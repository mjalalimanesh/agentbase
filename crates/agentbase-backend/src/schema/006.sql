-- Additional context requires separate opt-in. Existing stream grants remain narrow.
ALTER TABLE activity_consent ADD COLUMN connections INTEGER NOT NULL DEFAULT 0
    CHECK (connections IN (0,1) AND (connections = 0 OR enabled = 1));

CREATE TABLE stream_origins (
    event_id INTEGER PRIMARY KEY REFERENCES events(id) ON DELETE CASCADE,
    payload TEXT NOT NULL
) STRICT;
PRAGMA user_version = 6;
