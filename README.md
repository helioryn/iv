# IV — the context drip

**IV** is a Rust-native local context service for AI agents: it keeps a curated long-term memory of a
project and **drips only the right facts into each agent session, within a token budget**.

*Intravenous: direct into the bloodstream of your workflow.*

> Pre-alpha, early. Local-first, no telemetry, no accounts.
>
> **Status (owner, 2026-12-24):** IV is an independent exploratory project — **not a product yet, no release schedule**, not tied to any launch. Research, prototypes and specs only.

## Vision — a standalone Rust studio (best of Studio + T3 Code)

**IV is a complete, Rust-native, standalone AI development studio** — not a plugin for Studio. It takes
the best of both worlds:

- **From T3 Code (the cockpit):** multi-harness control plane (OpenCode, Claude Code, Codex, … — bring your
  own subscriptions/keys), threads with per-thread git worktrees, inline diff review + one-click
  commit/push/PR, permission modes (Supervised / Auto-accept / Auto / Full access), desktop + web + phone
  clients and remote access, fast and polished.
- **From Studio (the institution):** a named team with roles (master, chief, engineer, webmaster, uiux,
  director, reviewer, radar), an explicit autonomy policy (green/amber/red), ledger of record + decisions
  + approval gates, independent review before merge, receipts/backstage (every claim cites a commit/PR/
  ledger/task), and The Floor's live agent visualisation (roster orbs, particle flows, task rail).
- **New in IV:** native speed, local-first single binary, the **context drip** (receipt-backed memory
  dripped into sessions within a token budget), benign IV family modules later (I/O lens, Identity vault,
  Intent visualizer).

## What it does first (v1 — context drip)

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

## Language: Rust

Everything IV owns is written in Rust. Owner instruction 2026-12-28: no Blood; change IV to Rust.
See `AGENTS.md`.

## Slice 1 — context drip (current)

```sh
cargo run --manifest-path drip/Cargo.toml -- drip --task T-20261224-177 --budget 4000 --out context-pack
```

Reads the source root (`--source`, default `~/Projects/studio`) read-only, indexes receipt-backed
facts (Studio records, notes/docs, repo files, `git log`), ranks them deterministically for the
task, and writes:

- `context-pack.md` — the budgeted agent-readable pack (header, budget/usage in tokens, included
  facts grouped by kind with scores, reasons, excerpts and receipts, omitted summary).
- `context-pack.json` — the full machine-readable record: task, budget, estimated tokens, source
  statuses, generator/toolchain versions, every candidate fact with receipt/score/reason/
  included/omitted_reason, and the omitted list.

Token estimate is deterministic (`ceil(bytes/4)`) over **all** emitted markdown bytes, so the
emitted pack's `estimated_tokens ≤ budget` whenever the budget can fit the minimal header; the JSON
record is not counted against the markdown budget. Output is scrubbed of home paths, session ids,
email addresses, phone-like numbers, credential tokens and sensitive key/value assignments. Unknown tasks, missing sources and too-small
budgets still emit a deterministic empty/minimal pack with clear notes. Exit codes: 0 pack written,
1 runtime/write failure, 2 usage error. Full schema, ingest exclusions, receipt format, ranking
signals and redaction rules: [`docs/FORMAT.md`](docs/FORMAT.md).

Layout:

- `drip/` — Rust crate for the `iv` CLI (`drip`, `pack`, `serve`).
- `cockpit/` — Rust cockpit workspace.
- `io-lens/` — Rust I/O lens.
- `fixtures/` — synthetic Studio records + `gitlog.txt` for deterministic tests.
- `examples/T-20261224-177/` — real demo pack built from live Studio records (redacted, committed).
  It was produced by the earlier implementation and is kept as is, because regenerating it needs
  the original `~/Projects/studio` records.
- `examples/recipes/` — recipe examples, regenerated from a copy of `fixtures/studio` outside any
  git repository.
- `docs/` — `FORMAT.md`, `ROADMAP.md`.

Requires Rust 1.85 or newer. Checks: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test` in `drip/`.

## Status

- Project approved by the owner 2026-12-24; slice 1 (context drip) implemented in `docs/ROADMAP.md`.
- v1 is local-only CLI + files; anything serving/network/public is a later owner decision.
- S4 (owner-approved 2026-12-25, stdio only): `iv serve` runs a Model Context Protocol
  server on stdio — a harness launches IV as a subprocess and calls the drip/pack tools
  live. Still local-only: no listener, no network; HTTP serving remains not authorized.
  See `docs/FORMAT.md` "MCP serving (S4)" and `docs/recipes/mcp.md`.
