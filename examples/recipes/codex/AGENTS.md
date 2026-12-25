# IV context pack — T-20260115-001
Task: T-20260115-001 — Fixture context drip: build the receipt-backed context pack
Budget: 4000 tokens · Used: 2313 tokens (estimated ceil(bytes/4))
Sources: 8 ok, 0 empty, 0 partial, 1 unavailable

## task

### F0001 · task · score 160 · target task file; mentions T-20260115-001; keywords: fixture, context, drip, build
T-20260115-001 — Fixture context drip: build the receipt-backed context pack
receipt: work/tasks/T-20260115-001.md:1

### F0002 · task · score 160 · target task file; mentions T-20260115-001; keywords: drip, receipt, pack, acceptance
Acceptance — - `iv drip --task T-20260115-001 --budget 1200` emits Markdown and JSON deterministically. - Every included fact has a valid receipt and the pack stays within budget.
receipt: work/tasks/T-20260115-001.md:19-22

### F0003 · task · score 140 · target task file; keywords: context, drip, scope; cross-ref T-20260115-002
Scope — - Context drip CLI with a token budget and deterministic ranking. - Receipts for every fact; related task T-20260115-002 is a follow-up only. - Out of scope: prompt mode, network serving.
receipt: work/tasks/T-20260115-001.md:13-17

### F0004 · task · score 120 · target task file; keywords: fixture, context, drip, build
Request — Build the fixture context drip: ingest real records, index facts with receipts, rank fastest.
receipt: work/tasks/T-20260115-001.md:9-11

### F0005 · task · score 120 · mentions T-20260115-001; task file mentions task; keywords: fixture, context, receipt, pac...
Request — Follow up after T-20260115-001: add fixture receipt examples for the context pack.
receipt: work/tasks/T-20260115-002.md:9-11

### F0011 · task · score 90 · target task file; keywords: fixture
Status: in progress — fixture slice
receipt: work/tasks/T-20260115-001.md:7

### F0013 · task · score 80 · target task file
Project(s): alpha (`~/Projects/alpha`, `helioryn/alpha`)
receipt: work/tasks/T-20260115-001.md:3

### F0014 · task · score 80 · target task file
Risk tier: green (local-only CLI)
receipt: work/tasks/T-20260115-001.md:4

### F0015 · task · score 80 · target task file
Owner (agent): engineer → reviewer → master
receipt: work/tasks/T-20260115-001.md:5

### F0016 · task · score 80 · target task file
Created: 2026-01-15
receipt: work/tasks/T-20260115-001.md:6

### F0017 · task · score 50 · keywords: fixture, receipt; cross-ref T-20260115-002
T-20260115-002 — Related fixture task beta: receipt follow-up
receipt: work/tasks/T-20260115-002.md:1

### F0018 · task · score 50 · keywords: fixture, acceptance; cross-ref T-20260115-002
Acceptance — - Fixture examples cite work/tasks/T-20260115-002.md lines cleanly.
receipt: work/tasks/T-20260115-002.md:13-15

### F0026 · task · score 30 · cross-ref T-20260115-002
Project(s): alpha (`~/Projects/alpha`)
receipt: work/tasks/T-20260115-002.md:3

### F0027 · task · score 30 · cross-ref T-20260115-002
Risk tier: green
receipt: work/tasks/T-20260115-002.md:4

### F0028 · task · score 30 · cross-ref T-20260115-002
Owner (agent): engineer
receipt: work/tasks/T-20260115-002.md:5

### F0030 · task · score 30 · cross-ref T-20260115-002
Status: review-ready
receipt: work/tasks/T-20260115-002.md:7

### F0042 · task · score 10 · keywords: fixture
T-20260114-099 — Older fixture task: unrelated widget cleanup
receipt: work/tasks/T-20260114-099.md:1

## ledger

### F0008 · ledger · score 100 · mentions T-20260115-001; ledger row for task; keywords: fixture, context, drip, pack
T-20260115-001 | Fixture context drip task | alpha | engineer | in progress — implementing | Ship the context pack; [task](tasks/T-20260115-001.md)
receipt: work/ledger.md:11

