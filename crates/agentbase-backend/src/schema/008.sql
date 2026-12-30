-- Optional project comparisons. Only explicitly selected captures have
-- repository-scoped fingerprints. Revoking extra context forgets them.
CREATE TABLE worktree_snapshots (
    snapshot_id INTEGER PRIMARY KEY REFERENCES snapshots(id) ON DELETE CASCADE,
    checkout TEXT NOT NULL,
    payload TEXT NOT NULL
) STRICT;

CREATE TRIGGER unlink_worktree_snapshots
AFTER UPDATE OF generation ON activity_consent
WHEN NEW.generation != OLD.generation
BEGIN
    DELETE FROM worktree_snapshots;
END;
PRAGMA user_version = 8;
