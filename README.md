# IV — the context drip

**IV** is a Blood-native local context service for AI agents: it keeps a curated long-term memory of a
project and **drips only the right facts into each agent session, within a token budget**.

*Intravenous: direct into the bloodstream of your workflow.*

> Pre-alpha, early. Local-first, no telemetry, no accounts.

## What it does (v1 — context drip)

- **Ingest** a project's real trail: repo files/commits, notes, ledger/decisions/task records.
- **Index** facts with receipts (file + line, commit SHA, ledger row, decision).
- **Drip**: given a task or prompt, select the most relevant facts for the current context window budget
  and emit a compact context pack (Markdown + JSON) with receipts — never inventing anything, never
  exceeding the budget.
- **Recipes** for coding agents (OpenCode, Claude Code, Codex …): inject the pack via instructions /
  MCP / a session-start file.

## IV family (same name, more veins)

| Module | What | Status |
| --- | --- | --- |
| **Context drip** | curated context infused into agent sessions within a token budget | **Now — first build** |
| **I/O lens** | live native monitor of what flows in/out of your machine or agents (files, network, tokens) | idea |
| **Identity vault** | local-first keys/tokens/passkeys/approvals injected as short-lived capabilities, never in prompts | idea |
| **Intent visualizer** | replay why an agent did something: plan → decisions → tool calls → approvals, as a timeline/mesh | idea |

## Language: Blood

Everything IV owns is written in [Blood](https://blood-lang.org) (pre-alpha: pin the toolchain, keep
crypto/TLS/network out until audited, tests with `blood test`). See `AGENTS.md`.

## Status

- Project approved by the owner 2026-12-24; slice 1 in `docs/ROADMAP.md`.
- v1 is local-only CLI + files; anything serving/network/public is a later owner decision.
