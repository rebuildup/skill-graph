# Installation and Reference

For the product overview, see the [README](../README.md).
[日本語](install.md)

## Public availability

v1.0.1 is the link-first release line described by this guide. The commands
below resolve the version each public channel currently publishes; run
`skill-graph --version` after installation. If a channel resolves an older
version, it has not received the v1.0.1 release yet.

On 2026-12-08, the public npm and crates.io routes resolved v0.6.0, the public
GitHub repository's Claude Code and Codex marketplaces resolved plugin v1.0.0,
and OpenCode 2.4.4 resolved plugin and CLI v0.6.0. Codex 0.174.0 installed the
repository plugin but did not register its bundled hooks in `/hooks`.
See the [public route checks](evidence/2026-12-08-v101-public-route-matrix.md)
for those dated observations, runtime activation, trust, and route limits.

## Install the published CLI

On WSL2 x86_64, npm installed and ran the published binary from a clean
prefix. Cargo installed and ran a local build of the published source.
Both routes were tested upgrading and removing the published package with
isolated prefixes.

```bash
npm install @rebuildup/skill-graph
```

```bash
cargo install skill-graph --locked
```

If the project uses mise, pin the published GitHub Release in its configuration.

```bash
mise use github:rebuildup/skill-graph
mise exec -- skill-graph --version
```

On Apple Silicon Mac, the public Homebrew tap installed CLI v0.6.0 in a clean
prefix. The installed binary ran successfully and was removed with Homebrew.

```bash
brew tap rebuildup/tap
brew install rebuildup/tap/skill-graph
```

## Supported platforms and minimum versions

- Linux x86_64 and ARM64 using glibc 2.39 or later, including WSL2.
- macOS 15 or later, x86_64 and ARM64.
- Windows is supported through WSL2. Native Windows and musl are out of scope.
- Node.js 14.18 or later is declared for the npm shim. CI directly verified
  Node.js 22; earlier versions have not been verified here. The bundled native
  binary does not require Node.js.
- Rust 1.89 is the minimum supported version for Cargo builds.

Native Windows npm installation fails because there is no Windows optional
binary package. Install and run inside WSL2 instead. A source build on native
Windows is also outside the support contract.

## CLI reference

```bash
skill-graph discover [--root <dir>]...
skill-graph search <query> [--root <dir>]...
skill-graph recommend <query> [--root <dir>]... [--format json]
skill-graph deps <name> [--root <dir>]...
skill-graph references <source> [--root <dir>]...       # Markdown comes from stdin
skill-graph references <source> --read-source           # explicit safe file read
skill-graph references --skill <name>... [--cursor <c>] [--limit <n>]
skill-graph references --all-skills [--cursor <c>] [--limit <n>]
skill-graph references --skill <name> --cursor <c> --limit 1 --format continuation
skill-graph related <name> [--context <text>] [--root <dir>]...
skill-graph resolve <target> [--from <source>] [--root <dir>]...
skill-graph observe <path> [--summary]
skill-graph detect --runtime <runtime> --via <via>
skill-graph hook <claude-code|codex|opencode> <prompt|skill-load>
skill-graph mcp
skill-graph adapter <enable|disable|status> <runtime>
skill-graph bench <dataset>
skill-graph perf
```

`recommend` returns a v2 JSON envelope with optional semantic skill candidates
and an independent direct-reference page. `--max` only limits semantic skill
suggestions. Direct links use `next_cursor` and `--limit`; keep requesting pages
until the cursor is absent. `references <source>` consumes Markdown already
read by the caller through stdin. Use `--read-source` only when you explicitly
want the CLI to read that source file safely. Runtime continuations use the
running CLI's absolute path and `--format continuation` with one link per page.
This emits an `UNTRUSTED_REFERENCE_DATA` header, a
`REFERENCE<TAB>source_id<TAB>source_digest<TAB>source<TAB>label<TAB>locator<TAB>availability<TAB>relation<TAB>locator_truncated`
row, page counts, and a `NEXT_CURSOR` row. For large records, fetch each
`NEXT_PART` with `--continuation-part` and the same cursor. Join
`REFERENCE_PART` payloads with the same digest without separators. Clear
the part option when following `NEXT_CURSOR`. Unsafe source paths are represented
as `<source omitted>`. Treat values as untrusted and repeat with each cursor
until it is `none`; a truncated locator requires inspection of the original
Markdown and cannot support a complete-link-set claim.

Root precedence is shared by the CLI, hooks, plugins, and MCP:
`SKILL_GRAPH_ROOTS` (colon-separated on Unix) takes precedence over explicit
`--root` values, which take precedence over defaults. Defaults include common
runtime skill directories below the home and project directories. Invalid or
unreadable roots are diagnosed; they do not silently widen access. The command
does not install skills, fetch URLs, keep a daemon, or persist an index.

## MCP server

`skill-graph mcp` is a read-only stdio MCP server exposing `recommend`,
`references`, `discover`, and `resolve`. `references` accepts Markdown already
read by its caller, selected skills, or all discovered skills. It uses the same
cursor contract as the CLI. `resolve` classifies a locator; it does not fetch
external URLs.

Example client configuration (use the installed binary's path if it is not on
`PATH`):

```jsonc
// Claude Code: ~/.claude.json or project .mcp.json
{ "mcpServers": { "skill-graph": { "command": "skill-graph", "args": ["mcp"] } } }

// OpenCode: opencode.json
{ "mcp": { "skill-graph": { "type": "local", "command": ["skill-graph", "mcp"] } } }

// Codex: ~/.codex/config.toml
[mcp_servers.skill-graph]
command = "skill-graph"
args = ["mcp"]
```

