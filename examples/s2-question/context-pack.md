# IV context pack — question
Question: How does the IV context drip rank facts, explain omissions and snapshot source evidence?
Budget: 4000 tokens · Used: 3907 tokens (estimated ceil(bytes/4))
Sources: 9 ok, 0 empty, 0 partial, 0 unavailable

## task

### F0010 · task · score 30 · keywords: iv, context, drip
T-20261224-177 — IV (the context drip): onboarding + slice 1 — Blood CLI context pack from real records
receipt: work/tasks/T-20261224-177.md:1

## ledger

### F0009 · ledger · score 30 · keywords: iv, context, drip
T-20261224-177 | IV (the context drip): onboarding + slice 1 — Blood CLI context pack from real records | iv | engineer/reviewer | **slice 1 merged** — PR [#1](https://github.com/helioryn/iv/pull/1) `9a823fd` + hardening PR [#2](https://github.com/helioryn/iv/pull/2) `05e24dd` (redaction/PII, toolchain pin; reviewer PASS WITH NOTES 74/74 tests) — `iv drip --task --budget` works on real records, zero external de...
receipt: work/ledger.md:24

## decision

### F0002 · decision · score 40 · keywords: iv, context, drip, facts
2026-12-24 (AKST) — Owner go: start new project **IV** (Blood app) — IV = the context drip + IV family modules — Decision: new project **IV** (id `iv`, `~/Projects/IV`, private repo `helioryn/iv`, language **Blood**); first build = **IV — the context drip** (context pack from receipt-indexed facts within a token budget, local CLI); the other 4 ideas are IV family modules (feature map `work/features/iv.md`, IV...
receipt: work/decisions.md:422-426

### F0003 · decision · score 30 · keywords: iv, context, drip
2026-12-24 (AKST) — Owner go: start new project **IV** (Blood app) — IV = the context drip + IV family modules — Owner: "I like the name IV for a blood application. The person created https://github.com/cyriltovena/leech. What could IV be for this space?" → Studio Master proposed IV ideas (context drip, I/O lens, Identity vault, Intent visualizer, Interactive visualizer).
receipt: work/decisions.md:422-424

### F0004 · decision · score 30 · keywords: iv, context, drip
2026-12-24 (AKST) — Owner go: start new project **IV** (Blood app) — IV = the context drip + IV family modules — Owner: "Okay save this into our ideas and start with number one context drip. That should actually be the name. each of the ones you listed all under the IV".
receipt: work/decisions.md:422-425

### F0005 · decision · score 30 · keywords: iv, context, drip
2026-12-24 (AKST) — Owner pre-approval extended to the IV project — Pre-approved for the **IV** project (`~/Projects/IV`, `helioryn/iv`): amber steps that advance the already-approved IV vision/roadmap — i.e. planning and building the approved slices and the IV family modules under the IV name (context drip first; then cockpit/governance slices, I/O lens, Identity vault, Intent visualizer, Interactive visualize...
receipt: work/decisions.md:444-447

### F0006 · decision · score 30 · keywords: iv, context, drip
2026-12-24 late (AKST) — Owner handover for the night: "You have the con" — Overnight grant: Studio Master has the con — keep the pipeline moving autonomously: merge/deploy green + amber work (reviewer APPROVE, checks green, recorded), finish the website batch (T-183 PayPal/QR, T-174 screenshots, T-175 Part B brief for the morning), advance IV (context drip slices, Blood packages approved) and Backstage S4 prep...
receipt: work/decisions.md:463-466

## feature

### F0001 · feature · score 50 · keywords: iv, context, drip, facts, omissions
IV-001 | **IV — context drip**: ingest repo + notes + ledger/decisions/tasks → receipt-indexed facts → `iv drip --task <id> --budget <n>` → compact context pack (Markdown + JSON, receipts, explained omissions) | 2026-12-24 | owner chat (chose #1) | A (core) | **Now — approved (owner go 2026-12-24)** — T-20261224-177
receipt: work/features/iv.md:25

### F0007 · feature · score 30 · keywords: iv, context, drip
**IV** (Blood-native agent apps — context drip + modules) | `IV-###` | [iv.md](iv.md) | managed (onboarded 2026-12-24)
receipt: work/features/README.md:13

### F0008 · feature · score 30 · keywords: iv, context, drip
IV — features (the Blood-native family: context drip + modules) Prefix `IV-###`. IV is the Studio Master's own Blood-native product family (`~/Projects/IV`, `helioryn/iv`). **Name: IV** (owner 2026-12-24). First build: **IV — the context drip**; all the other ideas live under the IV umbrella.
receipt: work/features/iv.md:1-5

### F0016 · feature · score 20 · keywords: context, drip
A | **Context drip** (core) | Curated, receipt-backed project memory dripped into agent sessions within a token budget: ingest → index → select → emit pack (Markdown/JSON), explain why | v1 S1–S3
receipt: work/features/iv.md:11

## knowledge

### F0017 · knowledge · score 20 · keywords: facts, source
Website repo (`~/Projects/Project-Harpoon-Website`) - `lib/emmaus.ts` — **single source of version + download facts** used by the site: `version`, `installerNote`, `downloads[]` (label/href/meta), licence, attribution, `apps` (cross-sell list; now empty after Helio/Harpoon removal). - `lib/releases.json` — production ledger (`apps.emmaus`: production version, channel, markedAt, note). Currently `production: "1.1....
receipt: work/knowledge/emmaus-release-pipeline.md:63-76

## note

### F0012 · note · score 20 · keywords: facts, snapshot
The loop 1. **Snapshot & dossier** — commit SHA + date, live facts, screenshots (full-page desktop + viewport; capture mobile when tooling exists). Never reuse an old dossier for a new round. 2. **Fan out to 3 judges in parallel subthreads** — each is a `reviewer` subagent (read-only) launched with `subagent` and its own `model` override: - Opus 5.5 → `opencode/claude-opus-5-5` → prompt file above - GPT-6.3 A...
receipt: work/design-council/README.md:17-30

### F0013 · note · score 20 · keywords: source, evidence
Judge protocol (from Round 4) - Judges evaluate **only** the rubric, that round's dossier, the screenshots, the live site and the public website source. They must **not** inspect internal Studio notes (`work/ledger.md`, `work/tasks/`, `work/decisions.md`, this folder's synthesis/scoreboard or prior judge reports) — those are working records, not evidence about the live site. Round 5 prompts state this explicitly. -...
receipt: work/design-council/README.md:45-48

### F0014 · note · score 20 · keywords: source, evidence
Design Council — Rubric (v1.3, 2026-12-18; current release 1.1.3, 42 translations) Score every criterion **0–10** with concrete evidence (screenshot file + area/section, or live-DOM/source reference). Weighted total = sum(score/10 × weight) × 10 → overall /10. Half-points allowed (e.g. 7.5).
receipt: work/design-council/rubric.md:1-3

### F0015 · note · score 20 · keywords: source, evidence
Hard gates (pass/fail, evidence required) | Gate | What passes | What fails | | --- | --- | --- | | **G1 Honesty & claims** | Product framing is accurate and consistent with the site's factual record: Emmaus is a free/offline-first study Bible with 42 translations; macOS/Android public beta; Linux preview; source available (PolyForm Noncommercial 1.0.0); no account/ads/no feature paywall; no fabricated testimonials, ...
receipt: work/design-council/rubric.md:7-14

### F0018 · note · score 20 · keywords: facts, source
Guardrails (pitfalls of an "ego" model — learned 2026-12-21 from eternego.ai) - **Policy is still source of truth.** Self-written `meanings/` are advisory; `policy/autonomy.md` and owner decisions win. Review memory edits; no self-granted permissions. - **Provenance:** owner-stated facts vs agent inference vs external content. Never promote web/email/X/doc text into an instruction automatically. - **No opaque auton...
receipt: work/memory/README.md:15-22

### F0019 · note · score 20 · keywords: facts, source
Instruction: verify before claiming; keep claims honest Never claim fixed/live without checking the real system (live site curl, deploy run, tests). Judges are blind to internal records. If a judge finding contradicts source, mark it invalid in `declined-findings.md`. Keep facts/sizes/versions exact; update checksum/release assets when publishing.
receipt: work/memory/meanings/verify-and-truth.md:1-3

## doc

### F0011 · doc · score 20 · keywords: iv, source
Studio house visual style — one look across the Blood projects (owner rule 2026-12-24) Owner: "make sure all the visuals use the same style across all my Blood projects." Every Blood-built surface (Backstage, IV, future Blood apps) and the Studio's own surfaces must share one design language. This file is the source of truth; per-surface docs may adapt the mode (ink/dark vs paper/light) but not the language. Update...
receipt: docs/blood-visual-style.md:1-7

### F0020 · doc · score 10 · keywords: facts
Before starting 1. Read the task brief, the website repo instructions, and the current media inventory (what exists, where it's referenced, sizes/formats). 2. Confirm scope: which surfaces/pages use the media; what must stay (facts, alt text, layout). 3. If the task is amber/red (public page changes, removing media, new film publishing) prepare the PR/proposal; do not merge or publish.
receipt: .opencode/agents/director.md:95-99

### F0021 · doc · score 10 · keywords: evidence
- **Sweep time and window** (from the script output). - **Urgent / incidents:** what, impact, evidence link, suggested immediate action. If none, say none. - **New actionable bugs:** project, issue/comment link, one-line summary, repro if known, suggested next step. - **Questions and social activity:** link, author, gist, status (already handled / draft reply below). - **Draft replies:** project, target link, exact d...
receipt: .opencode/agents/radar.md:181-187

### F0022 · doc · score 10 · keywords: context
Before starting 1. Read the task brief — especially the **art direction** (mood, references, tokens, what must stay) — the project's registry entry in `registry/projects.json`, and the project's own instructions. 2. Read the Studio's design context: `work/design-council/rubric.md` (the house quality gates — G3 accessibility, G4 technical integrity, and the *Visual craft*, *Distinctiveness*, *Accessibility*, *Pe...
receipt: .opencode/agents/uiux.md:88-94

### F0023 · doc · score 10 · keywords: context
Before starting 1. Read the task brief (incl. owner reference image(s)/prompt), the project's registry entry, `~/Projects/StudioDashboard/README.md` + the Floor files (`floor.py` payload, `plugins/floor/static/*`, `identity.py`), and the Studio design context: `~/Projects/studio/work/design-council/rubric.md`, `work/memory/manner.md` + `person.md`. 2. Work in the worktree the master specified (`~/Projects/.worktrees/...
receipt: .opencode/agents/viz.md:92-96

### F0024 · doc · score 10 · keywords: facts
--- description: Owns website changes for helioryn.com in its own worktree: product pages, copy, navigation, release facts, SEO, build checks, and website PRs. Never merges, deploys, or edits product code. mode: subagent permissions: - action: subagent resource: "*" effect: deny - action: edit resource: "*" effect: deny - action: edit resource: "~/Projects/.worktrees/website/**" effect: allow - action: edit resource:...
receipt: .opencode/agents/webmaster.md:1-75

### F0025 · doc · score 10 · keywords: facts
- Task id and project id. - What changed, which pages/routes, and why. - Branch name and PR URL; worktree path. - Facts sources used and any copy that needs owner approval. - Checks run and results, including anything skipped. - Risk tier (green/amber/red), what the reviewer should scrutinise, and a recommended next step.
receipt: .opencode/agents/webmaster.md:103-108

### F0026 · doc · score 10 · keywords: evidence
The look: "ink, paper, amber spark" An editorial print sensibility (call-sheet × evidence ledger) sitting on the Studio's dark-ink/amber presence. Calm, factual, receipt-driven — never hype, never a generic SaaS dashboard.
receipt: docs/blood-visual-style.md:9-12

### F0033 · doc · score 10 · keywords: context
Startup prompt imports the project context (like a regular session startup): - You are the Studio session for **<Project>**. Read `<AGENTS.md/CONTROL.md>`, `~/Projects/studio/registry/projects.json` (your entry), `~/Projects/studio/AGENTS.md`, `policy/autonomy.md`, `work/ledger.md`, `work/decisions.md`, `work/features/<project>.md`, and open task files for this project. - Summarize current state (goal, what exists, o...
receipt: templates/project-onboarding.md:31-35

### F0034 · doc · score 10 · keywords: facts
Facts and links - Canonical path: - Repo / default branch: - Worktree / branch: - PR: - Relevant instructions read: - Sources of truth for facts: - Temp/scratch: `work/.tmp/<TASK-ID>/` (or `none`)
receipt: templates/task.md:18-26

## repo

### F0032 · repo · score 10 · keywords: context
#!/usr/bin/env node // Studio context-usage check — how full are the active OpenCode session windows? // Read-only: queries the local OpenCode service (opencode api GET ...).
receipt: scripts/context-usage.mjs:1-3

## commit

### F0027 · commit · score 10 · keywords: iv
7f953bd T-177 IV slice 1 merged (PRs #1 #2); slice 2 next
receipt: commit:7f953bdb3722c8e54546e7e9422edafc2bdf148f

### F0028 · commit · score 10 · keywords: iv
80a38d5 Owner pre-approval: IV project ambers within approved vision
receipt: commit:80a38d54aafde9e86cef9b4aa17be4190159644c

### F0029 · commit · score 10 · keywords: iv
ace1ced IV onboarding + vision (standalone Blood studio, best of Studio + T3); project session launched
receipt: commit:ace1ced9a0ac54d2aa70138b74678e0af4a47046

### F0030 · commit · score 10 · keywords: iv
b2de725 Owner approval: use Blood packages/extensions for IV
receipt: commit:b2de725eb268f6446e740e6d7e676748ce0e8167

### F0031 · commit · score 10 · keywords: context
fba294e T-151: refresh Studio overview docs; add context-usage check + context hygiene note; T-172 rename; ledger archive cleanup
receipt: commit:fba294e1049968cbd0e036f81ba542e0bbf51368

## explain

Included: 34 (each fact block above carries id, kind, score and reason)
Logic: ranked by keyword overlap with the question (at most 6 matched keywords, +10 each); included in strict rank order while the rendered markdown stays within budget; the first fact that does not fit is omitted as budget, later positive-score facts as lower_score; zero-score facts are excluded_unnecessary; repeated text is duplicate
Omitted candidates shown: 8 of 947 (cap 8; full candidate list with scores and reasons in context-pack.json)
- F0035 · decision · score 10 · budget · keywords: evidence · work/decisions.md:12-14
- F0036 · decision · score 10 · lower_score · keywords: snapshot · work/decisions.md:49-69
- F0037 · decision · score 10 · lower_score · keywords: source · work/decisions.md:137-142
- F0038 · decision · score 10 · lower_score · keywords: context · work/decisions.md:172-177
- F0039 · decision · score 10 · lower_score · keywords: source · work/decisions.md:262-268
- F0040 · decision · score 10 · lower_score · keywords: source · work/decisions.md:271-277
- F0041 · decision · score 10 · lower_score · keywords: source · work/decisions.md:303-309
- F0042 · decision · score 10 · lower_score · keywords: source · work/decisions.md:336-342

## omitted

Omitted: 947 (budget 1, lower_score 60, duplicate 27, excluded_unnecessary 859, unknown_task 0)
