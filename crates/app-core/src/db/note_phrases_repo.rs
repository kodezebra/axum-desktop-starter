use crate::db::support::parse_time;
use crate::domain::clinical::NotePhrase;
use crate::error::Result;
use rusqlite::{params, Connection};
use uuid::Uuid;

const COLUMNS: &str = "id, user_id, abbreviation, expansion, created_at, updated_at";

fn row_to_phrase(row: &rusqlite::Row<'_>) -> rusqlite::Result<NotePhrase> {
    Ok(NotePhrase {
        id: row.get::<_, String>(0)?.parse().unwrap_or_else(|_| Uuid::nil()),
        user_id: row.get(1)?,
        abbreviation: row.get(2)?,
        expansion: row.get(3)?,
        created_at: parse_time(row.get(4)?),
        updated_at: parse_time(row.get(5)?),
    })
}

pub fn list_for_user(conn: &Connection, user_id: &str) -> Result<Vec<NotePhrase>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM note_phrases WHERE user_id = ?1 ORDER BY abbreviation"
    ))?;
    let rows = stmt.query_map(params![user_id], row_to_phrase)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn upsert(conn: &Connection, phrase: &NotePhrase) -> Result<NotePhrase> {
    conn.execute(
        "INSERT INTO note_phrases (id, user_id, abbreviation, expansion, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(user_id, abbreviation) DO UPDATE SET
            expansion = excluded.expansion,
            updated_at = excluded.updated_at",
        params![
            phrase.id.to_string(),
            phrase.user_id,
            phrase.abbreviation,
            phrase.expansion,
            phrase.created_at.to_rfc3339(),
            phrase.updated_at.to_rfc3339(),
        ],
    )?;
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM note_phrases WHERE user_id = ?1 AND abbreviation = ?2"),
        params![phrase.user_id, phrase.abbreviation],
        row_to_phrase,
    )
    .map_err(Into::into)
}

pub fn delete_for_user(conn: &Connection, id: Uuid, user_id: &str) -> Result<bool> {
    let n = conn.execute(
        "DELETE FROM note_phrases WHERE id = ?1 AND user_id = ?2",
        params![id.to_string(), user_id],
    )?;
    Ok(n > 0)
}
