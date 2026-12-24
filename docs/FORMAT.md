# IV context pack — format & policy (slice 2)

```sh
iv drip --task <T-id> --budget <tokens> [--out DIR] [--source DIR]
iv drip --question "<text>" --budget <tokens> [--out DIR] [--source DIR]
```

The Blood toolchain is pinned in `package.blood` (`toolchain: "0.0.21"`); IV has zero Blood package
dependencies (no `package.lock`). `pkg/git`, `pkg/walk` and `pkg/md` were evaluated for slice 2 and
skipped (see `README.md`): they add FFI/transitive grants or rendering-only APIs without improving
correctness for the read-only receipt pipeline.

Reads a project's real trail **read-only**, indexes receipt-backed facts, ranks them for one task
or one question, and emits three files under `--out` (default `context-pack`):

- `context-pack.md` — the budgeted human/agent-readable pack;
- `context-pack.json` — the full machine-readable record (every candidate + explain);
- `snapshot.json` — frozen source evidence behind every candidate at pack time.

All three files are written together or not at all (one privacy gate covers all three).

## CLI and exit codes

| Flag | Default | Meaning |
| --- | --- | --- |
| `--task ID` | — | Task id to drip, e.g. `T-20261224-177` |
| `--question TEXT` | — | Prompt/question text to drip (mutually exclusive with `--task`) |
| `--budget N` | required | Non-negative token budget for `context-pack.md` |
| `--out DIR` | `context-pack` | Output directory for the three pack files |
| `--source DIR` | `$HOME/Projects/studio` | Source root (read-only, `~/` expanded) |

Exactly one of `--task` or `--question` is required. Exit codes are deterministic:

- **0** = pack written (including empty packs for an unknown task, no-match question, unavailable
  source or a budget too small);
- **1** = runtime/write failure, or the privacy gate refused to write (nothing written);
- **2** = CLI usage error: missing budget/invalid budget, both `--task` and `--question`, neither,
  an empty/whitespace-only question, or question text with no searchable characters (no ASCII
  letter/digit/underscore).

Question text is **redacted before use**: keyword extraction and storage both see the scrubbed text
(home paths, session ids, emails, phones, credential tokens and sensitive assignments become
`[redacted…]`), so credential-like question text never becomes a keyword or reaches any output.
The stored question is whitespace-collapsed and limited to 300 characters; keyword extraction uses
the full scrubbed question (at most 12 keywords). A question consisting only of stopwords or digits
is valid input and yields a no-match empty pack with a clear note (not a usage error). A concise
summary is printed to stdout.

## Ingest (read-only, bounded)

Studio records (when `work/` exists):

- `work/ledger.md` — rows in `Active`, `Waiting on owner`, `Blocked`, `Recently completed` and
  `Parked` tables (kind `ledger`, receipt kind `ledger`).
- `work/decisions.md` — dated `##` sections, split at bullet boundaries so each chunk covers only
  the lines it cites. Every split chunk restarts with the section heading text and is cited from
  the heading line to the last bullet line in that chunk (kind `decision`, receipt kind
  `decision`).
- `work/tasks/*.md` — title, `- **Key:** value` fields and `##` sections. In task mode full facts
  are emitted for the target task file, task files mentioning the target id, and task files
  cross-referenced by the target task; every other task file contributes only its title fact
  (kind `task`). In question mode, task files whose raw text contains at least one question
  keyword contribute full facts (bounded to the first 6 matching files in sorted path order);
  the rest contribute only their title fact.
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

