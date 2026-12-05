# v1.0.0 G01 registry recheck — v0.6.0 predecessor

Read-only registry state rechecked on 2026-12-05 while preparing the
v1.0.0 candidate. No package was published, changed, or downloaded with
credentials. This is a successor observation to the 2026-12-03 record, not a
substitute for the owner operation required by G01.

| Registry artifact | Observed state |
|---|---|
| npm `@rebuildup/skill-graph@0.6.0` | Absent (`npm view` returned no version; registry record was previously verified HTTP 404) |
| npm `@rebuildup/skill-graph-linux-x64@0.6.0` | Absent |
| npm `@rebuildup/skill-graph-linux-arm64@0.6.0` | Absent |
| npm `@rebuildup/skill-graph-darwin-x64@0.6.0` | Absent |
| npm `@rebuildup/skill-graph-darwin-arm64@0.6.0` | Absent |
| npm `@rebuildup/skill-graph-opencode@0.6.0` | Present; declares dependency `@rebuildup/skill-graph@0.6.0`, which is absent; no `dist.attestations` field returned. Treat install as unverified. |
| crates.io `skill-graph@0.6.0` | API returned HTTP 404 |
| npm native platform packages `@0.5.0` | All four targets are present. These are usable real registry predecessors for exact candidate package install/upgrade/rollback on the native matrix. |

Commands used:

```text
npm view @rebuildup/skill-graph@0.6.0 version
npm view @rebuildup/skill-graph-linux-x64@0.6.0 version
npm view @rebuildup/skill-graph-linux-arm64@0.6.0 version
npm view @rebuildup/skill-graph-darwin-x64@0.6.0 version
npm view @rebuildup/skill-graph-darwin-arm64@0.6.0 version
npm view @rebuildup/skill-graph-opencode@0.6.0 version
npm view @rebuildup/skill-graph-opencode@0.6.0 dependencies --json
npm view @rebuildup/skill-graph-opencode@0.6.0 dist.attestations --json
GET https://crates.io/api/v1/crates/skill-graph/0.6.0
npm view @rebuildup/skill-graph-<linux-x64|linux-arm64|darwin-x64|darwin-arm64>@0.5.0 version
```

The repository contains no credentials for the approved v0.6.0 publishing
operation. G01 remains owner-bound: register Trusted Publishers for the five
missing npm package names, remove the legacy `NPM_TOKEN`, run the already
approved v0.6.0 npm workflow, and publish the approved crate with owner
credentials. This does not authorize v1.0.0 publication.
