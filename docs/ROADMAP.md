# IV — roadmap

Charter: T-20261224-177 (owner go 2026-12-24: name **IV**; start with **context drip**; all listed
IV ideas live under the IV umbrella).

## v1 slices — context drip (local-only)

- **S1 (first)** — Blood scaffold + ingest readers (markdown/ledger/decisions/tasks/git log) + receipt
  model + deterministic rank + `iv drip --task <id> --budget <n>` → Markdown/JSON context pack + tests.
- **S2** — prompt/question mode (`iv drip --question "..."`), explain/why output (included/omitted +
  scores), snapshot of source facts per pack; fixture-based property tests.
- **S3** — agent recipes: session-start context file for OpenCode/Claude Code/Codex (local), optional
  `iv pack --out FILE`; docs + examples.
- **S4** — owner review; then decide on MCP/HTTP serving, incremental index, and IV family modules.

## IV family (ideas under the umbrella — not built yet)

- **I/O lens** — live monitor of what flows in/out of your machine/agents (files, network, model calls/tokens).
- **Identity vault** — local-first keys/tokens/passkeys/approvals injected as short-lived capabilities; never in prompts/logs.
- **Intent visualizer** — replay why an agent did something (plan → decisions → tool calls → approvals).
- **Interactive visualizer** — trace/inspect a running Blood program's data flow.

Each module needs its own owner go + slice plan.
