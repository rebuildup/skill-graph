# v1.0.0 publication record

Date: 2026-12-05. Owner approval for the release was given in the release
session; the tag, the dispatch, the publication and the `main` merge were
executed against the approved freeze manifest only.

## The published subject

| Item | Value |
| --- | --- |
| release head (frozen candidate) | `19b3cb7e853579e2f727addcb554746e87c82bc8` |
| freeze run / attempt | `47524416220` / 1（event `push`, ref `refs/heads/release-1-0-0`） |
| manifest SHA-256 | `d5d23631b36e68441ffdfc4ce0f6562ad0feba21108078156dba7d380a39511b` |
| tag | `v1.0.0` → `19b3cb7e853579e2f727addcb554746e87c82bc8` |
| `main` merge commit | `78761b86f8dd7db454dbedc9e3aae79c6744ddae` |

The freeze was verified independently before the promotion: the manifest
bytes were rehashed locally from the run's own `approved-manifest`
artifact, `scripts/verify-freeze-manifest.py` accepted it bound to run
`47524416220` attempt 1, head SHA `19b3cb7`, event `push`, ref
`refs/heads/release-1-0-0` with all five channels present and all 11
artifact digests matched, and `gh attestation verify` accepted the
bundle against the same run, ref, commit and signer workflow.

The freeze job also recorded `PASS: crate upgrade 0.5.0 -> 1.0.0`,
`PASS: npm upgrade package 0.5.0 -> 1.0.0` and the offline eval gate
(60/60, required recall 1.0, recall@3 1.0, zero forbidden hits, 6/6
negative abstentions).

## The GitHub Release

