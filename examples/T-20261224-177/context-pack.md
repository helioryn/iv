# IV context pack — T-20261224-177
Task: T-20261224-177 — IV (the context drip): onboarding + slice 1 — Blood CLI context pack from real records
Budget: 4000 tokens · Used: 3945 tokens (estimated ceil(bytes/4))
Sources: 9 ok, 0 empty, 0 partial, 0 unavailable

## task

### F0001 · task · score 160 · target task file; mentions T-20261224-177; keywords: iv, context, drip, onboarding
T-20261224-177 — IV (the context drip): onboarding + slice 1 — Blood CLI context pack from real records
receipt: work/tasks/T-20261224-177.md:1

### F0002 · task · score 160 · target task file; mentions T-20261224-177; keywords: iv, drip, slice, cli
Delegation log — | When | Worker | Brief / result | | --- | --- | --- | | 2026-12-24 | IV project session | launched — conducts slice 1 (engineer + reviewer), reports PR for master merge | | 2026-12-24 | engineer ([redacted-session]) | slice 1 brief sent — worktree `~/Projects/.worktrees/iv/T-20261224-177`, branch `feat/T-20261224-177-iv-slice1`; scaffold + readers + receipts + ranking + `iv drip` CLI + tests +...
receipt: work/tasks/T-20261224-177.md:49-54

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
Acceptance — - [ ] `blood test` passes (fixtures + property tests), `blood check` + `blood lint` + `blood build` clean - [ ] `iv drip --task T-… --budget N` produces Markdown + JSON context pack from real Studio records with receipts per fact, deterministic, ≤ budget, omissions explained - [ ] No network/TLS code; read-only sources; redaction; no secrets - [ ] PR opened by worker; independent reviewer; master m...
receipt: work/tasks/T-20261224-177.md:42-47

### F0010 · task · score 90 · target task file; keywords: iv
Project(s): iv (`~/Projects/IV`, `helioryn/iv` — private)
receipt: work/tasks/T-20261224-177.md:3

### F0011 · task · score 90 · target task file; keywords: iv
Owner (agent): engineer → reviewer → master (IV project session conducts)
receipt: work/tasks/T-20261224-177.md:5

### F0012 · task · score 90 · target task file; keywords: slice
Status: in progress — project session launched for slice 1
receipt: work/tasks/T-20261224-177.md:7

### F0013 · task · score 80 · target task file
Created: 2026-12-24
receipt: work/tasks/T-20261224-177.md:6

## ledger

### F0008 · ledger · score 100 · mentions T-20261224-177; ledger row for task; keywords: iv, context, drip, onboarding
T-20261224-177 | IV (the context drip): onboarding + slice 1 — Blood CLI context pack from real records | iv | engineer/reviewer | in progress — onboarding done (registry, repo `helioryn/iv`, permissions, feature map `work/features/iv.md`, decisions); project session `[redacted-session]` launched for slice 1; vision updated: IV = standalone Blood studio (best of Studio + T3 Code); context drip first | Owner go 20...
receipt: work/ledger.md:24

## decision

