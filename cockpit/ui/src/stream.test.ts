import { afterEach, expect, it, vi } from "vitest";
import { streamEvents } from "./stream";

afterEach(() => {
  vi.useRealTimers();
});

const sse = (...seqs: number[]) => ({
  ok: true,
  status: 200,
  body: new Response(seqs.map((seq) => `data: ${JSON.stringify({ seq })}\n\n`).join("")).body,
});

it("reconnects with backoff and does not repeat events", async () => {
  vi.useFakeTimers();
  const fetchMock = vi
    .fn()
    .mockResolvedValueOnce(sse(1, 2))
    .mockRejectedValueOnce(new Error("down"))
    .mockResolvedValueOnce(sse(1, 2, 3))
    .mockResolvedValue({ ok: false, status: 401 });
  (globalThis as any).fetch = fetchMock;
  const seen: number[] = [];
  const close = streamEvents("/e", "tok", (d) => seen.push(JSON.parse(d).seq));
  await vi.advanceTimersByTimeAsync(0);
  expect(seen).toEqual([1, 2]);
  await vi.advanceTimersByTimeAsync(500);
  expect(fetchMock).toHaveBeenCalledTimes(2);
  await vi.advanceTimersByTimeAsync(999);
  expect(fetchMock).toHaveBeenCalledTimes(2);
  await vi.advanceTimersByTimeAsync(1);
  expect(seen).toEqual([1, 2, 3]);
  // A connection that closed right away does not reset the backoff.
  await vi.advanceTimersByTimeAsync(1999);
  expect(fetchMock).toHaveBeenCalledTimes(3);
  await vi.advanceTimersByTimeAsync(1);
  expect(fetchMock).toHaveBeenCalledTimes(4);
  await vi.advanceTimersByTimeAsync(20000);
  expect(fetchMock).toHaveBeenCalledTimes(4);
  close();
});

it("stops reconnecting once closed", async () => {
  vi.useFakeTimers();
  const fetchMock = vi.fn().mockRejectedValue(new Error("down"));
  (globalThis as any).fetch = fetchMock;
  const close = streamEvents("/e", "tok", () => {});
  await vi.advanceTimersByTimeAsync(0);
  close();
  await vi.advanceTimersByTimeAsync(20000);
  expect(fetchMock).toHaveBeenCalledTimes(1);
});

it("resets the backoff after a stable connection", async () => {
  vi.useFakeTimers();
  let end!: () => void;
  const stable = {
    ok: true,
    status: 200,
    body: new ReadableStream({ start: (c) => { end = () => c.close(); } }),
  };
  const fetchMock = vi
    .fn()
    .mockRejectedValueOnce(new Error("down"))
    .mockResolvedValueOnce(stable)
    .mockResolvedValue({ ok: false, status: 401 });
  (globalThis as any).fetch = fetchMock;
  const close = streamEvents("/e", "tok", () => {});
  await vi.advanceTimersByTimeAsync(500);
  expect(fetchMock).toHaveBeenCalledTimes(2);
  await vi.advanceTimersByTimeAsync(6000);
  end();
  await vi.advanceTimersByTimeAsync(500);
  expect(fetchMock).toHaveBeenCalledTimes(3);
  close();
});
