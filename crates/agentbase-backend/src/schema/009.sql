-- Materialize only bounded review metadata at capture. Either snapshot
-- disappearing also erases the comparison and decisions made against it.
CREATE TABLE snapshot_changes (
    newer INTEGER PRIMARY KEY REFERENCES snapshots(id) ON DELETE CASCADE,
    older INTEGER NOT NULL REFERENCES snapshots(id) ON DELETE CASCADE,
    payload TEXT NOT NULL,
    CHECK (older < newer)
) STRICT;
CREATE INDEX snapshot_changes_older ON snapshot_changes(older);
ALTER TABLE inbox_reviews ADD COLUMN baseline_id INTEGER REFERENCES snapshots(id) ON DELETE CASCADE;
CREATE INDEX inbox_review_baseline ON inbox_reviews(baseline_id);
PRAGMA user_version = 9;
