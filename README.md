# skill-graph

**Give your coding agent the context it needs, when it needs it.**

[日本語](README.ja.md) · [Installation guide](docs/install.en.md) · [Evidence](docs/evidence/)

skill-graph connects Agent Skills and ordinary Markdown documents to your agent's workflow. It recommends relevant skills when you start a task, then follows the references in the material the agent actually reads. No new skill format, embedding service, database or background daemon.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/architecture-dark.svg">
    <img alt="Task → skill recommendation → document read → standard Markdown references and continuation" src="assets/readme/architecture-light.svg" width="880">
  </picture>
</p>

## Why skill-graph?

Installing skills does not guarantee that an agent reads the relevant ones. A project can contain dozens of skills, specifications and design decisions that never reach the context of a task.

skill-graph makes that context discoverable at two points:

- **At the prompt:** find relevant installed skills and expose their paths and direct references.
- **While working:** when a supported tool returns a skill or Markdown document, recommend its direct standard Markdown links, including ordinary documents and links that are not yet resolved.

A link is a reference, not a mandatory skill load. The agent retains its normal tools and permissions. Large reference sets use bounded pages and continuation rather than silently dropping the tail. See the [standard-link contract](docs/specs/standard-link-recommendation.md).

For example, a project's design skill might link to a layout contract and an accessibility guide. A request to implement a panel can surface the skill; reading it can surface both documents. No custom dependency declaration is needed.

### What a real session looks like

This is a real session on a WSL2 development machine, with the runtime's own hook output and the agent's own answer. Paths are shortened; nothing is simulated.

```text
$ claude -p "List the top-level files of this repository and state what each one is for. Do not change anything."

# UserPromptSubmit hook, as the runtime ran it:
{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"skill-graph: skills relevant to this task — code-review (…/code-review/SKILL.md), github-delivery (…/github-delivery/SKILL.md), writing-discipline (…/writing-discipline/SKILL.md). Read the matching SKILL.md files if the task needs them. Direct Markdown references: … Delivered all 10 references."}}

# the agent's answer:
| File | Purpose |
| --- | --- |
| README.md | English product README: what skill-graph is, the install route per runtime, the links to the guide and the evidence. |
| Cargo.toml | Rust crate manifest (v1.0.1): dependencies, the publish set, dev/test profiles. |

# the event log for that machine:
sessions 9 / prompt submits 10 / recommendations 9 / document reads 43
reference recommendations 14 / delivered reference edges 390 / remaining 0
emitted 5 (delivery 55.6%) / skill loads 2 (conversion 20%) / unnecessary loads 0
```

The same route on macOS — the managed adapter instead of the plugin — recorded four prompt submits, four recommendations and one skill load, with no error.

The binary those sessions ran is the release candidate, installed through the machine's own setup route and checked against the freeze manifest that approved it:

| Machine | Candidate binary | sha256 |
| --- | --- | --- |
| macOS 27.2.1 (arm64) | `~/.local/state/pc-setup/skill-graph-candidate/1.0.1/skill-graph` | `a379805f040661efdf78fbb9e0b9e1f008913a3170dc55a67e1a8845dd744f7f` |
| WSL2 (x86_64) | `~/.local/state/pc-setup/skill-graph-candidate/1.0.1/skill-graph` | `984a5fcd434734eb8d1272c1cdb58a26740b0f998f1d9b750234f951d2d38faa` |

Re-running the setup and the update afterwards leaves the registration pointing at the same candidate, with no drift and no new backup, and the hook keeps answering.

[The real-machine incident and its resolution](docs/evidence/2026-12-07-v100-real-environment-incidents.md) records the commands, the digests and the before/after.

## Get started

Choose **one** integration for each runtime. The plugin is the simplest route; use the CLI with its adapter when you manage software and hooks separately.

| Runtime | Install |
| --- | --- |
| Claude Code | `claude plugin marketplace add rebuildup/skill-graph` then `claude plugin install skill-graph@rebuildup` |
| Codex | `codex plugin marketplace add rebuildup/skill-graph --sparse .agents/plugins --sparse plugins/skill-graph` then `codex plugin add skill-graph@rebuildup` |
| OpenCode | `opencode plugin add @rebuildup/skill-graph-opencode` |

