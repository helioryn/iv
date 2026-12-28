# IV cockpit (Phase 3 slice 1 — headless shell)

Local-first Rust workspace: daemon (`iv-cockpitd`), CLI (`iv-cockpit`), core, adapter contract and OpenCode adapter.

## Crates

- `iv-adapter` — adapter contract + normalized events + permission hook
- `iv-adapter-opencode` — OpenCode subprocess adapter
- `iv-cockpit-core` — SQLite schema/migrations, projects, threads, event log, policy, worktree manager
- `iv-cockpitd` — daemon over Unix domain socket (`$IV_HOME/cockpit.sock`, 0600)
- `iv-cockpit-cli` — `iv-cockpit` CLI

## Checks

```sh
cd cockpit
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```

No TCP listener; IPC is Unix socket only. Context drip is invoked via existing `iv` CLI (stub), not reimplemented.
