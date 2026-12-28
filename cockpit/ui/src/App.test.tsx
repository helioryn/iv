import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/react";
import { App } from "./App";

class MockES { onmessage: any = null; close() {} }
(globalThis as any).EventSource = MockES;

beforeEach(() => {
  (window as any).__IV_TOKEN__ = "test";
  (globalThis as any).fetch = vi.fn().mockResolvedValue({ json: async () => ({ threads: [], ok: true }) }) as any;
});

describe("App", () => {
  it("renders shell", () => {
    render(<App />);
    expect(screen.getByText(/IV \/ The Drip/)).toBeInTheDocument();
  });

  it("shows confirmation dialog on commit click", async () => {
    // provide a thread
    (globalThis as any).fetch = vi.fn().mockResolvedValue({
      json: async () => ({ threads: [{ id: "t1", title: "Thread1", status: "active", permission_mode: "supervised" }], ok: true }),
    }) as any;
    render(<App />);
    await waitFor(() => expect(screen.getByText("Thread1")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Thread1"));
    await waitFor(() => expect(screen.getByTestId("commit-btn")).toBeInTheDocument());
    fireEvent.click(screen.getByTestId("commit-btn"));
    expect(screen.getByTestId("confirm-dialog")).toBeInTheDocument();
  });

  it("shows full-access warning when selecting full-access mode", async () => {
    (globalThis as any).fetch = vi.fn().mockResolvedValue({
      json: async () => ({ threads: [{ id: "t1", title: "Thread1", status: "active", permission_mode: "supervised" }], ok: true }),
    }) as any;
    render(<App />);
    await waitFor(() => expect(screen.getByText("Thread1")).toBeInTheDocument());
    fireEvent.click(screen.getByText("Thread1"));
    await waitFor(() => expect(screen.getByTestId("mode-selector")).toBeInTheDocument());
    fireEvent.change(screen.getByTestId("mode-selector"), { target: { value: "full_access" } });
    expect(screen.getByTestId("full-access-warning")).toBeInTheDocument();
  });
});
