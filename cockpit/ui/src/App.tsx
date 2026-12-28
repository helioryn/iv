import React, { useEffect, useMemo, useState } from "react";
import "./drip.css";
import { RunPrompt, eventSummary } from "./RunPrompt";
import { streamEvents } from "./stream";

type Thread = {
  id: string;
  title: string;
  status: string;
  project_id?: string;
  worktree_path?: string;
  branch?: string;
  permission_mode?: string;
};

type EventItem = {
  seq?: number;
  type?: string;
  actor?: string;
  ts?: string;
  payload?: unknown;
  receipt_refs?: string[];
  session_id?: string | null;
};

type FileChange = { path: string; code: string };

type WorktreeStatus = {
  branch: string;
  default_branch: string;
  on_default_branch: boolean;
  staged: FileChange[];
  unstaged: FileChange[];
  untracked: string[];
  clean: boolean;
};

type RosterCell = {
  role: string;
  actor?: string | null;
  thread_id?: string | null;
  session_id?: string | null;
  status: string;
};

type TaskRecord = {
  id: string;
  title: string;
  status: string;
  owner_role?: string | null;
  risk_tier?: string | null;
};

type DecisionRecord = {
  id: string;
  scope?: string | null;
  text: string;
  source_ref?: string | null;
};

type ApprovalRecord = {
  id: string;
  action: string;
  status: string;
  risk_tier: string;
};

type ReceiptRecord = {
  id: string;
  kind: string;
  reference: string;
};

type ReplayFrame = {
  seq: number;
  ts: string;
  event_type: string;
  actor: string;
  payload?: unknown;
  receipt_refs?: string[];
};

type LiveSnapshot = {
  roster: RosterCell[];
  bag_level: number;
  drip_rate: number;
  infusions: ReplayFrame[];
  tasks: TaskRecord[];
  events_total: number;
};

type MergeReadiness = {
  ready: boolean;
  review_ok: boolean;
  checks_green: boolean;
  head_sha: string;
  reasons: string[];
};

declare global {
  interface Window {
    __IV_TOKEN__?: string;
  }
}

function token(): string {
  if (typeof window !== "undefined" && window.__IV_TOKEN__) {
    return window.__IV_TOKEN__;
  }
  if (typeof document !== "undefined") {
    const meta =
      document.querySelector('meta[name="iv-token"]') ||
      document.querySelector('meta[name="cockpit-token"]');
    const content = meta?.getAttribute("content");
    if (content) return content;
  }
  return "";
}

const API = "/api";

const MODES = ["supervised", "auto_accept", "auto", "full_access"] as const;
const MODE_LABELS: Record<string, string> = {
  supervised: "Supervised",
  auto_accept: "Auto-accept",
  auto: "Auto",
  full_access: "Full access",
};

async function apiFetch(path: string, opts?: RequestInit) {
  const res = await fetch(`${API}${path}`, {
    ...opts,
    headers: { ...(opts?.headers || {}), Authorization: `Bearer ${token()}` },
  });
  return res.json();
}

function isSessionStart(payload: unknown): boolean {
  try {
    const value = typeof payload === "string" ? JSON.parse(payload) : payload;
    return (value as any)?.kind === "session.start";
  } catch {
    return false;
  }
}

function isChecksRefresh(payload: unknown): boolean {
  try {
    const value = typeof payload === "string" ? JSON.parse(payload) : payload;
    return (value as any)?.checks_status !== undefined;
  } catch {
    return false;
  }
}

