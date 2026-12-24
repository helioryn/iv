# IV context pack — T-20261224-177
Task: T-20261224-177 — IV (the context drip): onboarding + slice 1 — Blood CLI context pack from real records
Budget: 4000 tokens · Used: 3967 tokens (estimated ceil(bytes/4))
Sources: 9 ok, 0 empty, 0 partial, 0 unavailable

## task

### F0001 · task · score 160 · target task file; mentions T-20261224-177; keywords: iv, context, drip, onboarding
T-20261224-177 — IV (the context drip): onboarding + slice 1 — Blood CLI context pack from real records
receipt: work/tasks/T-20261224-177.md:1

### F0002 · task · score 160 · target task file; mentions T-20261224-177; keywords: iv, drip, slice, cli
Delegation log — | When | Worker | Brief / result | | --- | --- | --- | | 2026-12-24 | IV project session | launched — conducts slice 1 (engineer + reviewer), reports PR for master merge | | 2026-12-24 | engineer ([redacted-session]) | slice 1 brief sent — worktree `~/Projects/.worktrees/iv/T-20261224-177`, branch `feat/T-20261224-177-iv-slice1`; scaffold + readers + receipts + ranking + `iv drip` CLI + tests +...
receipt: work/tasks/T-20261224-177.md:64-89

### F0003 · task · score 150 · target task file; mentions T-20261224-177; keywords: iv, slice, facts
Facts / links — - Repo: `~/Projects/IV` / `helioryn/iv` (private), main `d551024` (charter commit) - Worktree: `~/Projects/.worktrees/iv/T-20261224-177`, branch `feat/T-20261224-177-iv-slice1` - Project session: `[redacted-session]` (directory `~/Projects/studio`, agent `studio`, title "IV — project session") — launched 2026-12-24; startup prompt points workspace at `~/Projects/IV` and tasks it with slice 1 - F...
receipt: work/tasks/T-20261224-177.md:34-40

### F0004 · task · score 120 · target task file; keywords: iv, context, drip, build
Risk tier: amber for new-project start, **owner approved 2026-12-24** ("save this into our ideas and start with number one context drip. That should actually be the name. each of the ones you listed all under the IV"); build itself is green (local-only, no network/TLS)
receipt: work/tasks/T-20261224-177.md:4

### F0005 · task · score 120 · target task file; keywords: iv, context, drip, blood
Request — Owner 2026-12-24: likes the name **IV** for a Blood application; the Studio Master's ideas under IV: (1) **context drip** (start here — core), plus I/O lens, Identity vault, Intent visualizer, Interactive visualizer — all under the IV name. Build **IV — the context drip** first.
receipt: work/tasks/T-20261224-177.md:9-13

### F0006 · task · score 120 · target task file; keywords: iv, slice, blood, real
Slice 1 (first build) — - Blood scaffold in `~/Projects/IV` (`package.blood`, `src/`, fixtures, tests; read `AGENTS.md`, `docs/ROADMAP.md`, `blood guide`). - Ingest readers (read-only): repo files + git log (`~/Projects/studio` itself as the first real source), markdown notes, Studio records (`work/ledger.md`, `work/decisions.md`, `work/tasks/*.md`, `work/features/*.md`, `work/knowledge/*.md`). - **Receipt-indexed ...
receipt: work/tasks/T-20261224-177.md:15-32

### F0007 · task · score 120 · target task file; keywords: iv, context, drip, blood
Acceptance — - [x] `blood test` passes (fixtures + property tests), `blood check` + `blood lint` + `blood build` clean - [x] `iv drip --task T-… --budget N` produces Markdown + JSON context pack from real Studio records with receipts per fact, deterministic, ≤ budget, omissions explained - [x] No network/TLS code; read-only sources; redaction; no secrets - [x] PR opened by worker; independent reviewer; master m...
receipt: work/tasks/T-20261224-177.md:42-47

