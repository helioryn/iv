# IV context pack — format & policy (slice 1 + S2-Q question mode + S2-E explain + S2-S snapshot + S3 recipes + S4 MCP serving)

`iv drip --task <T-id> --budget <tokens> [--out DIR] [--source DIR] [--explain] [--snapshot]`
`iv drip --question <text> --budget <tokens> [--out DIR] [--source DIR] [--explain] [--snapshot]`
`iv pack (--task <T-id> | --question <text>) --budget <tokens> --out FILE [--source DIR] [--force]`
`iv serve [--source DIR]`

The context drip is the Rust crate `iv` in `drip/` (Rust 1.85 or newer). Pack JSON records
`"toolchain": "rust 1.85+ (edition 2021)"`.

Reads a project's real trail **read-only**, indexes receipt-backed facts, ranks them for one task,
and emits `context-pack.md` (the budgeted, human/agent-readable pack) plus `context-pack.json`
(the full machine-readable record) under `--out` (default `context-pack`).

## CLI and exit codes

| Flag | Default | Meaning |
| --- | --- | --- |
| `--task ID` | — | Task id to drip, e.g. `T-20261224-177` (task mode; exactly one of `--task` / `--question` is required) |
| `--question TEXT` | — | Question to drip an answer pack for (question mode; exactly one of `--task` / `--question` is required) |
| `--budget N` | required | Non-negative token budget for `context-pack.md` (at most 15 digits) |
| `--out DIR` | `context-pack` | Output directory for the two pack files |
| `--source DIR` | `$HOME/Projects/studio` | Source root (read-only, `~/` expanded) |
| `--explain` | off | Opt-in (S2-E): add the `## explain` section to the markdown and the `explain` object to the JSON (see "Explain mode (S2-E)") |
| `--snapshot` | off | Opt-in (S2-S): also write `snapshot.json`, the frozen source evidence the pack was built from (see "Snapshot (S2-S)") |

Exit codes are deterministic: **0** = pack written (including empty packs for an unknown task, a
question with no matching facts, an unavailable source or a budget too small); **1** = runtime/write
failure; **2** = CLI usage error (missing/invalid `--budget`, or not exactly one of `--task` /
`--question`). A concise summary is printed to stdout: the files written, the task or question id,
the fact counts, the budget usage, the source status counts, the snapshot line when one was
written, and a note when the budget was too small.

`iv pack` takes the same selectors and writes one recipe file (see "Recipes (S3)"):

| Flag | Default | Meaning |
| --- | --- | --- |
| `--task ID` / `--question TEXT` | — | Exactly one, as for `iv drip` |
| `--budget N` | required | Non-negative token budget for the pack markdown |
| `--out FILE` | required | The single recipe file to write (e.g. `AGENTS.md`, `CLAUDE.md`); there is no default target |
| `--source DIR` | `$HOME/Projects/studio` | Source root (read-only, `~/` expanded) |
| `--force` | off | Overwrite the target if it already exists (without it, an existing target is refused) |

For `iv pack`, exit **1** also covers a safety-gate refusal and an existing target without
`--force` (nothing is written in either case), and exit **2** also covers a missing `--out`.

## Question mode (S2-Q)

`iv drip --question "..."` emits the same pack pair as task mode, ranked against the question
instead of a task file:

- **Pack identity:** the JSON `task` field carries a stable synthetic id, `Q-` + 16 lowercase hex
  digits of the FNV-1a 64-bit digest (`iv::textutil::fnv1a64` — a plain non-crypto checksum) of the normalized
  question. Normalization is: scrub (the redaction rules below), collapse whitespace, trim,
  ASCII-lowercase. The same question text (modulo case/whitespace and scrubbing) always yields
  the same id. `task_title` holds the sanitized question text (excerpted to 200 bytes) and
  `task_found` is `false` — no task file is targeted.
- **Sanitization:** the question is user text and passes through the same scrubber and
  `output_is_safe` write gate as fact text before it is stored or rendered; a question containing
  a credential-like string or a home path is stored/rendered only in its redacted form.
- **Ranking differences:** keywords are extracted from the question with the same extractor used
  for task titles/headings (stopwords dropped, ≤ 4 matched keywords at +10 each). The task-file
  signals do not apply: no +80 target-file bonus, no task-id mention bonuses, no cross-references.
  Commit recency (+8/+4/+1) applies only to commits that already matched a keyword, so recency
  alone never includes a fact. Tiebreak order, duplicate marking and zero-score exclusion
  (`excluded_unnecessary`) are unchanged; `unknown_task` never occurs in question mode.
