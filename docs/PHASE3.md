# IV Phase 3 — cockpit + institution architecture & slice plan (T-20261226-211)

Scoping document only. Owner approved the three IV phases (2026-12-26); Phase 1 (incremental index,
now `.iv/index.json`) and Phase 2 (Rust `iv-io-lens`: `watch`/`net`/`proc`) are delivered on `main`
`32e3ae3`. Phase 3 is the standalone Rust-native studio: the cockpit (best of T3 Code) + the
institution (best of Studio) around IV's context drip.

This file recommends architecture and slices. Nothing here is an approved build: **each slice is
separately owner-gated**, and the language/framework choices are proposals unless marked as existing.

## 1. Vision recap and hard rules

Existing repo facts this plan builds on:

- `drip/` is the Rust context drip: ingest/rank/pack pipeline, sanitization + write gates.
- CLI today: `iv drip` (task/question, `--budget`, `--out`, `--explain`, `--snapshot`),
  `iv pack` (session-start recipe to an explicit `--out`, refuses overwrite without `--force`),
  `iv serve` (MCP **stdio** JSON-RPC 2.0, spec 2025-03-26; tools `iv_drip`, `iv_pack`; no listener,
  no network; stdout protocol-only).
- `io-lens/` is the separate Rust crate `iv-io-lens` (`watch`, `net`, `proc`, text or JSON lines).
- Docs: `docs/FORMAT.md`, `docs/ROADMAP.md`, recipes for OpenCode / Claude Code / Codex / MCP.
- Mirrored Studio patterns: risk tiers green/amber/red (`policy/autonomy.md`), work ledger
  (`work/ledger.md`), `work/decisions.md`, `work/tasks/*.md`, `work/features/`, independent reviewer
  before merge, task/worktree/branch/PR flow, receipts, roster roles.

Hard rules:

- **Local-first, no telemetry, no accounts.** No cloud sync, no analytics, no phone-home, no
  external assets in the UI. Network only where a harness itself calls its model provider or the
  user explicitly triggers `git`/`gh`.
- **Owner language rule (2026-12-28):** no Blood; IV is Rust, including the context drip.
- **Local-only constraints:** no public network serving. Loopback cockpit HTTP and stdio MCP stay
  within the already approved slices.
- **Naming rule (2026-12-24):** never use "Studio" or "Floor" in IV branding, UI labels, copy or
  visuals. Use IV vocabulary: IV, The Drip, the bag, drip rate, bag level, dose, infusion, vein,
  cells, bloodstream. (This doc names Studio only as the external pattern it mirrors and as the
  compatible records format.) The live view is **IV / The Drip**, never "The Floor".
- **Each slice is separately owner-gated.** Green slices still go worktree → branch → PR →
  independent reviewer. Amber/red never start without the owner naming that action.
- **Amber/red gates called out explicitly:**
  - **Remote access** (any non-loopback bind, phone access, tunnel) — **amber**, owner decision
    with a concrete auth/TLS plan; public exposure is **red**.
  - **TLS/network serving** (HTTP beyond loopback, any listener, TLS termination) — **amber**;
    current IV rules say HTTP serving is not authorized until the owner says so. The context drip
    itself has no network or TLS code.
  - **Secrets/keychain** (reading/writing secrets, OS keychain integration, storing tokens) —
    **amber** to design/integrate; exposing/copying/changing secrets is **red**.
  - **Auto-merge** — **red**: never merge automatically, never bypass checks or review. Merge
    stays an explicit authorized action after independent review + green checks.
  - Also owner-required per existing IV rules: public release/publishing, money, destructive
    actions, anything outside the approved vision.

## 2. Component map — language/framework choices (proposals)