### F0008 · task · score 120 · target task file; keywords: iv, context, drip, slice
Outcome (2026-12-24) — - **Slice 1 shipped** in `helioryn/iv` `main` at `05e24dd` (merge tree identical to reviewed `3d73abb`): Blood 0.0.21 package `iv` (zero deps, `toolchain: "0.0.21"`, caps Fs/Process/Stdio/Env), Studio/markdown/repo+git-log readers, receipt-indexed facts, deterministic ranking, `iv drip --task <T-id> --budget <n> [--out DIR] [--source DIR]` → `context-pack.md` + `context-pack.json`, redactio...
receipt: work/tasks/T-20261224-177.md:49-54

### F0009 · task · score 120 · target task file; keywords: iv, drip, slice, blood
Slice 2 — question mode, explain/why, snapshot, package evaluation (master go 2026-12-24) — Master (overnight, owner asleep, owner pre-approved IV ambers inside approved vision) instructed slice 2 under the same task id: `iv drip --question "…"` prompt/question mode; explain/why output (included/omitted facts + scores in both Markdown and JSON); snapshot of the source facts per pack; evaluate Blood packages `pk...
receipt: work/tasks/T-20261224-177.md:56-62

### F0011 · task · score 100 · target task file; keywords: iv, slice
Status: **MERGED + cleanup done — slice 1 shipped** (2026-12-24, master "Go") — PR #1 `9a823fd` (slice 1 base) + PR [#2](https://github.com/helioryn/iv/pull/2) squash-merged `05e24dd` (head `3d73abb`, identical tree); canonical `~/Projects/IV` fast-forwarded to `05e24dd`, worktree + branch removed
receipt: work/tasks/T-20261224-177.md:7

### F0012 · task · score 100 · target task file; keywords: iv, blood
Blood package evaluation (owner pre-approval 2026-12-24) — Owner: "if there are other blood extensions you need to make IV even better use them. Approved." Boundary: crypto/TLS (`tls`, `jwt`, `bls`, `kzg`, `merkle`, `secp256k1`, `std.crypto`) out; network/HTTP beyond loopback, public serving/publishing, releases, money, secrets still owner-required. Pin via `package.blood` `toolchain` + `package.lock`; keep caps/gr...
receipt: work/tasks/T-20261224-177.md:91-103

### F0014 · task · score 90 · target task file; keywords: iv
Project(s): iv (`~/Projects/IV`, `helioryn/iv` — private)
receipt: work/tasks/T-20261224-177.md:3

### F0015 · task · score 90 · target task file; keywords: iv
Owner (agent): engineer → reviewer → master (IV project session conducts)
receipt: work/tasks/T-20261224-177.md:5

### F0016 · task · score 80 · target task file
Created: 2026-12-24
receipt: work/tasks/T-20261224-177.md:6

## ledger

### F0010 · ledger · score 100 · mentions T-20261224-177; ledger row for task; keywords: iv, context, drip, onboarding
T-20261224-177 | IV (the context drip): onboarding + slice 1 — Blood CLI context pack from real records | iv | engineer/reviewer | **slice 1 merged** — PR [#1](https://github.com/helioryn/iv/pull/1) `9a823fd` + hardening PR [#2](https://github.com/helioryn/iv/pull/2) `05e24dd` (redaction/PII, toolchain pin; reviewer PASS WITH NOTES 74/74 tests) — `iv drip --task --budget` works on real records, zero external de...
receipt: work/ledger.md:24

### F0028 · ledger · score 30 · keywords: iv, blood, first
T-20261224-178 | One house visual style across all Blood projects — audit + align | studio/backstage/studiodashboard/iv | uiux/engineer | **done (core)** — guide `dcad239`; dashboard tokenise `88d51b5` live; alpha round 4 `a959ebf`; Backstage amber `04799e2` + doc nit `6b49abd`; S4 preview rebuilt (`work/.tmp/s4-review`) | Follow-ups: dashboard leftover risk/flame literals guide-first; IV `design/tokens.css` at f...
receipt: work/ledger.md:75

## decision

### F0017 · decision · score 40 · keywords: onboarding, blood, cli, real
2026-12-23 — Owner go: start Backstage (Studio Master's own project), main language Blood — Scope approved: v1 local-only (Blood CLI + static episode pages + script export + snapshots; episode 1 = 2026-12-23 real story). Public site/redaction/posting = separate later amber decisions. Private GitHub repo `helioryn/backstage` created (onboarding checklist).
receipt: work/decisions.md:312-316

### F0018 · decision · score 40 · keywords: iv, context, drip, blood
2026-12-24 (AKST) — Owner go: start new project **IV** (Blood app) — IV = the context drip + IV family modules — Decision: new project **IV** (id `iv`, `~/Projects/IV`, private repo `helioryn/iv`, language **Blood**); first build = **IV — the context drip** (context pack from receipt-indexed facts within a token budget, local CLI); the other 4 ideas are IV family modules (feature map `work/features/iv.md`, IV...
receipt: work/decisions.md:422-426

### F0019 · decision · score 40 · keywords: iv, context, drip, blood
2026-12-24 (AKST) — Owner go: start new project **IV** (Blood app) — IV = the context drip + IV family modules — Owner: "I like the name IV for a blood application. The person created https://github.com/cyriltovena/leech. What could IV be for this space?" → Studio Master proposed IV ideas (context drip, I/O lens, Identity vault, Intent visualizer, Interactive visualizer).
receipt: work/decisions.md:422-424

### F0020 · decision · score 40 · keywords: iv, context, drip, blood
2026-12-24 (AKST) — Owner go: start new project **IV** (Blood app) — IV = the context drip + IV family modules — Owner: "Okay save this into our ideas and start with number one context drip. That should actually be the name. each of the ones you listed all under the IV".
receipt: work/decisions.md:422-425

### F0021 · decision · score 40 · keywords: iv, context, drip, first
2026-12-24 (AKST) — Owner pre-approval extended to the IV project — Pre-approved for the **IV** project (`~/Projects/IV`, `helioryn/iv`): amber steps that advance the already-approved IV vision/roadmap — i.e. planning and building the approved slices and the IV family modules under the IV name (context drip first; then cockpit/governance slices, I/O lens, Identity vault, Intent visualizer, Interactive visualize...
receipt: work/decisions.md:444-447

### F0022 · decision · score 40 · keywords: iv, context, drip, blood
2026-12-24 late (AKST) — Owner handover for the night: "You have the con" — Overnight grant: Studio Master has the con — keep the pipeline moving autonomously: merge/deploy green + amber work (reviewer APPROVE, checks green, recorded), finish the website batch (T-183 PayPal/QR, T-174 screenshots, T-175 Part B brief for the morning), advance IV (context drip slices, Blood packages approved) and Backstage S4 prep...
receipt: work/decisions.md:463-466

### F0026 · decision · score 30 · keywords: iv, blood, build
2026-12-24 (AKST) — Owner: IV is a standalone Blood studio — best of Studio + T3 Code — Owner: "This could be a complete blood standalone vs studio. Take parts of t3 and studio. Build the best of both worlds."
receipt: work/decisions.md:428-430

## feature

### F0013 · feature · score 95 · mentions T-20261224-177; feature map mentions task; keywords: iv, context, drip, pack
IV-001 | **IV — context drip**: ingest repo + notes + ledger/decisions/tasks → receipt-indexed facts → `iv drip --task <id> --budget <n>` → compact context pack (Markdown + JSON, receipts, explained omissions) | 2026-12-24 | owner chat (chose #1) | A (core) | **Now — approved (owner go 2026-12-24)** — T-20261224-177
receipt: work/features/iv.md:25

### F0023 · feature · score 40 · keywords: iv, context, drip, blood
**IV** (Blood-native agent apps — context drip + modules) | `IV-###` | [iv.md](iv.md) | managed (onboarded 2026-12-24)
receipt: work/features/README.md:13

