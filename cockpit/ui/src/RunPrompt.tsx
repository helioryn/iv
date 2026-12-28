import React, { useState } from "react";

const MAX_PROMPT_BYTES = 32 * 1024;

type Props = {
  threadId: string;
  token: () => string;
  onStarted: (sessionId: string) => void;
};

export function RunPrompt({ threadId, token, onStarted }: Props) {
  const [prompt, setPrompt] = useState("");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<string | null>(null);

  async function run(e: React.FormEvent) {
    e.preventDefault();
    if (!prompt.trim() || busy) return;
    if (new TextEncoder().encode(prompt).length > MAX_PROMPT_BYTES) {
      setStatus(`prompt is longer than ${MAX_PROMPT_BYTES} bytes`);
      return;
    }
    setBusy(true);
    try {
      const res = await fetch(`/api/threads/${encodeURIComponent(threadId)}/sessions`, {
        method: "POST",
        headers: { "Content-Type": "application/json", Authorization: `Bearer ${token()}` },
        body: JSON.stringify({ prompt }),
      });
      const data = await res.json();
      if (data.ok && data.session?.id) {
        onStarted(data.session.id);
        setPrompt("");
        setStatus(`session ${data.session.id} started`);
      } else {
        setStatus(data.error || "failed");
      }
    } catch {
      setStatus("failed");
    } finally {
      setBusy(false);
    }
  }

  return (
    <section>
      <h3>Infuse a prompt</h3>
      <form onSubmit={run} style={{ display: "flex", flexDirection: "column", gap: 4, maxWidth: 640 }}>
        <textarea placeholder="prompt" rows={3} maxLength={MAX_PROMPT_BYTES} value={prompt} onChange={(e) => setPrompt(e.target.value)} />
        <button type="submit" disabled={busy || !prompt.trim()}>Run</button>
        {status && <span style={{ fontSize: 12 }}>{status}</span>}
      </form>
    </section>
  );
}

/** A one-line summary of an event payload. */
export function eventSummary(payload: unknown): string {
  let value = payload;
  if (typeof value === "string") {
    try {
      value = JSON.parse(value);
    } catch {
      return payload as string;
    }
  }
  if (!value || typeof value !== "object") return value == null ? "" : String(value);
  const v = value as Record<string, unknown>;
  const parts = [v.kind, v.status, v.text, v.error].filter((x) => typeof x === "string");
  if (typeof v.code === "number") parts.push(`code ${v.code}`);
  if (typeof v.stderr === "string") parts.push(v.stderr.slice(-150));
  const text = parts.length ? parts.join(" · ") : JSON.stringify(value);
  return text.length > 200 ? `${text.slice(0, 200)}…` : text;
}