- **Empty packs:** a question matching no facts yields a pack with zero included facts and the
  note `no facts matched the question` (exit 0). When nothing was ingested at all, the note is
  `source root unavailable; no facts ingested` or `no facts ingested`, as in task mode. Every question pack carries the note
  `question mode: facts ranked by keyword overlap with the question; no task file targeted`.
- **Markdown header:** `# IV context pack — Q-…` followed by a `Question: <sanitized question>`
  line instead of the `Task:` line (the same 200-byte excerpt as `task_title`); the rest of the layout (budget line, sources line, grouped
  facts, omitted summary) is identical.

## Explain mode (S2-E)

`--explain` is opt-in and works in both task and question mode. Without it, both pack files
are byte-identical to the pre-S2-E format (schema 1, no `explain` key). With it:

- **Markdown:** a `## explain` section is emitted after the grouped facts and before
  `## omitted`. It states the deterministic selection rule for the mode (`Logic:` — a fixed
  template mirroring the ranking signals above, never generated from fact content), the
  included count, and up to **8** omitted candidates with id, kind, score, omitted reason,
  the fact's ranking reason (truncated to 70 chars) and receipt reference. Shown candidates
  are chosen with priority to `budget` / `lower_score` / `unknown_task` omissions in ranked
  order, then the remaining omitted candidates in ranked order. The section is emitted
  markdown, so it **counts against the same token budget** and selection accounts for its
  size (fewer facts fit). The minimal budget-too-small marker carries no sections; the JSON
  `explain` object is still emitted for marker packs.
- **JSON:** one additive top-level `explain` object is appended after the pack's own fields:
  `{ "logic": "…", "omitted_cap": 8, "omitted_total": N, "omitted_shown": [ { "id", "kind",
  "score", "omitted_reason", "reason", "reference" } ] }`. The schema stays **1** and the
  field is absent (not null) when `--explain` is not passed; schema-1 readers tolerate the
  extra key. `omitted_total` always equals `stats.omitted`, and every shown entry mirrors
  the matching `facts[]` / `omitted[]` entry.
- **Privacy:** explain content derives only from already-scrubbed fact fields, and the write
  gate checks the explain payload (logic, entry fields, references) with the same
  `is_safe_output` / `is_safe_reference` rules as every other field before writing.

Note: the pack's recorded `toolchain` field is emitted by `pack_toolchain` in `drip/src/model.rs`
and records `"rust 1.85+ (edition 2021)"`. It is derived from the crate's declared `rust-version`,
so pack bytes do not depend on which compiler built `iv`.

## Snapshot (S2-S)

`--snapshot` is opt-in and works in both task and question mode. Without it, no snapshot is
built, no `snapshot.json` is written, and both pack files are byte-identical to the
pre-S2-S format. With it, a third file, `snapshot.json`, is written next to the pack pair:
the frozen **source evidence** the pack was built from, so a pack stays verifiable and
replayable after the source moves on. The snapshot is built and gated **before** anything
is written — if it fails its safety gate, `iv` refuses the whole drip (exit 1, no files),
exactly like a pack gate failure.

- **Budget:** the snapshot is a side artifact — it is not dripped into an agent's context,
  so it is **not** counted against the token budget (the same treatment the JSON pack
  record gets; the budget governs `context-pack.md` only). Its size is bounded by the
  evidence caps below, and the run summary reports how many facts and source files it froze.
