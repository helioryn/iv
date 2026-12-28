CREATE TABLE IF NOT EXISTS approval (
    id TEXT PRIMARY KEY,
    decision_id TEXT,
    thread_id TEXT,
    project_id TEXT,
    requester TEXT,
    action TEXT NOT NULL,
    risk_tier TEXT NOT NULL,
    policy_rule TEXT,
    status TEXT NOT NULL DEFAULT 'pending',
    approver TEXT,
    decided_at TEXT,
    note TEXT,
    bounds TEXT
);

CREATE TABLE IF NOT EXISTS audit_event (
    id TEXT PRIMARY KEY,
    thread_id TEXT,
    project_id TEXT,
    actor TEXT NOT NULL,
    action TEXT NOT NULL,
    outcome TEXT NOT NULL,
    detail TEXT,
    ts TEXT NOT NULL
);
