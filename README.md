# IV — the context drip

**IV** is a Blood-native local context service for AI agents: it keeps a curated long-term memory of a
project and **drips only the right facts into each agent session, within a token budget**.

*Intravenous: direct into the bloodstream of your workflow.*

> Pre-alpha, early. Local-first, no telemetry, no accounts.

## Vision — a standalone Blood studio (best of Studio + T3 Code)

**IV is a complete, Blood-native, standalone AI development studio** — not a plugin for Studio. It takes
the best of both worlds:

- **From T3 Code (the cockpit):** multi-harness control plane (OpenCode, Claude Code, Codex, … — bring your
  own subscriptions/keys), threads with per-thread git worktrees, inline diff review + one-click
  commit/push/PR, permission modes (Supervised / Auto-accept / Auto / Full access), desktop + web + phone
  clients and remote access, fast and polished.
- **From Studio (the institution):** a named team with roles (master, chief, engineer, webmaster, uiux,
  director, reviewer, radar), an explicit autonomy policy (green/amber/red), ledger of record + decisions
  + approval gates, independent review before merge, receipts/backstage (every claim cites a commit/PR/
  ledger/task), and The Floor's live agent visualisation (roster orbs, particle flows, task rail).
- **New in Blood:** native speed, local-first single binary, the **context drip** (receipt-backed memory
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

## Language: Blood

Everything IV owns is written in [Blood](https://blood-lang.org) (pre-alpha: pin the toolchain, keep
crypto/TLS/network out until audited, tests with `blood test`). See `AGENTS.md`.

## Slice 2 — task + question drip, explain and snapshot (current)

```sh
# task mode (slice 1 contract, now with explain section + snapshot)
iv drip --task T-20261224-177 --budget 4000 --out examples/T-20261224-177
# question / prompt mode
iv drip --question "How does the IV context drip rank facts, explain omissions and snapshot source evidence?" \
  --budget 4000 --out examples/s2-question
```

Reads the source root (`--source`, default `~/Projects/studio`) read-only, indexes receipt-backed
facts (Studio records, notes/docs, repo files, `git log`), ranks them deterministically for the
task or by keyword overlap with the question, and writes:

- `context-pack.md` — the budgeted agent-readable pack (header, budget/usage in tokens, included
  facts grouped by kind with scores, reasons, excerpts and receipts, a compact `## explain`
  section with the selection logic and up to 8 omitted candidates with scores/reasons, omitted
  summary).
- `context-pack.json` — the full machine-readable record: `mode` (`task` | `question`), task or
  redacted question, budget, estimated tokens, source statuses, generator/toolchain versions,
  `explain` (logic + shown omitted entries), every candidate fact with receipt/score/reason/
  included/omitted_reason, and the omitted list.
- `snapshot.json` — frozen source evidence behind every candidate at pack time: the scrubbed cited
  source lines (≤ 8 lines per fact, 240 chars per line, with truncation/unavailable notes) or the
  commit SHA + subject table, plus receipts, scores, reasons, included flags, source statuses and
  stats — so facts stay auditable even if sources change.

`--task` and `--question` are mutually exclusive; neither (or an empty/punctuation-only question)
is a usage error (exit 2). A question with no matching facts emits an empty pack with an honest
no-match note. Token estimate is deterministic (`ceil(bytes/4)`) over **all** emitted markdown
bytes, so the emitted pack's `estimated_tokens ≤ budget` whenever the budget can fit the minimal
header; the JSON records are not counted against the markdown budget. Output in all three files is
scrubbed of home paths, session ids, email addresses, phone-like numbers, credential tokens and
sensitive key/value assignments (question text included, before keyword extraction). Unknown
tasks, no-match questions, missing sources and too-small budgets still emit a deterministic
empty/minimal pack with clear notes. Exit codes: 0 pack written, 1 runtime/write failure or
privacy-gate refusal, 2 usage error. Full schema, ingest exclusions, receipt format, ranking
signals, explain rules, snapshot schema and redaction rules: [`docs/FORMAT.md`](docs/FORMAT.md).

Layout:

- `package.blood` — Blood manifest (`toolchain: "0.0.21"` pinned, `caps: [.Fs, .Process, .Stdio, .Env]`, zero deps, no network/TLS/crypto).
- `src/` — `textutil`, `sanitize`, `model`, readers (`ledger`, `decisions`, `tasks`, `features`,
  `markdown`, `commits`, `collect`), `rank`, `pack`, `snapshot`, `args`, `main` + `*_tests.blood`.
- `fixtures/` — synthetic Studio records + `gitlog.txt` for deterministic tests.
- `examples/T-20261224-177/` — real task-mode demo pack built from live Studio records (redacted,
  committed: markdown, JSON, snapshot).
- `examples/s2-question/` — real question-mode demo pack against live Studio records (redacted,
  committed: markdown, JSON, snapshot).
- `docs/` — `FORMAT.md`, `ROADMAP.md`.

Blood packages evaluated for slice 2 and **not adopted** (zero external deps kept):
`pkg/git` pulls transitive `diff` (allow_ffi + 10 FFI callbacks) and `walk` (allow_ffi) and would
replace a tested read-only `git log` shell with a pre-alpha FFI surface; `pkg/walk` needs
`allow_ffi` and Env/Fs caps for a deterministic crawl we already bound explicitly with secret
exclusions; `pkg/md` is a Markdown→HTML/ANSI renderer, not a line-preserving parser, so it cannot
supply exact receipt line ranges.

Checks: `blood test`, `blood check`, `blood lint`, `blood build`.

## Status

- Project approved by the owner 2026-12-24; slice 1 and slice 2 (task/question drip, explain,
  snapshot) implemented in `docs/ROADMAP.md`.
- v1 is local-only CLI + files; anything serving/network/public is a later owner decision.
