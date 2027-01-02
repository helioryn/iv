# IV → Blood port status

Branch `port/blood`. Owner instruction 2027-01-01 ("port it all to blood")
supersedes the 2026-12-28 "no Blood; change IV to Rust" instruction for this
branch. Rust originals stay intact; the Blood tree lives in `blood/`
(package `iv`, Blood 0.0.30, `.blood` sources, `blood check|test|build|run`).

Blood findings (verified 2027-01-01): anomalyco/blood, early pre-alpha, no
back-compat before 1.0, ownership checker has known gaps, crypto/TLS unaudited
in pure-Blood backend. Toolchain installs via blood-lang.org/install.sh to
`~/.blood`, needs Clang 16+. Std has Fs/Process/Env/Stdio/JSON; packages exist
for SQLite (`sql.sqlite`/`bsqlite`), MCP (`mcp.stdio`), HTTP, UI/TUI. That
covers drip fully; cockpit daemon/desktop are the hard slices (below).

## Status by module

| Rust | Blood | Status |
|---|---|---|
| drip/textutil, model, sanitize | textutil/model/sanitize.blood | ported, tests pass |
| drip/fsutil, index, collect | fsutil/index/collect.blood | ported, tests + git-fixture smoke pass |
| drip/rank, pack, output, snapshot | rank/pack/output/snapshot.blood | ported, harness tests pass, JSON byte-shape verified |
| drip/serve (MCP stdio), main (CLI) | serve/main.blood | ported, check/test/build pass; CLI+MCP smoke verified |
| io-lens/tokens | iolens.blood | ported, check/test/build pass; CLI+MCP smoke verified |
| io-lens/net, proc_io, watcher main | — | not yet; `/proc` parse is easy, watcher needs Fs-watch check |
| cockpit adapter contract + normalizers | adapter/harness.blood | ported, 14 tests pass |
| cockpit core project/thread/events/roles/policy | cockpit.blood | ported (pure logic; persistence injected), 8 tests pass |
| cockpit core db (rusqlite) | — | feasible via `sql.sqlite` pkg; not yet |
| cockpit core records/institution/worktree/drip/session | — | not yet; worktree = git/gh spawns, session needs concurrency model check |
| cockpit adapter process supervision | — | hardest: process groups, signals, killpg, watchdog; Blood Process capability check needed |
| cockpitd (axum, 31 routes, SSE) | — | feasible via `http` pkg if SSE/static/middleware hold; acceptance = unmodified TS UI works |
| cockpit-desktop (Tauri) | keep Rust shell | blocked by design; shell spawns daemon binary, Blood daemon drops in |
| cockpit UI (React/TS) | keep as-is | freeze API/SSE/JSON contract |

## Known deviations

- Pack `toolchain` string kept as `rust 1.85+ (edition 2021)` for byte parity;
  change deliberately when Blood becomes the shipped binary.
- `mtime_ns` u128 → u64; io error messages lose `(os error N)` suffix.
- CLI help text approximates clap 4; all `iv:` diagnostics exact.
- Non-UTF8 filenames skipped in walks (Rust walked lossily).

## Remaining work estimate

Drip+io-lens tokens+cockpit pure core: done, 50 Blood tests pass, binary builds (911K), drip+MCP smoke verified on fixtures/studio. Then db/records/institution/worktree (~3.5k Rust lines, medium),
process supervision+session (~0.7k, hard), daemon (~2.1k, medium-hard),
io-lens net/proc/watch (~0.9k, easy-medium). Desktop/UI: keep.