| Duty | Recommendation (proposal) | Alternatives | Rationale |
| --- | --- | --- | --- |
| Core daemon/orchestrator | **Rust** (single `iv-cockpitd` binary) | TypeScript/Node, Go | Matches `drip/` and `iv-io-lens`; single local binary, strong process/PTY + SQLite ecosystem, no runtime to ship. |
| Local storage | **SQLite** via `rusqlite` (bundled), WAL; migrations in-tree | JSON files, sled, Postgres | One local file, transactional, queryable, zero server; JSONL export for replay. |
| Harness adapters | **Out-of-process subprocess adapters** in Rust; optional stdio JSON-RPC/SDK transport per harness | In-process SDKs, ACP, session-file parsing | Visible processes, harness owns its auth/login, versionable, crash-isolated. Session files are fragile and read-only import at best. |
| Thread/worktree manager | **Rust core shelling out to `git` and `gh`** | libgit2/`git2`, GitHub API client | Git CLI handles worktrees/hooks/attributes correctly; matches the repo's thin-shell pattern. `gh` already holds the user's GitHub auth; no token handling in IV. |
| Local UI | **TypeScript + React + Vite**, static bundle served by daemon | Svelte, Solid, server-rendered templates | Ecosystem/component speed; no Node server at runtime; bundle assets locally (no CDN/fonts). |
| Desktop client | **Tauri 2** wrapper later | Electron, native (Swift/GTK/WinUI) | Small binary, Rust backend shares daemon crates; trade-offs: system-webview differences (Linux WebKitGTK), extra packaging/signing work. Electron is heavier; native is 3x the work. |
| Institution layer | Rust domain/policy engine + markdown records + SQLite projection | Separate service | Same daemon, explicit policy gates, records stay git-reviewable and IV-ingestible. |
| Live visualization | TypeScript/React canvas/SVG reading the event stream | Native Rust GUI toolkit | First UI slice should reuse the web stack. |

### Core daemon / orchestrator

`iv-cockpitd` owns projects, threads, sessions, events, tasks, approvals, reviews and receipts.
It is a local daemon with a CLI (`iv-cockpit`) and, from S2, a loopback-only API. In S1 the CLI and
daemon talk over a Unix domain socket (`$IV_HOME/cockpit.sock`, `0600` in a `0700` dir) — no TCP
listener. Suggested stack: Rust 2021, `serde`/`serde_json`, `clap`, `rusqlite` (bundled SQLite),
`tokio` for async process supervision, `git`/`gh` via subprocess; avoid a web framework until S2.
Rejected: Node/TypeScript daemon (two runtimes with the Rust lens/adapter layer, heavier memory).

### Harness adapters (bring-your-own keys)

IV never asks for, stores or proxies model API keys. Each harness uses the user's existing
login/subscription/key in its normal environment. IV filters what it logs (never env dumps, never
raw auth headers), not what the harness needs to run.

Adapter contract (proposal): `detect(version/capabilities)`, `start(prompt, cwd, permission_map)`,
`send(follow-up)`, `interrupt()`, `resolve_permission(request_id, allow/deny)`, and an event stream
normalized to `message`/`tool_call`/`tool_result`/`permission_request`/`usage`/`exit`.

- **OpenCode (first adapter target):** prefer its non-interactive CLI/headless mode (or local
  server API if it gives cleaner event/permission streaming) as a subprocess with structured
  output; adapt to its permission model. Recipe/MCP wiring already exists in `docs/recipes/`.
- **Claude Code:** headless CLI (`-p` with streaming JSON output) or its Agent SDK; map tool
  permission prompts through the adapter. Verify exact flags/version at the adapter slice.
- **Codex:** non-interactive `exec` mode or its stdio JSON-RPC/app-server mode; map approvals the
  same way. Verify flags/version at the adapter slice.
- **MCP boundary:** `iv serve` (Rust, stdio) is how harnesses receive the context drip live
  (`iv_drip`/`iv_pack`); session-start recipes (`iv pack`) are the fallback. MCP is not the
  cockpit orchestration bus.
- **Session files:** read-only import for history/backstage if useful; never the live control
  plane. Pin the tested harness versions in adapter docs; capability gaps must surface as explicit
  "unsupported in this mode", never silent fallbacks.

### Thread / worktree manager

- One git worktree per thread, created from the project default branch (or a user-chosen base):
  `$IV_HOME/worktrees/<project-id>/<thread-id>/`, branch `iv/<thread-id>-<slug>`. Keeping worktrees
  out of the project checkout avoids polluting it; `.iv/index.json` stays where the drip puts
  it (source root, excluded from git).
- Operations via `git` CLI: add/remove worktree, status, diff (staged/unstaged/untracked),
  commit, push. PR via `gh pr create` only after the user asks (one-click = explicit click, never
  background).
- Guards: never commit to the default branch, never force-push/history-rewrite, never delete a
  dirty/unpushed worktree without confirmation. Merging is out of the thread manager's scope
  (owner/master + review gate only).

### Permission modes (modeled on Studio green/amber/red)

