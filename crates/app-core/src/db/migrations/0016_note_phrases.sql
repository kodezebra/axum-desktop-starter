-- Personal note abbreviations (SmartPhrase-lite): typing ".abbr" plus
-- Space/Enter in a SOAP field expands to the clinician's own text.
CREATE TABLE IF NOT EXISTS note_phrases (
    id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    abbreviation TEXT NOT NULL,
    expansion TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE (user_id, abbreviation)
);

CREATE INDEX IF NOT EXISTS idx_note_phrases_user
    ON note_phrases (user_id, abbreviation);
