# Installation and Reference

This guide covers installation, CLI commands, runtime adapters, MCP, observation,
privacy, and known limits. Product behavior is summarized in the
[README](../README.md); the Japanese edition is [docs/install.md](install.md).

## Release status

The v1.0.0 release is published (`v1.0.0`, tag `19b3cb7`) as a prerelease —
it went out before its acceptance, so it is not the *Latest* release and no
channel recommends it as the current one. The corrected build is under a
version of its own, **v1.0.1**, which is the release candidate and is not
published yet. The v0.6.0 distribution recovery is complete: crates.io and
all six npm packages carry the approved v0.6.0 bytes, with an SLSA provenance
attestation on the five CLI packages
([issue #557](https://github.com/rebuildup/skill-graph/issues/557)). Use the
table below for what each route actually delivers. The published tag and its
bytes are fixed; recheck the
[releases page](https://github.com/rebuildup/skill-graph/releases) because the
registry status can change.

Registry availability varies by release and by channel. Read back from the
registries on 2026-12-07:

| Channel | State on 2026-12-07 |
|---|---|
| GitHub Release binary archives | v1.0.0, published as a prerelease — install it by tag |
| Plugin marketplace (Claude Code, Codex) | 1.0.0; manifest and bundled binary digests verified |
| Homebrew formula | v0.6.0 (the published v1.0.0 release is not finally accepted) |
| mise GitHub backend | an unversioned install resolves v0.6.0; `latest` is not the prerelease v1.0.0 |
| npm | all six packages at 0.6.0, each with an SLSA provenance attestation (the OpenCode plugin package excepted: it was published before the OIDC path and cannot be attested after the fact) |
| crates.io `skill-graph` | 0.6.0 |

The release candidate carries v1.0.1 and publishes with it; the published
v1.0.0 prerelease stays available by tag.

See the [registry recheck](evidence/2026-12-05-v100-g01-v060-registry-recheck.md),
[channel verification](evidence/2026-11-30-v060-channel-verification.md) and
[publication record](evidence/2026-12-05-v100-publication.md). Do not assume
an npm or crates.io package exists just because its command appears below.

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

That command does not complete today. The published
`@rebuildup/skill-graph-opencode@0.6.0` pins `@rebuildup/skill-graph@0.6.0`,
and that CLI package is not in the registry. Until the 0.6.0 CLI packages are
published, install the CLI and enable the adapter instead:

```bash
skill-graph adapter enable opencode
```

Check the registry status table above before installing.

## CLI installation

Use the GitHub Release, Homebrew, or mise for the command-line distribution —
those carry the published binaries today:

```bash
mise use -g github:rebuildup/skill-graph@1.0.1   # pinned; see the cooldown note below
brew install rebuildup/tap/skill-graph
```

The following package-manager commands apply only when the requested version is
present in that registry — as of 2026-12-07 that is 0.6.0 for npm and
crates.io:

```bash
npm install -g @rebuildup/skill-graph
bun add -g @rebuildup/skill-graph
pnpm add -g @rebuildup/skill-graph
cargo install skill-graph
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

Each runtime updates its own plugin with its own plugin manager:

| Route | Update | Remove |
|---|---|---|
| Claude Code plugin | `claude plugin update skill-graph@rebuildup` | `claude plugin uninstall skill-graph@rebuildup` |
| Codex plugin | `codex plugin marketplace upgrade` then `codex plugin add skill-graph@rebuildup` | `codex plugin remove skill-graph@rebuildup` |
| OpenCode plugin | `opencode plugin update @rebuildup/skill-graph-opencode` | remove the entry from `plugins[]` in `opencode.json` and restart OpenCode |

For the CLI, re-run the install command for your package manager. Note
that `npm install -g @rebuildup/skill-graph@latest` installs whatever
`latest` points at — 0.6.0 on 2026-12-07 — so pin the version you want:
`npm install -g @rebuildup/skill-graph@0.6.0`.

- Update through the package manager that installed the CLI (`mise upgrade`,
  `brew upgrade`, or the applicable registry command). Registry availability
  is release-specific; check the release table above. A CLI update does not
  rewrite the plugin the OpenCode adapter materialised, so re-run
  `skill-graph adapter enable opencode` after every update.
- Temporarily disable event and state writes with
  `SKILL_GRAPH_HOOK_NOSTATE=1`.
- Remove only adapter entries with `skill-graph adapter disable <runtime>`.
- Before uninstalling a package, disable its adapter or remove its plugin so
  the runtime no longer points at it. A missing binary fails open, but removing
  stale configuration keeps the runtime clean.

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
