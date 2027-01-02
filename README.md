<p align="center">
  <img src="brand/iv-logo-a-blood.png" alt="IV — the context drip" width="240">
</p>

<p align="center">
  <a href="outreach/iv-intro-v2.mp4">
    <img src="outreach/iv-intro-poster.jpg" alt="Watch the 30-second IV intro video" width="720">
  </a>
</p>

<p align="center">
  <a href="outreach/iv-intro-v2.mp4">▶ Watch the 30-second intro video</a>
  · <a href="https://helioryn.com/products">Helioryn products</a>
</p>

# IV — the context drip

**IV** is a local context service (Blood port in progress on `port/blood`, see `blood/PORTING.md`; Rust originals intact) for AI agents: it keeps a curated long-term memory of a
project and **drips only the right facts into each agent session, within a token budget**.

*Intravenous: direct into the bloodstream of your workflow.*

> Pre-alpha, early. Local-first, no telemetry, no accounts.
>
> **Status (owner, 2026-12-24):** IV is an independent exploratory project — **not a product yet, no release schedule**, not tied to any launch. Research, prototypes and specs only.

## Current state — January 2027

- **Rust-native core.** `drip/` is the context drip CLI (`drip`, `pack`, `serve`), `cockpit/` is the
  loopback cockpit workspace, and `io-lens/` is the standalone I/O monitor. TypeScript/React remains
  the cockpit UI.
- **Context drip v1 S1–S4 merged:** task/question/explain/snapshot packs, agent recipes, stdio MCP
  server (`iv serve`; tools `iv_drip`, `iv_pack`), and the incremental index cache.
- **I/O lens slices 1–3 merged:** file watcher, network/process I/O, and model-call token usage.
- **Cockpit P3-S1–P3-S4 merged:** headless shell, loopback API + React/Vite UI, harness breadth
  (OpenCode/Claude Code/Codex adapters), and diff review/git actions/permission modes/policy.
  Browser session start (#31) and the Rust context-drip rewrite (#30) are merged too.
- **In review / planned:** P3-S5 institution layer (in review); P3-S6 desktop client and
  remote-access proposal are planned and owner-gated. Still pre-alpha, local-only, no release
  schedule; stdio MCP only, no public HTTP/network serving.
- **Brand and promo:** blood-bag logo in [`brand/iv-logo-a-blood.png`](brand/iv-logo-a-blood.png),
  30-second 1080p intro video in [`outreach/iv-intro-v2.mp4`](outreach/iv-intro-v2.mp4), poster
  [`outreach/iv-intro-poster.jpg`](outreach/iv-intro-poster.jpg).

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

## Slice 1 — context drip (implemented)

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
- `docs/` — `FORMAT.md`, `ROADMAP.md`, `PHASE3.md`, `recipes/`.
- `brand/` — official logo asset (`iv-logo-a-blood.png`).
- `outreach/` — 30-second intro video (`iv-intro-v2.mp4`) and poster (`iv-intro-poster.jpg`).

Requires Rust 1.85 or newer. Checks: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test` in `drip/`.

## Status

- Project approved by the owner 2026-12-24; slice 1 (context drip) implemented in `docs/ROADMAP.md`.
- v1 is local-only CLI + files; anything serving/network/public is a later owner decision.
- S4 (owner-approved 2026-12-25, stdio only): `iv serve` runs a Model Context Protocol
  server on stdio — a harness launches IV as a subprocess and calls the drip/pack tools
  live. Still local-only: no listener, no network; HTTP serving remains not authorized.
  See `docs/FORMAT.md` "MCP serving (S4)" and `docs/recipes/mcp.md`.
