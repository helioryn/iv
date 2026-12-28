# IV cockpit (Phase 3 slices 1–2)

Local-first Rust workspace: daemon (`iv-cockpitd`), CLI (`iv-cockpit`), core, adapter contract and OpenCode adapter, plus a loopback-only web UI.

## Crates

- `iv-adapter` — adapter contract + normalized events + permission hook
- `iv-adapter-opencode` — OpenCode subprocess adapter
- `iv-cockpit-core` — SQLite schema/migrations, projects, threads, event log, policy, worktree manager
- `iv-cockpitd` — daemon (Unix socket + loopback HTTP API/UI)
- `iv-cockpit-cli` — `iv-cockpit` CLI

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
#         iv-cockpitd launch: http://127.0.0.1:8787/#token=<token>
```

Open the printed launch URL in a browser. The UI reads the per-launch token from the URL fragment,
removes it from the address bar and keeps it for that tab. A `window.__IV_TOKEN__` set by a host
takes precedence. Select a thread and use **Run** to start a session through
`POST /api/threads/{id}/sessions`, which shares the `iv-cockpit thread run` path. Only `127.0.0.1` binds (verified via `ss -ltnp`).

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