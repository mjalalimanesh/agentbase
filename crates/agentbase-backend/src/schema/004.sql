CREATE TABLE bundle_pins (
    reference TEXT PRIMARY KEY CHECK (length(reference) = 64),
    digest TEXT NOT NULL CHECK (length(digest) = 64),
    observed_at INTEGER NOT NULL
) STRICT;
PRAGMA user_version = 4;
