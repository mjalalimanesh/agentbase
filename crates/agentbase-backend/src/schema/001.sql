CREATE TABLE snapshots (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    observed_at INTEGER NOT NULL,
    resources INTEGER NOT NULL,
    incomplete INTEGER NOT NULL,
    payload TEXT NOT NULL
) STRICT;
CREATE INDEX snapshots_by_time ON snapshots(observed_at);
PRAGMA user_version = 1;
