use std::path::PathBuf;

use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};
use crate::identity;

/// Persistent server settings in `<data_dir>/config.json`.
/// Precedence: defaults < config file < CLI flags.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileConfig {
    pub port: u16,
    pub lan: bool,
    pub log_level: String,
}

impl Default for FileConfig {
    fn default() -> Self {
        Self {
            port: identity::DEFAULT_PORT,
            // app-server is a LAN product: bind all interfaces by default.
            // `--no-lan` (or "lan": false in config.json) opts back to loopback.
            lan: true,
            log_level: "info".to_string(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct RawFileConfig {
    port: Option<u16>,
    lan: Option<bool>,
    log_level: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub data_dir: PathBuf,
}

impl AppPaths {
    pub fn resolve() -> Result<Self> {
        let dirs = ProjectDirs::from(
            identity::QUALIFIER,
            identity::ORGANIZATION,
            identity::APP_SLUG,
        )
        .ok_or_else(|| {
            AppError::Io(std::io::Error::other(
                "could not determine OS data directory",
            ))
        })?;
        let data_dir = dirs.data_dir().to_path_buf();
        std::fs::create_dir_all(&data_dir)?;
        Ok(Self { data_dir })
    }

    pub fn with_data_dir(data_dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&data_dir)?;
        Ok(Self { data_dir })
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_dir.join("app.sqlite")
    }

    /// Standard clinical reference library, kept apart from operational
    /// and facility data. Rebuildable from a dataset.
    pub fn reference_db_path(&self) -> PathBuf {
        self.data_dir.join("references.sqlite")
    }

    pub fn log_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn lock_path(&self) -> PathBuf {
        self.data_dir.join("app.lock")
    }

    pub fn runtime_path(&self) -> PathBuf {
        self.data_dir.join("runtime.json")
    }

    /// Stable per-install host identity, persisted on first use.
    pub fn config_path(&self) -> PathBuf {
        self.data_dir.join("config.json")
    }

    /// Load config.json, creating it with defaults on first run. Missing
    /// fields fall back to defaults.
    pub fn load_file_config(&self) -> Result<FileConfig> {
        let path = self.config_path();
        if path.exists() {
            let text = std::fs::read_to_string(&path)?;
            let raw: RawFileConfig = serde_json::from_str(&text).map_err(|e| {
                AppError::Io(std::io::Error::other(format!(
                    "parse {}: {e}",
                    path.display()
                )))
            })?;
            let d = FileConfig::default();
            return Ok(FileConfig {
                port: raw.port.unwrap_or(d.port),
                lan: raw.lan.unwrap_or(d.lan),
                log_level: raw.log_level.unwrap_or(d.log_level),
            });
        }
        let config = FileConfig::default();
        self.save_file_config(&config)?;
        Ok(config)
    }

    /// Persist settings (used to remember `--lan` so later plain launches
    /// stay in LAN mode). Writes via a temp file in the same directory.
    pub fn save_file_config(&self, config: &FileConfig) -> Result<()> {
        let tmp = self.data_dir.join("config.json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(config).unwrap_or_default())?;
        std::fs::rename(&tmp, self.config_path())?;
        Ok(())
    }

    pub fn host_id(&self) -> Result<String> {
        let path = self.data_dir.join("host-id.txt");
        if let Ok(existing) = std::fs::read_to_string(&path) {
            let existing = existing.trim();
            if !existing.is_empty() {
                return Ok(existing.to_string());
            }
        }
        let id = uuid::Uuid::new_v4().to_string();
        std::fs::write(&path, &id)?;
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::{AppPaths, FileConfig};

    #[test]
    fn save_and_load_file_config_roundtrip() {
        let dir = std::env::temp_dir().join(format!("droryx-config-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let paths = AppPaths::with_data_dir(dir.clone()).expect("paths");
        let cfg = FileConfig {
            port: 8899,
            lan: true,
            log_level: "info".to_string(),
        };
        paths.save_file_config(&cfg).expect("save");
        let loaded = paths.load_file_config().expect("load");
        assert!(loaded.lan);
        assert_eq!(loaded.port, 8899);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
