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

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateNote {
    pub title: String,
    #[serde(default)]
    pub body: String,
    /// Optimistic concurrency: the `updated_at` the client last saw.
    /// The update only applies when it still matches (else Conflict).
    pub expected_updated_at: i64,
}