| Mode | Behavior | Notes |
| --- | --- | --- |
| **Supervised** | Approve edits, commands, network and anything outside the worktree | Default for new threads. |
| **Auto-accept** | Auto-accept file edits inside the thread worktree; still ask for commands, network, pushes/PRs, outside-worktree access | Best default after trust is established. |
| **Auto** | Green actions inside the worktree run unattended; amber asks (push, PR, installs/network, secrets, outside worktree); red blocked | Mirrors Studio tiering; actions logged as policy decisions. |
| **Full access** | No approval prompts; may act outside the worktree | Explicit per-thread opt-in, marked in UI. Hard blocks still hold: no direct default-branch commit, no force-push, no secret exposure, no auto-merge. |

Enforcement is layered: (1) adapter maps the mode to the harness's own permission settings/prompts;
(2) the daemon policy engine gates operations it performs (`git push`, PR, worktree delete,
context-drip recipe writes, approval/merge actions) and records every allow/deny/override;
(3) the worktree boundary is organizational, not an OS sandbox — without OS-level isolation
(landlock/seccomp/seatbelt/container, a later amber decision) a harness subprocess has the user's
filesystem rights. Document that limit honestly; never label worktree isolation as a sandbox.

### Institution layer

- **Roles (roster):** named definitions (role, brief, adapter/model preference, default permission
  mode, allowed actions) — e.g. master, chief, engineer, webmaster, uiux, director, reviewer,
  radar. Roster cells are assignable to threads; a role's brief is injected per session.
- **Policy:** per-project green/amber/red rules (Studio-compatible shape) in a project policy file;
  amber/red approval must name the action. Policy evaluation produces a recorded decision.
- **Ledger/decisions/approvals:** keep the existing Studio markdown formats as the portable,
  git-diffable record (`work/ledger.md` tables, `work/decisions.md` `##` sections,
  `work/tasks/*.md` with `- **Key:** value`, `work/features/`, `work/knowledge/`) so `iv drip`
  ingests them unchanged. SQLite indexes/projects them; approvals are first-class rows plus an
  event and (for owner decisions) a decisions entry.
- **Independent review gate:** reviewer runs in a separate read-only session/checkout with fresh
  context and (where possible) a different adapter/model; the author cannot approve their own
  change. Verdict (`approve` / `approve_with_notes` / `fail`) cites head SHA and evidence. Merge
  stays blocked until review approves and checks are green.
- **Receipts & replay (backstage):** every claim cites commit SHA / PR / `file:line` / task /
  ledger or decision row / approval id. Append-only event log is the source for replay; secret
  scrubbing happens before persistence. This is the IV equivalent of Studio's receipts/Backstage
  trail (IV label: receipts + replay).
- **Live visualization ("IV / The Drip"):** read-only projection of real events — roster cells in
  the bloodstream, bag level / drip rate, infusion flows, task rail. Real data only; no decorative
  fake activity. Ships after the event log and UI exist.

### Clients and remote access

- **Local web UI first (S2):** daemon serves the static TypeScript/React bundle and an API on
  `127.0.0.1` (or Unix socket), no external requests. This is **amber** because current IV rules
  explicitly keep HTTP serving unauthorized until the owner approves; if approved, restrict to
  loopback, per-launch token and origin checks, no remote bind.
- **Desktop (later, Tauri 2):** wraps the same UI + daemon; packaging/signing/notarization is amber.
- **Phone / remote access:** deferred and **amber-gated**. Until the owner approves a concrete
  design (auth, TLS terminated in a best-fit component or an SSH/Tailscale
  private-network path, no public exposure), IV is local-only. No cloud relay or accounts.

### Integration boundary with the Rust context drip

- `iv` (Rust, `drip/`) remains the memory service: `iv drip --source <project>` for on-demand packs,
  `iv pack --out <explicit path>` for session-start recipes, `iv serve` (MCP stdio) launched per
  session or wired in harness configs. The cockpit stores references to packs/receipts, not a
  second memory implementation.
- Do not port ingest/rank/sanitize/receipts into the daemon or UI. If a cockpit need appears,
  prefer calling the existing CLI/MCP contract.
- `.iv/index.json` ownership stays with the drip service (per-source-root cache, excluded from
  ingest). Cockpit features must never break the deterministic pack/recipe outputs.
- **Drip source:** the cockpit drips from the project, using `project.source_root` when set and
  the project's canonical checkout otherwise. The thread worktree is where the harness runs and
  where the pack is stored, but it is not the source: the project holds the canonical records,
  including uncommitted ones, and keeps a single `.iv/index.json` cache.
