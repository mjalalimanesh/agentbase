-- Reviews contain local IDs and enums only. Pruning an anchor also removes its review.
CREATE TABLE inbox_reviews (
    alert TEXT PRIMARY KEY CHECK (length(alert) = 64),
    revision TEXT NOT NULL CHECK (length(revision) = 64),
    updated_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    mode TEXT NOT NULL CHECK (mode IN ('acknowledged','investigating','exception')),
    event_id INTEGER REFERENCES events(id) ON DELETE CASCADE,
    snapshot_id INTEGER REFERENCES snapshots(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX inbox_expiry ON inbox_reviews(expires_at);
CREATE TABLE inbox_preferences (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    preferences TEXT NOT NULL
) STRICT;
PRAGMA user_version = 5;
