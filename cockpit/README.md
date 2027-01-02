# IV cockpit (Phase 3 slices 1–6)

Local-first Rust workspace: daemon (`iv-cockpitd`), CLI (`iv-cockpit`), core, adapter contract and harness adapters, plus a loopback-only web UI.

P3-S5 adds the institution layer: roster roles, markdown-canonical `work/` records with a SQLite projection, task/decision/approval flows, independent review gate, receipts/replay, and the live **IV / The Drip** bloodstream view driven by real daemon events.

## Crates

- `iv-adapter` — adapter contract + normalized events + permission hook
- `iv-adapter-opencode` — OpenCode subprocess adapter
- `iv-cockpit-core` — SQLite schema/migrations, projects, threads, event log, policy, worktree manager, roster roles, markdown records, review gate, receipts/replay
- `iv-cockpitd` — daemon (Unix socket + loopback HTTP API/UI)
- `iv-cockpit-cli` — `iv-cockpit` CLI
- `iv-cockpit-desktop` — Tauri 2 desktop host; auto-starts the loopback daemon and stops it on exit

## Build the context drip first

The cockpit runs the `iv` binary from `drip/`. Build it before using the cockpit:

```sh
cargo build --release --manifest-path drip/Cargo.toml
```

The cockpit looks for `iv` in this order: `IV_BIN` (an error if it is set but not executable), the
newest `drip/target/{release,debug}/iv` of the IV checkout the cockpit runs from, an `iv` beside
the cockpit executable, then absolute `PATH` entries. Each drip call times out after 60 seconds.

Creating a thread (`iv-cockpit thread new` or the daemon API) and running one
(`iv-cockpit thread run`) each write a pack to `<worktree>/.iv/packs/<run-id>/` and record a
`context.drip` event. The drip source is the project's `--source-root` when given to
`iv-cockpit project add`, otherwise the project path. `.iv/` is kept out of git by its own
`.gitignore`, and only the 20 most recent packs per worktree are kept.

## P3-S2 loopback UI

Build the UI bundle:

```sh
cd cockpit/ui
npm install
npm run build
```

Run the daemon (binds 127.0.0.1 only):

```sh
cd cockpit
cargo run -p iv-cockpitd -- --port 8787
# prints: iv-cockpitd token: <token>
#         iv-cockpitd listening on http://127.0.0.1:8787
#         iv-cockpitd launch: http://127.0.0.1:8787/#launch=<code>
```

Open the printed launch URL in a browser. The URL carries a one-time code that expires after two
minutes. The UI removes it from the address bar and exchanges it for the per-launch token through
`POST /api/launch`, then keeps the token for that tab. A `window.__IV_TOKEN__` set by a host is
still used.

To get a new launch link, send `SIGUSR1` to the daemon, for example `kill -USR1 <pid>`. The daemon
prints a fresh link and invalidates any unused one. Pasting the new link into an already-open tab
also works.

Select a thread and use **Run** to start a session through `POST /api/threads/{id}/sessions`, which
shares the `iv-cockpit thread run` path. `GET` on the same route returns the running session, so
**Stop** works after a reload. `POST /api/sessions/{id}/stop` returns 404 for an unknown session and
409 for one that already ended.

Sessions:

- One session runs per thread at a time, across the daemon and the CLI.
- Prompts are limited to 32 KiB.
- A nonzero harness exit is recorded as `failed` with a redacted tail of its stderr, and
  `iv-cockpit thread run` exits nonzero.
- The harness runs in its own process group. `SIGINT` and `SIGTERM` are forwarded to it, and the
  group ends when the harness or its parent exits. On startup the daemon marks sessions left
  running by a dead process as `interrupted`.

The daemon accepts only its own origin (`http://127.0.0.1:<port>` or `http://localhost:<port>`),
sends CSP and frame-protection headers, and takes the token only from request headers. Only
`127.0.0.1` binds (verified via `ss -ltnp`).

## Checks

```sh
cd cockpit
cargo fmt --check
cargo clippy -- -D warnings
cargo test

cd ui
npm run typecheck
npm run build
npm run test
```

No TCP listener beyond loopback; no external assets/CDN in the UI bundle.


## P3-S5 institution layer

- Roles: `master`, `chief`, `engineer`, `reviewer`, `webmaster`, `uiux`, `radar`. Reviewer and radar are read-only.
- Canonical records stay in `work/{ledger.md,decisions.md,tasks/,features/,knowledge/}`. SQLite stores operational state and a rebuildable projection.
- Merge stays an explicit confirmed action. The daemon blocks merge until an independent `approve` or `approve_with_notes` exists for the current `head_sha` and checks are green. There is no auto-merge path.
- Live view reads `/api/live` and SSE `/api/live/events`; empty state is shown when no events exist.

## P3-S6 desktop client

The Tauri 2 host wraps the same loopback daemon and UI bundle. It never binds a
non-loopback interface. It finds the `iv` drip binary for the daemon, and closing
the app runs the daemon's graceful shutdown. Auto-updater is deferred (off). Packaging/signing prep
and the remote-access **proposal** live in `cockpit/docs/`.

```sh
cargo build --manifest-path drip/Cargo.toml --locked
cd cockpit/ui && npm run build
cd ..
cargo build -p iv-cockpitd --locked
cargo run -p iv-cockpit-desktop --locked
```

See `docs/DESKTOP_PACKAGING.md` and `docs/REMOTE_ACCESS_PROPOSAL.md`. IV stays
local-only until the owner approves a remote-access design.

The current cockpit UI is a functional first layout. A flashy, modern visual
redesign is recorded for a later slice and stays out of P3-S6.

## Permission modes and adapters

The cockpit policy engine always applies. Harness CLIs get extra flags only when they
expose a stable equivalent:

- Claude Code: `--permission-mode default|acceptEdits|auto|plan|bypassPermissions`.
- Codex: `--sandbox workspace-write|read-only|danger-full-access`. Plan-only maps to
  `read-only`; Full access maps to `danger-full-access`.
- OpenCode: `opencode run` has no per-mode flag. Supervised and plan-only omit
  `--auto`, so permission prompts are rejected. Auto, auto-accept and full access
  pass `--auto`. Git actions still go through the cockpit policy engine.
