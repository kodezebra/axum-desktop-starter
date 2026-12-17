use rusqlite::params;

use crate::config::AppPaths;
use crate::db::{now_ms, DbHandle};
use crate::domain::{Message, NewMessage, NewNote, Note, UpdateNote};
use crate::error::{CoreError, Result};

pub struct Services {
    db: DbHandle,
}

impl Services {
    pub fn new(paths: &AppPaths) -> Result<Self> {
        Ok(Self {
            db: DbHandle::open(&paths.db_path())?,
        })
    }

    pub fn create_note(&self, input: NewNote) -> Result<Note> {
        let title = validate_title(&input.title)?;
        let now = now_ms();
        let note = Note {
            id: uuid::Uuid::new_v4().to_string(),
            title,
            body: input.body,
            created_at: now,
            updated_at: now,
        };
        let stored = note.clone();
        self.db.run(move |conn| {
            conn.execute(
                "INSERT INTO notes (id, title, body, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![stored.id, stored.title, stored.body, stored.created_at, stored.updated_at],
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
        self.db.run(move |conn| {
            let now = now_ms();
            let changed = conn.execute(
                "UPDATE notes SET title = ?2, body = ?3, updated_at = ?4 WHERE id = ?1",
                params![id, title, body, now],
            )?;
            if changed == 0 {
                return Err(CoreError::NotFound("note".into()));
            }
            conn.query_row(
                "SELECT id, title, body, created_at, updated_at FROM notes WHERE id = ?1",
                params![id],
                row_to_note,
            )
            .map_err(|_| CoreError::NotFound("note".into()))
        })
    }

    pub fn create_message(&self, input: NewMessage) -> Result<Message> {
        let sender_name = input.sender_name.trim().to_string();
        let body = input.body.trim().to_string();
        if sender_name.is_empty() {
            return Err(CoreError::InvalidInput("sender name must not be empty".into()));
        }
        if body.is_empty() {
            return Err(CoreError::InvalidInput("message must not be empty".into()));
        }
        if body.chars().count() > 4000 {
            return Err(CoreError::InvalidInput("message is too long".into()));
        }
        let room_id = input.room_id.trim().to_string();
        let message = Message {
            id: uuid::Uuid::new_v4().to_string(),
            room_id: if room_id.is_empty() {
                "general".to_string()
            } else {
                room_id
            },
            sender_name,
            body,
            created_at: now_ms(),
        };
        let stored = message.clone();
        self.db.run(move |conn| {
            conn.execute(
                "INSERT INTO messages (id, room_id, sender_name, body, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![stored.id, stored.room_id, stored.sender_name, stored.body, stored.created_at],
            )?;
            Ok(stored)
        })
    }

    /// Most recent `limit` messages of a room, oldest first for display.
    pub fn list_messages(&self, room_id: String, limit: usize) -> Result<Vec<Message>> {
        let limit = limit.clamp(1, 200);
        self.db.run(move |conn| {
            let mut stmt = conn.prepare(
                "SELECT id, room_id, sender_name, body, created_at FROM messages \
                 WHERE room_id = ?1 ORDER BY created_at DESC, rowid DESC LIMIT ?2",
            )?;
            let mut rows: Vec<Message> = stmt
                .query_map(params![room_id, limit as i64], row_to_message)?
                .collect::<std::result::Result<_, _>>()?;
            rows.reverse();
            Ok(rows)
        })
    }

    pub fn delete_note(&self, id: String) -> Result<()> {
        self.db.run(move |conn| {
            let changed = conn.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
            if changed == 0 {
                return Err(CoreError::NotFound("note".into()));
            }
            Ok(())
        })
    }
}

fn validate_title(title: &str) -> Result<String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err(CoreError::InvalidInput("title must not be empty".into()));
    }
    Ok(title)
}

fn row_to_message(row: &rusqlite::Row) -> rusqlite::Result<Message> {
    Ok(Message {
        id: row.get(0)?,
        room_id: row.get(1)?,
        sender_name: row.get(2)?,
        body: row.get(3)?,
        created_at: row.get(4)?,
    })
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
                title: " Shopping ".into(),
                body: "milk".into(),
            })
            .unwrap();
        assert_eq!(note.title, "Shopping");

        let found = svc.get_note(note.id.clone()).unwrap();
        assert_eq!(found.body, "milk");

        let updated = svc
            .update_note(
                note.id.clone(),
                UpdateNote {
                    title: "Groceries".into(),
                    body: "milk, eggs".into(),
                },
            )
            .unwrap();
        assert_eq!(updated.title, "Groceries");
        assert!(updated.updated_at >= updated.created_at);

        assert_eq!(svc.list_notes(Some("eggs".into())).unwrap().len(), 1);
        assert_eq!(svc.list_notes(Some("nomatch".into())).unwrap().len(), 0);

        svc.delete_note(note.id.clone()).unwrap();
        assert!(matches!(
            svc.get_note(note.id),
            Err(CoreError::NotFound(_))
        ));
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn messages_round_trip() {
        use crate::domain::NewMessage;
        let (svc, paths) = test_services();
        let first = svc
            .create_message(NewMessage {
                room_id: "general".into(),
                sender_name: "Ada".into(),
                body: "hello".into(),
            })
            .unwrap();
        svc.create_message(NewMessage {
            room_id: "general".into(),
            sender_name: "Bo".into(),
            body: "hi ada".into(),
        })
        .unwrap();
        let list = svc.list_messages("general".into(), 50).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, first.id); // oldest first
        assert_eq!(list[1].sender_name, "Bo");
        assert!(svc.list_messages("other".into(), 50).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }

    #[test]
    fn empty_title_rejected() {
        let (svc, paths) = test_services();
        let err = svc.create_note(NewNote {
            title: "  ".into(),
            body: String::new(),
        });
        assert!(matches!(err, Err(CoreError::InvalidInput(_))));
        let _ = std::fs::remove_dir_all(&paths.data_dir);
    }
}
