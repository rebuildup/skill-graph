# @rebuildup/skill-graph-opencode

OpenCode plugin for [skill-graph](https://github.com/rebuildup/skill-graph):
recommends the Agent Skills relevant to the current task and injects them
into the session context. Emits skill-usage events for
`skill-graph observe` funnel metrics.

## Install

```bash
opencode plugin add @rebuildup/skill-graph-opencode
```

or add `"@rebuildup/skill-graph-opencode"` to `plugins[]` in
`opencode.json` / `opencode.jsonc`.

The package depends on `@rebuildup/skill-graph`, which ships the
platform binary as optional dependencies — no global CLI install,
postinstall downloads, or builds required. The plugin resolves the CLI
in this order: `SKILL_GRAPH_BIN` env → `skill-graph` on `PATH` → the
bundled npm dependency.

> **The published 0.6.0 release cannot be installed yet.** It pins
> `@rebuildup/skill-graph@0.6.0`, and that CLI package is not in the
> registry, so the install fails to resolve the binary. Install the CLI
> and point the plugin at it until the CLI package is published:
>
> ```bash
> npm install -g @rebuildup/skill-graph
> opencode plugin add @rebuildup/skill-graph-opencode
> ```
>
> See the
> [channel status](https://github.com/rebuildup/skill-graph/blob/release-1-0-0/README.md#what-each-route-gives-you-today).

## Notes

- Fails open: a missing binary or internal error never blocks a session.
- Prompts are stored only as SHA-256 hashes; conversation bodies, commands,
  and tool responses are never persisted.
- Source of truth: `index.ts` is a byte-identical vendored copy of
  `src/assets/opencode-plugin.ts` in the repository;
  `scripts/check-opencode-plugin-sync.sh` enforces the sync.
