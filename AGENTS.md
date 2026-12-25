# IV — project instructions

**IV (the context drip)** is a Blood-native local context service for AI agents: it keeps a curated,
receipt-backed memory of a project and drips only the relevant facts into each agent session, within a
token budget. Owner: Helioryn. Project owner/author: Studio Master (`studio`). Built under
`~/Projects/studio/policy/autonomy.md` (green → worktree → PR → independent reviewer → master merges;
amber/red → owner decision).

## Main language: Blood

Everything IV owns is written in **Blood** — https://blood-lang.org · https://github.com/anomalyco/blood

- Read `blood guide` (offline) + the Blood skill before writing Blood. Toolchain: `~/.blood/bin/blood`
  (0.0.22 pinned); clang 19 present.
- Blood is early pre-alpha (no back-compat before 1.0): pin the toolchain, keep modules small and well
  tested (`blood test`, property tests, `provide` service replacement), finish with `blood check` +
  `blood lint` + `blood build`.
- **Crypto/TLS unaudited: no network/TLS/publishing logic in Blood code.** v1 is local-only. Serving
  over HTTP/MCP or any public surface is a separate owner decision.
- Thin shell may call read-only `git` / `gh` for metadata; no JS/TS/Python business logic.

## Product vision (owner 2026-12-24)

IV is a **complete Blood-native standalone studio** — best of Studio + T3 Code: the T3 cockpit (multi-harness
threads, worktree per thread, one-click PR, permission modes, desktop/web/phone, remote) plus Studio's
institution (agent team roles, green/amber/red autonomy policy, ledger/decisions/approvals, independent
review, receipts, live Floor visualisation) plus IV's own context drip. Slices start with **context drip**
(the memory layer everything else uses); the cockpit/governance UI comes in later slices, each owner-gated.
Do not build beyond the approved slice; record ideas in `work/features/iv.md`.

## What IV v1 must do (context drip)

- Ingest a project's real trail (read-only): repo files + git log/commits, notes/markdown, Studio-style
  records (`ledger.md`, `decisions.md`, `tasks/`, `features/`, `knowledge/`).
- Build a fact index where **every fact has a receipt** (file:line / commit SHA / ledger or decision row).
- `iv drip` (CLI): given a task (`--task T-...`) or a prompt/question and a token budget (`--budget N`),
  select the most relevant facts (deterministic, explainable ranking) and emit a context pack: Markdown
  + JSON with receipts, estimated token count ≤ budget, and a list of what was included/omitted and why.
- Never invent facts; unknown stays empty with a clear note. Deterministic output for tests.
- Later slices: agent recipes/integration (session-start file / MCP), incremental index, modules from the
  IV family (I/O lens, Identity vault, Intent visualizer). Roadmap in `docs/ROADMAP.md`.

## Layout (target)

- `package.blood` — Blood manifest.
- `src/` — Blood sources (readers/index/rank/render/cli) + tests (`*_tests.blood`).
- `tests/` or `fixtures/` — fixture records for deterministic tests.
- `docs/` — ROADMAP, FORMAT.

## Boundaries & hygiene

- One task = one branch/worktree: `~/Projects/.worktrees/iv/<task-id>`, branch from `main`. Never commit
  to `main`; never force-push; never merge your own PR.
- Read-only toward other repos/Studio records. Never include secrets, credentials, raw session
  transcripts or personal paths in context packs.
- Scratch in `~/Projects/studio/work/.tmp/<task-id>/`; never large files in `/tmp`.
- Report: what changed, branch + PR, checks run with results, risk tier, unverified, next step.

## Decision authority (owner 2026-12-24)

The owner pre-approved amber steps in IV that advance this approved vision/roadmap (slices, IV family
modules under the IV name, private repos/components inside IV, private design choices): the Studio
Master/session may decide and record them when comfortable — independent reviewer green, tests/checks
green, local-only Blood rules, no personal data/secrets. **Still owner-required:** public/publishing
(public repo, release, launch post, web/network/MCP serving beyond loopback), money, secrets,
destructive actions, anything outside the approved vision. Record decisions in the task file/ledger.

## Blood packages/extensions (owner approved 2026-12-24)

The owner approved using Blood's own packages (`blood pkg add <name>`) and Blood-ecosystem Git packages
where they make IV better — e.g. `walk`, `git` (read local repo history/diffs), `fuzzy`, `regex`,
`syntax`, `tree_sitter`, `md`, `toml`/`yaml`, `diff`, `kv`/`bsqlite`/`sql`, `cache`, `graph`, `trie`,
`watch`, `verify`, `semver`, `time`, `log`, `metrics`; for UI: `ui`/`ui.app`/`ui.desktop`/`ui.web`,
`tui`/`terminal`, `svg`, `image`, `motion`, `color`, `shader`, `gpu`, `audio`, `timeline`. Evaluate with
`blood guide packages` / `blood map '<pkg>.*' --docs`, pin versions + `package.lock`, keep `caps`/`grants`
tight, review early/pre-alpha packages carefully, and follow `~/Projects/studio/docs/blood-visual-style.md`
for any UI. **Boundary:** Blood crypto/TLS (`std.crypto`, `tls`, `jwt`, `bls`, `kzg`, `merkle`,
`secp256k1` and anything built on them) stays out (unaudited). Network/HTTP beyond loopback, public
serving/publishing, releases, money, secrets still owner-required.

## Naming rule (owner 2026-12-24)

This is the blood project: **never use "Studio" or "Floor"** in IV branding, visuals, UI labels, copy or
docs — keep everything in relation to the **IV**: IV, The Drip, the bag, drip rate, bag level, dose,
infusion, vein, cells, bloodstream. (The bag mockup reads "IV"; the live view is "IV / The Drip", not
"The Floor"; the agents are the roster cells in the bloodstream.)
