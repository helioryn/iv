# Recipe — Claude Code

Claude Code reads **`CLAUDE.md`** at the project root as its session-start instructions.
An IV recipe puts a budgeted, receipt-backed context pack in that file, so a session
starts with the drip already in place.

## Generate

From the project root, drip the pack for the task you are about to work on:

```sh
iv pack --task T-20261224-177 --budget 4000 --source . --out CLAUDE.md
```

Question mode works the same way:

```sh
iv pack --question "How does the context drip rank receipt-backed facts?" --budget 4000 --source . --out CLAUDE.md
```

The file written is exactly the `context-pack.md` those inputs would drip — no framing
is added or removed. `--source` is read-only; the only file written is the one `--out`
names. IV never edits Claude Code's own settings or configuration — `CLAUDE.md` is
written only because this command named it.

## Permission modes

When the cockpit starts Claude Code it passes `--permission-mode` for the thread mode:
`default` (Supervised), `acceptEdits` (Auto-accept), `auto` (Auto), `plan`
(Plan-only), `bypassPermissions` (Full access). Git actions still go through the
cockpit policy engine.

## Regenerate

Regeneration is explicit and user-invoked. If `CLAUDE.md` already exists, `iv pack`
refuses to overwrite it; pass `--force` when replacing it is the intent:

```sh
iv pack --task T-20261224-177 --budget 4000 --source . --out CLAUDE.md --force
```

One caution: a recipe file inside the source tree is itself a project doc, so on the
*next* run IV will ingest the previous recipe like any other markdown file. If that
ever matters, delete the old file before regenerating instead of using `--force`.

## Worked example

[`examples/recipes/claude-code/CLAUDE.md`](../../examples/recipes/claude-code/CLAUDE.md)
was generated from a copy of IV's fixture records placed outside any git repository (so the
enclosing repository's history is not ingested and the fixture tree stays untouched):

```sh
src="$(mktemp -d)/studio"
cp -r fixtures/studio "$src"
iv pack --question "How does the context drip rank receipt-backed facts?" --budget 4000 --source "$src" --out examples/recipes/claude-code/CLAUDE.md --force
```

Full format and safety rules: [`docs/FORMAT.md`](../FORMAT.md) ("Recipes (S3)").
