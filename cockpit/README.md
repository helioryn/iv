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
```

Open http://127.0.0.1:8787 in a browser. The UI reads the per-launch token from the `window.__IV_TOKEN__` global or the `<meta name="iv-token">` tag. Only `127.0.0.1` binds (verified via `ss -ltnp`).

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

No TCP listener beyond loopback; no external assets/CDN in the UI bundle. Context drip is invoked via existing `iv` CLI (stub), not reimplemented.

## P3-S5 institution layer

- Roles: `master`, `chief`, `engineer`, `reviewer`, `webmaster`, `uiux`, `radar`. Reviewer and radar are read-only.
- Canonical records stay in `work/{ledger.md,decisions.md,tasks/,features/,knowledge/}`. SQLite stores operational state and a rebuildable projection.
- Merge stays an explicit confirmed action. The daemon blocks merge until an independent `approve` or `approve_with_notes` exists for the current `head_sha` and checks are green. There is no auto-merge path.
- Live view reads `/api/live` and SSE `/api/live/events`; empty state is shown when no events exist.

## P3-S6 desktop client

The Tauri 2 host wraps the same loopback daemon and UI bundle. It never binds a
non-loopback interface. Auto-updater is deferred (off). Packaging/signing prep
and the remote-access **proposal** live in `cockpit/docs/`.

```sh
cd cockpit/ui && npm run build
cd ..
cargo build -p iv-cockpitd --locked
cargo run -p iv-cockpit-desktop --locked
```

See `docs/DESKTOP_PACKAGING.md` and `docs/REMOTE_ACCESS_PROPOSAL.md`. IV stays
local-only until the owner approves a remote-access design.

The current cockpit UI is a functional first layout. A flashy, modern visual
redesign is recorded for a later slice and stays out of P3-S6.
