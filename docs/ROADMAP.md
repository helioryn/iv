# IV — roadmap

Charter: T-20261224-177 (owner go 2026-12-24: name **IV**; start with **context drip**; all listed
IV ideas live under the IV umbrella).

Status as of 2026-12-28 (`main` at `75fe691`). Merge dates are in AKST.

## Vision — standalone IV workspace (owner 2026-12-24)

- **Context drip** — receipt-backed project memory dripped into sessions within a token budget. This is
  the core memory layer the rest of IV builds on.
- **Cockpit (T3-inspired):** multi-harness control plane (OpenCode/Claude Code/Codex/…, bring your own keys),
  threads with worktree-per-thread, diff review + one-click commit/push/PR, permission modes, desktop/web/
  phone, remote access.
- **Institution:** named agent team roles, autonomy policy (green/amber/red), ledger/decisions/approvals,
  independent reviewer before merge, receipts, and the live **IV / The Drip** visualisation.
- **IV family modules:** I/O lens, Identity vault, Intent visualizer, Interactive visualizer.
- Local-first; single binary later.

**Languages (owner 2026-12-26):** the context drip stays in Blood. Every other component uses its
best-fit language: Rust for the I/O lens and the cockpit daemon, TypeScript/React for the cockpit UI.

Each slice below is separately owner-gated.

## At a glance

