import React, { useEffect, useState } from "react";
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
  payload?: any;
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

  async function loadThreads() {
    const data = await apiFetch("/threads");
    setThreads(data.threads || []);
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

  useEffect(() => {
    loadThreads();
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
    const close = streamEvents(`${API}/threads/${encodeURIComponent(selected)}/events`, token(), (data) => {
      try {
        const ev = JSON.parse(data) as EventItem;
        setEvents((prev) => (ev.seq !== undefined && prev.some((x) => x.seq === ev.seq) ? prev : [...prev, ev]));
        if (ev.session_id && isSessionStart(ev.payload)) refreshRunning();
      } catch {
        /* ignore */
      }
    });
    return () => {
      live = false;
      clearTimeout(timer);
      close();
    };
  }, [selected]);

  useEffect(() => {
    if (!selected) return;
    setStatus(null);
    setDiffText("");
    const t = threads.find((x) => x.id === selected);
    if (t?.permission_mode) setMode(t.permission_mode);
    loadStatus(selected).catch(() => {});
    loadDiff(selected, "unstaged").catch(() => {});
  }, [selected, threads]);

  async function createThread(e: React.FormEvent) {
    e.preventDefault();
    await fetch(`${API}/threads`, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token()}`,
      },
      body: JSON.stringify({ project, title }),
    });
    setTitle("");
    loadThreads();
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

  return (
    <div className="drip-shell" style={{ display: "flex", height: "100vh", fontFamily: "sans-serif" }}>
      <aside style={{ width: 280, borderRight: "1px solid #ccc", padding: 12, display: "flex", flexDirection: "column", gap: 12 }}>
        <h2>IV / The Drip</h2>
        <section>
          <h3>Bag</h3>
          <p style={{ color: "#666", fontSize: 12 }}>roster cells placeholder</p>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 4 }}>
            {Array.from({ length: 8 }).map((_, i) => (
              <div key={i} style={{ border: "1px solid #ddd", borderRadius: 4, padding: 4, textAlign: "center", fontSize: 10 }}>
                cell {i + 1}
              </div>
            ))}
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
      <main style={{ flex: 1, padding: 12, overflow: "auto" }}>
        {selected && <RunPrompt key={selected} threadId={selected} token={token} onStarted={setSessionId} />}
        <h3>Thread events</h3>
        <ul>
          {events.map((ev, i) => (
            <li key={i}>
              {ev.type} {ev.actor}{" "}
              {ev.session_id && <code title="session id" style={{ fontSize: 11 }}>{ev.session_id} </code>}
              <span style={{ color: "#666" }}>{eventSummary(ev.payload)}</span>
            </li>
          ))}
        </ul>

        {selected && (
          <section style={{ marginTop: 16 }}>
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

            <h3 style={{ marginTop: 12 }}>Actions</h3>
            <div style={{ display: "flex", gap: 8 }}>
              <button onClick={() => setConfirmAction("commit")} data-testid="commit-btn">Commit</button>
              <button onClick={() => setConfirmAction("push")} data-testid="push-btn">Push</button>
              <button onClick={() => setConfirmAction("pr")} data-testid="pr-btn">PR</button>
            </div>
            {actionResult && <div style={{ fontSize: 12, marginTop: 4 }}>{actionResult}</div>}

            {confirmAction === "commit" && (
              <div data-testid="confirm-dialog" style={{ border: "1px solid #999", padding: 8, marginTop: 8 }}>
                <p>Confirm commit?</p>
                <input placeholder="commit message" value={commitMsg} onChange={(e) => setCommitMsg(e.target.value)} />
                <button onClick={doCommit} data-testid="confirm-yes">Yes</button>
                <button onClick={() => setConfirmAction(null)} data-testid="confirm-no">No</button>
              </div>
            )}
            {confirmAction === "push" && (
              <div data-testid="confirm-dialog" style={{ border: "1px solid #999", padding: 8, marginTop: 8 }}>
                <p>Confirm push?</p>
                <button onClick={doPush} data-testid="confirm-yes">Yes</button>
                <button onClick={() => setConfirmAction(null)} data-testid="confirm-no">No</button>
              </div>
            )}
            {confirmAction === "pr" && (
              <div data-testid="confirm-dialog" style={{ border: "1px solid #999", padding: 8, marginTop: 8 }}>
                <p>Confirm PR?</p>
                <input placeholder="PR title" value={prTitle} onChange={(e) => setPrTitle(e.target.value)} />
                <textarea placeholder="PR body" value={prBody} onChange={(e) => setPrBody(e.target.value)} />
                <button onClick={doPr} data-testid="confirm-yes">Yes</button>
                <button onClick={() => setConfirmAction(null)} data-testid="confirm-no">No</button>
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
