-- The process that runs each session, so sessions left behind by a dead process can be ended.
CREATE TABLE IF NOT EXISTS session_owner (
    session_id TEXT PRIMARY KEY REFERENCES session(id),
    pid INTEGER NOT NULL,
    pid_start TEXT NOT NULL DEFAULT ''
);
