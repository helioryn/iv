import React, { useEffect, useState } from "react";
import { RunPrompt, eventSummary } from "./RunPrompt";

type Thread = {
  id: string;
  title: string;
  status: string;
  project_id?: string;
};

type EventItem = {
  seq?: number;
  type?: string;
  actor?: string;
  ts?: string;
  payload?: any;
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

export function App() {
  const [threads, setThreads] = useState<Thread[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [events, setEvents] = useState<EventItem[]>([]);
  const [title, setTitle] = useState("");
  const [project, setProject] = useState("");
  const [sessionId, setSessionId] = useState("");
  const [stopResult, setStopResult] = useState<string | null>(null);

  async function loadThreads() {
    const res = await fetch(`${API}/threads`, {
      headers: { Authorization: `Bearer ${token()}` },
    });
    const data = await res.json();
    setThreads(data.threads || []);
  }

  useEffect(() => {
    loadThreads();
  }, []);

  useEffect(() => {
    if (!selected) return;
    setEvents([]);
    const es = new EventSource(`${API}/threads/${selected}/events?token=${encodeURIComponent(token())}`);
    es.onmessage = (e) => {
      try {
        const ev = JSON.parse(e.data) as EventItem;
        setEvents((prev) => (ev.seq !== undefined && prev.some((x) => x.seq === ev.seq) ? prev : [...prev, ev]));
      } catch {
        /* ignore */
      }
    };
    return () => es.close();
  }, [selected]);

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
            <li key={i}>{ev.type} {ev.actor} <span style={{ color: "#666" }}>{eventSummary(ev.payload)}</span></li>
          ))}
        </ul>
      </main>
    </div>
  );
}