### F0009 · ledger · score 100 · mentions T-20260115-001; ledger row for task; keywords: fixture; cross-ref T-20260115-002
T-20260115-002 | Related fixture task beta | alpha | engineer | review-ready — PR [#7](https://example.invalid/alpha/pull/7) | Follow-up on T-20260115-001. [task](tasks/T-20260115-002.md)
receipt: work/ledger.md:12

### F0035 · ledger · score 10 · keywords: fixture
T-20260114-099 | Older fixture task | beta | studio | in progress | Not part of 2026-01-15. [task](tasks/T-20260114-099.md)
receipt: work/ledger.md:13

### F0036 · ledger · score 10 · keywords: fixture
— | Should the fixture wait for an owner decision? | alpha | amber | 2026-01-15 09:00Z | Wait for owner.
receipt: work/ledger.md:19

### F0037 · ledger · score 10 · keywords: fixture
— | Older fixture waiting question | alpha | green | 2026-01-10 09:00Z | Older question.
receipt: work/ledger.md:20

### F0038 · ledger · score 10 · keywords: fixture
T-20260115-003 | Fixture docs tune-up | alpha | Merged in fixture (#8) | 2026-01-15
receipt: work/ledger.md:32

### F0039 · ledger · score 10 · keywords: fixture
T-20260114-098 | Older completed fixture | beta | Done earlier | 2026-01-14
receipt: work/ledger.md:33

### F0040 · ledger · score 10 · keywords: fixture
T-20260115-004 | Fixture parked idea | alpha | not this sprint
receipt: work/ledger.md:39

## decision

### F0006 · decision · score 100 · mentions T-20260115-001; decision mentions task; keywords: fixture, context, drip, pack
2026-01-15 — Fixture decision alpha: context drip approved — Owner approved the fixture context drip task T-20260115-001 under the name IV. The first slice is a local context pack within a token budget, receipts for every fact. Session notes live under ~/Projects/studio/work/tasks/T-20260115-001.md.
receipt: work/decisions.md:5-9

### F0007 · decision · score 100 · mentions T-20260115-001; decision mentions task; keywords: fixture; cross-ref T-20260115-0...
2026-01-15 — Fixture decision beta: cross references — Notes that T-20260115-001 depends on the fixture beta task T-20260115-002.
receipt: work/decisions.md:16-18

### F0031 · decision · score 10 · keywords: fixture
2026-01-14 — Older fixture decision — Older fixture decision that predates the task; unrelated to the current sprint. Mentions T-20260114-099 only.
receipt: work/decisions.md:11-14

## feature

### F0010 · feature · score 95 · mentions T-20260115-001; feature map mentions task; keywords: fixture, context, drip, pack
AL-001 | **Fixture context drip**: ingest notes and emit a context pack | 2026-01-15 | owner chat | A | **Now — approved** — T-20260115-001
receipt: work/features/alpha.md:16

### F0020 · feature · score 40 · keywords: context, drip, receipt, backed
A | **Context drip** (core) | Receipt-backed project memory within a token budget | v1 S1
receipt: work/features/alpha.md:9

### F0032 · feature · score 10 · keywords: fixture
Alpha — features (fixture) Synthetic fixture for IV tests. Not real Studio data.
receipt: work/features/alpha.md:1-3

### F0033 · feature · score 10 · keywords: fixture
AL-002 | **Fixture vault**: unrelated idea held for later | 2026-01-15 | owner chat | C | Inbox
receipt: work/features/alpha.md:17

## knowledge

### F0012 · knowledge · score 80 · mentions T-20260115-001; keywords: fixture, context, drip, receipt
Context drip The context drip reads the fixture trail, ranks receipt-backed facts and emits a pack within the token budget. T-20260115-001 is the first slice.
receipt: work/knowledge/alpha-notes.md:5-8

### F0022 · knowledge · score 30 · keywords: fixture, context, drip
Releases Fixture release notes are prepared separately from the context drip work.
receipt: work/knowledge/alpha-notes.md:10-12

### F0034 · knowledge · score 10 · keywords: fixture
Alpha release chain (fixture) How the fixture alpha release chain fits together.
receipt: work/knowledge/alpha-notes.md:1-3

## note

### F0023 · note · score 30 · keywords: fixture, context, drip
Fixture note A standalone note about the fixture context drip and its receipts.
receipt: work/notes/fixture-note.md:1-3

### F0024 · note · score 30 · keywords: fixture, context, drip
Hostile fixture note Context drip hostile fixture for redaction tests.
receipt: work/notes/hostile-note.md:1-3

### F0025 · note · score 30 · keywords: fixture, context, drip
- [redacted] [redacted] [redacted] [redacted] - keys [redacted] [redacted] [redacted] [redacted] - email [redacted-email] phone [redacted-phone] json {[redacted], [redacted]} - context drip redaction fixture: home ~/Projects/studio and session [redacted-session] - dotted [redacted] [redacted] [redacted] [redacted] [redacted] {[redacted]}
receipt: work/notes/hostile-note.md:5-9

### F0041 · note · score 10 · keywords: fixture
It references ~/Projects/studio/work/notes/fixture-note.md as an example home path.
receipt: work/notes/fixture-note.md:5

## doc

### F0021 · doc · score 30 · keywords: fixture, context, drip
Fixture guide A small docs fixture that mentions the context drip and the token budget once.
receipt: docs/guide.md:1-3

## repo

### F0019 · repo · score 40 · keywords: fixture, context, drip, receipt
// Fixture script: prints a receipt line for the context drip demo. console.log("fixture demo"); console.log("receipts stay honest");
receipt: scripts/demo.mjs:1-3

## omitted

Omitted: 6 (budget 0, lower_score 0, duplicate 1, excluded_unnecessary 5, unknown_task 0)