Excluded from every walk: `.git`, `node_modules`, `target`, `build`, `dist`, `out`, `.next`,
`.venv`, `venv`, `vendor`, `.cache`, `coverage`, `blood-build`, `.blood`, `.blood-db`, `.tmp`,
`logs`, `approvals`, `tools`; at the root also `work`, `examples`, `fixtures`. Files are skipped if
named like secrets/transcripts (`.env*`, `*secret*`, `*credential*`, `*transcript*`, `*.bak`) or
carrying an excluded/binary extension (`.key`, `.pem`, `.log`, `.db`, `.sqlite*`, `.jsonl`,
images, archives, binaries, `.map`, `.lock`, …). The 128 KiB size cap applies to the bounded
`read_small` reader used for notes, docs and repo files; the structured Studio records (`ledger.md`,
`decisions.md`, `tasks/*.md`, `features/*.md`, `knowledge/*.md`) are read with `read_text` and are
not size-capped. Receipts never contain absolute paths.

Missing/unreadable inputs are recorded as `SourceStatus` entries with state `ok`, `empty`,
`partial` or `unavailable`; they never produce invented facts. A reader candidate that cannot be
kept (invalid receipt or empty excerpt) is **never dropped silently**: drops are counted per
source, reported in the source status detail as `, N dropped (invalid receipt | empty excerpt)`
with state `partial` (and for task candidates as a pack `notes` entry). `--task` not found in the
source yields an empty pack with a note; a question with no matching fact yields an empty pack with
a no-match note.

## Receipts

