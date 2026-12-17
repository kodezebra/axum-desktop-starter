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
            lan: false,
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
        self.data_dir.join("droryx.db")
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
        std::fs::write(
            &path,
            serde_json::to_string_pretty(&config).unwrap_or_default(),
        )?;
        Ok(config)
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
