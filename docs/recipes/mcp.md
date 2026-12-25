# Recipe — MCP serving (live drip over stdio)

`iv serve` runs IV as a **Model Context Protocol server on stdio**: a coding-agent harness
launches IV as a subprocess and calls two tools live in the session —

- **`iv_drip`** — drip a budgeted, receipt-backed context pack for a task or question and
  return it (pack markdown as text content, pack JSON as structured content; an optional
  snapshot comes back as an additional text item — serve never writes files for `iv_drip`).
- **`iv_pack`** — write the pack markdown as one session-start recipe file at the exact
  `out` path the call names (refused if it exists, unless `force`), returning a
  confirmation with pack stats.

Both tools run the same pipeline and the same safety gate as the CLI. The full protocol
contract (versions, errors, atomicity) is in [`docs/FORMAT.md`](../FORMAT.md)
("MCP serving (S4)").

## Launch

```sh
iv serve --source /path/to/project
```

`--source` is the source root the tools read (read-only); a tool call may override it per
call with its `source` argument. Without `--source`, the CLI default
(`~/Projects/studio`) applies. The harness owns the process: it starts IV when a session
starts and closes its stdin when the session ends — IV exits cleanly at EOF. Stdout is
protocol-only; IV's one startup diagnostic line goes to stderr.

## Claude Code

Register IV once, from a terminal:

```sh
claude mcp add iv -- iv serve --source /path/to/project
```

or declare it in the project's `.mcp.json`:

```json
{
  "mcpServers": {
    "iv": {
      "command": "iv",
      "args": ["serve", "--source", "/path/to/project"]
    }
  }
}
```

## OpenCode

In `opencode.json`:

```json
{
  "mcp": {
    "iv": {
      "type": "local",
      "command": ["iv", "serve", "--source", "/path/to/project"],
      "enabled": true
    }
  }
}
```

## Codex

In `~/.codex/config.toml`:

```toml
[mcp_servers.iv]
command = "iv"
args = ["serve", "--source", "/path/to/project"]
```

## A first call

Once a harness is connected, `tools/list` shows `iv_drip` and `iv_pack`. A minimal
`iv_drip` call (shown here as the raw protocol line, for the curious):

```json
{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"iv_drip","arguments":{"task":"T-20261224-177","budget":4000}}}
```

You can smoke-test a build the same way without any harness — the server answers each
line as it arrives and exits when stdin closes:

```sh
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}' '{"jsonrpc":"2.0","method":"notifications/initialized"}' '{"jsonrpc":"2.0","id":2,"method":"tools/list"}' | iv serve --source .
```
