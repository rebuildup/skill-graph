# v1.0.0 version and disposition plan — a proposal, not an execution

Date: 2026-12-06. Authority: [#557](https://github.com/rebuildup/skill-graph/issues/557).

The v1.0.0 GitHub Release was published while the final acceptance was
unestablished. This record states what that leaves public, what each
consumer actually receives, and what the owner can decide. **Nothing here
has been executed.** Every change listed is an external state change and
needs the owner's explicit approval.

## 1. The immutable facts

| Fact | Value |
| --- | --- |
| Published tag | `v1.0.0` → `19b3cb7e853579e2f727addcb554746e87c82bc8` |
| Published manifest | `d5d23631b36e68441ffdfc4ce0f6562ad0feba21108078156dba7d380a39511b` |
| Published assets | 4 native tarballs, `sha256sums.txt`, `freeze-manifest.json` |
| The bytes | fixed; no re-tag, no byte replacement, no yank, no unpublish is proposed |
| The closure candidate | a later commit; its crate and OpenCode npm archive differ from the published candidate's, and its documentation is corrected |
| The final acceptance | not established — the closure gate denies |

The published tag cannot be withdrawn. What can be withdrawn is the
**recommendation**: which version each channel points a user at by
default, and how the premature release is described.

## 2. What each consumer receives today

Read back from the registries, the release list, the tap, the mise
backend and the repositories themselves on 2026-12-06:

| Consumer | Resolves to | Default? | Verified how |
| --- | --- | --- | --- |
| GitHub "Latest" release | **v1.0.0** (marked *Latest*, not a prerelease) | yes — `gh release download` and the releases page follow it | `gh release list`: the *Latest* badge sits on v1.0.0 |
| Homebrew (`rebuildup/tap`) | **1.0.0** | yes | the formula's `version` and four asset digests |
| mise `github:` backend, unversioned | **0.6.0** | yes | `mise ls-remote` lists up to 0.6.0 and reports "1 newer release hidden by minimum_release_age" |
| mise `github:` backend, `@1.0.0` | 1.0.0 | only when asked for | installed and ran: `skill-graph 1.0.0` |
| mise `github:` backend, `@0.6.0` | 0.6.0 | only when asked for | installed and ran: `skill-graph 0.6.0` — the rollback route is tested, not promised |
| npm `@rebuildup/skill-graph` | **0.5.0** (`latest`) | yes | `npm view … dist-tags` |
| npm `@rebuildup/skill-graph-opencode` | 0.6.0, which pins an absent CLI package | yes, and **broken** | `npm view …@0.6.0 dependencies` |
| crates.io `skill-graph` | **0.5.0** | yes | the crates.io API |
| Plugin marketplace (Claude Code, Codex) | plugin.json **1.0.0** from `main` | yes | `main`'s plugin manifest and the four bundled binary digests |
| `pc-setup` mise lock | **0.6.0** | yes, until its update-train bot reconciles | the committed lock entry |

Two of these are time-dependent: mise hides releases younger than its
24-hour `minimum_release_age`, so v1.0.0 enters the unversioned
resolution roughly 2026-12-06 13:42 UTC; `pc-setup`'s update-train
workflow asks for `latest`, so its next reconciliation would move the
skill-graph pin from 0.6.0 to 1.0.0 once that happens.

## 3. The proposal

The rule the owner set is that v1.0.0 is the completed final product,
so the premature release must not be what users are pointed at by
default, and the last actually usable verified distribution must be the
default instead.

| # | Change | Effect | Cost / risk |
| --- | --- | --- | --- |
| 1 | Mark the published `v1.0.0` release as a **prerelease** | GitHub's *Latest* moves back to v0.6.0; the release stays published with its bytes and becomes the release a final candidate will succeed | the release body still needs updating separately (see #3); a prerelease badge is visible |
| 2 | Move the Homebrew formula back to **v0.6.0** | `brew install rebuildup/tap/skill-graph` gives the last accepted release | the v1.0.0 assets are unreachable through brew until the final release; the formula's digests must be the v0.6.0 ones |
| 3 | Update the published release body to the corrected notes | the release page stops presenting v1.0.0 as complete and carries the corrected install commands and the per-channel table | `gh release edit v1.0.0 --notes-file docs/release/v1.0.0.md`; the body is an external artifact |
| 4 | Keep the plugin marketplace on **1.0.0** | Claude Code and Codex users keep the current plugin | it is the unaccepted candidate; the alternative is reverting `plugin.json` on `main` to 0.6.0, which contradicts the release branch and would need its own freeze |
| 5 | Leave `pc-setup` alone until the final release | the lock keeps 0.6.0 | its update-train bot will move the pin to 1.0.0 once mise stops hiding it — either accept that, or the owner pins it |
| 6 | Publish the **v0.6.0 registry recovery** separately from the final release | the five missing CLI packages and the crate appear, and the OpenCode npm route works again | needs the npm trusted-publisher registration and a crates.io credential; the publish order is v0.6.0 then v1.0.0 so `latest` never moves backwards |
| 7 | Publish **v1.0.0** only after the closure is complete | the final release is the completed product | needs the closure gate to pass, i.e. the owner actions, the G conditions and the natural-use observation |

Nothing in 1–3 requires a new build, a new tag or a new freeze: they
change what users are pointed at and how the release is described, not
what was published.

## 4. What is not proposed

- No re-tag of `v1.0.0`, no replacement of its bytes, no yank, no
  unpublish, no deletion of the release.
- No publish of the closure candidate's manifest under the v1.0.0 name:
  the closure candidate's crate and OpenCode npm archive differ from the
  published candidate's, and its documentation is corrected. It is a
  different artifact and gets its own version decision.
- No rollback offered through an untested resolver: the only rollback
  routes named here are the ones that were installed and run in this
  session — `mise install github:rebuildup/skill-graph@0.6.0` (verified,
  `skill-graph 0.6.0`) and the npm/crates versions that are actually
  published.

## 5. The decisions, in the order they unblock each other

1. **Approve or decline 1–3** (the recommendation withdrawal). This is
   the visible part of the premature release.
2. **Do the v0.6.0 registry recovery** (6): the npm trusted-publisher
   registration for the six packages through the official `npm trust`
   CLI, a crates.io credential, then the two publish dispatches in the
   v0.6.0 → v1.0.0 order. This is separately approved work — it
   restores an already approved release and is deliberately separate
   from the final release.
3. **Close the closure** so the final publication can happen: the
   remaining owner decisions, the G conditions and the natural-use
   observation.
4. **Then publish v1.0.0** (7) and integrate `main`.