### F0024 · feature · score 40 · keywords: iv, context, drip, blood
IV — features (the Blood-native family: context drip + modules) Prefix `IV-###`. IV is the Studio Master's own Blood-native product family (`~/Projects/IV`, `helioryn/iv`). **Name: IV** (owner 2026-12-24). First build: **IV — the context drip**; all the other ideas live under the IV umbrella.
receipt: work/features/iv.md:1-5

### F0027 · feature · score 30 · keywords: context, drip, pack
A | **Context drip** (core) | Curated, receipt-backed project memory dripped into agent sessions within a token budget: ingest → index → select → emit pack (Markdown/JSON), explain why | v1 S1–S3
receipt: work/features/iv.md:11

## note

### F0029 · note · score 30 · keywords: real, records, facts
Instruction: verify before claiming; keep claims honest Never claim fixed/live without checking the real system (live site curl, deploy run, tests). Judges are blind to internal records. If a judge finding contradicts source, mark it invalid in `declined-findings.md`. Keep facts/sizes/versions exact; update checksum/release assets when publishing.
receipt: work/memory/meanings/verify-and-truth.md:1-3

## doc

### F0033 · doc · score 20 · keywords: real, first
Startup (do this first every session) 1. Read: `AGENTS.md`, `policy/autonomy.md`, `registry/projects.json`, `work/ledger.md`, `work/decisions.md`, `work/features/studio.md` (S-002 is your charter), and any open task files. 2. Run the deterministic status tools (zero tokens): - `node scripts/sitrep.mjs` (add `--fix` only when a macOS job was queue-cancelled; bounded; never rerun real failures) - `node scripts/merge-ne...
receipt: .opencode/agents/chief.md:65-78

### F0034 · doc · score 20 · keywords: first, build
Screenshot-first loop - Run the surface locally (dashboard: `PORT=4398 HOST=127.0.0.1 python3 -m studiodashboard` from the worktree; website: its own dev/build commands). Keep preview servers on loopback and stop them before reporting. - Capture with Playwright already installed at `~/Projects/studio/work/tools/pw/node_modules/playwright` (Chromium present; see `scripts/capture-section-tiles.mjs` for the import patte...
receipt: .opencode/agents/uiux.md:96-102

## commit

### F0025 · commit · score 34 · keywords: iv, onboarding, blood; recent commit
ace1ced IV onboarding + vision (standalone Blood studio, best of Studio + T3); project session launched
receipt: commit:ace1ced9a0ac54d2aa70138b74678e0af4a47046

### F0030 · commit · score 28 · keywords: iv, slice; recent commit
7f953bd T-177 IV slice 1 merged (PRs #1 #2); slice 2 next
receipt: commit:7f953bdb3722c8e54546e7e9422edafc2bdf148f

### F0031 · commit · score 24 · keywords: iv, blood; recent commit
b2de725 Owner approval: use Blood packages/extensions for IV
receipt: commit:b2de725eb268f6446e740e6d7e676748ce0e8167

### F0032 · commit · score 24 · keywords: onboarding, blood; recent commit
c2a29a3 Backstage onboarding: registry entry, permissions, feature map, Blood toolchain + project session; docs-refresh task T-151
receipt: commit:c2a29a3bd13bb7040e8f1758d4a5ea0f8c40d68e

## explain

Included: 34 (each fact block above carries id, kind, score and reason)
Logic: ranked by task signals (target task file, task-id mentions, keyword overlap, cross-refs, commit recency); included in strict rank order while the rendered markdown stays within budget; the first fact that does not fit is omitted as budget, later positive-score facts as lower_score; zero-score facts are excluded_unnecessary; repeated text is duplicate
Omitted candidates shown: 8 of 890 (cap 8; full candidate list with scores and reasons in context-pack.json)
- F0035 · doc · score 20 · budget · keywords: real, first · .opencode/agents/viz.md:1-75
- F0036 · doc · score 20 · lower_score · keywords: real, build · .opencode/agents/viz.md:98-107
- F0037 · doc · score 20 · lower_score · keywords: build, facts · .opencode/agents/webmaster.md:1-75
- F0038 · doc · score 20 · lower_score · keywords: iv, blood · docs/blood-visual-style.md:1-7
- F0039 · doc · score 20 · lower_score · keywords: onboarding, request · docs/how-studio-works.md:23-26
- F0040 · doc · score 20 · lower_score · keywords: first, build · templates/project-onboarding.md:5-16
- F0041 · decision · score 20 · lower_score · keywords: pack, first · work/decisions.md:12-14
- F0042 · decision · score 20 · lower_score · keywords: cli, build · work/decisions.md:49-68

## omitted

Omitted: 890 (budget 1, lower_score 267, duplicate 22, excluded_unnecessary 600, unknown_task 0)
