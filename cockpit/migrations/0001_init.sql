CREATE TABLE IF NOT EXISTS project (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    path TEXT NOT NULL,
    default_branch TEXT NOT NULL DEFAULT 'main',
    source_root TEXT,
    archived_at TEXT
);

CREATE TABLE IF NOT EXISTS thread (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES project(id),
    title TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'active',
    worktree_path TEXT,
    branch TEXT,
    base_ref TEXT,
    permission_mode TEXT NOT NULL DEFAULT 'supervised',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS session (
    id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL REFERENCES thread(id),
    adapter_id TEXT NOT NULL,
    role TEXT,
    external_session_ref TEXT,
    model_label TEXT,
    cwd TEXT,
    status TEXT NOT NULL DEFAULT 'running',
    started_at TEXT NOT NULL,
    ended_at TEXT
);

CREATE TABLE IF NOT EXISTS event (
    id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL REFERENCES thread(id),
    session_id TEXT,
    seq INTEGER NOT NULL,
    ts TEXT NOT NULL,
    event_type TEXT NOT NULL,
    actor TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    parent_id TEXT,
    UNIQUE(thread_id, seq)
);

CREATE TABLE IF NOT EXISTS policy_decision (
    id TEXT PRIMARY KEY,
    thread_id TEXT,
    project_id TEXT,
    action TEXT NOT NULL,
    risk_tier TEXT NOT NULL,
    allowed INTEGER NOT NULL,
    reason TEXT NOT NULL,
    decided_at TEXT NOT NULL
);