export function App() {
  const [threads, setThreads] = useState<Thread[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [events, setEvents] = useState<EventItem[]>([]);
  const [title, setTitle] = useState("");
  const [project, setProject] = useState("");
  const [sessionId, setSessionId] = useState("");
  const [stopResult, setStopResult] = useState<string | null>(null);

  const [status, setStatus] = useState<WorktreeStatus | null>(null);
  const [diffText, setDiffText] = useState("");
  const [diffKind, setDiffKind] = useState<"unstaged" | "staged" | "untracked">("unstaged");
  const [mode, setMode] = useState<string>("supervised");
  const [showFullAccessWarning, setShowFullAccessWarning] = useState(false);
  const [pendingMode, setPendingMode] = useState<string | null>(null);
  const [confirmAction, setConfirmAction] = useState<string | null>(null);
  const [commitMsg, setCommitMsg] = useState("");
  const [prTitle, setPrTitle] = useState("");
  const [prBody, setPrBody] = useState("");
  const [actionResult, setActionResult] = useState<string | null>(null);

  const [live, setLive] = useState<LiveSnapshot | null>(null);
  const [tasks, setTasks] = useState<TaskRecord[]>([]);
  const [decisions, setDecisions] = useState<DecisionRecord[]>([]);
  const [approvals, setApprovals] = useState<ApprovalRecord[]>([]);
  const [receipts, setReceipts] = useState<ReceiptRecord[]>([]);
  const [replay, setReplay] = useState<ReplayFrame[]>([]);
  const [readiness, setReadiness] = useState<MergeReadiness | null>(null);
  const [taskTitle, setTaskTitle] = useState("");
  const [decisionTitle, setDecisionTitle] = useState("");
  const [reviewActor, setReviewActor] = useState("reviewer");
  const [reviewSha, setReviewSha] = useState("");
  const [reviewVerdict, setReviewVerdict] = useState("approve");
  const [uiError, setUiError] = useState<string | null>(null);

  async function loadThreads() {
    const data = await apiFetch("/threads");
    setThreads((data.threads || []).filter((t: Thread) => t.title !== "institution"));
  }

  async function loadLive() {
    const data = await apiFetch("/live");
    if (data.ok && data.live) setLive(data.live);
  }

  async function loadInstitution() {
    const [t, d, a, r] = await Promise.all([
      apiFetch("/tasks"),
      apiFetch("/decisions"),
      apiFetch("/approvals"),
      apiFetch("/receipts"),
    ]);
    setTasks(t.tasks || []);
    setDecisions(d.decisions || []);
    setApprovals(a.approvals || []);
    setReceipts(r.receipts || []);
  }

  async function loadStatus(tid: string) {
    const data = await apiFetch(`/threads/${tid}/worktree/status`);
    if (data.ok) setStatus(data.status);
  }

  async function loadDiff(tid: string, kind: "unstaged" | "staged" | "untracked") {
    const q =
      kind === "staged" ? "staged=true" : kind === "untracked" ? "untracked=true" : "staged=false";
    const data = await apiFetch(`/threads/${tid}/worktree/diff?${q}`);
    if (data.ok) setDiffText(data.diff || "");
  }

  async function loadReplay(tid: string) {
    const data = await apiFetch(`/threads/${tid}/replay`);
    if (data.ok) setReplay(data.replay || []);
  }

  async function loadReadiness(tid: string) {
    const data = await apiFetch(`/threads/${tid}/merge-readiness`);
    if (data.ok) setReadiness(data.readiness);
  }

  useEffect(() => {
    loadThreads();
    loadLive();
    loadInstitution();
    let timer: ReturnType<typeof setTimeout> | undefined;
    const close = streamEvents(
      `${API}/live/events`,
      token(),
      () => {
        clearTimeout(timer);
        timer = setTimeout(() => {
          loadLive().catch(() => {});
          loadInstitution().catch(() => {});
        }, 100);
      },
      (data) => data
    );
    return () => {
      clearTimeout(timer);
      close();
    };
  }, []);

  useEffect(() => {
    if (!selected) return;
    setEvents([]);
    setSessionId("");
    setStopResult(null);
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const refreshRunning = () => {
      clearTimeout(timer);
      timer = setTimeout(() => {
        fetch(`${API}/threads/${encodeURIComponent(selected)}/sessions`, {
          headers: { Authorization: `Bearer ${token()}` },
        })
          .then((res) => res.json())
          .then((data) => {
            if (live && typeof data.running === "string") setSessionId(data.running);
          })
          .catch(() => {});
      }, 50);
    };
    refreshRunning();
    let refresh: ReturnType<typeof setTimeout> | undefined;
    let gateChanged = false;
    const refreshThread = (ev: EventItem) => {
      // Readiness queries GitHub checks, so harness output does not trigger it.
      if (!ev.session_id && !isChecksRefresh(ev.payload)) gateChanged = true;
      clearTimeout(refresh);
      refresh = setTimeout(() => {
        loadLive().catch(() => {});
        loadReplay(selected).catch(() => {});
        if (gateChanged) loadReadiness(selected).catch(() => {});
        gateChanged = false;
      }, 100);
    };
    const close = streamEvents(`${API}/threads/${encodeURIComponent(selected)}/events`, token(), (data) => {
      try {
        const ev = JSON.parse(data) as EventItem;
        setEvents((prev) => (ev.seq !== undefined && prev.some((x) => x.seq === ev.seq) ? prev : [...prev, ev]));
        if (ev.session_id && isSessionStart(ev.payload)) refreshRunning();
        refreshThread(ev);
      } catch {
        /* ignore */
      }
    });
    return () => {
      live = false;
      clearTimeout(timer);
      clearTimeout(refresh);
      close();
    };
  }, [selected]);

  useEffect(() => {
    if (!selected) return;
    setStatus(null);
    setDiffText("");
    setReplay([]);
    setReadiness(null);
    const t = threads.find((x) => x.id === selected);
    if (t?.permission_mode) setMode(t.permission_mode);
    loadStatus(selected).catch(() => {});
    loadDiff(selected, "unstaged").catch(() => {});
    loadReplay(selected).catch(() => {});
    loadReadiness(selected).catch(() => {});
  }, [selected, threads]);

  async function createThread(e: React.FormEvent) {
    e.preventDefault();
    const res = await fetch(`${API}/threads`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token()}`,
      },
      body: JSON.stringify({ project, title }),
    });
    const data = await res.json();
    if (!data.ok) {
      setUiError(data.error || "thread create failed");
      return;
    }
    setUiError(null);
    setTitle("");
    loadThreads();
    loadLive();
  }

  async function stopSession(e: React.FormEvent) {
    e.preventDefault();
    if (!sessionId) return;
    const res = await fetch(`${API}/sessions/${encodeURIComponent(sessionId)}/stop`, {
      method: "POST",
      headers: { Authorization: `Bearer ${token()}` },
    });
    const data = await res.json();
    setStopResult(data.ok ? "stopped" : data.error || "failed");
  }

  function requestModeChange(newMode: string) {
    if (newMode === "full_access") {
      setPendingMode(newMode);
      setShowFullAccessWarning(true);
    } else {
      applyMode(newMode);
    }
  }

  async function applyMode(newMode: string) {
    if (!selected) return;
    const data = await apiFetch(`/threads/${selected}/mode`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ mode: newMode, confirm: newMode === "full_access" }),
    });
    if (data.ok) {
      setMode(data.mode || newMode);
      setThreads((prev) => prev.map((t) => (t.id === selected ? { ...t, permission_mode: data.mode || newMode } : t)));
    } else {
      setActionResult(data.error || "mode change failed");
    }
    setShowFullAccessWarning(false);
    setPendingMode(null);
  }

  async function doCommit() {
    if (!selected) return;
    const data = await apiFetch(`/threads/${selected}/commit`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ message: commitMsg, confirm: true }),
    });
    setActionResult(data.ok ? `committed ${data.commit_sha}` : data.error || "commit failed");
    setConfirmAction(null);
    loadStatus(selected);
    loadDiff(selected, diffKind);
  }

  async function doPush() {
    if (!selected) return;
    const data = await apiFetch(`/threads/${selected}/push`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ confirm: true }),
    });
    setActionResult(data.ok ? "pushed" : data.error || "push failed");
    setConfirmAction(null);
  }

  async function doPr() {
    if (!selected) return;
    const data = await apiFetch(`/threads/${selected}/pr`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ title: prTitle, body: prBody, confirm: true }),
    });
    setActionResult(data.ok ? `PR: ${data.pr_url}` : data.error || "PR failed");
    setConfirmAction(null);
  }

  async function createTask(e: React.FormEvent) {
    e.preventDefault();
    if (!project || !taskTitle) return;
    await apiFetch("/tasks", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ project, title: taskTitle, request: taskTitle }),
    });
    setTaskTitle("");
    loadInstitution();
    loadLive();
  }

  async function createDecision(e: React.FormEvent) {
    e.preventDefault();
    if (!project || !decisionTitle) return;
    await apiFetch("/decisions", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ project, title: decisionTitle, bullets: [decisionTitle] }),
    });
    setDecisionTitle("");
    loadInstitution();
  }

  async function decideApproval(id: string, approve: boolean) {
    await apiFetch(`/approvals/${id}/decide`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ approve, role: "master", approver: "master" }),
    });
    loadInstitution();
  }

  async function startReview() {
    if (!selected) return;
    const data = await apiFetch(`/threads/${selected}/review/start`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ actor: reviewActor }),
    });
    setActionResult(data.ok ? `review checkout ${data.checkout}` : data.error || "review start failed");
  }

  async function submitReview() {
    if (!selected) return;
    const data = await apiFetch(`/threads/${selected}/review`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        actor: reviewActor,
        role: "reviewer",
        verdict: reviewVerdict,
        head_sha: reviewSha || readiness?.head_sha || "",
      }),
    });
    setActionResult(data.ok ? `review ${data.review?.verdict}` : data.error || "review failed");
    loadReadiness(selected);
  }

  async function requestMerge() {
    if (!selected) return;
    setConfirmAction("merge");
  }

  async function doMerge() {
    if (!selected) return;
    const data = await apiFetch(`/threads/${selected}/merge`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ confirm: true, role: "master", actor: "master" }),
    });
    setActionResult(data.ok ? "merged" : data.error || "merge blocked");
    setConfirmAction(null);
    loadReadiness(selected);
  }

  const bagFill = useMemo(() => {
    if (!live) return 0;
    return Math.min(100, live.bag_level * 12);
  }, [live]);

  return (
    <div className="drip-shell">
      <aside className="bag">
        <h2>IV / The Drip</h2>
        <section>
          <h3>Bag</h3>
          <p className="muted">
            bag level {live ? live.bag_level : 0} · drip rate {live ? live.drip_rate : 0}/min · events{" "}
            {live ? live.events_total : 0}
          </p>
          <div className="bag-meter" data-testid="bag-level">
            <span style={{ width: `${bagFill}%` }} />
          </div>
        </section>
        <section>
          <h3>Roster cells</h3>
          <div data-testid="roster-cells">
            {(live?.roster || []).map((cell) => (
              <div
                key={cell.role}
                className={`cell${cell.status !== "idle" ? " active" : ""}`}
                data-testid={`cell-${cell.role}`}
              >
                {cell.role}
                <div className="muted">{cell.status}</div>
              </div>
            ))}
            {!live?.roster?.length && <p className="muted">no roster assignments yet</p>}
          </div>
        </section>
        <section>
          <h3>Threads</h3>
          <form onSubmit={createThread} style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <input placeholder="project" value={project} onChange={(e) => setProject(e.target.value)} />
            <input placeholder="title" value={title} onChange={(e) => setTitle(e.target.value)} />
            <button type="submit">New thread</button>
          </form>
          <ul style={{ listStyle: "none", padding: 0 }}>
            {threads.map((t) => (
              <li key={t.id}>
                <button onClick={() => { setSelected(t.id); setEvents([]); }}>{t.title}</button>
              </li>
            ))}
          </ul>
        </section>
        <section>
          <h3>Stop session</h3>
          <form onSubmit={stopSession} style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <input placeholder="session id" value={sessionId} onChange={(e) => setSessionId(e.target.value)} />
            <button type="submit">Stop</button>
            {stopResult && <span style={{ fontSize: 12 }}>{stopResult}</span>}
          </form>
        </section>
      </aside>
      <main className="main">
        <section className="bloodstream" data-testid="bloodstream">
          <div className="vein" />
          <h3 style={{ margin: 12 }}>Bloodstream</h3>
          <p className="muted" style={{ margin: "0 12px" }}>
            live infusions from daemon events only
          </p>
          <ul data-testid="infusions">
            {(live?.infusions || []).map((inf, i) => (
              <li key={`${inf.ts}-${inf.seq}-${i}`}>
                {inf.event_type} · {inf.actor} · seq {inf.seq}
              </li>
            ))}
          </ul>
          {!live?.infusions?.length && <p className="muted" style={{ margin: 12 }}>no infusions yet</p>}
        </section>

        {uiError && <div data-testid="ui-error" className="panel">{uiError}</div>}

        {selected && <RunPrompt key={selected} threadId={selected} token={token} onStarted={setSessionId} />}
        <h3>Thread events</h3>
        <ul>
          {events.map((ev, i) => (
            <li key={i}>
              {ev.type} {ev.actor}{" "}
              {ev.session_id && <code title="session id" style={{ fontSize: 11 }}>{ev.session_id} </code>}
              <span style={{ color: "#666" }}>{eventSummary(ev.payload)}</span>
              {ev.receipt_refs?.length ? ` · ${ev.receipt_refs.join(", ")}` : ""}
            </li>
          ))}
        </ul>

        <section className="panel">
          <h3>Tasks</h3>
          <form onSubmit={createTask} style={{ display: "flex", gap: 4 }}>
            <input placeholder="task title" value={taskTitle} onChange={(e) => setTaskTitle(e.target.value)} />
            <button type="submit">Record task</button>
          </form>
          <ul data-testid="task-rail">
            {tasks.map((t) => (
              <li key={t.id}>
                {t.id} · {t.title} · {t.status}
              </li>
            ))}
          </ul>
        </section>

        <section className="panel">
          <h3>Decisions</h3>
          <form onSubmit={createDecision} style={{ display: "flex", gap: 4 }}>
            <input
              placeholder="decision title"
              value={decisionTitle}
              onChange={(e) => setDecisionTitle(e.target.value)}
            />
            <button type="submit">Record decision</button>
          </form>
          <ul>
            {decisions.map((d) => (
              <li key={d.id}>
                {d.scope || d.text} {d.source_ref ? `· ${d.source_ref}` : ""}
              </li>
            ))}
          </ul>
        </section>

        <section className="panel">
          <h3>Approvals</h3>
          <ul data-testid="approval-list">
            {approvals.map((a) => (
              <li key={a.id}>
                {a.action} · {a.status} · {a.risk_tier}{" "}
                {a.status === "pending" && (
                  <>
                    <button onClick={() => decideApproval(a.id, true)}>Approve</button>
                    <button onClick={() => decideApproval(a.id, false)}>Deny</button>
                  </>
                )}
              </li>
            ))}
          </ul>
        </section>

        <section className="panel">
          <h3>Receipts</h3>
          <ul data-testid="receipt-list">
            {receipts.map((r) => (
              <li key={r.id}>
                {r.kind}: {r.reference}
              </li>
            ))}
          </ul>
        </section>

        {selected && (
          <section className="panel">
            <h3>Permission mode</h3>
            <select
              value={mode}
              onChange={(e) => requestModeChange(e.target.value)}
              data-testid="mode-selector"
            >
              {MODES.map((m) => (
                <option key={m} value={m}>{MODE_LABELS[m]}</option>
              ))}
            </select>

            <h3 style={{ marginTop: 12 }}>Worktree status</h3>
            {status && (
              <div data-testid="worktree-status">
                <div>branch: {status.branch}</div>
                <div>on default branch: {String(status.on_default_branch)}</div>
                <div>clean: {String(status.clean)}</div>
                <div>staged: {status.staged.map((f) => f.path).join(", ")}</div>
                <div>unstaged: {status.unstaged.map((f) => f.path).join(", ")}</div>
                <div>untracked: {status.untracked.join(", ")}</div>
              </div>
            )}

            <div style={{ marginTop: 8 }}>
              <button onClick={() => { setDiffKind("unstaged"); if (selected) loadDiff(selected, "unstaged"); }} data-testid="unstaged-tab">Unstaged</button>
              <button onClick={() => { setDiffKind("staged"); if (selected) loadDiff(selected, "staged"); }} data-testid="staged-tab">Staged</button>
              <button onClick={() => { setDiffKind("untracked"); if (selected) loadDiff(selected, "untracked"); }} data-testid="untracked-tab">Untracked</button>
            </div>
            <pre style={{ background: "#f4f4f4", padding: 8, maxHeight: 200, overflow: "auto" }} data-testid="diff-view">{diffText}</pre>

            <h3 style={{ marginTop: 12 }}>Independent review</h3>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <input value={reviewActor} onChange={(e) => setReviewActor(e.target.value)} placeholder="reviewer actor" />
              <input value={reviewSha} onChange={(e) => setReviewSha(e.target.value)} placeholder="head sha" />
              <select value={reviewVerdict} onChange={(e) => setReviewVerdict(e.target.value)} data-testid="verdict-selector">
                <option value="approve">approve</option>
                <option value="approve_with_notes">approve_with_notes</option>
                <option value="fail">fail</option>
              </select>
              <button onClick={startReview} data-testid="review-start">Start review checkout</button>
              <button onClick={submitReview} data-testid="review-submit">Submit verdict</button>
            </div>
            {readiness && (
              <div data-testid="merge-readiness">
                ready: {String(readiness.ready)} · review: {String(readiness.review_ok)} · checks:{" "}
                {String(readiness.checks_green)}
                {readiness.reasons.length ? ` · ${readiness.reasons.join("; ")}` : ""}
              </div>
            )}

            <h3 style={{ marginTop: 12 }}>Replay</h3>
            <ol data-testid="replay-timeline">
              {replay.map((frame) => (
                <li key={frame.seq}>
                  #{frame.seq} {frame.ts} {frame.event_type} {frame.actor}
                  {frame.receipt_refs?.length ? ` · ${frame.receipt_refs.join(", ")}` : ""}
                </li>
              ))}
            </ol>

            <h3 style={{ marginTop: 12 }}>Actions</h3>
            <div style={{ display: "flex", gap: 8 }}>
              <button onClick={() => setConfirmAction("commit")} data-testid="commit-btn">Commit</button>
              <button onClick={() => setConfirmAction("push")} data-testid="push-btn">Push</button>
              <button onClick={() => setConfirmAction("pr")} data-testid="pr-btn">PR</button>
              <button onClick={requestMerge} data-testid="merge-btn">Merge</button>
            </div>
            {actionResult && <div style={{ fontSize: 12, marginTop: 4 }}>{actionResult}</div>}

            {confirmAction === "commit" && (
              <div className="confirm-overlay">
                <div data-testid="confirm-dialog">
                  <p>Confirm commit?</p>
                  <input placeholder="commit message" value={commitMsg} onChange={(e) => setCommitMsg(e.target.value)} />
                  <button onClick={doCommit} data-testid="confirm-yes">Yes</button>
                  <button onClick={() => setConfirmAction(null)} data-testid="confirm-no">No</button>
                </div>
              </div>
            )}
            {confirmAction === "push" && (
              <div className="confirm-overlay">
                <div data-testid="confirm-dialog">
                  <p>Confirm push?</p>
                  <button onClick={doPush} data-testid="confirm-yes">Yes</button>
                  <button onClick={() => setConfirmAction(null)} data-testid="confirm-no">No</button>
                </div>
              </div>
            )}
            {confirmAction === "pr" && (
              <div className="confirm-overlay">
                <div data-testid="confirm-dialog">
                  <p>Confirm PR?</p>
                  <input placeholder="PR title" value={prTitle} onChange={(e) => setPrTitle(e.target.value)} />
                  <textarea placeholder="PR body" value={prBody} onChange={(e) => setPrBody(e.target.value)} />
                  <button onClick={doPr} data-testid="confirm-yes">Yes</button>
                  <button onClick={() => setConfirmAction(null)} data-testid="confirm-no">No</button>
                </div>
              </div>
            )}
            {confirmAction === "merge" && (
              <div className="confirm-overlay">
                <div data-testid="confirm-dialog">
                  <p>Confirm merge? This stays blocked until independent review and green checks.</p>
                  <button onClick={doMerge} data-testid="confirm-yes">Yes</button>
                  <button onClick={() => setConfirmAction(null)} data-testid="confirm-no">No</button>
                </div>
              </div>
            )}
          </section>
        )}

        {showFullAccessWarning && (
          <div data-testid="full-access-warning" style={{ position: "fixed", top: 0, left: 0, right: 0, bottom: 0, background: "rgba(0,0,0,0.5)", display: "flex", alignItems: "center", justifyContent: "center" }}>
            <div style={{ background: "#fff", padding: 16, borderRadius: 8 }}>
              <h3>Full-access warning</h3>
              <p>Full-access mode allows actions outside the worktree. Hard blocks still apply.</p>
              <button onClick={() => applyMode(pendingMode || "full_access")} data-testid="full-access-confirm">I understand</button>
              <button onClick={() => { setShowFullAccessWarning(false); setPendingMode(null); }} data-testid="full-access-cancel">Cancel</button>
            </div>
          </div>
        )}
      </main>
    </div>
  );
}
