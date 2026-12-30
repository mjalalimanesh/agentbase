CREATE TABLE versions (
  profile TEXT NOT NULL CHECK(length(profile)=64),
  revision TEXT NOT NULL CHECK(length(revision)=64),
  number INTEGER NOT NULL CHECK(number>0),
  saved_at INTEGER NOT NULL,
  document TEXT NOT NULL CHECK(length(document)<=65536),
  PRIMARY KEY(profile, revision), UNIQUE(profile,number)
) STRICT;
CREATE TABLE assignments (
  workspace TEXT NOT NULL,
  profile TEXT NOT NULL,
  revision TEXT NOT NULL,
  assignment TEXT NOT NULL,
  PRIMARY KEY(workspace,profile),
  FOREIGN KEY(profile,revision) REFERENCES versions(profile, revision)
) STRICT;
CREATE TABLE profile_runs (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  workspace TEXT NOT NULL,
  profile TEXT NOT NULL,
  revision TEXT NOT NULL,
  recorded_at INTEGER NOT NULL,
  record TEXT NOT NULL,
  FOREIGN KEY(profile,revision) REFERENCES versions(profile, revision) ON DELETE CASCADE
) STRICT;
CREATE INDEX recent_runs ON profile_runs(workspace,profile,id DESC);
PRAGMA user_version=1;
