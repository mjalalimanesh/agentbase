-- Command categories and review indicators require a new opt-in.
UPDATE activity_consent SET enabled = 0, generation = generation + 1 WHERE enabled = 1;
PRAGMA user_version = 3;
