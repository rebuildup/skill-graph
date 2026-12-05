# Installation and Reference

This guide covers installation, CLI commands, runtime adapters, MCP, observation,
privacy, and known limits. Product behavior is summarized in the
[README](../README.md); the Japanese edition is [docs/install.md](install.md).

## Release status

At the 2026-12-05 registry recheck, v0.6.0 was the latest verified published
release. The v1.0.0 source in this repository is an unpublished candidate. Its
versioned install commands below are post-release instructions and will work
only after v1.0.0 has been separately approved and published. Recheck the
[releases page](https://github.com/rebuildup/skill-graph/releases) before
installing because the registry status can change.

Registry availability varies by release. The 2026-12-05 recheck found these
v0.6.0 results:

| Channel | v0.6.0 status |
|---|---|
| GitHub Release binary archives | Verified |
| Homebrew formula | Verified |
| mise GitHub backend | Verified; release-age cooldown can hide recent versions |
| npm `@rebuildup/skill-graph-opencode` | Present, but its pinned CLI dependency is absent; install not verified |
| Other five npm packages | Absent from the registry at recheck |
| crates.io `skill-graph` | Absent from the registry at recheck |

See the [registry recheck](evidence/2026-12-05-v100-g01-v060-registry-recheck.md)
and [channel verification](evidence/2026-11-30-v060-channel-verification.md).
For v0.6.0, use a verified channel. Do not assume an npm or crates.io package
exists just because its command appears below.

## Recommended installation: runtime plugins

Plugin installation is the recommended path for Claude Code and Codex. These
plugins bundle the runtime hook and platform binary; a separate CLI installation
or `adapter enable` is not needed.

### Claude Code

```bash
claude plugin marketplace add rebuildup/skill-graph
claude plugin install skill-graph@rebuildup
```

The marketplace metadata is in `.claude-plugin/marketplace.json`; the plugin is
in `plugins/skill-graph/`. It registers `UserPromptSubmit` and `PostToolUse`
hooks and provides the `skill-graph` shim. The shim selects
`SKILL_GRAPH_BIN`, then a PATH binary, then a bundled platform binary.

### Codex

```bash
codex plugin marketplace add rebuildup/skill-graph \
  --sparse .agents/plugins --sparse plugins/skill-graph
codex plugin add skill-graph@rebuildup
```

The plugin registers `UserPromptSubmit` and `PostToolUse` hooks. Codex pins hook
trust to the installed hook definition. Review and approve it in `/hooks` in the
Codex TUI. A plugin update can require reviewing the hooks again.

### OpenCode

OpenCode uses its npm plugin rather than the Agent Plugins format:

```bash
opencode plugin add @rebuildup/skill-graph-opencode
```

Run this after the v1.0.0 plugin and CLI packages have been separately
published. At the latest v0.6.0 registry check, the OpenCode package existed
but its pinned CLI dependency did not, so that package set was not install
verified. For the currently published CLI, use a verified CLI channel and
enable the adapter instead:

```bash
skill-graph adapter enable opencode
```

The v1.0.0 plugin and CLI source in this repository are an unpublished
candidate. Check the registry status table before installing.

## CLI installation

Use the GitHub Release, Homebrew, or mise for the verified v0.6.0 command-line
distribution. These examples target existing releases:

```bash
mise use -g github:rebuildup/skill-graph          # latest visible release
brew install rebuildup/tap/skill-graph
```

The following package-manager commands apply only when the requested version is
present in that registry:

```bash
npm install -g @rebuildup/skill-graph
bun add -g @rebuildup/skill-graph
pnpm add -g @rebuildup/skill-graph
cargo install skill-graph
```

After v1.0.0 is published, a version-pinned mise install can use:

```bash
mise use -g github:rebuildup/skill-graph@1.0.0
```

mise's default `minimum_release_age = 24h` cooldown hides very recent releases
from `latest`, unpinned resolution, `mise ls-remote`, and `mise latest`. To use
a known release immediately, specify its version or set
`MISE_MINIMUM_RELEASE_AGE=0s`.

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

The summary reports delivery, conversion, unnecessary-load, and timeliness
metrics by runtime. Its schema and event definitions are in the repository's
observation specification. `observe` reads its input without modifying it.

## Update and uninstall

- Update through the package manager that installed the CLI (`mise upgrade`,
  `brew upgrade`, or the applicable registry command). Registry availability
  is release-specific; check the release table above.
- Temporarily disable event and state writes with
  `SKILL_GRAPH_HOOK_NOSTATE=1`.
- Remove only adapter entries with `skill-graph adapter disable <runtime>`.
- Before uninstalling a package, disable its adapter or remove its plugin so
  the runtime no longer points at it. A missing binary fails open, but removing
  stale configuration keeps the runtime clean.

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
