import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { takeLaunchToken } from "./launch";
import { RunPrompt, eventSummary } from "./RunPrompt";

afterEach(() => {
  cleanup();
  delete window.__IV_TOKEN__;
  window.sessionStorage.clear();
  window.history.replaceState(null, "", "/");
});

describe("takeLaunchToken", () => {
  it("reads the fragment token and strips it from the address bar", () => {
    window.history.replaceState(null, "", "/?a=1#token=abc");
    takeLaunchToken();
    expect(window.__IV_TOKEN__).toBe("abc");
    expect(window.location.hash).toBe("");
    expect(window.location.search).toBe("?a=1");
    delete window.__IV_TOKEN__;
    takeLaunchToken();
    expect(window.__IV_TOKEN__).toBe("abc");
  });

  it("keeps a token set by the desktop host", () => {
    window.__IV_TOKEN__ = "host";
    takeLaunchToken();
    expect(window.__IV_TOKEN__).toBe("host");
  });

  it("leaves other fragments alone", () => {
    window.history.replaceState(null, "", "/#section");
    takeLaunchToken();
    expect(window.__IV_TOKEN__).toBeUndefined();
    expect(window.location.hash).toBe("#section");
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
  });
});