### F0014 · decision · score 40 · keywords: onboarding, blood, cli, real
2026-12-23 — Owner go: start Backstage (Studio Master's own project), main language Blood — Scope approved: v1 local-only (Blood CLI + static episode pages + script export + snapshots; episode 1 = 2026-12-23 real story). Public site/redaction/posting = separate later amber decisions. Private GitHub repo `helioryn/backstage` created (onboarding checklist).
receipt: work/decisions.md:312-316

### F0015 · decision · score 40 · keywords: iv, context, drip, blood
2026-12-24 (AKST) — Owner go: start new project **IV** (Blood app) — IV = the context drip + IV family modules — Decision: new project **IV** (id `iv`, `~/Projects/IV`, private repo `helioryn/iv`, language **Blood**); first build = **IV — the context drip** (context pack from receipt-indexed facts within a token budget, local CLI); the other 4 ideas are IV family modules (feature map `work/features/iv.md`, IV...
receipt: work/decisions.md:422-426

### F0016 · decision · score 40 · keywords: iv, context, drip, blood
2026-12-24 (AKST) — Owner go: start new project **IV** (Blood app) — IV = the context drip + IV family modules — Owner: "I like the name IV for a blood application. The person created https://github.com/cyriltovena/leech. What could IV be for this space?" → Studio Master proposed IV ideas (context drip, I/O lens, Identity vault, Intent visualizer, Interactive visualizer).
receipt: work/decisions.md:422-424

### F0017 · decision · score 40 · keywords: iv, context, drip, blood
2026-12-24 (AKST) — Owner go: start new project **IV** (Blood app) — IV = the context drip + IV family modules — Owner: "Okay save this into our ideas and start with number one context drip. That should actually be the name. each of the ones you listed all under the IV".
receipt: work/decisions.md:422-425

### F0018 · decision · score 40 · keywords: iv, context, drip, first
2026-12-24 (AKST) — Owner pre-approval extended to the IV project — Pre-approved for the **IV** project (`~/Projects/IV`, `helioryn/iv`): amber steps that advance the already-approved IV vision/roadmap — i.e. planning and building the approved slices and the IV family modules under the IV name (context drip first; then cockpit/governance slices, I/O lens, Identity vault, Intent visualizer, Interactive visualize...
receipt: work/decisions.md:444-447

### F0022 · decision · score 30 · keywords: iv, blood, build
2026-12-24 (AKST) — Owner: IV is a standalone Blood studio — best of Studio + T3 Code — Owner: "This could be a complete blood standalone vs studio. Take parts of t3 and studio. Build the best of both worlds."
receipt: work/decisions.md:428-430

### F0035 · decision · score 20 · keywords: pack, first
2026-12-17 12:55 AKST — Master-approved amber decisions (owner standing delegation) — **T-026 Turkish Bible (CC BY-ND 4.0 data + packs-v2 release): APPROVED by master.** Evidence: 2 independent reviewer passes (first failed 148 text diffs + missing pack notice; fixed; re-review exact VPL match 0 diffs, notices in all pack meta/manifest/release notes); all CI green; rollback = revert merge; packs-v1 and v1.1.2 unt...
receipt: work/decisions.md:12-14

### F0036 · decision · score 20 · keywords: cli, build
2026-12-17 — Owner approvals: release reading speed, fix Linux .deb, Linux parity, X reply drafts — Dev/build/docker/opencode on server: install OpenCode **V2** (npm `@opencode/cli` or equivalent — the earlier `curl opencode.ai/install` gave legacy 1.19.6, replace), Node present v20, gh 2.46 present, Docker Engine + compose plugin + `llo` in docker group, build toolchain per project as needed.
receipt: work/decisions.md:49-68

## feature

### F0009 · feature · score 95 · mentions T-20261224-177; feature map mentions task; keywords: iv, context, drip, pack
IV-001 | **IV — context drip**: ingest repo + notes + ledger/decisions/tasks → receipt-indexed facts → `iv drip --task <id> --budget <n>` → compact context pack (Markdown + JSON, receipts, explained omissions) | 2026-12-24 | owner chat (chose #1) | A (core) | **Now — approved (owner go 2026-12-24)** — T-20261224-177
receipt: work/features/iv.md:25

### F0019 · feature · score 40 · keywords: iv, context, drip, blood
**IV** (Blood-native agent apps — context drip + modules) | `IV-###` | [iv.md](iv.md) | managed (onboarded 2026-12-24)
receipt: work/features/README.md:13

### F0020 · feature · score 40 · keywords: iv, context, drip, blood
IV — features (the Blood-native family: context drip + modules) Prefix `IV-###`. IV is the Studio Master's own Blood-native product family (`~/Projects/IV`, `helioryn/iv`). **Name: IV** (owner 2026-12-24). First build: **IV — the context drip**; all the other ideas live under the IV umbrella.
receipt: work/features/iv.md:1-5

### F0023 · feature · score 30 · keywords: context, drip, pack
A | **Context drip** (core) | Curated, receipt-backed project memory dripped into agent sessions within a token budget: ingest → index → select → emit pack (Markdown/JSON), explain why | v1 S1–S3
receipt: work/features/iv.md:11

## note

### F0024 · note · score 30 · keywords: real, records, facts
Instruction: verify before claiming; keep claims honest Never claim fixed/live without checking the real system (live site curl, deploy run, tests). Judges are blind to internal records. If a judge finding contradicts source, mark it invalid in `declined-findings.md`. Keep facts/sizes/versions exact; update checksum/release assets when publishing.
receipt: work/memory/meanings/verify-and-truth.md:1-3

## doc

### F0026 · doc · score 20 · keywords: real, first
Startup (do this first every session) 1. Read: `AGENTS.md`, `policy/autonomy.md`, `registry/projects.json`, `work/ledger.md`, `work/decisions.md`, `work/features/studio.md` (S-002 is your charter), and any open task files. 2. Run the deterministic status tools (zero tokens): - `node scripts/sitrep.mjs` (add `--fix` only when a macOS job was queue-cancelled; bounded; never rerun real failures) - `node scripts/merge-ne...
receipt: .opencode/agents/chief.md:65-78

### F0027 · doc · score 20 · keywords: first, build
Screenshot-first loop - Run the surface locally (dashboard: `PORT=4398 HOST=127.0.0.1 python3 -m studiodashboard` from the worktree; website: its own dev/build commands). Keep preview servers on loopback and stop them before reporting. - Capture with Playwright already installed at `~/Projects/studio/work/tools/pw/node_modules/playwright` (Chromium present; see `scripts/capture-section-tiles.mjs` for the import patte...
receipt: .opencode/agents/uiux.md:96-102

### F0028 · doc · score 20 · keywords: real, first
--- description: Visual scene engineer for Studio's live surfaces — neon swarm / control-room scenes (glowing clusters, particle streams, gradient flow links, hex/icon nodes, HUD panels, sparklines) for The Floor (graph + list) and similar live visuals. Screenshot-first, real data only, own worktree; opens a PR; never merges or deploys. mode: subagent permissions: - action: subagent resource: "*" effect: deny - act...
receipt: .opencode/agents/viz.md:1-75

### F0029 · doc · score 20 · keywords: real, build
Build rules - **Real data only, honest states** — no fabricated agents, numbers, sparklines or labels. Unavailable/degraded/stale/empty states stay truthful (and can be styled beautifully, e.g. calm message card). - **CSP**: the dashboard serves `script-src 'self'; style-src 'self'` — no inline scripts/styles/`on*=`; no external fonts/libs/images/CDNs; everything inline asset files (SVG defs, CSS, canvas drawing ...
receipt: .opencode/agents/viz.md:98-107

### F0030 · doc · score 20 · keywords: build, facts
--- description: Owns website changes for helioryn.com in its own worktree: product pages, copy, navigation, release facts, SEO, build checks, and website PRs. Never merges, deploys, or edits product code. mode: subagent permissions: - action: subagent resource: "*" effect: deny - action: edit resource: "*" effect: deny - action: edit resource: "~/Projects/.worktrees/website/**" effect: allow - action: edit resource:...
receipt: .opencode/agents/webmaster.md:1-75

### F0031 · doc · score 20 · keywords: iv, blood
Studio house visual style — one look across the Blood projects (owner rule 2026-12-24) Owner: "make sure all the visuals use the same style across all my Blood projects." Every Blood-built surface (Backstage, IV, future Blood apps) and the Studio's own surfaces must share one design language. This file is the source of truth; per-surface docs may adapt the mode (light/dark) but not the language.
receipt: docs/blood-visual-style.md:1-5

### F0032 · doc · score 20 · keywords: iv, context
Where it applies - **Studio Dashboard** (`studiodashboard`): dark ink + amber spark — reference implementation of tokens. - **Backstage**: episode pages/index/feeds (paper editorial mode: newsprint + ink + amber, serif display, ticket-stub receipt chips) — same type/token family, light mode. - **IV**: cockpit + context packs (dark ink + amber spark, identity colours for agents, mono for ids/ metrics, same chips/s...
receipt: docs/blood-visual-style.md:47-55

### F0033 · doc · score 20 · keywords: onboarding, request
Other known projects are deliberately **not** onboarded until the owner hands them over (`cadence`), and `helio`/`harpoon` were removed from management at the owner's request (2026-12-16). One superseded website checkout is never touched. Every new project gets full onboarding (`templates/project-onboarding.md`) and its own dedicated session — only after the owner's explicit go.
receipt: docs/how-studio-works.md:23-26

### F0034 · doc · score 20 · keywords: first, build
1. Project setup - [ ] Canonical folder + git repo initialized; GitHub repo created (private unless the owner wants it public); default branch `main`; first commit pushed. - [ ] Project instructions file in the repo (`AGENTS.md` / `CONTROL.md` / `README.md`) — what it is, stack, how to run/test, boundaries, conventions. - [ ] `.gitignore` set (secrets, scratch, build output, large assets). - [ ] Add to `registry/pr...
receipt: templates/project-onboarding.md:5-16

## commit

### F0021 · commit · score 34 · keywords: iv, onboarding, blood; recent commit
ace1ced IV onboarding + vision (standalone Blood studio, best of Studio + T3); project session launched
receipt: commit:ace1ced9a0ac54d2aa70138b74678e0af4a47046

### F0025 · commit · score 24 · keywords: onboarding, blood; recent commit
c2a29a3 Backstage onboarding: registry entry, permissions, feature map, Blood toolchain + project session; docs-refresh task T-151
receipt: commit:c2a29a3bd13bb7040e8f1758d4a5ea0f8c40d68e

## omitted

Omitted: 846 (budget 1, lower_score 233, duplicate 22, excluded_unnecessary 590, unknown_task 0)
