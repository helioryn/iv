import { afterEach, beforeEach, describe, it, expect, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { App } from "./App";

function mockFetch(handler: (url: string) => unknown) {
  (globalThis as unknown as { fetch: unknown }).fetch = vi.fn().mockImplementation(async (url: string) => ({
    json: async () => handler(String(url)),
  }));
}

beforeEach(() => {
  (window as unknown as { __IV_TOKEN__: string }).__IV_TOKEN__ = "test";
  mockFetch(() => ({ threads: [], ok: true, live: { roster: [], bag_level: 0, drip_rate: 0, infusions: [], tasks: [], events_total: 0 } }));
});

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
    const live = fetchMock.mock.calls.find(([url]) => url.startsWith("/api/live/events")) as any;
    expect(live[0]).toBe("/api/live/events");
    expect(live[1].headers.Authorization).toBe("Bearer test");
    const call = fetchMock.mock.calls.find(([url]) => url.startsWith("/api/threads/t1/events")) as any;
    expect(call[0]).toBe("/api/threads/t1/events");
    expect(call[1].headers.Authorization).toBe("Bearer test");
  });

  it("shows confirmation dialog on commit click", async () => {
    mockFetch((url) => {
      if (url.includes("/threads") && !url.includes("/threads/")) {
        return { threads: [{ id: "t1", title: "Thread1", status: "active", permission_mode: "supervised" }], ok: true };
      }
      return { ok: true, threads: [{ id: "t1", title: "Thread1", status: "active", permission_mode: "supervised" }], live: { roster: [], bag_level: 0, drip_rate: 0, infusions: [], tasks: [], events_total: 0 }, replay: [], readiness: { ready: false, review_ok: false, checks_green: false, head_sha: "", reasons: [] } };
    });
    render(<App />);
    await waitFor(() => expect(screen.getByText("Thread1")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Thread1"));
    await waitFor(() => expect(screen.getByTestId("commit-btn")).toBeInTheDocument());
    fireEvent.click(screen.getByTestId("commit-btn"));
    expect(screen.getByTestId("confirm-dialog")).toBeInTheDocument();
  });

  it("shows full-access warning when selecting full-access mode", async () => {
    mockFetch((url) => {
      if (url.includes("/threads") && !url.includes("/threads/")) {
        return { threads: [{ id: "t1", title: "Thread1", status: "active", permission_mode: "supervised" }], ok: true };
      }
      return { ok: true, threads: [{ id: "t1", title: "Thread1", status: "active", permission_mode: "supervised" }], live: { roster: [], bag_level: 0, drip_rate: 0, infusions: [], tasks: [], events_total: 0 }, replay: [], readiness: { ready: false, review_ok: false, checks_green: false, head_sha: "", reasons: [] } };
    });
    render(<App />);
    await waitFor(() => expect(screen.getByText("Thread1")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Thread1"));
    await waitFor(() => expect(screen.getByTestId("mode-selector")).toBeInTheDocument());
    fireEvent.change(screen.getByTestId("mode-selector"), { target: { value: "full_access" } });
    expect(screen.getByTestId("full-access-warning")).toBeInTheDocument();
  });

  it("renders live roster and infusions from daemon data only", async () => {
    mockFetch((url) => {
      if (url.includes("/live") && !url.includes("/events")) {
        return {
          ok: true,
          live: {
            roster: [{ role: "reviewer", status: "assigned" }, { role: "engineer", status: "idle" }],
            bag_level: 2,
            drip_rate: 3,
            infusions: [{ seq: 1, ts: "2026-12-28T00:00:00Z", event_type: "commit", actor: "alice" }],
            tasks: [],
            events_total: 1,
          },
        };
      }
      return { ok: true, threads: [], tasks: [], decisions: [], approvals: [], receipts: [] };
    });
    render(<App />);
    await waitFor(() => expect(screen.getByTestId("cell-reviewer")).toBeInTheDocument());
    expect(screen.getByTestId("bloodstream")).toBeInTheDocument();
    expect(screen.getByText(/commit · alice · seq 1/)).toBeInTheDocument();
    expect(screen.queryByText(/cell 1/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Studio/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Floor/)).not.toBeInTheDocument();
  });

  it("renders replay timeline from recorded events", async () => {
    mockFetch((url) => {
      if (url.includes("/replay")) {
        return {
          ok: true,
          replay: [
            { seq: 1, ts: "2026-12-28T00:00:00Z", event_type: "user_message", actor: "alice", receipt_refs: ["file:work/tasks/T-1.md:1"] },
            { seq: 2, ts: "2026-12-28T00:00:01Z", event_type: "commit", actor: "alice", receipt_refs: ["commit:abc"] },
          ],
        };
      }
      if (url.includes("/threads") && !url.includes("/threads/")) {
        return { threads: [{ id: "t1", title: "Thread1", status: "active", permission_mode: "supervised" }], ok: true };
      }
      return { ok: true, live: { roster: [], bag_level: 0, drip_rate: 0, infusions: [], tasks: [], events_total: 0 }, readiness: { ready: false, review_ok: false, checks_green: false, head_sha: "abc", reasons: ["independent review required"] } };
    });
    render(<App />);
    await waitFor(() => expect(screen.getByText("Thread1")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Thread1"));
    await waitFor(() => expect(screen.getByTestId("replay-timeline")).toBeInTheDocument());
    expect(screen.getByText(/#1 .* user_message alice/)).toBeInTheDocument();
    expect(screen.getByText(/#2 .* commit alice/)).toBeInTheDocument();
  });

  it("shows merge confirmation and blocked readiness", async () => {
    mockFetch((url) => {
      if (url.includes("/threads") && !url.includes("/threads/")) {
        return { threads: [{ id: "t1", title: "Thread1", status: "active", permission_mode: "supervised" }], ok: true };
      }
      if (url.includes("/merge-readiness")) {
        return { ok: true, readiness: { ready: false, review_ok: false, checks_green: false, head_sha: "abc", reasons: ["independent approve required"] } };
      }
      return { ok: true, live: { roster: [], bag_level: 0, drip_rate: 0, infusions: [], tasks: [], events_total: 0 }, replay: [] };
    });
    render(<App />);
    await waitFor(() => expect(screen.getByText("Thread1")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Thread1"));
    await waitFor(() => expect(screen.getByTestId("merge-btn")).toBeInTheDocument());
    expect(screen.getByTestId("merge-readiness")).toHaveTextContent("ready: false");
    fireEvent.click(screen.getByTestId("merge-btn"));
    expect(screen.getByTestId("confirm-dialog")).toBeInTheDocument();
  });
});
