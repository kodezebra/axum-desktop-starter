use rusqlite::{params, OptionalExtension};

use crate::config::AppPaths;
use crate::db::{now_ms, DbHandle};
use crate::domain::{ImportPayload, ImportPreview, NewNote, Note, Tombstone, UpdateNote};
use crate::error::{CoreError, Result};

pub struct Services {
    db: DbHandle,
    paths: AppPaths,
}

impl Services {
    pub fn new(paths: &AppPaths) -> Result<Self> {
        Ok(Self {
            db: DbHandle::open(&paths.db_path())?,
            paths: paths.clone(),
        })
    }

    pub fn note_count(&self) -> Result<i64> {
        self.db.run(|conn| {
            let count: i64 = conn.query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))?;
            Ok(count)
        })
    }

    /// `PRAGMA integrity_check` on the live database ("ok" when healthy).
    pub fn integrity_check(&self) -> Result<String> {
        self.db.run(|conn| integrity_of_conn(conn))
    }

    /// Verify a database file without disturbing the live connection.
    pub fn verify_db_file(path: &std::path::Path) -> Result<String> {
        let conn = rusqlite::Connection::open(path)?;
        integrity_of_conn(&conn)
    }

    /// Consistent copy of the database file (checkpointed inside the DB
    /// worker job, so no write can interleave with the copy), verified with
    /// an integrity check before it is handed out.
    pub fn backup_to(&self, dest: std::path::PathBuf) -> Result<()> {
        let source = self.paths.db_path();
        let verify_path = dest.clone();
        self.db.run(move |conn| {
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&source, &dest)?;
            let result = Self::verify_db_file(&verify_path)?;
            if result != "ok" {
                return Err(CoreError::Database(format!(
                    "backup failed integrity check: {result}"
                )));
            }
            Ok(())
        })
    }

    pub fn create_note(&self, input: NewNote) -> Result<Note> {
        let title = validate_title(&input.title)?;
        let id = match &input.id {
            Some(id) if !id.trim().is_empty() => uuid::Uuid::parse_str(id.trim())
                .map(|u| u.to_string())
                .map_err(|_| CoreError::InvalidInput("id must be a UUID".into()))?,
            _ => uuid::Uuid::new_v4().to_string(),
        };
        let now = now_ms();
        let note = Note {
            id,
            title,
            body: input.body,
            created_at: now,
            updated_at: now,
        };
        self.db.run(move |conn| {
            // OR IGNORE makes offline-outbox retries idempotent: a replayed
            // create returns the already-stored row instead of duplicating.
            conn.execute(
                "INSERT OR IGNORE INTO notes (id, title, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![note.id, note.title, note.body, note.created_at, note.updated_at],
            )?;
            let stored = conn.query_row(
                "SELECT id, title, body, created_at, updated_at FROM notes WHERE id = ?1",
                params![note.id],
                row_to_note,
            )?;
            Ok(stored)
        })
    }

    pub fn list_notes(&self, search: Option<String>) -> Result<Vec<Note>> {
        self.db.run(move |conn| {
            let pattern = search
                .as_deref()
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .map(|q| format!("%{q}%"));
            let mut notes = Vec::new();
            if let Some(pattern) = pattern {
                let mut stmt = conn.prepare(
                    "SELECT id, title, body, created_at, updated_at FROM notes \
                     WHERE title LIKE ?1 OR body LIKE ?1 \
                     ORDER BY updated_at DESC, created_at DESC",
                )?;
                let rows = stmt.query_map(params![pattern], row_to_note)?;
                for r in rows {
                    notes.push(r?);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, title, body, created_at, updated_at FROM notes \
                     ORDER BY updated_at DESC, created_at DESC",
                )?;
                let rows = stmt.query_map([], row_to_note)?;
                for r in rows {
                    notes.push(r?);
                }
            }
            Ok(notes)
        })
    }

    pub fn get_note(&self, id: String) -> Result<Note> {
        self.db.run(move |conn| {
            conn.query_row(
                "SELECT id, title, body, created_at, updated_at FROM notes WHERE id = ?1",
                params![id],
                row_to_note,
            )
            .map_err(|_| CoreError::NotFound("note".into()))
        })
    }

    pub fn update_note(&self, id: String, input: UpdateNote) -> Result<Note> {
        let title = validate_title(&input.title)?;
        let body = input.body;
        let expected = input.expected_updated_at;
        self.db.run(move |conn| {
            let now = now_ms();
            let changed = conn.execute(
                "UPDATE notes SET title = ?2, body = ?3, updated_at = ?4 \
                 WHERE id = ?1 AND updated_at = ?5",
                params![id, title, body, now, expected],
            )?;
            if changed == 0 {
                let exists: Option<i64> = conn
                    .query_row("SELECT 1 FROM notes WHERE id = ?1", params![id], |r| r.get(0))
                    .optional()?;
                return Err(if exists.is_some() {
                    CoreError::Conflict("note was changed elsewhere".into())
                } else {
                    CoreError::NotFound("note".into())
                });
            }
            conn.query_row(
                "SELECT id, title, body, created_at, updated_at FROM notes WHERE id = ?1",
                params![id],
                row_to_note,
            )
            .map_err(|_| CoreError::NotFound("note".into()))
        })
    }

    pub fn delete_note(&self, id: String) -> Result<()> {
        self.db.run(move |conn| {
            let tx = conn.transaction()?;
            let changed = tx.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
            if changed == 0 {
                return Err(CoreError::NotFound("note".into()));
            }
            tx.execute(
                "INSERT OR IGNORE INTO tombstones (id, deleted_at) VALUES (?1, ?2)",
                params![id, now_ms()],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_tombstones(&self) -> Result<Vec<Tombstone>> {
        self.db.run(|conn| {
            let mut stmt = conn.prepare("SELECT id, deleted_at FROM tombstones ORDER BY deleted_at")?;
            let rows = stmt.query_map([], |r| {
                Ok(Tombstone {
                    id: r.get(0)?,
                    deleted_at: r.get(1)?,
                })
            })?;
            Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
        })
    }

    /// Classify an import payload against current state without applying.
    pub fn preview_import(&self, payload: ImportPayload) -> Result<ImportPreview> {
        self.db.run(move |conn| classify_import(conn, &payload))
    }

    /// Apply a previously previewed import. Incoming notes win only when
    /// strictly newer; tombstones delete only when not older than the host
    /// copy. Everything else is reported as a skipped conflict — nothing is
    /// silently overwritten. Caller backs up before calling this.
    pub fn apply_import(&self, payload: ImportPayload) -> Result<ImportPreview> {
        for note in &payload.notes {
            validate_title(&note.title)?;
        }
        self.db.run(move |conn| {
            let preview = classify_import(conn, &payload)?;
            let tx = conn.transaction()?;
            for note in &payload.notes {
                tx.execute(
                    "INSERT INTO notes (id, title, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5) \
                     ON CONFLICT(id) DO UPDATE SET title = excluded.title, body = excluded.body, \
                     created_at = excluded.created_at, updated_at = excluded.updated_at \
                     WHERE excluded.updated_at > notes.updated_at",
                    params![note.id, note.title, note.body, note.created_at, note.updated_at],
                )?;
            }
            for tomb in &payload.deleted {
                tx.execute(
                    "DELETE FROM notes WHERE id = ?1 AND updated_at <= ?2",
                    params![tomb.id, tomb.deleted_at],
                )?;
                tx.execute(
                    "INSERT OR IGNORE INTO tombstones (id, deleted_at) VALUES (?1, ?2)",
                    params![tomb.id, tomb.deleted_at],
                )?;
            }
            tx.commit()?;
            Ok(preview)
        })
    }
}

fn classify_import(conn: &rusqlite::Connection, payload: &ImportPayload) -> Result<ImportPreview> {
    let mut preview = ImportPreview::default();
    for note in &payload.notes {
        let existing: Option<(String, String, i64)> = conn
            .query_row(
                "SELECT title, body, updated_at FROM notes WHERE id = ?1",
                params![note.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match existing {
            None => preview.creates += 1,
            Some((title, body, updated_at)) => {
                if note.updated_at > updated_at {
                    preview.updates += 1;
                } else if note.title == title && note.body == body {
                    preview.skips += 1;
                } else {
                    preview.skips += 1;
                    preview.conflicts.push(note.id.clone());
                }
            }
        }
    }
    for tomb in &payload.deleted {
        let existing: Option<i64> = conn
            .query_row("SELECT updated_at FROM notes WHERE id = ?1", params![tomb.id], |r| {
                r.get(0)
            })
            .optional()?;
        match existing {
            None => preview.skips += 1,
            Some(updated_at) if tomb.deleted_at >= updated_at => preview.deletes += 1,
            Some(_) => {
                preview.skips += 1;
                preview.conflicts.push(tomb.id.clone());
            }
        }
    }
    Ok(preview)
}

fn integrity_of_conn(conn: &rusqlite::Connection) -> Result<String> {
    let mut stmt = conn.prepare("PRAGMA integrity_check")?;
    let rows: Vec<String> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(rows.join("; "))
}

fn validate_title(title: &str) -> Result<String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err(CoreError::InvalidInput("title must not be empty".into()));
    }
    Ok(title)
}

fn row_to_note(row: &rusqlite::Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        title: row.get(1)?,
        body: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{NewNote, UpdateNote};

    fn test_services() -> (Services, AppPaths) {
        let dir = std::env::temp_dir().join(format!("app-core-test-{}", uuid::Uuid::new_v4()));
        let paths = AppPaths::with_data_dir(dir).unwrap();
        let services = Services::new(&paths).unwrap();
        (services, paths)
    }

    #[test]
    fn crud_round_trip() {
        let (svc, paths) = test_services();
        let note = svc
            .create_note(NewNote {
                id: None,
                title: " Shopping ".into(),
                body: "milk".into(),
            })
            .unwrap();
        assert_eq!(note.title, "Shopping");

        let found = svc.get_note(note.id.clone()).unwrap();
        assert_eq!(found.body, "milk");

        let created_at = note.created_at;
        let updated = svc
            .update_note(
                note.id.clone(),
                UpdateNote {
                    title: "Groceries".into(),
                    body: "milk, eggs".into(),
                    expected_updated_at: created_at,
                },
            )
            .unwrap();
        assert_eq!(updated.title, "Groceries");
        assert!(updated.updated_at >= updated.created_at);

        // Stale writers lose instead of silently overwriting.
        let stale = svc.update_note(
            note.id.clone(),
            UpdateNote {
                title: "Stale".into(),
                body: String::new(),
                expected_updated_at: created_at - 1000,
            },
        );
        assert!(matches!(stale, Err(CoreError::Conflict(_))));

        assert_eq!(svc.list_notes(Some("eggs".into())).unwrap().len(), 1);
        assert_eq!(svc.list_notes(Some("nomatch".into())).unwrap().len(), 0);

        svc.delete_note(note.id.clone()).unwrap();
        assert!(matches!(
            svc.get_note(note.id.clone()),
            Err(CoreError::NotFound(_))
        ));
        assert!(svc.list_tombstones().unwrap().iter().any(|t| t.id == note.id));
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn create_with_client_id_is_idempotent() {
        let (svc, paths) = test_services();
        let id = uuid::Uuid::new_v4().to_string();
        let first = svc
            .create_note(NewNote {
                id: Some(id.clone()),
                title: "Once".into(),
                body: "a".into(),
            })
            .unwrap();
        let second = svc
            .create_note(NewNote {
                id: Some(id),
                title: "Twice".into(),
                body: "b".into(),
            })
            .unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(svc.list_notes(None).unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn backup_is_verified() {
        let (svc, paths) = test_services();
        svc.create_note(NewNote {
            id: None,
            title: "Kept".into(),
            body: "in backup".into(),
        })
        .unwrap();
        assert_eq!(svc.integrity_check().unwrap(), "ok");
        let dest = paths.data_dir.join("backups/test.db");
        svc.backup_to(dest.clone()).unwrap();
        assert_eq!(Services::verify_db_file(&dest).unwrap(), "ok");
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn reviewed_import_preview_and_apply() {
        use crate::domain::{ImportPayload, Tombstone};
        let (svc, paths) = test_services();
        let base = svc
            .create_note(NewNote {
                id: None,
                title: "Host".into(),
                body: "v1".into(),
            })
            .unwrap();

        // Newer incoming version wins; stale incoming version conflicts.
        let newer = Note {
            title: "Local newer".into(),
            updated_at: base.updated_at + 1000,
            ..base.clone()
        };
        let preview = svc
            .preview_import(ImportPayload {
                notes: vec![newer.clone()],
                deleted: vec![],
            })
            .unwrap();
        assert_eq!(preview.updates, 1);
        let applied = svc
            .apply_import(ImportPayload {
                notes: vec![newer],
                deleted: vec![],
            })
            .unwrap();
        assert_eq!(applied.updates, 1);
        assert_eq!(svc.get_note(base.id.clone()).unwrap().title, "Local newer");

        let stale = Note {
            title: "Stale".into(),
            updated_at: base.updated_at,
            ..base.clone()
        };
        let preview = svc
            .preview_import(ImportPayload {
                notes: vec![stale],
                deleted: vec![],
            })
            .unwrap();
        assert_eq!(preview.conflicts, vec![base.id.clone()]);

        // Tombstone deletes only when not older than the host copy.
        let now = svc.get_note(base.id.clone()).unwrap().updated_at;
        let report = svc
            .apply_import(ImportPayload {
                notes: vec![],
                deleted: vec![Tombstone {
                    id: base.id.clone(),
                    deleted_at: now + 1000,
                }],
            })
            .unwrap();
        assert_eq!(report.deletes, 1);
        assert!(svc.get_note(base.id).is_err());
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn empty_title_rejected() {
        let (svc, paths) = test_services();
        let err = svc.create_note(NewNote {
            id: None,
            title: "  ".into(),
            body: String::new(),
        });
        assert!(matches!(err, Err(CoreError::InvalidInput(_))));
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }
}
