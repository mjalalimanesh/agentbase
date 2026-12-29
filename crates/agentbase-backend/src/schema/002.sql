CREATE TABLE activity_consent (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    generation INTEGER NOT NULL DEFAULT 0,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1))
) STRICT;
INSERT INTO activity_consent (singleton) VALUES (1);

CREATE TABLE events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    generation INTEGER NOT NULL,
    sequence INTEGER NOT NULL CHECK (sequence > 0),
    received_at INTEGER NOT NULL,
    snapshot_id INTEGER REFERENCES snapshots(id) ON DELETE SET NULL,
    conflict INTEGER NOT NULL DEFAULT 0,
    payload TEXT NOT NULL,
    UNIQUE (session_id, sequence)
) STRICT;
CREATE INDEX events_by_time ON events(received_at);
CREATE INDEX events_by_snapshot ON events(snapshot_id);
PRAGMA user_version = 2;
