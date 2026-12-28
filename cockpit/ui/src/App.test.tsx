import { describe, it, expect, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { App } from "./App";

describe("App", () => {
  it("renders shell", () => {
    (window as any).__IV_TOKEN__ = "test";
    (globalThis as any).fetch = vi.fn().mockResolvedValue({ json: async () => ({ threads: [] }) }) as any;
    render(<App />);
    expect(screen.getByText(/IV \/ The Drip/)).toBeInTheDocument();
  });
});