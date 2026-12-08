# skill-graph

**Make the links in your project knowledge reachable by your coding agent.**

[日本語](README.ja.md) · [Installation guide](docs/install.en.md) · [Evidence](docs/evidence/)

Your skills already link to specifications, design decisions and guides. But an agent can miss those documents even after it finds the right skill.

skill-graph surfaces **every direct standard Markdown reference from a selected or observed read document**, including ordinary documents and uninstalled or unresolved skills. The agent can follow the relevant links as it works, without a custom dependency format or installing every referenced skill.

- Discover relevant knowledge at the start of a task.
- Reach linked specifications and guides during the task.
- Keep the original source, destination and availability visible; continue through large reference sets without silently dropping links.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/architecture-dark.svg">
    <img alt="Task, optional skill discovery, document read, direct Markdown references and continuation" src="assets/readme/architecture-light.svg" width="880">
  </picture>
</p>

## What changes in a task?

For example, a design skill links to a layout contract, which in turn links to an accessibility guide. Reading each source can expose its outgoing links even when the next document is not an installed skill. The agent decides which documents it needs and reads them using its normal tools.

This is the [standard-link contract](docs/specs/standard-link-recommendation.md), not automatic fetching or forced context loading. A historical contract test checked all seven authored destinations of an unmodified real design skill. Current real-task link reach and application are being evaluated; the earlier skill-load experiment is not a measure of this effect. See [current evaluation scope](docs/specs/link-effect-and-public-readme.md).

## Availability

The link-first **v1.0.1 candidate is not released**. A previous stable version, v0.6.0, is available on npm and crates.io; that version is not evidence of the current candidate's link behavior. See [Releases](https://github.com/rebuildup/skill-graph/releases).

The repository contains integrations for Claude Code, Codex and OpenCode. The current candidate has been exercised in local development environments; that is distinct from a clean install through a public marketplace or registry. Public installation instructions for the final version will be admitted against the actual route, rather than inferred from its manifest. See the [installation guide](docs/install.en.md) for version-specific details.

## How it works

Optional semantic skill discovery is separate from direct reference delivery. When a supported runtime returns a Markdown read or native skill load, the reference engine preserves the authored destinations and provenance. Large outputs use bounded pages and explicit continuation. CLI and read-only MCP expose the same model.

No daemon, database, embedding service or proprietary skill metadata. Existing runtime permissions still apply; a recommendation never installs, fetches or executes a destination automatically.

## Evidence

[Standard-link contract and tests](docs/specs/standard-link-recommendation.md) · [Real-machine incident and adoption record](docs/evidence/2026-12-07-v100-real-environment-incidents.md) · [Historical evaluation](docs/evidence/v1.0.0-proof-index.md)

The old skill-load A/B, semantic ranking evaluation and aggregate delivery counts measure different things. They are not estimates of how much the current link-first product improves task outcomes.

## Development

[Specifications](docs/specs/) · [Design decisions](docs/adr/) · [Development contract](AGENTS.md)

License: [MIT](LICENSE).
