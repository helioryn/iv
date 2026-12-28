# IV cockpit (Phase 3 slices 1–2)

Local-first Rust workspace: daemon (`iv-cockpitd`), CLI (`iv-cockpit`), core, adapter contract and OpenCode adapter, plus a loopback-only web UI.

## Crates

- `iv-adapter` — adapter contract + normalized events + permission hook
- `iv-adapter-opencode` — OpenCode subprocess adapter
- `iv-cockpit-core` — SQLite schema/migrations, projects, threads, event log, policy, worktree manager
- `iv-cockpitd` — daemon (Unix socket + loopback HTTP API/UI)
- `iv-cockpit-cli` — `iv-cockpit` CLI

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

No TCP listener beyond loopback; no external assets/CDN in the UI bundle. Context drip is invoked via the Rust `iv` CLI (`drip/`), discovered through `IV_BIN`, `PATH`, or `drip/target/{debug,release}/iv`.