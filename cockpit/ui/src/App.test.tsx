import { afterEach, describe, it, expect, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { App } from "./App";

afterEach(() => {
  cleanup();
  delete window.__IV_TOKEN__;
});

describe("App", () => {
  it("renders shell", () => {
    (window as any).__IV_TOKEN__ = "test";
    (globalThis as any).fetch = vi.fn().mockResolvedValue({ json: async () => ({ threads: [] }) }) as any;
    render(<App />);
    expect(screen.getByText(/IV \/ The Drip/)).toBeInTheDocument();
  });

  it("restores the running session and streams events with a header token", async () => {
    window.__IV_TOKEN__ = "test";
    const event = { seq: 1, type: "system", actor: "iv", session_id: "s9", payload: '{"kind":"session.start"}' };
    const fetchMock = vi.fn(async (url: string) => {
      if (url.endsWith("/events")) {
        return { ok: true, body: new Response(`data: ${JSON.stringify(event)}\n\n`).body };
      }
      if (url.endsWith("/sessions")) return { ok: true, json: async () => ({ ok: true, running: "s9" }) };
      return { ok: true, json: async () => ({ threads: [{ id: "t1", title: "One", status: "open" }] }) };
    });
    (globalThis as any).fetch = fetchMock;
    render(<App />);
    fireEvent.click(await screen.findByText("One"));
    expect(await screen.findByText("s9")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByPlaceholderText("session id")).toHaveValue("s9"));
    const call = fetchMock.mock.calls.find(([url]) => url.endsWith("/events")) as any;
    expect(call[0]).toBe("/api/threads/t1/events");
    expect(call[1].headers.Authorization).toBe("Bearer test");
  });
});
