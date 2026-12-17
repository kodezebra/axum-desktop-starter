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
    pub title: String,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateNote {
    pub title: String,
    #[serde(default)]
    pub body: String,
}

/// A chat message. Deliberately minimal: display name instead of user
/// accounts (real identity arrives with pairing/accounts), one implicit
/// shared room unless a clone adds more.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub room_id: String,
    pub sender_name: String,
    pub body: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NewMessage {
    #[serde(default = "default_room")]
    pub room_id: String,
    pub sender_name: String,
    pub body: String,
}

fn default_room() -> String {
    "general".to_string()
}
