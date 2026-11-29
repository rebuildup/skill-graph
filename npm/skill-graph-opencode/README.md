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

## Notes

- Fails open: a missing binary or internal error never blocks a session.
- Prompts are stored only as SHA-256 hashes; conversation bodies, commands,
  and tool responses are never persisted.
- Source of truth: `index.ts` is a byte-identical vendored copy of
  `src/assets/opencode-plugin.ts` in the repository;
  `scripts/check-opencode-plugin-sync.sh` enforces the sync.
