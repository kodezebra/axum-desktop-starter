use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewNote {
    /// Optional client-generated id (offline outbox replay). Honored
    /// idempotently: creating twice with the same id returns the same note.
    #[serde(default)]
    pub id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserPublic {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role_id: String,
    pub role_name: String,
    pub active: bool,
    pub created_at: i64,
    #[serde(default)]
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub builtin: bool,
    pub permissions: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewUser {
    pub username: String,
    pub display_name: String,
    pub password: String,
    pub role_id: String,
}

/// Records a deletion so it can propagate during reviewed import.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tombstone {
    pub id: String,
    pub deleted_at: i64,
}

/// Export/import payload between a local offline node and the host.
/// Import is always previewed and confirmed by a human before applying.
#[derive(Debug, Clone, Deserialize)]
pub struct ImportPayload {
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(default)]
    pub deleted: Vec<Tombstone>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ImportPreview {
    pub creates: usize,
    pub updates: usize,
    pub deletes: usize,
    pub skips: usize,
    pub conflicts: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateNote {
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// Optimistic concurrency: the `updated_at` the client last saw.
    /// The update only applies when it still matches (else Conflict).
    pub expected_updated_at: i64,
}

