use std::path::Path;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use crate::error::{CoreError, Result};

const MIGRATIONS: &[(i64, &str)] = &[(1, include_str!("migrations/0001_notes.sql"))];
const CURRENT_VERSION: i64 = 1;

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

type Job = Box<dyn FnOnce(&mut Connection) + Send>;

/// Cloneable handle to the single DB worker thread, which alone owns the
/// connection. Callers pass a closure; it runs to completion on that thread,
/// so no connection or transaction is ever held across an await.
#[derive(Clone)]
pub struct DbHandle {
    tx: mpsc::Sender<Job>,
}

impl DbHandle {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        migrate(&mut conn, path)?;

        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("db-worker".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    job(&mut conn);
                }
            })
            .map_err(|e| CoreError::Io(e.to_string()))?;
        Ok(Self { tx })
    }

    pub fn run<T, F>(&self, f: F) -> Result<T>
    where
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let (done_tx, done_rx) = mpsc::channel();
        let job: Job = Box::new(move |conn| {
            let _ = done_tx.send(f(conn));
        });
        self.tx
            .send(job)
            .map_err(|_| CoreError::Database("database worker stopped".into()))?;
        done_rx
            .recv()
            .map_err(|_| CoreError::Database("database worker stopped".into()))?
    }
}

// Only one migration exists today, so the pre-migration backup branch cannot
// fire yet; it becomes live when migration 2 lands.
#[allow(clippy::impossible_comparisons)]
fn migrate(conn: &mut Connection, path: &Path) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > CURRENT_VERSION {
        return Err(CoreError::Database(format!(
            "database version {version} is newer than this app supports ({CURRENT_VERSION})"
        )));
    }
    if version >= 1 && version < CURRENT_VERSION {
        backup(conn, path, version)?;
    }
    for (v, sql) in MIGRATIONS {
        if *v > version {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", v)?;
            tx.commit()?;
        }
    }
    Ok(())
}

fn backup(conn: &Connection, path: &Path, from_version: i64) -> Result<()> {
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
    let dir = path
        .parent()
        .map(|p| p.join("backups"))
        .ok_or_else(|| CoreError::Io("database path has no parent".into()))?;
    std::fs::create_dir_all(&dir)?;
    let dest = dir.join(format!(
        "app.db.pre-migration.{from_version}.{}.bak",
        now_ms()
    ));
    std::fs::copy(path, dest)?;
    Ok(())
}
