# skill-graph

**Make the links in your project knowledge reachable by your coding agent.**

[日本語](README.ja.md) · [Installation guide](docs/install.en.md) · [Evidence](docs/evidence/)

A skill may point to a specification, a design decision, or a guide your
coding agent still needs to read. When the agent reads a Markdown document
or loads a skill, skill-graph surfaces its direct links with their source,
destination, and availability. The agent can open relevant destinations with
its usual tools. Longer link lists continue across pages.

## What changes in a task?

In a Claude Code review, skill-graph surfaced the standard-link specification
when the agent read the measurement spec. Two seconds later, the agent opened
that document and used its rules to explain a regression test: two authored
links to the same file count as two links and one destination.

The WSL2 session recorded 33 of 33 eligible links delivered and a later read
for 1 of 11 observable destinations that were unread at delivery. A separate
Apple Silicon Mac review recorded 25 of 25 links delivered and 1 of 14 such
destinations opened.
[Review trace and measurement scope](docs/evidence/2026-12-08-v101-link-candidate-adoption.md)

![The agent cites the linked specification's rules — FR-02 revision identity, FR-05 distinct edges — in its review finding.](assets/herdr/excerpt.png)

*The agent applied the document it reached through a delivered link: its
finding quotes the spec's edge-identity rules by clause.*
[Review output in Herdr](assets/herdr/current.png)

## Availability

The link-first **v1.0.1 candidate is awaiting release**. The older v0.6.0 CLI
is available on npm and crates.io. The installation guide covers the published
CLI, and the public route checks record the older plugin versions resolved
for Claude Code, Codex, and OpenCode.
[Installation guide](docs/install.en.md) · [Public route checks](docs/evidence/2026-12-08-v101-public-route-matrix.md)

## How it works

Optional semantic skill discovery is separate from direct reference delivery. When a supported runtime returns a Markdown read or native skill load, the reference engine preserves the authored destinations and provenance. Large outputs use bounded pages and explicit continuation. CLI and read-only MCP expose the same model.

No daemon, database, embedding service or proprietary skill metadata. Existing runtime permissions still apply; a recommendation never installs, fetches or executes a destination automatically.

## Evidence

[Standard-link contract and tests](docs/specs/standard-link-recommendation.md) · [Real-machine incident and adoption record](docs/evidence/2026-12-07-v100-real-environment-incidents.md) · [Historical evaluation](docs/evidence/v1.0.0-proof-index.md)

The old skill-load A/B, semantic ranking evaluation and aggregate delivery counts measure different things. They are not estimates of how much the current link-first product improves task outcomes.

## Development

[Specifications](docs/specs/) · [Design decisions](docs/adr/) · [Development contract](AGENTS.md)

License: [MIT](LICENSE).
