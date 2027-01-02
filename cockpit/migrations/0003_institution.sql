-- P3-S5 institution layer: roles, records projection, reviews, receipts.
-- Markdown under work/ remains canonical; these tables are operational state
-- plus a rebuildable projection.

CREATE TABLE IF NOT EXISTS role (
    id TEXT PRIMARY KEY,
    brief TEXT NOT NULL,
    default_permission_mode TEXT NOT NULL,
    can_edit INTEGER NOT NULL,
    can_commit INTEGER NOT NULL,
    can_push INTEGER NOT NULL,
    can_review INTEGER NOT NULL,
    can_merge INTEGER NOT NULL,
    can_approve INTEGER NOT NULL,
    read_only_checkout INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS roster_assignment (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES project(id),
    thread_id TEXT REFERENCES thread(id),
    session_id TEXT,
    role_id TEXT NOT NULL REFERENCES role(id),
    actor TEXT NOT NULL,
    assigned_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS task (
    id TEXT NOT NULL,
    project_id TEXT NOT NULL REFERENCES project(id),
    title TEXT NOT NULL,
    status TEXT NOT NULL,
    owner_role TEXT,
    risk_tier TEXT,
    thread_ids TEXT,
    brief_path TEXT,
    links TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (project_id, id)
);

CREATE TABLE IF NOT EXISTS decision (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES project(id),
    scope TEXT,
    text TEXT NOT NULL,
    approved_action TEXT,
    decided_by TEXT,
    decided_at TEXT NOT NULL,
    source_ref TEXT
);

CREATE TABLE IF NOT EXISTS review (
    id TEXT PRIMARY KEY,
    thread_id TEXT NOT NULL REFERENCES thread(id),
    project_id TEXT,
    pr_ref TEXT,
    branch TEXT,
    head_sha TEXT NOT NULL,
    reviewer_role TEXT NOT NULL,
    reviewer_actor TEXT NOT NULL,
    author_actor TEXT,
    adapter TEXT,
    model TEXT,
    verdict TEXT NOT NULL,
    findings TEXT,
    independent_of_author INTEGER NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS receipt (
    id TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    reference TEXT NOT NULL,
    path TEXT,
    line_start INTEGER,
    line_end INTEGER,
    sha TEXT,
    project_id TEXT,
    thread_id TEXT,
    event_id TEXT,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS pull_request (
    thread_id TEXT PRIMARY KEY REFERENCES thread(id),
    pr_number INTEGER,
    pr_url TEXT,
    pr_state TEXT,
    checks_status TEXT,
    head_sha TEXT,
    updated_at TEXT NOT NULL
);

ALTER TABLE thread ADD COLUMN role TEXT;
ALTER TABLE thread ADD COLUMN author TEXT;
ALTER TABLE thread ADD COLUMN head_sha TEXT;
ALTER TABLE thread ADD COLUMN checks_status TEXT;
ALTER TABLE thread ADD COLUMN review_worktree_path TEXT;

ALTER TABLE event ADD COLUMN receipt_refs TEXT;

ALTER TABLE approval ADD COLUMN request_event_id TEXT;
ALTER TABLE approval ADD COLUMN created_at TEXT;
