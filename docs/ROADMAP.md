# IV — roadmap

Charter: T-20261224-177 (owner go 2026-12-24: name **IV**; start with **context drip**; all listed
IV ideas live under the IV umbrella).

## Vision — standalone Blood studio (best of Studio + T3 Code; owner 2026-12-24)

- **Context drip** — receipt-backed project memory dripped into sessions within a token budget (first build).
- **Cockpit (T3-inspired):** multi-harness control plane (OpenCode/Claude Code/Codex/…, bring your own keys),
  threads with worktree-per-thread, diff review + one-click commit/push/PR, permission modes, desktop/web/
  phone, remote access.
- **Institution (Studio-inspired):** named agent team roles, autonomy policy (green/amber/red), ledger/
  decisions/approvals, independent reviewer before merge, receipts (Backstage), live Floor visualisation.
- **IV family modules:** I/O lens, Identity vault, Intent visualizer, Interactive visualizer.
- Native Blood UI where it fits (Blood native UI/Wasm); local-first; single binary later.

Each slice below is separately owner-gated.

## v1 slices — context drip (local-only)

- **S1 (done)** — Blood scaffold + ingest readers (markdown/ledger/decisions/tasks/git log) + receipt
  model + deterministic rank + `iv drip --task <id> --budget <n>` → Markdown/JSON context pack + tests.
- **S2 (done)** — prompt/question mode (`iv drip --question "..."`), explain/why output (included/omitted +
  scores in Markdown and JSON), snapshot of source facts per pack (`snapshot.json`); fixture-based
  property tests; `pkg/git`/`pkg/walk`/`pkg/md` evaluated and skipped.
- **S3** — agent recipes: session-start context file for OpenCode/Claude Code/Codex (local), optional
  `iv pack --out FILE`; docs + examples.
- **S4** — owner review; then decide on MCP/HTTP serving, incremental index, and IV family modules.

## IV family (ideas under the umbrella — not built yet)

- **I/O lens** — live monitor of what flows in/out of your machine/agents (files, network, model calls/tokens).
- **Identity vault** — local-first keys/tokens/passkeys/approvals injected as short-lived capabilities; never in prompts/logs.
- **Intent visualizer** — replay why an agent did something (plan → decisions → tool calls → approvals).
- **Interactive visualizer** — trace/inspect a running Blood program's data flow.

Each module needs its own owner go + slice plan.
