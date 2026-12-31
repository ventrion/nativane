# nativane-cli

The command `nativane` looks at a running application that is written with [Nativane](https://nativane.dev), and operates it: for a coding agent, a test, or you.

**This is an alpha.** What it prints still changes.

```sh
cargo install --locked nativane-cli
```

Start the application with `NATIVANE_INSPECT=1`; in Rust it needs the feature `inspect` of the crate `nativane`. Then:

```sh
nativane tree            # every node, with its frame and state
nativane issues          # clipped text, controls without a name, duplicate ids, ...
nativane skill install   # puts the skill for coding agents into your project
nativane --help
```

## For agents that speak the Model Context Protocol

`nativane mcp` offers the same as tools:

```json
{ "mcpServers": { "nativane": { "command": "nativane", "args": ["mcp"] } } }
```

Its name in the MCP Registry is `mcp-name: io.github.ventrion/nativane`.

Licence: Apache-2.0. Source, documents and issues: [github.com/ventrion/nativane](https://github.com/ventrion/nativane).