- **Pack storage:** each thread creation and each session run writes its own pack to
  `<worktree>/.iv/packs/<run-id>/`, ignored by git through `.iv/.gitignore`. The `context.drip`
  event stores worktree-relative paths, or `status: "failed"` with a short error. The 20 most
  recent packs per worktree are kept.

## 3. Data model sketch (proposal; SQLite + markdown)

SQLite file `$IV_HOME/cockpit.sqlite` (WAL, `0600`), schema migrations in `cockpit/migrations/`.
Markdown records remain canonical for `ledger`/`decisions`/`tasks`/`features`/`knowledge`;
SQLite stores operational state and a rebuildable projection of those records.

| Entity | Key fields |
| --- | --- |
| `project` | id, name, path (canonical checkout), repo remote, default_branch, source_root (drip `--source`), policy_profile, archived_at |
| `thread` | id, project_id, title, status (active/idle/archived), worktree_path, branch, base_ref/base_sha, permission_mode, created_at, updated_at |
| `session` | id, thread_id, adapter_id, role, external_session_ref (harness id, if any), model_label (display only), cwd, status, started_at, ended_at |
| `event` | id, thread_id, session_id, seq (monotonic per thread), ts (UTC ISO-8601), type (user_message, assistant_message, tool_call, tool_result, permission_request, policy_decision, approval, review, commit, push, pr, system), actor, payload_json (scrubbed), parent_id, receipt_refs |
| `task` | id (`T-YYYYMMDD-NNN` compatible), project_id, title, status, owner_role, risk_tier, thread_ids, brief_path (markdown), links, created_at, updated_at |
| `decision` | id, project_id, scope, text, approved_action (explicitly named), decided_by, decided_at, source_ref (`work/decisions.md:line`) |
| `approval` | id, request_event_id, project_id/thread_id, requester, action (exact named action), risk_tier, policy_rule, status (pending/approved/denied), approver (owner or delegated role), decided_at, note, bounds (thread/project/time) |
| `review` | id, thread_id, pr_ref/branch, head_sha, reviewer_role, adapter/model, verdict (approve/approve_with_notes/fail), findings, independent_of_author, created_at |
| `receipt` | id, kind (file, ledger, decision, commit, pack, pr, approval, review, check), reference, path/line range or sha, created_at (same receipt shape as `iv::model::Receipt` where applicable) |
| `adapter` | id (opencode/claude-code/codex), transport (cli/stdio-jsonrpc/sdk), command, detected_version, capabilities_json, default_permission_map, enabled |
| `worktree` / `pull_request` | thread_id, worktree_path, branch, base_sha, head_sha, diff_stat; pr_number, pr_url, pr_state, checks_status (or PR fields on thread + separate PR table) |

On-disk layout (proposal):

```
$IV_HOME/ (default ~/.iv; 0700)
  config.toml                 # projects, adapter paths, UI prefs; no secrets
  cockpit.sqlite              # operational DB (WAL, 0600)
  cockpit.sock                # daemon UDS (0600) in S1
  worktrees/<project>/<thread>/
    .iv/packs/<run-id>/       # per-run context packs (self-ignored by .iv/.gitignore)
  events/                     # optional JSONL replay export
project checkout/
  work/{ledger.md,decisions.md,tasks/,features/,knowledge/}   # existing-compatible records
  .iv/index.json              # drip-owned incremental cache (self-ignored by .iv/.gitignore)
```

`events` is append-only. Clients never write SQLite directly; daemon mutations are transactional
and append an event. Export/import must be deterministic enough for replay and tests.

## 4. Security & trust boundaries

- **Local-only default:** no outbound connections from IV itself; daemon IPC over `0600` Unix
  socket; loopback UI only after explicit owner approval (S2); no telemetry, accounts, CDN assets,
  auto-update or cloud sync.
- **Harness auth:** bring-your-own keys/subscriptions stay in the harness's own config/keychain.
  IV never prompts for model API keys, stores them, or proxies model traffic. For GitHub, shell
  out to the user's existing `gh` auth rather than copying tokens. Any future IV token storage
  uses the OS keychain — amber decision; identity vault remains a separate IV family idea.
