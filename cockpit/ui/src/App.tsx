import React, { useEffect, useState } from "react";

type Thread = {
  id: string;
  title: string;
  status: string;
};

function token(): string {
  return window.__IV_TOKEN__ || "";
}

export function App() {
  const [threads, setThreads] = useState<Thread[]>([]);
  const [selected, setSelected] = useState<string | null>(null);
  const [events, setEvents] = useState<any[]>([]);
  const [title, setTitle] = useState("");
  const [project, setProject] = useState("");

  async function loadThreads() {
    const res = await fetch("/api/threads", {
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
    const es = new EventSource(`/api/threads/${selected}/events/stream?token=${token()}`);
    es.onmessage = (e) => {
      try {
        const ev = JSON.parse(e.data);
        setEvents((prev) => [...prev, ev]);
      } catch {
        /* ignore */
      }
    };
    return () => es.close();
  }, [selected]);

  async function createThread(e: React.FormEvent) {
    e.preventDefault();
    await fetch("/api/threads", {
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

  return (
    <div style={{ display: "flex", height: "100vh" }}>
      <aside style={{ width: 260, borderRight: "1px solid #ccc", padding: 12 }}>
        <h2>IV / The Drip</h2>
        <p>Bag (roster cells placeholder)</p>
        <form onSubmit={createThread}>
          <input placeholder="project" value={project} onChange={(e) => setProject(e.target.value)} />
          <input placeholder="title" value={title} onChange={(e) => setTitle(e.target.value)} />
          <button type="submit">New thread</button>
        </form>
        <ul>
          {threads.map((t) => (
            <li key={t.id}>
              <button onClick={() => { setSelected(t.id); setEvents([]); }}>{t.title}</button>
            </li>
          ))}
        </ul>
      </aside>
      <main style={{ flex: 1, padding: 12, overflow: "auto" }}>
        <h3>Thread events</h3>
        <ul>
          {events.map((ev, i) => (
            <li key={i}>{ev.type} {ev.actor}</li>
          ))}
        </ul>
      </main>
    </div>
  );
}