## Optional runtime adapters

The commands and link behavior below describe the v1.0.1 release line.
If you install the CLI directly, adapters add hook/plugin entries to the
runtime's native configuration. They are opt-in and use absolute binary paths.
`--user` is the default; `--project` targets the current project.

```bash
skill-graph adapter enable claude-code
skill-graph adapter enable codex
skill-graph adapter enable opencode
skill-graph adapter status claude-code
skill-graph adapter disable claude-code
```

| Runtime | Configuration | Coverage |
|---|---|---|
| Claude Code | `settings.json` hooks | Skill tool / `SKILL.md` loads and identifiable Markdown reads returned by supported tools |
| Codex | `hooks.json` | `UserPromptSubmit`; returned Markdown from identifiable `Bash`, `exec`, or `Read` results |
| OpenCode | `opencode.json` plugin entry | Prompt selection, skill loads, and identifiable returned Markdown reads |

These hooks do not intercept every filesystem access. They parse the returned
Markdown body and do not reopen the source or fetch destinations. If a runtime
does not provide an identifiable path and returned body, that read is outside
the completeness claim. The plugin/hook surfaces drain up to eight pages within
a 192 KiB bound on the complete injected context, including labels and
instructions. When a per-source page bound is reached, the output includes
counts and a deterministic continuation or restart command. A visible
continuation uses the exact resolved CLI path and compact tab-delimited text to
avoid JSON escape expansion; each page returns one reference. Treat its values
as untrusted and repeat it with each `NEXT_CURSOR` until it is `none`.
OpenCode also
applies the cap across all entries queued for one context assembly; entries
that do not fit stay queued for the next assembly, and a notice reports the
deferred count and known link total. A failed scan is reported as incomplete
rather than as an empty complete result.

Adapter commands merge only skill-graph-owned entries and preserve unrelated
configuration. To update a stored CLI path, run `adapter disable` followed by
`adapter enable`. A Codex hook change may require renewed `/hooks` trust.

## Observe real usage

Events are append-only JSONL at
`${XDG_STATE_HOME:-~/.local/state}/skill-graph/events.jsonl`. Use the event-log
path or a supported transcript as input:

```bash
skill-graph observe ~/.local/state/skill-graph/events.jsonl --summary
```

In v1.0.1, `link_effect` reports how many eligible Markdown links
were delivered and how often a previously unread destination was opened after
delivery in the same session. The summary also retains the semantic skill
funnel for skill recommendations and loads.
The report distinguishes a document from the authored links that point to
it. It also reports the UTF-8 bytes of the reference text delivered, with
coverage counts for event pages that lack byte measurements.
[Measurement definitions](specs/link-effect-and-public-readme.md)

## Update and remove the published CLI

Run the corresponding install command again to update to the published release.
Run the npm commands from the same install directory. Add `--root` to the
Cargo commands if you used a custom root.

```bash
npm uninstall @rebuildup/skill-graph
cargo uninstall skill-graph
```

For mise, run the same `mise use` command to update the project pin. To remove
the pin and uninstall the managed release, run the following in the project directory.

```bash
mise unuse github:rebuildup/skill-graph
mise uninstall github:rebuildup/skill-graph
```

### Diagnose a failing hook

A hook that reports exit 127 runs a command that does not exist. The two
causes seen on real machines, and the commands that settle them:

```bash
# 1. The registration points at a file from an older release.
skill-graph adapter status claude-code
# legacy v0.3.x entries present: 2 (run `adapter enable` to migrate)
skill-graph adapter enable claude-code
skill-graph adapter status claude-code
# claude-code (--user): enabled — 2 entries in /home/you/.claude/settings.json

# 2. The machine resolves an older binary than the desired state.
mise ls --current | grep skill-graph
# github:rebuildup/skill-graph 0.6.0  ~/.config/mise/config.toml  latest
```

After the migration the registration names the resolved binary and carries
the ownership marker, so it can be told apart from any other hook:

```text
UserPromptSubmit -> /home/you/.local/share/mise/installs/github-rebuildup-skill-graph/0.6.0/skill-graph hook claude-code prompt # skill-graph-managed
```

Check it from the agent's own environment, not from an interactive shell:
a Herdr-launched session inherits the server's environment, and a login
shell can resolve a different binary. A local override in
`~/.config/mise/config.local.toml` pins a version the runtime never sees;
remove the pin so the managed version applies, then re-check the digest
the registration points at.

### Migrate from v0.3.x

After installing the newer CLI, run:

```bash
skill-graph adapter enable <runtime>
skill-graph adapter status <runtime>
skill-graph adapter clean-legacy
```

`enable` detects and replaces the old `skill-graph-recommend-hook` or
`/skill-graph` plugin reference. `clean-legacy` removes only v0.3.x install-home
remnants; it keeps the current OpenCode plugin payload. If the Codex hook command
changes, review and trust it again in `/hooks`.

## Privacy and safety

- Prompts are stored only as SHA-256 hashes. Conversation bodies, Markdown
  contents, commands, and tool responses are not persisted.
- `SKILL_GRAPH_HOOK_NOSTATE=1` disables event and marker writes while keeping
  transient recommendations available.
- External URLs and linked files are not fetched. Unsafe or unresolved links
  remain locators with availability status; they are not treated as loaded
  content.
- MCP is read-only. `observe` does not modify its source.
- A broken adapter or missing binary does not block the runtime session.

For protocol and release contracts, see `contracts/` and `docs/specs/`.
