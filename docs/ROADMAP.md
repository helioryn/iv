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

- **S1 (first)** — Blood scaffold + ingest readers (markdown/ledger/decisions/tasks/git log) + receipt
  model + deterministic rank + `iv drip --task <id> --budget <n>` → Markdown/JSON context pack + tests.
- **S2** — prompt/question mode (`iv drip --question "..."`), explain/why output (included/omitted +
  scores), snapshot of source facts per pack; fixture-based property tests.
  - **S2-Q question mode: built** (2026-12-24, pending review) — `--question` with exactly-one-of
    `--task`/`--question` validation, keyword ranking against the sanitized question, stable `Q-…`
    pack ids, e2e + property tests. See `docs/FORMAT.md` "Question mode (S2-Q)".
  - **S2-E explain/why output: built** (2026-12-25, pending review) — opt-in `--explain` flag:
    `## explain` markdown section (selection logic + capped omitted-fact detail, counted
    against the same budget) and one additive JSON `explain` object; schema stays 1 and
    default output is byte-identical. This slice also bumps the Blood pin 0.0.21 → 0.0.22.
    See `docs/FORMAT.md` "Explain mode (S2-E)".
  - S2-S source snapshot: **built** (2026-12-25, pending review) — opt-in `--snapshot` flag:
    a third output `snapshot.json` freezing the source evidence each pack was built from
    (scrubbed cited lines per fact, commit list, cited-file manifest with FNV-1a checksums),
    behind its own safety gate; pack schema stays 1 and default output is byte-identical.
    See `docs/FORMAT.md` "Snapshot (S2-S)".
- **S3** — agent recipes: session-start context file for OpenCode/Claude Code/Codex (local), optional
  `iv pack --out FILE`; docs + examples.
  - S3 recipes: **built** (2026-12-25, pending review) — `iv pack` subcommand writes the pack
    markdown as one session-start recipe file at the exact `--out` path (byte-identical to the
    drip's `context-pack.md`, behind the same safety gate; an existing target is refused unless
    `--force`). Per-harness recipes in `docs/recipes/`, worked examples in `examples/recipes/`.
    See `docs/FORMAT.md` "Recipes (S3)".
- **S4** — owner review; then decide on MCP/HTTP serving, incremental index, and IV family modules.
  - S4 MCP over stdio: **built** (2026-12-25, pending review) — owner approved MCP over
    stdio only (HTTP serving in any form remains **not** authorized). `iv serve` runs a
    Model Context Protocol server on stdio (JSON-RPC 2.0, newline-delimited, stdout
    protocol-only; spec 2025-03-26) exposing the existing pipeline as two tools —
    `iv_drip` (pack returned live; a requested snapshot is returned as content, never
    written) and `iv_pack` (the one caller-named recipe file, same gate and overwrite
    rules) — behind the same all-or-nothing safety gate, with protocol tests. No new caps
    or dependencies; pack schema stays 1 and CLI outputs are byte-identical. See
    `docs/FORMAT.md` "MCP serving (S4)" and `docs/recipes/mcp.md`.
  - Still open after S4: incremental index, IV family modules — each its own owner go.

## IV family (ideas under the umbrella — not built yet)

- **I/O lens** — live monitor of what flows in/out of your machine/agents (files, network, model calls/tokens).
- **Identity vault** — local-first keys/tokens/passkeys/approvals injected as short-lived capabilities; never in prompts/logs.
- **Intent visualizer** — replay why an agent did something (plan → decisions → tool calls → approvals).
- **Interactive visualizer** — trace/inspect a running Blood program's data flow.

Each module needs its own owner go + slice plan.