Codex requires hook trust review in `/hooks` after installation or a change to the trusted hook. For runtime-specific commands and supported versions, see the [installation guide](docs/install.en.md).

### CLI and managed environments

Install the latest stable CLI through one package manager:

```sh
mise use -g github:rebuildup/skill-graph
# alternatives: npm install -g @rebuildup/skill-graph
# brew install rebuildup/tap/skill-graph
# cargo install skill-graph
```

If you are not already using the plugin for that runtime, enable its adapter (choose one):

```sh
skill-graph adapter enable codex
skill-graph adapter status codex
```

The same commands accept `claude-code` or `opencode`. With Herdr or another long-lived session launcher, the executable must resolve inside the launched agent process, not just the login shell. Verify the runtime's actual hook and binary after updating. Managed pc-setup/dotfiles adoption is being verified under [#600](https://github.com/rebuildup/skill-graph/issues/600); do not assume it is complete.

Supported platforms: Linux x64/ARM64 (glibc 2.39+, including WSL2) and macOS 15+ x64/ARM64. Native Windows and musl are outside the supported distribution matrix.

## Use it

Start your usual agent session and work on a real project. There is no additional prompt syntax.

For an explicit inspection from your project directory:

```sh
skill-graph discover
skill-graph recommend "fix the failing test" --format json
skill-graph references --skill <installed-skill-name>
```

Replace the placeholder with a discovered skill name. The CLI and read-only MCP server expose the same recommendation/reference interfaces. The [CLI reference](docs/install.en.md#cli-reference) covers roots, output formats and continuation.

## Evidence and limits

The offline 60-case evaluation measures recommendation recall, forbidden hits and abstention; it does not prove productivity. Earlier evaluation recorded required recall@3 of 54/54, zero forbidden hits and 6/6 negative abstentions. The controlled Devin A/B recorded 0.621 vs 2.069 observed skill loads per session (58 tasks per arm), a narrow simulated-prefix proxy rather than a measurement of standard-link delivery or the default adapter path. Two later ordinary review sessions observed delivery 100%, conversion 1/4 and zero unnecessary loads; the sample is small and applies to the recorded build, not a general causal effect.

[Evaluation methods and limitations](docs/evidence/v1.0.0-proof-index.md) · [Controlled A/B](docs/evidence/2026-11-29-v050-usage-effect-devin-ab-large.md)

## Update and troubleshoot

Use the same installation route for updates and removal. Do not enable the CLI adapter alongside the plugin for the same runtime. For a materialized OpenCode adapter, refresh it after a CLI update; for changed Codex hooks, review trust again.

If a hook reports exit 127, the command it runs does not exist. The usual cause is a registration left over from an older release: `skill-graph adapter status <runtime>` reports `legacy v0.3.x entries present` and names the binary it would use. Run `skill-graph adapter enable <runtime>` to migrate the registration and re-check the resolved binary. A successful command in a different shell does not prove that a Herdr-launched hook can resolve the same binary — check it from the agent's own environment. Check registration and trust before adding another hook, and do not disable unrelated hooks or bypass trust to hide errors.

The machine-level causes are the other half: a stale binary in the package manager's desired state (a local pin that overrides the managed version) is invisible to the runtime, which only sees the path its hook names. Verify the binary that the registration points at, and its version, after every update.

[Update, remove and troubleshoot](docs/install.en.md)

## Release status

The stable CLI and OpenCode npm distribution are v0.6.0. Claude Code/Codex marketplaces on main currently carry a corrected 1.0.0 build; the old GitHub v1.0.0 release is a prerelease. The 1.0.1 candidate is not yet published. Its artifacts must not be confused with the published 1.0.0 tag. See [release notes](docs/release/v1.0.1.md) and [Releases](https://github.com/rebuildup/skill-graph/releases).

## Development

[Specifications](docs/specs/) · [Design decisions](docs/adr/) · [Development contract](AGENTS.md)

License: [MIT](LICENSE).