- **Logging/redaction:** scrubbing follows `docs/FORMAT.md` redaction rules (home paths in
  displayed/exported output, credential prefixes, key/value assignments, private-key blocks) as a
  pre-persistence gate; never persist env dumps, auth headers, raw tool output containing secrets.
  A pack/snapshot carries the same privacy boundary as today.
- **Permission enforcement:** worktree boundary + adapter permission mapping + daemon policy engine
  with recorded decisions. Supervised is default; Full access is explicit, visible and
  per-thread; hard red rules (default-branch commits, force-push, secret exposure, auto-merge) are
  enforced in the daemon, not only in the UI. OS sandboxing is a later amber slice; until then
  document that the worktree is not a kernel sandbox.
- **Amber/red summary:** loopback HTTP serving (amber), remote access/pairing (amber, public red),
  TLS/network listeners (amber), secrets/keychain (amber to integrate, red to expose/change),
  auto-merge and check/review bypass (red), destructive worktree/branch deletes (confirmation,
  red if unmerged work), public release/publishing/money (owner-required).

## 5. Phased slice plan

Each slice: one worktree, one PR, independent review, separately owner-gated. Run existing IV
checks (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` in `drip/`)
in every slice that touches the repo, even when only adding cockpit/web files. No slice rewrites
`drip/` ranking behavior.

### P3-S1 (recommended first) — Headless shell: threads + worktree + one adapter + event log

- **Goal:** prove the vertical shell end to end without any network listener.
- **Scope:** new Rust workspace `cockpit/`; SQLite schema/migrations; project registration;
  thread list/create/archive; git worktree create/remove; OpenCode adapter (subprocess,
  normalized events, permission hook stub); append-only event log; CLI commands
  (`project add/list`, `thread list/new/run/events`, `session stop`); UDS daemon/CLI control.
  Context-drip invocation calls the existing `iv drip` CLI via subprocess (no
  reimplementation).
- **Language:** Rust (daemon + CLI); tests in Rust.
- **Risk tier:** green (local CLI/subprocess/worktree; no listener, no network, no secrets).
- **Acceptance checks:** `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test` covering
  temp-git-repo worktree creation, event sequencing, fake adapter fixture, and policy deny path;
  manual smoke: register a project, create a thread, launch one real OpenCode run, see ordered
  events and existing pack bytes unchanged; no listening TCP socket; existing drip
  checks green; docs updated in `cockpit/README.md`.
- **Dependencies:** owner picks first harness (recommend OpenCode); Rust/git toolchain; owner go
  for P3-S1.
- **Suggested layout:**
  `cockpit/{Cargo.toml, migrations/, crates/iv-cockpit-core/, crates/iv-cockpitd/,
  crates/iv-cockpit-cli/, crates/iv-adapter/ (contract), crates/iv-adapter-opencode/,
  tests/fixtures/}` — keep `drip/` and `io-lens/` independent.

### P3-S2 — Local cockpit UI (loopback-only)

- **Goal:** usable local cockpit: thread list/create, live transcript/events, stop/interrupt.
- **Scope:** daemon local API + static TypeScript/React/Vite UI bundle served on `127.0.0.1`
  (per-launch token, origin check, no external assets); The Drip shell layout (roster cells
  placeholder, bag/thread rail) with real data only; Unix-socket/local-only fallback where
  possible.
- **Language:** Rust API + TypeScript/React UI.
- **Risk tier:** amber — introduces local HTTP listener; requires explicit owner approval given
  current "HTTP serving not authorized" rule. Loopback only, no remote bind, no TLS.
- **Acceptance checks:** UI typecheck/build/tests; API tests reject missing token and non-loopback
  bind; verify with `ss -ltnp` only `127.0.0.1`; manual smoke of thread create + streaming events;
  no network calls/assets in built bundle; drip checks green.
- **Dependencies:** P3-S1; owner approval of loopback listener.

### P3-S3 — Harness breadth (Claude Code, Codex)

- **Goal:** multi-harness control plane with the same normalized contract.
- **Scope:** adapters for Claude Code and Codex per tested CLI/JSON-RPC versions; capability matrix
  (streaming, permission prompts, interrupt, resume); adapter version detection and clear
  unsupported-mode errors; fixtures for each; harness-specific recipes/MCP wiring reuse.
- **Language:** Rust adapters.
- **Risk tier:** green (subprocess/local only, bring-your-own auth untouched).
- **Acceptance checks:** contract tests against fixture streams; real manual run per harness;
  no credential/env capture in events; deterministic event normalization tests; drip checks
  green.
- **Dependencies:** P3-S1; can proceed in parallel with S2.

### P3-S4 — Diff review, git actions, permission modes and policy engine

- **Goal:** review a thread's worktree changes, one-click commit/push/PR, and enforce the four
  permission modes with green/amber/red policy decisions.
- **Scope:** diff/status view (staged/unstaged/untracked), commit/push/PR buttons with explicit
  confirmation, `gh` preflight, guards against default-branch/force-push; policy engine + approval
  records + audit events; mode selector per thread; Full-access warning and hard-block rules.
- **Language:** Rust core/API + TypeScript UI.
- **Risk tier:** amber (permission model, security/access control, pushes/PR creation).
- **Acceptance checks:** integration tests with temp git repo/remote for worktree diff, commit,
  push guard refusal, PR-preflight failure; policy unit tests for every mode/tier; UI tests for
  confirmation and Full-access warning; no auto-merge path exists; drip checks green.
- **Dependencies:** P3-S1, P3-S2 (UI), P3-S3 optional.

### P3-S5 — Institution layer: roles, records, review gate, receipts/replay, live view

- **Goal:** the institution around the cockpit: roles, markdown-compatible ledger/decisions/tasks,
  approvals, independent review session, receipts/replay, live "IV / The Drip" visualization.
- **Scope:** roster/role definitions; Studio-compatible markdown writers + SQLite projection;
  task/decision/approval flows; reviewer role in isolated/read-only checkout with verdict tied to
  head SHA; receipt links throughout; replay timeline; live bloodstream view from real events.
- **Language:** Rust + TypeScript/React.
- **Risk tier:** amber (data formats/authority, approval/security semantics, new governance flow).
- **Acceptance checks:** round-trip tests: cockpit-written ledger/decisions/tasks parse with
  `iv drip` (pack candidates include them, deterministic pack unchanged when read-only); reviewer
  cannot edit; merge action blocked until review approve + checks green; replay renders a recorded
  session from events; no fake data in live view; drip checks green and existing pack bytes
  unchanged.
- **Dependencies:** P3-S1..S4.

### P3-S6 — Desktop client + remote-access proposal (gated)

- **Goal:** polished desktop app (Tauri 2) over the same daemon/UI, and a written remote-access
  design for owner decision — not an implementation.
- **Scope:** Tauri wrapper, local packaging/signing prep, auto-start of daemon, updater deferred;
  remote/phone design doc (auth, TLS termination outside the drip, private-network option, threat
  model) left as a proposal only.
- **Language:** Rust (Tauri host) + TypeScript UI; docs.
- **Risk tier:** amber (packaging/signing); remote access itself remains separately owner-gated
  (amber; public exposure red) and is not built in this slice. Secrets/keychain work, if any, is
  separately gated.
- **Acceptance checks:** desktop build/local smoke on chosen platform; no remote listener;
  signing/release steps documented but not published; security review of proposed remote design;
  drip checks green.
- **Dependencies:** P3-S2, P3-S4/S5; explicit owner decisions on packaging platform and remote
  access.

**Recommended first slice:** P3-S1 — the smallest useful vertical slice that proves the shell
(thread list + create thread in a git worktree + launch one harness adapter + event log, headless,
no listener). It validates the riskiest unknowns (adapter contract, worktree lifecycle, event
model, policy hook) before committing to UI or institution layers.

## 6. Open questions for the owner

1. **Client order:** local web UI first then Tauri desktop (recommended), or desktop-first?
2. **First harness and order:** OpenCode first (recommended, recipes already exist), then Claude
   Code / Codex — confirm order/preferences.
3. **Loopback listener:** may S2 run a loopback-only local HTTP API/UI (current IV rule says HTTP
   serving is not authorized)? If not, should S2 stay Unix-socket/CLI-only?
4. **Records authority:** keep existing markdown files canonical for ledger/decisions/tasks with
   SQLite as projection (recommended), or move authority into SQLite and export markdown?
5. **Role roster and merge authority:** which roles/models form the default roster, and does merge
   stay owner/master-only (recommended) or is a delegated in-app approver allowed later?
6. **Remote access gate:** confirm IV stays local-only through S5; if/when remote is wanted, is a
   private-network path (SSH/Tailscale) acceptable or must IV ship its own auth+TLS?
7. **Desktop packaging platform order** (macOS/Linux/Windows) when S6 is reached.
