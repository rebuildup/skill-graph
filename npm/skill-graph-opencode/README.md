# @rebuildup/skill-graph-opencode

OpenCode plugin for [skill-graph](https://github.com/rebuildup/skill-graph):
recommends the Agent Skills relevant to the current task, surfaces direct
Markdown references from project documents and skills, and injects them into
the session context. Emits skill-usage events for `skill-graph observe` metrics.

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

The public npm route installs the published plugin and its matching CLI
dependency. See the [project repository](https://github.com/rebuildup/skill-graph)
for current release information.

## Notes

- Fails open: a missing binary or internal error never blocks a session.
- Prompts are stored only as SHA-256 hashes; conversation bodies, commands,
  and tool responses are never persisted.
- Source of truth: `index.ts` is a byte-identical vendored copy of
  `src/assets/opencode-plugin.ts` in the repository;
  `scripts/check/opencodePluginSync.sh` enforces the sync.