Every fact owns a receipt (`iv.model.Receipt`, validated structurally by `Receipt.is_valid`:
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

Task-mode signals (deterministic integers, summed; reasons joined with `"; "`):

- target task file facts: **+80** (`target task file`);
- task-id mention (word-boundary, case-insensitive): **+40** (`mentions <id>`), plus kind bonuses
  ledger **+20**, decision **+20**, feature **+15**, commit **+25**, non-target task **+10**;
- keyword overlap with the task title and `##` headings (≤ 4 keywords, stopwords/digits excluded):
  **+10** each (`keywords: …`);
- cross-reference to another task id mentioned in the target task file: **+30** (`cross-ref <id>`);
- commit recency (git-log order): newest 10 **+8**, next 40 **+4**, older **+1**.

Question-mode signals:

- keywords come from the scrubbed question (word characters, ≥ 2 chars, no stopwords, no pure
  digits, no `redacted` markers, unique in first-seen order, ≤ 12);
- keyword overlap with the fact text, **≤ 6** matched keywords at **+10** each
  (`keywords: …`); no task-id, target-file, cross-reference, kind or commit-recency signals;
- zero matched keywords → score 0.

Tiebreak order (both modes): score desc, source path asc (`git` for commits), line asc, text asc,
kind asc, receipt reference asc. Duplicates (same lowercased whitespace-collapsed text as an
earlier candidate) are marked `duplicate`; zero-score candidates are marked
`excluded_unnecessary`. Omitted facts always carry a reason from: `budget`, `lower_score`,
`duplicate`, `excluded_unnecessary`, `unknown_task` (task mode only, when the task file is not
found).

## Token budget

The budget governs **`context-pack.md`**, the pack dripped into an agent's context, and counts
**all emitted markdown bytes** (headers, notes, grouped facts, receipts, the compact explain
section and omitted summary):

```
estimated_tokens = ceil(markdown_bytes / 4)
```

The JSON pack and `snapshot.json` are complete machine-readable records and are not counted against
the markdown budget. The `Used:` number in the markdown header is iterated to a fixed point so it
matches `estimated_tokens`.

Selection is strict rank order: candidates are included as long as the rendered markdown stays
within budget. The first fact that does not fit is omitted as `budget`; every later positive-score
fact is omitted as `lower_score`. If no fact fits but the header fits, the pack carries
`budget_too_small: true`, a `Note: budget too small: no fact fits…` line and zero included facts.
If even the header cannot fit, the minimal deterministic marker

```
# IV context pack — <task id | question>
budget too small: <N> tokens cannot fit the pack header
```

is emitted with `budget_too_small: true` and all eligible facts omitted as `budget`. The minimal
marker does not carry the explain section; every non-minimal pack does. The property tests assert
`estimated_tokens <= budget` whenever the budget is at least the minimal marker size.

**Explain effect on the budget:** the `## explain` section is always present in non-minimal packs
and counts against the markdown budget like any other byte. It lists at most `explain_cap = 8`
omitted candidates (each with id, kind, score, omission reason, truncated reason ≤ 70 chars and
receipt reference) plus one fixed logic line and one count line, so it costs roughly 60–90 tokens
in the typical pack; included facts are reduced accordingly. The full omitted list (all candidates)
remains in `context-pack.json` and `snapshot.json` is unaffected by markdown budget pressure.

## Explain / why output

The explanation appears in both formats:

- **Markdown** — fact blocks show `### <id> · <kind> · score <score> · <reason>`; the
  `## explain` section states the selection logic, the included count, and the capped list of
  omitted candidates; `## omitted` carries the full reason counts.
- **JSON** — every fact in `facts[]` carries `score`, `reason`, `included`, `omitted_reason`;
  `omitted[]` repeats omitted facts compactly; `explain` carries the selection logic and exactly
  the omitted candidates rendered in Markdown.

Deterministic selection of the shown omitted candidates (cap 8): first omitted candidates with a
budget/score reason (`budget`, `lower_score`, `unknown_task`) in ranked order, then the remaining
omitted candidates (`duplicate`, `excluded_unnecessary`) in ranked order. Each entry's `reason` is
limited to 70 characters (the full reason stays in `facts[]` / `omitted[]`). Markdown prints
`(no signal)` when the reason is empty. Markdown and JSON always agree on included ids/scores,
shown omitted ids/scores/omission reasons/references, and `omitted_total`.

```markdown
## explain

Included: 34 (each fact block above carries id, kind, score and reason)
Logic: ranked by task signals (…); included in strict rank order while the rendered markdown stays within budget; the first fact that does not fit is omitted as budget, later positive-score facts as lower_score; zero-score facts are excluded_unnecessary; repeated text is duplicate
Omitted candidates shown: 8 of 890 (cap 8; full candidate list with scores and reasons in context-pack.json)
- F0035 · doc · score 20 · budget · keywords: real, first · .opencode/agents/viz.md:1-75
- F0036 · doc · score 20 · lower_score · keywords: real, build · .opencode/agents/viz.md:98-107
…

## omitted

Omitted: 890 (budget 1, lower_score 267, duplicate 22, excluded_unnecessary 600, unknown_task 0)
```

## `context-pack.json`

Schema 2 adds `mode`, `question`, `question_found` and `explain`. In task mode `mode` is `"task"`,
`task`/`task_title`/`task_found` describe the task and `question` is `""`, `question_found` is
`false`. In question mode `mode` is `"question"`, `question` is the redacted question text,
`question_found` is true when at least one candidate scored > 0, and `task`/`task_title` are `""`
with `task_found: false`.

```json
{
  "schema": 2,
  "generator": "iv 0.2.0",
  "toolchain": "blood 0.0.21",
  "mode": "task",                 // "task" | "question"
  "task": "T-20261224-177",       // "" in question mode
  "task_title": "T-20261224-177 — …",  // "" in question mode
  "task_found": true,             // false in question mode
  "question": "",                 // redacted question in question mode
  "question_found": false,        // true when a question matched ≥ 1 fact
  "budget": 4000,
  "budget_scope": "context-pack.md",
  "estimated_tokens": 3967,
  "pack_bytes": 15865,
  "budget_too_small": false,
  "notes": [],
  "source": {
    "name": "studio",
    "display": "~/Projects/studio",
    "statuses": [{ "source": "ledger", "state": "ok", "detail": "59 ledger rows" }]
  },
  "stats": {
    "candidates": 924, "included": 34, "omitted": 890,
    "omit_budget": 1, "omit_lower_score": 267, "omit_duplicate": 22,
    "omit_excluded_unnecessary": 600, "omit_unknown_task": 0
  },
  "explain": {
    "logic": "ranked by task signals (…); included in strict rank order …",
    "omitted_cap": 8,
    "omitted_total": 890,
    "omitted_shown": [
      { "id": "F0035", "kind": "doc", "score": 20, "omitted_reason": "budget",
        "reason": "keywords: real, first", "reference": ".opencode/agents/viz.md:1-75" }
    ]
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
    { "id": "F0035", "kind": "doc", "score": 20, "reference": ".opencode/agents/viz.md:1-75", "reason": "keywords: real, first", "omitted_reason": "budget" }
  ]
}
```

`facts[]` lists every candidate in ranked order (included or not); `omitted[]` repeats the omitted
ones compactly. `stats.omitted` equals the sum of all `omit_*` counters and
`stats.included + stats.omitted == stats.candidates == facts.length`.

## `context-pack.md`

Task mode:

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

## explain
… (see above)

## omitted

Omitted: <N> (budget <a>, lower_score <b>, duplicate <c>, excluded_unnecessary <d>, unknown_task <e>)
```

Question mode replaces the title/task lines with:

```
# IV context pack — question
Question: <redacted question>
```

and otherwise uses the same body (fact kinds, explain, omitted). The selection logic line inside
`explain` names the mode's ranking signals.

## `snapshot.json` — frozen source evidence

One snapshot is written per pack next to `context-pack.json`. Relationship:

- `context-pack.json` records the **pack decision**: every candidate's id, kind, scrubbed excerpt
  (`text`), receipt, score, reason, token count, `included`/`omitted_reason`, stats, explain and
  the source statuses.
- `snapshot.json` records the **frozen source evidence** behind those same candidates as they
  existed when the pack was built, so a fact can later be audited/reproduced even if the source
  changes. Its `facts[]` has the same order, ids, receipts, scores, reasons, included flags and
  excerpts as `context-pack.json`'s `facts[]`, plus `evidence[]` and `evidence_note`; it also
  records the commit SHA/subject table. It is not budgeted and does not repeat pack stats beyond
  the copied `stats`/`budget` fields.

```json
{
  "schema": 1,
  "generator": "iv 0.2.0",
  "toolchain": "blood 0.0.21",
  "pack_schema": 2,
  "mode": "task",                   // or "question"
  "task": "T-20261224-177",         // "" in question mode
  "question": "",                   // redacted question in question mode
  "budget": 4000,
  "source": { "name": "studio", "display": "~/Projects/studio", "statuses": [ … ] },
  "stats": { "candidates": 924, "included": 34, "omitted": 890, "omit_budget": 1, "omit_lower_score": 267, "omit_duplicate": 22, "omit_excluded_unnecessary": 600, "omit_unknown_task": 0 },
  "commits": [
    { "sha": "ace1ced9a0ac54d2aa70138b74678e0af4a47046", "subject": "IV onboarding + vision (…)", "included": true }
  ],
  "facts": [
    {
      "id": "F0006", "kind": "task",
      "receipt": { "kind": "file", "reference": "work/tasks/T-20261224-177.md:15-32", "path": "work/tasks/T-20261224-177.md", "line_start": 15, "line_end": 32, "sha": "" },
      "score": 120, "reason": "target task file; keywords: iv, slice, blood, real",
      "excerpt": "Slice 1 (first build) — …",
      "included": true, "omitted_reason": "",
      "evidence": ["## Slice 1 (first build)", "", "- Blood scaffold in `~/Projects/IV` …"],
      "evidence_note": "truncated to 8 of 18 cited lines"
    }
  ]
}
```

Evidence rules (deterministic, read-only, no crypto/hash libraries, no timestamps):

- File/ledger/decision receipts: the source file is read (regular file, ≤ 1 MiB, cached once per
  path), lines `line_start..line_end` are captured, each line is passed through the same
  `iv.sanitize.scrub` redaction, trimmed, and limited to 240 characters; at most 8 lines are kept
  per candidate. `evidence_note` is `"truncated to 8 of N cited lines"` when more lines were cited,
  or `"source lines unavailable at snapshot time"` when the file cannot be read or the range is
  out of bounds (evidence is then `[]`).
- Commit receipts: `evidence` is `[]` and `evidence_note` is `"commit receipt (see commits)"`;
  `commits[]` lists each commit candidate once (ranked order) with full SHA, scrubbed subject and
  `included`.
- Snapshot text, evidence and every content field pass the same privacy gate as the pack
  (`iv.snapshot.snapshot_is_safe`: `is_safe_output` over the serialized JSON and every field,
  `Receipt.is_valid` + `is_safe_reference` for receipts). A pack/snapshot that fails is not written
  and `iv` exits 1.

## Redaction & privacy

All emitted text in all three files (fact excerpts, reasons, notes, status details, question,
evidence lines, commit subjects, explain entries, JSON) is scrubbed:

- `/home/<user>/…` and `/Users/<user>/…` become `~/…`;
- session ids (`ses_` on a word boundary with an id-like `[A-Za-z0-9_]` tail of at least 6 chars,
  e.g. `ses_d5adb6ccbffdMTYlPA8YiTmTH1`) become `[redacted-session]`; benign names such as
  `responses_notes.md` are preserved;
- email addresses (`local@domain.tld`, letter-only TLD) become `[redacted-email]`;
- phone-like numbers (`+<10-15 digits>` with optional separators, `(ddd) ddd-dddd`,
  `ddd-ddd-dddd`) become `[redacted-phone]` (dates, task ids and versions are preserved);
- credential-like token prefixes, matched case-insensitively on a word boundary, become
  `[redacted]`: `ghp_`, `gho_`, `ghs_`, `ghu_`, `ghr_`, `github_pat_`, `xoxb-`, `AKIA`,
  `sk-`, `re_`, `Bearer …`; `re_` requires a token-like tail (≥16 chars, or ≥8 chars including a
  digit) so identifiers like `re_export` are preserved;
- PEM private-key blocks (`BEGIN [RSA|EC|OPENSSH|ENCRYPTED] PRIVATE KEY`) are redacted through the
  matching `END ... PRIVATE KEY` line (header + base64 body), not just the header;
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
  lines until dedent (so `PASSWORD: |` bodies are covered) when the scrubber sees real newlines;
  note that markdown chunks join lines with spaces before scrubbing, so in a drip pack a header-key
  or block-scalar match can extend to the end of that joined chunk (secrets are still removed, and
  extra prose in the same chunk may be redacted with them). Keys that are actual file references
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

The question is scrubbed before keyword extraction and storage; `redacted` is in the keyword
stopword list so `[redacted]` markers never become search keywords. `is_safe_output` rejects output
containing any of these forms (absolute home paths, session-id shapes, email addresses, phone-like
numbers, token prefixes or sensitive assignments). The write gate
(`iv.pack.output_is_safe` + `iv.snapshot.snapshot_is_safe`, used by `iv` before writing) checks
both serialized streams (`context-pack.md`, `context-pack.json`, `snapshot.json`) **and** every
content field (fact text/reason/kind/id, notes, statuses, task title, question, explain entries,
commit subjects, evidence lines) with `is_safe_output`, while every receipt is validated
structurally with `is_safe_reference` + `Receipt.is_valid` (receipt `path:line` references are never
passed through the assignment heuristic). A pack that fails the gate is not written and `iv` exits
1. Tests cover both the positive paths (token-named receipt files, JSON-escaped counter keys,
credential-like question text) and negative leaked-secret cases for pack and snapshot, end to end.
Receipts are source-relative. No network, TLS or crypto code exists in IV.

## Determinism

No timestamps, randomness, locale/host absolute paths, crypto hashes or unordered iteration:
directories are sorted, candidates are sorted by the explicit tiebreak above, all caps are fixed
(explain 8 entries, snapshot 8 lines per candidate, 240 chars per line), and two runs on the same
inputs produce byte-identical `context-pack.md`, `context-pack.json` and `snapshot.json`.
