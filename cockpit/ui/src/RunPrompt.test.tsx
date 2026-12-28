import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { initLaunch, watchLaunch } from "./launch";
import { parseSse } from "./stream";
import { RunPrompt, eventSummary } from "./RunPrompt";

afterEach(() => {
  cleanup();
  delete window.__IV_TOKEN__;
  window.sessionStorage.clear();
  window.history.replaceState(null, "", "/");
});

function exchange(token: string) {
  const fetchMock = vi.fn().mockResolvedValue({ ok: true, json: async () => ({ ok: true, token }) });
  (globalThis as any).fetch = fetchMock;
  return fetchMock;
}

describe("launch", () => {
  it("exchanges the fragment code and strips it from the address bar", async () => {
    const fetchMock = exchange("abc");
    window.history.replaceState(null, "", "/?a=1#launch=c0de");
    expect(await initLaunch()).toBe(true);
    expect(fetchMock.mock.calls[0][0]).toBe("/api/launch");
    expect(JSON.parse(fetchMock.mock.calls[0][1].body)).toEqual({ code: "c0de" });
    expect(window.__IV_TOKEN__).toBe("abc");
    expect(window.location.hash).toBe("");
    expect(window.location.search).toBe("?a=1");
    delete window.__IV_TOKEN__;
    await initLaunch();
    expect(window.__IV_TOKEN__).toBe("abc");
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it("keeps a token set by the desktop host", async () => {
    window.__IV_TOKEN__ = "host";
    window.sessionStorage.setItem("iv-token", "old");
    await initLaunch();
    expect(window.__IV_TOKEN__).toBe("host");
  });

  it("leaves other fragments alone", async () => {
    window.history.replaceState(null, "", "/#section");
    await initLaunch();
    expect(window.__IV_TOKEN__).toBeUndefined();
    expect(window.location.hash).toBe("#section");
  });

  it("works when sessionStorage is unavailable", async () => {
    const spy = vi.spyOn(window, "sessionStorage", "get").mockImplementation(() => {
      throw new Error("denied");
    });
    try {
      expect(await initLaunch()).toBe(true);
      exchange("abc");
      window.history.replaceState(null, "", "/#launch=c0de");
      expect(await initLaunch()).toBe(true);
      expect(window.__IV_TOKEN__).toBe("abc");
    } finally {
      spy.mockRestore();
    }
  });

  it("reports a rejected code", async () => {
    (globalThis as any).fetch = vi.fn().mockResolvedValue({ ok: false });
    window.history.replaceState(null, "", "/#launch=used");
    expect(await initLaunch()).toBe(false);
    expect(window.__IV_TOKEN__).toBeUndefined();
  });

  it("handles a launch fragment pasted into an open tab", async () => {
    exchange("fresh");
    const onChange = vi.fn();
    const unwatch = watchLaunch(onChange);
    window.location.hash = "#launch=next";
    await waitFor(() => expect(onChange).toHaveBeenCalledWith(true));
    expect(window.__IV_TOKEN__).toBe("fresh");
    expect(window.location.hash).toBe("");
    unwatch();
  });
});

describe("parseSse", () => {
  it("splits complete events and keeps the remainder", () => {
    expect(parseSse(": keep-alive\n\ndata: one\n\ndata: tw")).toEqual({ events: ["one"], rest: "data: tw" });
  });
});

describe("RunPrompt", () => {
  it("starts a session on the thread", async () => {
    const fetchMock = vi.fn().mockResolvedValue({ json: async () => ({ ok: true, session: { id: "s1" } }) });
    (globalThis as any).fetch = fetchMock;
    const onStarted = vi.fn();
    render(<RunPrompt threadId="t1" token={() => "tok"} onStarted={onStarted} />);
    fireEvent.change(screen.getByPlaceholderText("prompt"), { target: { value: "hello" } });
    fireEvent.click(screen.getByText("Run"));
    await waitFor(() => expect(onStarted).toHaveBeenCalledWith("s1"));
    const [url, init] = fetchMock.mock.calls[0];
    expect(url).toBe("/api/threads/t1/sessions");
    expect(init.headers.Authorization).toBe("Bearer tok");
    expect(JSON.parse(init.body)).toEqual({ prompt: "hello" });
  });

  it("shows errors", async () => {
    (globalThis as any).fetch = vi.fn().mockResolvedValue({ json: async () => ({ ok: false, error: "busy" }) });
    render(<RunPrompt threadId="t1" token={() => "tok"} onStarted={() => {}} />);
    fireEvent.change(screen.getByPlaceholderText("prompt"), { target: { value: "hello" } });
    fireEvent.click(screen.getByText("Run"));
    expect(await screen.findByText("busy")).toBeInTheDocument();
  });

  it("summarizes payloads", () => {
    expect(eventSummary('{"kind":"context.drip","status":"ok"}')).toBe("context.drip · ok");
    expect(eventSummary('{"n":1}')).toBe('{"n":1}');
    expect(eventSummary(undefined)).toBe("");
    expect(eventSummary({ status: "failed", code: 2, stderr: "boom" })).toBe("failed · code 2 · boom");
  });
});
