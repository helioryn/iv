/** Split complete server-sent events off `buffer` and return their data with the remainder. */
export function parseSse(buffer: string): { events: string[]; rest: string } {
  const parts = buffer.replace(/\r\n/g, "\n").split("\n\n");
  const rest = parts.pop() ?? "";
  const events: string[] = [];
  for (const part of parts) {
    const data = part
      .split("\n")
      .filter((line) => line.startsWith("data:"))
      .map((line) => line.slice(5).replace(/^ /, ""));
    if (data.length) events.push(data.join("\n"));
  }
  return { events, rest };
}

const RETRY_MIN = 500;
const RETRY_MAX = 10000;
const STABLE_AFTER = 5000;

function seqOf(data: string): number | undefined {
  try {
    const seq = JSON.parse(data)?.seq;
    return typeof seq === "number" ? seq : undefined;
  } catch {
    return undefined;
  }
}

/**
 * Stream server-sent events with the token in a header. Reconnects with backoff and skips events
 * already delivered. Returns a function that closes the stream.
 */
export function streamEvents(
  url: string,
  token: string,
  onEvent: (data: string) => void,
  keyOf?: (data: string) => string
): () => void {
  const controller = new AbortController();
  const { signal } = controller;
  let lastSeq = -Infinity;
  const seen = new Set<string>();
  const deliver = (data: string) => {
    if (signal.aborted) return;
    if (keyOf) {
      const key = keyOf(data);
      if (seen.has(key)) return;
      seen.add(key);
      onEvent(data);
      return;
    }
    const seq = seqOf(data);
    if (seq !== undefined) {
      if (seq <= lastSeq) return;
      lastSeq = seq;
    }
    onEvent(data);
  };
  const wait = (ms: number) =>
    new Promise<void>((resolve) => {
      const done = () => {
        clearTimeout(timer);
        signal.removeEventListener("abort", done);
        resolve();
      };
      const timer = setTimeout(done, ms);
      signal.addEventListener("abort", done);
    });
  (async () => {
    let delay = RETRY_MIN;
    while (!signal.aborted) {
      try {
        const res = await fetch(url, {
          headers: { Authorization: `Bearer ${token}`, Accept: "text/event-stream" },
          signal,
        });
        if (res.status === 401 || res.status === 403 || res.status === 404) return;
        if (res.ok && res.body) {
          const opened = Date.now();
          try {
            const reader = res.body.getReader();
            const decoder = new TextDecoder();
            let buffer = "";
            for (;;) {
              const { done, value } = await reader.read();
              if (done) break;
              const parsed = parseSse(buffer + decoder.decode(value, { stream: true }));
              buffer = parsed.rest;
              parsed.events.forEach(deliver);
            }
          } finally {
            if (Date.now() - opened >= STABLE_AFTER) delay = RETRY_MIN;
          }
        }
      } catch {
        /* retry below */
      }
      if (signal.aborted) return;
      await wait(delay);
      delay = Math.min(delay * 2, RETRY_MAX);
    }
  })();
  return () => controller.abort();
}