| Area | Status |
| --- | --- |
| Context drip (v1 S1–S4) | Merged |
| Phase 1 — incremental index | Merged |
| Phase 2 — I/O lens (slices 1–3) | Merged |
| Phase 3 — cockpit (P3-S1–S3) | Merged |
| Phase 3 — P3-S4 | In review (#25) |
| Phase 3 — P3-S5 | In review (#27) |
| Phase 3 — P3-S6 | Planned, owner-gated |
| Context drip wired into the cockpit | Next priority |
| Identity vault, Intent visualizer, Interactive visualizer | Ideas |

## Next priority — get the IV core running under the rest of the build

The context drip is built, but the cockpit does not use it yet. `iv-cockpit context-drip` is a stub:
it calls `iv pack --out` without a task, question, budget or source, and sessions start without a
context pack. The core needs to be running and connected before more of the cockpit depends on it.

- **Runnable core:** a documented setup that installs the pinned Blood toolchain (0.0.22), builds
  `iv`, and makes the binary discoverable by the cockpit.
- **Cockpit integration:** replace the stub with a real call to the existing `iv` CLI or `iv serve`,
  using the project's source root and a task or question within a token budget. Ingest, ranking,
  redaction and receipts stay in Blood.
- **Session infusion:** give each cockpit session its context pack, and record the pack reference in
  the event log.
- **Cockpit wiring gaps:** connect the Claude Code and Codex adapters to the CLI and daemon (only
  OpenCode is launched today), and hand the per-launch token to the UI so the browser can call the
  API.
- **I/O lens:** decide whether and how `iv-io-lens` output feeds the cockpit. It currently runs on
  its own.

Existing pack and recipe output stays byte-identical.

## v1 slices — context drip (local-only)

- **S1 (first): merged** (2026-12-23 to 2026-12-24, #1, #2) — Blood scaffold + ingest readers
  (markdown/ledger/decisions/tasks/git log) + receipt model + deterministic rank +
  `iv drip --task <id> --budget <n>` → Markdown/JSON context pack + tests.
- **S2: merged** — prompt/question mode, explain/why output and source snapshot.
  - **S2-Q question mode** (2026-12-24, #4) — `--question` with exactly-one-of
    `--task`/`--question` validation, keyword ranking against the sanitized question, stable `Q-…`
    pack ids, e2e + property tests. See `docs/FORMAT.md` "Question mode (S2-Q)".
  - **S2-E explain/why output** (2026-12-25, #5) — opt-in `--explain` flag:
    `## explain` markdown section (selection logic + capped omitted-fact detail, counted
    against the same budget) and one additive JSON `explain` object; schema stays 1 and
    default output is byte-identical. This slice also bumps the Blood pin 0.0.21 → 0.0.22.
    See `docs/FORMAT.md` "Explain mode (S2-E)".
  - **S2-G generator string** (2026-12-25, #6) — the pack's toolchain string comes from
    `pack_toolchain` (Blood 0.0.22).
  - **S2-S source snapshot** (2026-12-25, #7) — opt-in `--snapshot` flag:
    a third output `snapshot.json` freezing the source evidence each pack was built from
    (scrubbed cited lines per fact, commit list, cited-file manifest with FNV-1a checksums),
    behind its own safety gate; pack schema stays 1 and default output is byte-identical.
    See `docs/FORMAT.md` "Snapshot (S2-S)".
- **S3 agent recipes: merged** (2026-12-25, #11) — `iv pack` subcommand writes the pack
  markdown as one session-start recipe file at the exact `--out` path (byte-identical to the
  drip's `context-pack.md`, behind the same safety gate; an existing target is refused unless
  `--force`). Per-harness recipes in `docs/recipes/`, worked examples in `examples/recipes/`.
  See `docs/FORMAT.md` "Recipes (S3)".
- **S4 MCP over stdio: merged** (2026-12-25, #12) — owner approved MCP over stdio only for the
  context drip. `iv serve` runs a Model Context Protocol server on stdio (JSON-RPC 2.0,
  newline-delimited, stdout protocol-only; spec 2025-03-26) exposing the existing pipeline as two
  tools — `iv_drip` (pack returned live; a requested snapshot is returned as content, never
  written) and `iv_pack` (the one caller-named recipe file, same gate and overwrite
  rules) — behind the same all-or-nothing safety gate, with protocol tests. No new caps
  or dependencies; pack schema stays 1 and CLI outputs are byte-identical. The Blood drip has no
  HTTP listener. See `docs/FORMAT.md` "MCP serving (S4)" and `docs/recipes/mcp.md`.

## Phase 1 — incremental index

- **Merged** (2026-12-26, #13, #17) — `.iv-index.json` at the source root caches parsed facts per
  file. Only changed files are re-read, and a missing or corrupt cache triggers a full rebuild.
  See `docs/FORMAT.md` "Incremental index (cache)".

## Phase 2 — I/O lens

Standalone Rust crate `io-lens/` (`iv-io-lens`). Read-only observation, with text or JSON output.

- **Slice 1: merged** (2026-12-26, #14) — `watch`: recursive file system watcher for created,
  modified, removed and renamed files.
- **Slice 2: merged** (2026-12-26, #15) — `net`: network connections; `proc`: per-process I/O.
- **Slice 3: merged** (2026-12-26, #18) — `tokens`: model-call token usage aggregated from local
  agent JSONL transcripts.

No further I/O lens slice is planned yet.

## Phase 3 — cockpit + institution

Architecture and full slice specs are in [`docs/PHASE3.md`](PHASE3.md). Code lives in `cockpit/`.

- **P3-S1 headless shell: merged** (2026-12-27, #19) — projects, threads, one git worktree per
  thread, OpenCode adapter, SQLite event log and the `iv-cockpit` CLI. Context-drip invocation is
  still a stub.
- **P3-S2 loopback cockpit UI: merged** (2026-12-27, #20, #22, #23) — `iv-cockpitd` serves an HTTP
  API and a React/Vite UI on `127.0.0.1`, with a per-launch token and origin check: thread
  list/create, live events and session stop.
- **P3-S3 harness breadth: merged** (2026-12-27, #24) — Claude Code and Codex adapters with a
  capability matrix and version detection. They are not yet selectable from the CLI or daemon.
- **P3-S4 diff review, git actions, permission modes and policy engine: in review** (#25).
- **P3-S5 institution layer: in review** (#27, stacked on #25) — roles, records, review gate, receipts/replay and the
  live IV / The Drip view.
- **P3-S6 desktop client + remote-access proposal: planned** — needs owner decisions on the
  packaging platform and remote access. Remote access stays a design proposal.

## IV family (ideas under the umbrella — not built yet)

- **Identity vault** — local-first keys/tokens/passkeys/approvals injected as short-lived capabilities; never in prompts/logs.
- **Intent visualizer** — replay why an agent did something (plan → decisions → tool calls → approvals).
- **Interactive visualizer** — trace/inspect a running Blood program's data flow.

Each module needs its own owner go + slice plan.
