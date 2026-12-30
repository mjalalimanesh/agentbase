-- Per-workspace redacted imports. The scope, generation and store instance
-- protect review tokens against deletion, recovery and concurrent edits.
CREATE TABLE trace_grants (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    instance BLOB NOT NULL CHECK(length(instance) = 16),
    generation INTEGER NOT NULL DEFAULT 0 CHECK(generation >= 0)
) STRICT;
INSERT INTO trace_grants(singleton, instance) VALUES (1, randomblob(16));
CREATE TABLE traces (
    id TEXT PRIMARY KEY CHECK(length(id) = 64),
    revision TEXT NOT NULL CHECK(length(revision) = 64),
    first_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    summary TEXT NOT NULL,
    payload TEXT NOT NULL
) STRICT;
CREATE INDEX trace_expiry ON traces(expires_at);
PRAGMA user_version = 7;