[Release v1.0.0](https://github.com/rebuildup/skill-graph/releases/tag/v1.0.0)
is published — not a draft, not a prerelease — by `release.yml` run
`47526170631`, dispatched with the tag, the freeze run id and the
approved manifest digest. Its assets are the frozen bytes:

| Asset | SHA-256 |
| --- | --- |
| `freeze-manifest.json` | `d5d23631b36e68441ffdfc4ce0f6562ad0feba21108078156dba7d380a39511b` |
| `sha256sums.txt` | `92bad0f4234b5155cddd7c842ce6bd4789e94dfb8f535a3b2e6cf6cfbd07c151` |
| `skill-graph-aarch64-apple-darwin.tar.gz` | `87f371a39332cbceb5f2ce0cbdd6ccdf0c48991125088c604b3640293d5cd47a` |
| `skill-graph-aarch64-unknown-linux-gnu.tar.gz` | `3488c52b332913666575c3ce94f8cf9ac7b4544fd02fb8712d108de0928c7a02` |
| `skill-graph-x86_64-apple-darwin.tar.gz` | `c371f2026672c3380f30f75722225653b62112cdf7ae248ffa53863206fc4ff7` |
| `skill-graph-x86_64-unknown-linux-gnu.tar.gz` | `d0b1c067bd6451784b701da1a59435315d0b9c4e19742a9bd1cf94958a6d9aa3` |

The four native tarball digests equal the ones every freeze since
`ecd6c86` produced.

## The mise and Homebrew channels

The mise GitHub backend was verified against the published release, in an
isolated `MISE_DATA_DIR` so the host's own installation is untouched:

```text
mise install github:rebuildup/skill-graph@1.0.0
→ installed 1 tool: skill-graph-x86_64-unknown-linux-gnu.tar.gz
→ skill-graph --version → skill-graph 1.0.0
```

The installed executable's SHA-256 is
`401146acd85b13768ff2a6c0955dd1fb0deeffaeb49ee7ab9202695ffb3eb588`,
the same digest the marketplace bundle records in its `SHA256SUMS` — the
release tarball and the bundled plugin binary are the same executable.

The Homebrew formula in `rebuildup/homebrew-tap` was bumped to 1.0.0
(PR #4, merge `fd71bb9e5334395562bed95ff441ef61f2aca484`). Each of the
four asset URLs was fetched from the published release and rehashed; all
four match the approved manifest:

| Asset | SHA-256 |
| --- | --- |
| `skill-graph-x86_64-apple-darwin.tar.gz` | `c371f2026672c3380f30f75722225653b62112cdf7ae248ffa53863206fc4ff7` |
| `skill-graph-aarch64-apple-darwin.tar.gz` | `87f371a39332cbceb5f2ce0cbdd6ccdf0c48991125088c604b3640293d5cd47a` |
| `skill-graph-x86_64-unknown-linux-gnu.tar.gz` | `d0b1c067bd6451784b701da1a59435315d0b9c4e19742a9bd1cf94958a6d9aa3` |
| `skill-graph-aarch64-unknown-linux-gnu.tar.gz` | `3488c52b332913666575c3ce94f8cf9ac7b4544fd02fb8712d108de0928c7a02` |

## The plugin channel

The marketplace plugins are served from the repository's default branch,
which now carries the release: `plugins/skill-graph/plugin.json` declares
version `1.0.0` and `.claude-plugin/marketplace.json` points at
`./plugins/skill-graph`. The four bundled binaries on `main` are
byte-identical to the release head's and each matches its recorded
`SHA256SUMS` entry:

| Binary | SHA-256 |
| --- | --- |
| `skill-graph-linux-x64` | `401146acd85b13768ff2a6c0955dd1fb0deeffaeb49ee7ab9202695ffb3eb588` |
| `skill-graph-linux-arm64` | `0d243862c61f6e8ce6f4da2dc2293bb779814a7c04a71004ef79b8fb41233992` |
| `skill-graph-darwin-x64` | `4f46d75b9d244d79f877e644c6fba5beb3f2e6939e439277d537bb15f329b8fa` |
| `skill-graph-darwin-arm64` | `cde0381d79c99cba8a4d25c8854e3c70c2c6e618dc8e9c306eed16767cdbb9d7` |

## The npm channel

The first dispatch of the already approved v0.6.0 promotion,
[run 47520866138](https://github.com/rebuildup/skill-graph/actions/runs/47520866138),
verified the frozen artifacts and signed the provenance statement, then
failed at `npm publish` with `EOTP` — the account's publish-time 2FA
rejects a token publish — so nothing was published. The publish path now
selects OIDC trusted publishing by default
([proof](2026-12-05-v100-publish-channels.md)).

The trusted publisher registration for the six packages is owner-only
(npm's trust endpoints require a one-time password). `npm-trusted-publisher.yml`
performs it for the packages the approved manifest names and reads every
configuration back.

## The crates.io channel

`crates-publish.yml` ran twice against the approved manifest:

- Run `47526487899` failed before any publish: the workflow passed both the
  artifact download root and the `approved-manifest` directory inside it,
  so `scripts/verify-freeze-manifest.py` rejected every artifact as
  ambiguous. Fixed by passing the download root only, as
  `npm-publish.yml` does (PR #550).
- Run `47527617200` verified the approved manifest, resolved the freeze
  run, matched all 11 artifact digests and reached the crates.io token
  exchange, which answered `No Trusted Publishing config found for
  repository rebuildup/skill-graph` — the publisher registration is a
  crates.io web-UI operation with no API, so it is owner-only. Nothing was
  published.

The crate's pre-publish identity check was verified independently: a clean
checkout of the release head packs to
`bc7e3d0d19fb581814b0a17eadb3b93ea6d748908b3547c7ab16758418abdefe`, the
crates-channel digest of the approved manifest, and a clean checkout of
the `v0.6.0` tag packs to `95089e99c6f0bf8c…`, the crates-channel digest
of the approved v0.6.0 manifest.

## Registry state

| Channel | State |
| --- | --- |
| GitHub Release v1.0.0 | published, digests match the approved manifest |
| plugin marketplace | `main` carries plugin.json 1.0.0; all four bundled binaries match their recorded `SHA256SUMS` |
| mise GitHub backend | verified — `mise install github:rebuildup/skill-graph@1.0.0` delivers a working 1.0.0 executable |
| Homebrew tap | formula bumped to 1.0.0, every asset URL fetched and rehashed against the approved manifest |
| npm | the six packages still carry only 0.0.0-stage and 0.5.0 (the opencode package additionally 0.6.0) |
| crates.io | `skill-graph` still at 0.5.0 |

The npm and crates.io publishes are pending the two owner credentials
named in the remaining-gates record.
