# The command installs the skill

`nativane skill install` puts the skill for coding agents into the project of an application. `nativane skill` says what is there.

**The command carries the skill.** The files of `skills/nativane/` are compiled into it, from a copy in `crates/nativane-cli/skill/` that `cargo xtask gen` writes, as a package of Cargo has only what is in its own directory, so what is installed fits the installed version and no network is needed. It is the command, not the library, because an agent has the command to look at the application anyway.

**`.agents/skills/nativane` of the project**, which is the nearest folder above with a `.git`, else the present one. Agents that do not read this folder get a relative link in their own, so there is one copy to keep up to date. A link is only made for an agent that the project shows signs of, or with `--agent`. Where no link can be made, as on a Windows without the developer mode, or with `--copy`, there is a copy, which is updated like the first installation. A junction would need an absolute path, which holds in no other checkout. Git on Windows writes a committed link as a file unless `core.symlinks` is on; `--copy` is for teams that have this.

**Hashes, not a question.** `.installed.json` in the folder names each file with its SHA-256, taken without the CR of CRLF, which git may add. A file that is as it was installed is updated or removed without a question. Any other stops the whole command before it writes anything, and `--force` replaces it. Nothing is written through a link, and a folder that is a link is used only if it stays in the project.

**Older and newer.** The record has the version of the command. A higher one is not replaced without `--force`. Between two releases every build has the version of the last one, so an installation of the same version that differs from what the command carries is called older: nearly always it is, and it was not changed by anybody, so replacing it loses nothing.

**Only the references in use.** `--language`, else what was asked for the last time, else what `Cargo.toml`, `CMakeLists.txt`, `pyproject.toml`, `go.mod`, `tsconfig.json` and `package.json` in the present folder and those above it, up to the root, show, else all. A `package.json` counts only if nothing else shows a language, as projects in other languages have one for their tools. `SKILL.md` loses the lines that link to the others.

**The guide on own controls comes with each reference**, as `reference/own-control-<language>.md`, because an agent that has only the skill may have no network, and what it needs is the code for its platform. `cargo xtask gen` makes it from `docs/guides/own-control.md`: the text once, the code of this language for all platforms, and at the end what the files of the control have around the parts that the text shows. A line of the guide that ends in `<!-- for: … -->` or `<!-- guide only -->` says who reads it. The reference of the language links to it where it speaks of a NativeHost, and it is installed and removed with that reference. It adds 40 to 55 KB for each language.

**No MCP tool.** `nativane mcp` looks at a running application and operates it. Installing writes into a project that the server does not know, as its present folder is whatever the agent's host chose, and an agent that writes an application has a shell, or a user who can run one command.

**Claude Code from the repository.** `.claude-plugin/marketplace.json` lists one plugin, whose folder is `skills/nativane/`, without a version, so that each commit is an update. Tried with Claude Code 2.1.358, from the checkout and from GitHub: `claude plugin marketplace add ventrion/nativane` and `claude plugin install nativane@nativane`.

## Which agents read `.agents/skills` of a project

Looked up on 2026-12-30 in the documents of the agents themselves.

| Agent | Reads it | Its own folder | Source |
|---|---|---|---|
| Codex | yes | | <https://learn.chatgpt.com/docs/build-skills> |
| GitHub Copilot | yes | `.github/skills`, `.claude/skills` | <https://docs.github.com/en/copilot/concepts/agents/about-agent-skills> |
| Cursor | yes | `.cursor/skills` | <https://docs.grok.com/build/agents-window/skills> |
| Gemini CLI | yes | `.gemini/skills` | <https://geminicli.com/docs/cli/skills/> |
| OpenCode | yes | `.opencode/skills`, `.claude/skills` | <https://opencode.ai/docs/skills/> |
| pi | yes | | <https://github.com/badlogic/pi-mono/blob/main/packages/coding-agent/docs/skills.md> |
| goose | yes | | <https://goose-docs.ai/docs/guides/context-engineering/using-skills> |
| Junie | yes | `.junie/skills` | <https://junie.jetbrains.com/docs/agent-skills.html> |
| Factory | yes | `.factory/skills` | <https://docs.factory.com/cli/configuration/skills> |
| Windsurf (Devin) | yes | `.devin/skills` | <https://docs.devin.ai/desktop/cascade/skills> |
| Roo Code | yes | `.roo/skills` | <https://roocodeinc.github.io/Roo-Code/features/skills> |
| **Claude Code** | **no** | `.claude/skills`, follows links | <https://code.claude.com/docs/en/skills> |
| **Cline** | **no** | `.cline/skills`, `.claude/skills` | <https://docs.cline.bot/features/skills> |
| **Kiro** | **only its CLI from 3.7.1** | `.kiro/skills` | <https://kiro.dev/docs/skills/> |
| **Grok Build** in the terminal | **no** | `.grok/skills`, also reads Claude's | <https://docs.grok.com/build/features/skills-plugins-marketplaces> |

So `--agent` knows `claude`, `cline`, `kiro` and `grok`. The signs are the agent's folder in the project, for Claude Code also `CLAUDE.md`, and for Cline also `.clinerules`. Amp is left out: its manual could not be read.