- **Format:** `snapshot.json` is its own artifact with its own `schema` (currently **1**),
  independent of the pack schema (which stays 1; `pack_schema` records it). Fields:
  `schema`, `generator`, `toolchain` (mirroring the pack), `pack_schema`, `mode`
  (`"task"` / `"question"`), `task` (the pack id — the task id, or the `Q-…` id in
  question mode), `task_title` (the pack's title; the sanitized question in question mode),
  `budget`, `source` and `stats` (mirroring the pack), then `files`, `commits` and `facts`.
  There are deliberately **no timestamps**: like the pack, the snapshot is deterministic —
  two runs on the same inputs produce byte-identical files.
- **`facts[]`:** one entry per pack candidate, in the pack's order, mirroring the pack
  fact's `id`, `kind`, `receipt`, `score`, `reason`, `excerpt` (the fact text), `included`
  and `omitted_reason` — plus the frozen evidence: for file/ledger/decision receipts, the
  cited source lines as they existed at snapshot time, each line scrubbed, trimmed and
  capped at **240 chars**, at most **8 lines** per fact; `evidence_note` is `""` when the
  full cited range was captured, `"truncated to 8 of N cited lines"` when the cap cut it,
  or `"source lines unavailable at snapshot time"` when the file could not be read
  (missing, over the 1 MiB read cap, invalid UTF-8, a symlink or other non-regular file, or a
  path that leaves the source root) — never a silent gap. For commit
  receipts the evidence is the `commits[]` entry (`evidence_note` says so).
- **`commits[]`:** one entry per distinct commit SHA cited by any candidate, in
  first-citation order: `sha`, `subject` (from the commit fact's text) and `included`
  (whether the first fact citing it was included).
- **`files[]`:** one entry per distinct cited source file, in first-citation order:
  `path` (source-relative, as in the receipt), `available` (whether the content was
  actually read), `bytes` (the file's size on disk when it could be stat'ed, else 0),
  `lines` (line count of the content as read, 0 when unavailable) and `fnv64` (16
  lowercase hex digits of the FNV-1a 64-bit checksum of the content as read — a plain
  non-crypto checksum from `iv::textutil::fnv1a64`, the same one used for `Q-…` question ids; empty
  when unavailable). A changed source file therefore shows up as a changed `fnv64`/`bytes`
  when snapshots of two runs are compared.
- **Privacy:** snapshot content inherits the pack's redaction boundary. Evidence lines are
  scrubbed with the same scrubber as fact text before capture, after multiline PEM bodies and
  YAML block-scalar values are masked across the whole file; the whole snapshot (the
  serialized JSON stream and every content field, with receipts and cited paths validated
  structurally) must pass `iv::snapshot::snapshot_is_safe` before writing. Snapshots copy
  source content — treat a snapshot directory with the same care as a pack, and never
  publish one.

## Recipes (S3)

`iv pack` turns a drip into a **session-start recipe**: a single file that a coding-agent
harness reads when a session starts, carrying the pack with it. It runs the same collect,
ranking and pack build as `iv drip` (task or question mode; `--explain` and `--snapshot`
do not apply) and writes the resulting pack markdown to the one file `--out` names:

- **Content:** exactly the `context-pack.md` the same task/question, budget and source
  would drip — byte-identical, no framing added or removed. A recipe is the pack, placed
  where a harness reads it; the pack schema and both pack file formats are unchanged, and
  no `context-pack.*` or `snapshot.json` is written by `iv pack`.
- **Targets are explicit:** `--out` is required and is the only file written (missing
  parent directories are created). IV never looks up harness config locations, global
  settings or home-directory files itself — the session-start file is written only
  because the invocation named that exact path. Per-harness recipes (which file each
  harness reads, with worked examples) live in `docs/recipes/`:
  OpenCode → `AGENTS.md` (`docs/recipes/opencode.md`), Claude Code → `CLAUDE.md`
  (`docs/recipes/claude-code.md`), Codex → `AGENTS.md` (`docs/recipes/codex.md`).
  Worked examples generated from the fixture records are under `examples/recipes/`. They are
  regenerated from a copy of `fixtures/studio` placed outside any git repository, so the enclosing
  repository's history is not ingested and the fixture tree gets no cache file.
- **Overwrite policy:** if the target already exists, `iv pack` refuses (exit 1, nothing
  written) unless `--force` is passed. Regenerating a harness's session-start file is
  therefore always an explicit act, never a side effect. The target must be a file path;
  pointing `--out` at an existing directory fails as a write error (exit 1).
- **Safety:** the recipe passes the same write gate as a pack (`iv::pack::output_is_safe`
  over both serialized streams, every content field and every receipt) before anything
  is written; a refusal writes nothing. Recipes carry scrubbed pack content — treat a
  recipe file with the same care as a pack, and review it before committing it to a repo.
- **Ingest note:** a recipe file written inside the source tree is a project doc like any
  other, so a later run ingests the previous recipe's chunks as `doc` facts. That is the
  ordinary ingest rule (it applies to any markdown in the tree, including a drip's own
  output directory); to regenerate a recipe in place without the old one in the mix,
  delete the old file first instead of relying on `--force`.
- **Determinism:** no timestamps or host paths; the same inputs produce a byte-identical
  recipe file on every run.

## MCP serving (S4)

`iv serve [--source DIR]` runs IV as a **Model Context Protocol server on stdio**, so a
coding-agent harness that launches IV as a subprocess can call the drip/pack pipeline live
in its own session. This is a local subprocess speaking over its own stdin/stdout pipes —
there is no listener, no network, no HTTP. The crate depends only on `clap`, `serde` and
`serde_json`.

- **Transport:** JSON-RPC 2.0, one JSON object per line (newline-delimited) on stdin/stdout.
  **Stdout carries only protocol messages** — one response per line, with no literal
  newlines inside a message; all diagnostics (including the startup line naming the source
  and protocol version) go to stderr. A message split across reads is buffered until its
  newline arrives, and a response is written as soon as its line is complete — a client
  never has to close stdin to get an answer. A trailing partial line at EOF is handled as
  one final message; EOF then ends the server with exit **0**. A usage error (no `--source`
  and no `HOME` to default from) exits **2**, mirroring the other subcommands.
- **Protocol version:** the server targets MCP **2025-03-26**. `initialize` echoes the
  client's requested version when it is `2025-03-26` or `2024-11-05` and answers
  `2025-03-26` otherwise. The result carries `capabilities: {"tools": {}}` (tools only — no
  resources, prompts or logging are offered) and `serverInfo: {"name": "iv", "version":
  "0.1.0"}`.
- **Methods:** `initialize`, `ping` (empty-object result), `tools/list`, `tools/call`.
  Notifications (any message without an `id`, including `notifications/initialized`) never
  receive a response. Request ids are echoed back: string ids exactly; numeric ids as the
  same numeric value (the JSON encoder may normalize an exponent form such as `1e3` to
  `1000.0`).
- **Errors:** malformed JSON or invalid UTF-8 earns `-32700` (parse error, `id: null`) and the server keeps
  serving — a bad line never stops the loop; a non-object payload, a missing/non-string
  `method`, or a `jsonrpc` string other than `"2.0"` earns `-32600` (a missing `jsonrpc`
  field is accepted, and a non-string `jsonrpc` value is not rejected — dispatch keys on
  `method` and `params`); an unknown method earns
  `-32601` (`Method not found: <method>`); a `tools/call` with a missing/unknown tool name, a missing `arguments` object,
  or a non-object `arguments` earns `-32602`. Failures *inside* a tool (argument validation,
  gate refusals, write refusals) are tool results with `isError: true`, per MCP convention —
  never JSON-RPC errors.
- **Tool `iv_drip`:** arguments mirror `iv drip` — exactly one of `task` / `question`
  (validated, trimmed and worded exactly like the CLI), a required `budget` that must be a
  non-negative integer JSON number of at most 15 digits (a string, fraction, negative or longer
  number is a validation error),
  optional `explain` and `snapshot` booleans, and an optional per-call `source` overriding
  the launch `--source`. On success the result's `content` holds the pack markdown as its
  first text item — byte-identical to the `context-pack.md` the same inputs would drip —
  and `structuredContent` holds the pack JSON object (the same data as `context-pack.json`,
  serialized compactly, with the `explain` object included when `explain` was requested).
  Non-string `task`, `question` or `source` values are validation errors. `iv_drip` writes no
  pack files (the ingest cache described below is still maintained).
- **Snapshot over MCP is returned, never written.** When `snapshot: true`, the snapshot
  JSON (the same artifact `--snapshot` would write as `snapshot.json`, behind the same
  snapshot gate) is returned as an **additional text content item** after the pack markdown.
  Serve has no `--out`, and IV writes files only to targets the caller explicitly named —
  so serve never writes a snapshot file. This is the stated contract, not an accident of
  the transport.
- **Tool `iv_pack`:** arguments mirror `iv pack` — exactly one of `task` / `question`, a
  required `budget`, a required `out` naming the one recipe file to write, an optional
  `force` boolean and an optional per-call `source`. It runs the same gated writer as
  `iv pack`: an existing target is refused unless `force` is set, and the result on success
  is a confirmation text with the pack stats (the same summary lines the CLI prints) —
  **not** the pack content. Apart from the ingest cache, `out` is the only file serve ever
  writes, and only because the call named it exactly.
- **Safety and atomicity:** both tools build through the same pipeline as the CLI and pass
  the same all-or-nothing gate (`iv::pack::output_is_safe`, plus the snapshot gate when a
  snapshot is requested) **before** anything is returned or written. A gate refusal is a
  tool error (`isError: true`, a generic message) carrying **no pack content at all** — a
  caller never receives a partial pack, exactly as a refused CLI run writes no files.
- **Determinism:** responses contain no timestamps or randomness; the same request line in
  the same session state yields the same response line, apart from the echoed request id.

Per-harness wiring (launch command and config snippets for Claude Code, OpenCode and
Codex): [`docs/recipes/mcp.md`](recipes/mcp.md).

## Ingest (read-only, bounded)

Studio records (when `work/` exists):

- `work/ledger.md` — rows in `Active`, `Waiting on owner`, `Blocked`, `Recently completed` and
  `Parked` tables (kind `ledger`, receipt kind `ledger`).
- `work/decisions.md` — dated `##` sections, split at bullet boundaries so each chunk covers only
  the lines it cites. Every split chunk restarts with the section heading text and is cited from
  the heading line to the last bullet line in that chunk (kind `decision`, receipt kind
  `decision`).
- `work/tasks/*.md` — title, `- **Key:** value` fields and `##` sections. Full facts are emitted for
  the target task file, task files mentioning the target id, and task files cross-referenced by
  the target task; every other task file contributes only its title fact (kind `task`).
- `work/features/*.md` — table rows (feature-map / pillar rows) plus non-table prose chunks (kind
  `feature`).
- `work/knowledge/*.md` — markdown chunks (kind `knowledge`), capped at 10 chunks per file.

Notes and docs:

- Other `work/**/*.md` outside `tasks/`, `features/`, `knowledge/` (and excluding `ledger.md`,
  `decisions.md`, `ledger-archive.md`) — markdown chunks (kind `note`), capped at 80 files / 240
  chunks / 8 chunks per file. `work/design-council` is read at its top level only (round folders
  are generated dumps).
- Markdown outside `work/` (`docs/`, `policy/`, `.opencode/`, root notes, …) — markdown chunks
  (kind `doc`), capped at 80 files / 120 chunks / 6 chunks per file.

Repo files and git:

- Eligible text files outside `work/` (source/scripts/config/text extensions) become one fact each:
  first three non-empty lines with their exact line range (kind `repo`), capped at 80 files.
- `git -C <source> log -n 120 --format=%H%x1f%s` becomes commit facts (kind `commit`, text
  `<short7> <subject>`, receipt `commit:<full sha>`). Note: `git -C` uses git's normal discovery, so
  if `--source` has no `.git` of its own but sits inside an enclosing repository, that enclosing
  repository's history is what gets read; point `--source` at a repo root for repo-local history.
  The probe is killed after 15 seconds (`git log timed out`); failure text keeps the first stderr
  line, excerpted to 120 bytes. Lines without the `\x1f` separator are ignored.

Excluded from every walk: `.git`, `.iv`, `node_modules`, `target`, `build`, `dist`, `out`, `.next`,
`.venv`, `venv`, `vendor`, `.cache`, `coverage`, `.tmp`,
`logs`, `approvals`, `tools`; at the root also `work`, `examples`, `fixtures`. Files are skipped if
named like secrets/transcripts (`.env*`, `*secret*`, `*credential*`, `*transcript*`, `*.bak`) or
carrying an excluded/binary extension (`.key`, `.pem`, `.log`, `.db`, `.sqlite*`, `.jsonl`,
images, archives, binaries, `.map`, `.lock`, …). The 128 KiB size cap (`SMALL_FILE_CAP` in
`drip/src/collect.rs`) applies to notes, docs and repo files; the structured records (`ledger.md`,
`decisions.md`, `tasks/*.md`, `features/*.md`, `knowledge/*.md`) are not size-capped. Ingest reads
only regular files and does not follow symlinks below the source root. Receipts never contain absolute paths.

Missing/unreadable inputs are recorded as `SourceStatus` entries with state `ok`, `empty`,
`partial` or `unavailable`; they never produce invented facts.

## Incremental index (cache)

`iv::collect::collect_local` keeps a per-file cache in `.iv/index.json` under the source root
(`drip/src/index.rs`): for each ingested file other than task files it stores the relative path,
mtime (from `lstat`), size, drop counters, reader metadata, chunk limit and the parsed facts. On a run, a file whose mtime and size match its cache entry reuses the cached
facts instead of being re-read/re-parsed; changed files are re-parsed and the cache is
updated; entries for deleted files are dropped. A missing or corrupt cache triggers a
full rebuild with no error. A cached entry is reused only if its reader could have produced it:
matching path and kind, valid receipts for that file, bounded counters, and fact text that is
already scrubbed. Otherwise the file is re-parsed. The cache is written atomically through a
sibling temporary file and is never written through a symlink. If the source root is not
writable, the drip runs without a cache. The cache file is excluded from ingest, and so is any
legacy `.iv-index.json` left by earlier versions; that file is neither read nor deleted. Two runs on
unchanged inputs produce byte-identical output. A reader candidate that cannot be
kept (invalid receipt or empty excerpt) is **never dropped silently**: drops are counted per
source, reported in the source status detail as `, N dropped (invalid receipt | empty excerpt)`
with state `partial` (and for task candidates as a pack `notes` entry). `--task` not found in the
source yields an empty pack with a note.

### Keeping IV files out of git

IV stores its own files in a `.iv/` directory and never edits a project's tracked `.gitignore` or
its git configuration. `.iv/.gitignore` contains `*`, which ignores that directory's contents
including itself.

- **`.iv/index.json`:** the drip cache. If git would still see it, the cache is not written.
  The drip creates `.iv/` when it is missing and reuses an existing one only if it holds that
  `.gitignore` and nothing besides IV's own `index.json` and `packs/`. Any other `.iv/`, and the
  cockpit home (`~/.iv` or `IV_HOME`), is left untouched and the drip runs without a cache.
- **`.iv/packs/<run-id>/`:** the cockpit stores each thread run's context pack here in the thread
  worktree. If git would still see the packs, the cockpit refuses to store them. Only the 20 most
  recent packs per worktree are kept; older ones are deleted after a new pack is written, so an
  older `context.drip` event may point to a pack that no longer exists.

## Receipts

Every fact owns a receipt (`iv::model::Receipt`, validated structurally by `Receipt::is_valid`:
source-relative path, no home paths/session ids/emails/control chars/credential prefixes,
well-formed line range, exact `path:line` or `path:start-end` reference, or `commit:<40-hex>`;
the sensitive-key assignment heuristic is deliberately NOT run on receipt references, so paths such
as `work/notes/token-budget.md`, `authorization.md` or `password-policy.md` remain valid receipts):

```json
{
  "kind": "file",                 // "file" | "ledger" | "decision" | "commit"
  "reference": "work/tasks/T-20261224-177.md:1",   // "path:line" or "path:start-end", or "commit:<sha>"
  "path": "work/tasks/T-20261224-177.md",          // source-relative; "" for commits
  "line_start": 1,                // 1-based; 0 for commits
  "line_end": 1,                  // 0 for commits
  "sha": ""                       // full 40-hex SHA for commits; "" otherwise
}
```

File receipts must be source-relative (no leading `/`, `~`, `..`, backslash, scheme, or
drive letter) with `line_start >= 1` and `line_end >= line_start`; commit receipts require a full
lowercase 40-hex SHA. Fact text is always an excerpt/derived summary of the cited lines or SHA.

## Fact kinds, ids and ranking

Kinds: `task`, `ledger`, `decision`, `feature`, `knowledge`, `note`, `doc`, `repo`, `commit`.
Fact ids are `F` + 4-digit index (`F0001`, …) in final ranked order.

Signals (deterministic integers, summed; reasons joined with `"; "`):

- target task file facts: **+80** (`target task file`);
- task-id mention (word-boundary, case-insensitive): **+40** (`mentions <id>`), plus kind bonuses
  ledger **+20**, decision **+20**, feature **+15**, commit **+25**, non-target task **+10**;
- keyword overlap with the task title and `##` headings (≤ 4 keywords, stopwords/digits excluded):
  **+10** each (`keywords: …`);
- cross-reference to another task id mentioned in the target task file: **+30** (`cross-ref <id>`);
- commit recency (git-log order): newest 10 **+8**, next 40 **+4**, older **+1**.

Tiebreak order: score desc, source path asc (`git` for commits), line asc, text asc, kind asc,
receipt reference asc. Duplicates (same lowercased whitespace-collapsed text as an earlier
candidate) are marked `duplicate`; zero-score candidates are marked `excluded_unnecessary`.
Omitted facts always carry a reason from: `budget`, `lower_score`, `duplicate`,
`excluded_unnecessary`, `unknown_task` (when the task file is not found).

## Token budget

The budget governs **`context-pack.md`**, the pack dripped into an agent's context, and counts
**all emitted markdown bytes** (headers, notes, grouped facts, receipts, omitted summary):

```
estimated_tokens = ceil(markdown_bytes / 4)
```

The JSON file is the complete machine-readable record (all candidates, scores, receipts and
omission reasons) and is not counted against the markdown budget. The `Used:` number in the
markdown header is iterated to a fixed point so it matches `estimated_tokens`.

Selection is strict rank order: candidates are included as long as the rendered markdown stays
within budget. The first fact that does not fit is omitted as `budget`; every later positive-score
fact is omitted as `lower_score`. If no fact fits but the header does, the pack carries
`budget_too_small: true`, a `Note: budget too small: no fact fits…` line and zero included facts.
If even the header cannot fit, the minimal deterministic marker
`# IV context pack — <task>` / `budget too small: <N> tokens cannot fit the pack header` is emitted
with `budget_too_small: true` and all eligible facts omitted as `budget`. The property tests assert
`estimated_tokens <= budget` whenever the budget is at least the minimal marker size.

## `context-pack.json`

```json
{
  "schema": 1,
  "generator": "iv 0.1.0",
  "toolchain": "rust 1.85+ (edition 2021)",
  "task": "T-20261224-177",
  "task_title": "T-20261224-177 — …",
  "task_found": true,
  "budget": 4000,
  "budget_scope": "context-pack.md",
  "estimated_tokens": 3945,
  "pack_bytes": 15777,
  "budget_too_small": false,
  "notes": [],
  "source": {
    "name": "studio",
    "display": "~/Projects/studio",
    "statuses": [{ "source": "ledger", "state": "ok", "detail": "56 ledger rows" }]
  },
  "stats": {
    "candidates": 878, "included": 36, "omitted": 842,
    "omit_budget": 1, "omit_lower_score": 230, "omit_duplicate": 22,
    "omit_excluded_unnecessary": 589, "omit_unknown_task": 0
  },
  "facts": [
    {
      "id": "F0001", "kind": "task", "text": "…",
      "receipt": { "kind": "file", "reference": "work/tasks/T-20261224-177.md:1", "path": "work/tasks/T-20261224-177.md", "line_start": 1, "line_end": 1, "sha": "" },
      "score": 160, "reason": "target task file; mentions T-20261224-177; keywords: iv, context, drip, onboarding",
      "tokens": 84, "included": true, "omitted_reason": ""
    }
  ],
  "omitted": [
    { "id": "F0099", "kind": "decision", "score": 10, "reference": "work/decisions.md:120-124", "reason": "keywords: …", "omitted_reason": "budget" }
  ]
}
```

`facts[]` lists every candidate in ranked order (included or not); `omitted[]` repeats the omitted
ones compactly. `stats.omitted` equals the sum of all `omit_*` counters and
`stats.included + stats.omitted == stats.candidates == facts.length`. In question mode the same
schema is emitted with `task` set to the `Q-…` id, `task_title` set to the sanitized question and
`task_found: false` (see "Question mode (S2-Q)" above).

## `context-pack.md`

```
# IV context pack — <task>
Task: <title or "(task file not found)">
Budget: <N> tokens · Used: <U> tokens (estimated ceil(bytes/4))
Sources: <ok> ok, <empty> empty, <partial> partial, <unavailable> unavailable
[Note: …]

## <kind>            (only kinds with included facts, fixed order)

### <id> · <kind> · score <score> · <reason>
<excerpt>
receipt: <reference>

## omitted

Omitted: <N> (budget <a>, lower_score <b>, duplicate <c>, excluded_unnecessary <d>, unknown_task <e>)
```

## Redaction & privacy

All emitted text (fact excerpts, reasons, notes, status details, JSON) is scrubbed:

- `/home/<user>/…` and `/Users/<user>/…` become `~/…` (a directly following `home/<x>/` or
  `Users/<x>/` component is dropped too); Windows home paths
  (`<drive>:\Users\<user>\…` — either separator style, any drive letter, `Users` in any case,
  including the JSON-escaped doubled-backslash form) become `~/…` the same way; UNC home
  paths (`\\<server>\Users\<user>\…` or the `//<server>/Users/<user>/…` form, either
  separator style after the prefix, `Users` in any case, including the JSON-escaped
  doubled-backslash form) become `~/…` too — the server component is dropped together with
  the user name. UNC shares without a `Users\<user>` component (e.g.
  `\\<server>\public\docs`) carry no personal component and are preserved, as are URLs;
- C0 control bytes other than tab/newline/carriage return (and DEL) are stripped, so terminal
  escape sequences and other invisible payloads never reach emitted markdown or JSON;
  printable and non-ASCII bytes are preserved;
- session ids (`ses_` on a word boundary with an id-like `[A-Za-z0-9_]` tail of at least 6 chars,
  e.g. `ses_d5adb6ccbffdMTYlPA8YiTmTH1`) become `[redacted-session]`; benign names such as
  `responses_notes.md` are preserved;
- bare JWTs (three base64url segments joined by `.`, the first starting with `eyJ`, each
  segment at least 4 chars) become `[redacted]`; ordinary dotted strings (versions, file
  names, a lone header segment) are preserved;
- email addresses (`local@domain.tld`, letter-only TLD) become `[redacted-email]`;
- phone-like numbers (`+<10-15 digits>` with optional separators, `(ddd) ddd-dddd`,
  `ddd-ddd-dddd`) become `[redacted-phone]` (dates, task ids and versions are preserved);
- credential-like token prefixes, matched case-insensitively on a word boundary, become
  `[redacted]`: `ghp_`, `gho_`, `ghs_`, `ghu_`, `ghr_`, `github_pat_`, `xoxb-`, `AKIA`,
  `sk-`, `re_`, `Bearer …`; `re_` requires a token-like tail (≥16 chars, or ≥8 chars including a
  digit) so identifiers like `re_export` are preserved;
- PEM private-key blocks (`BEGIN [RSA|EC|OPENSSH|ENCRYPTED] PRIVATE KEY`) are redacted through the
  matching `END ... PRIVATE KEY` line (header + base64 body), not just the header; without an end
  marker the redaction covers the header line and the key material that follows it;
- sensitive key/value assignments, matched case-insensitively on the key (`=` or `:` forms, quoted
  or unquoted keys): `password`/`passwd`, `*token*` (excluding plural/counter keys such as
  `tokens`, `estimated_tokens`, `token_count`, `*_budget`, `*_limit`, `*_usage`), `*secret*`,
  `api_key`/`apikey`, `access_key`, `private_key`, `authorization`, `auth`, `cookie`/`set-cookie`,
  `www-authenticate`, `credential`. Quoted values are redacted through their closing quote.
  Header-like keys (`authorization`, `proxy-authorization`, `cookie`, `set-cookie`, `x-api-key`,
  `www-authenticate`, `x-auth-token`) redact their unquoted value **to end of line** (so
  `Authorization: Basic …`, `Digest …` and `Cookie: a=…; b=…` are fully covered). Other unquoted
  values stop at whitespace/comma/semicolon/quote/`}`/`)`; short benign values (`ok`, `none`,
  `true`, `false`, `null`, `yes`, `no`, `pending`, `not`, `really`, `unknown`, `unset`, `empty`,
  `maybe`, `on`, `off`, `auto`, `default`, `enabled`, `disabled`, `required`, `optional`, `na`,
  `n/a`) are not treated as credentials (so `secret: not really?` and `auth: ok` stay intact).
  YAML block scalars (`|` / `>`) and indented key continuations redact the following more-indented
  lines until dedent (so `PASSWORD: |` bodies are covered). Every reader strips control bytes and
  masks PEM bodies and these multiline values line by line before splitting the file, so a blank
  line inside them cannot expose their contents and receipt line numbers stay the same. Markdown
  chunks join lines with spaces before scrubbing, so a header-key match can extend to the end of
  that joined chunk (secrets are still removed, and extra prose in the same chunk may be redacted
  with them). Keys that are actual file references
  (containing `/` or `\`, or ending in a known source extension after the last dot: `.md`,
  `.json`, `.jsonc`, `.txt`, `.yml`, `.yaml`, `.toml`, `.js`, `.ts`, `.mjs`, `.cjs`, `.jsx`,
  `.tsx`, `.py`, `.sh`, `.conf`, `.ini`, `.xml`, `.sql`, `.html`, `.css`, `.blood`, `.plist`,
  `.swift`, `.kt`, `.java`, `.c`, `.h`, `.cc`, `.rs`, `.go`, `.rb`, `.m`), keys with a
  plural/counter suffix, and JSON-escaped quoted keys (e.g. `\"token_count\": 7` in the serialized
  pack) are not treated as credential assignments, so receipt references such as
  `token-budget.md:1-3`, `config/token.json`, `docs/guide.md` and counter objects stay intact.
  Ordinary dotted credential keys — `db.password`, `app.secret`, `jwt.token`, `x.password`,
  `aws.secret.access_key`, `spring.datasource.password`, `foo.bar.api_key`, `{"db.password": …}` —
  are still redacted and rejected by the gate. Examples:
  `PASSWORD=hunter2`, `TOKEN=uppertok`, `AWS_SECRET_ACCESS_KEY=awsval`, `"api_key": "…"`.

`is_safe_output` rejects output containing any of these forms (absolute home paths — POSIX
or Windows, drive-letter or UNC, including the JSON-escaped doubled-backslash form —
session-id shapes, JWT
shapes, email addresses, phone-like numbers, token prefixes or sensitive assignments). The write
gate (`iv::pack::output_is_safe`, used by `iv` before writing) checks both serialized streams
(`context-pack.md` and the JSON text) **and** every content field individually (generator,
toolchain, task, task title, budget scope, source name and display, each status field, notes, each
fact's id/kind/text/reason/omitted reason, each omitted entry and the explain payload) with
`is_safe_output`, while every receipt is validated structurally with
`is_safe_reference` + `Receipt::is_valid` (receipt `path:line` references are never passed through
the assignment heuristic). A pack that fails the gate is not written and `iv` exits 1. Tests cover
both the positive paths (token-named receipt files, JSON-escaped counter keys) and a negative
leaked-secret case, end to end. Receipts are source-relative. No network, TLS or crypto code exists
in IV.

## Determinism

No timestamps, randomness, locale/host absolute paths or unordered iteration: directories are
sorted, candidates are sorted by the explicit tiebreak above, all caps are fixed, and two runs on
the same inputs produce byte-identical `context-pack.md` and `context-pack.json`. The same holds
for `snapshot.json` when `--snapshot` is passed (its file manifest and evidence are derived only
from the source content and the pack), and for an `iv pack` recipe file, which is byte-identical
to the `context-pack.md` of the same run.
