# v0.6.0 公開チャネル検証（G01 自律実施分）

Date: 2026-11-30
Candidate: v0.6.0（既公開）。照合権威: GitHub Release 同梱の
`freeze-manifest.json`（schema `skill-graph/freeze-manifest/1`,
run_id 46262077529 attempt 1, ref `refs/heads/release-0-6-0`,
head_sha `28adcceb9bef3fa6c3be6f40d77574fd6a9b3255`）。

## 結果サマリ

| チャネル | 状態 | 証拠 |
|---|---|---|
| GitHub Release v0.6.0 | **PASS** | release asset 6 件（manifest, sha256sums, 4 tarball）。4 tarball の sha256 が manifest の `release` channel digest と全一致（下記再計算） |
| Homebrew tap (`rebuildup/homebrew-tap`) | **PASS** | `Formula/skill-graph.rb` version 0.6.0 の 4 sha256 が release asset 実測 digest と全一致 |
| npm `@rebuildup/skill-graph-opencode@0.6.0` | **PASS** | registry tarball の sha256 = manifest `npm-opencode` digest `bdf30e7f…`（byte-identical） |
| npm 他 5 package `@0.6.0` | **BLOCKED (owner)** | registry は 0.5.0 のみ。Trusted Publisher 登録 + `NPM_TOKEN` secret 削除 + `npm-publish.yml` dispatch が owner 操作（#398 comment 記載の手順どおり） |
| crates.io `skill-graph` | **BLOCKED (owner)** | registry は 0.5.0 のみ。`cargo publish` に crates.io token/login が必要で本ホストに credential なし。公開前検証 `verify-crate-artifact.sh` は #398 で PASS 済み（digest `95089e99…`） |
| mise (`github:` backend) | **PASS（経路確認）** | github backend は release asset を直接消費。`mise ls-remote` は `minimum_release_age` で 0.5.0/0.6.0 を隠す既知挙動（#410 / PR #459 で文書化）。asset 契約は release tarball digest 一致で担保 |
| Anthropic plugin directory | **BLOCKED (owner)** | 公式 directory への submit はアカウント・審査が必要。repo marketplace 経由の install/disable/update は #398 で実証済み |

## 再現手順

```bash
# Release assets + manifest
curl -sL https://github.com/rebuildup/skill-graph/releases/download/v0.6.0/freeze-manifest.json
curl -sL https://github.com/rebuildup/skill-graph/releases/download/v0.6.0/<asset>.tar.gz | sha256sum

# Homebrew formula
curl -s https://raw.githubusercontent.com/rebuildup/homebrew-tap/main/Formula/skill-graph.rb

# npm opencode package
url=$(npm view @rebuildup/skill-graph-opencode@0.6.0 dist.tarball)
curl -sL "$url" | sha256sum   # -> bdf30e7f4c9a4fe02b80706c7138a92d91d5ef20985cc7d11a94540d019df011
```

## 実測 digest（2026-11-30, 本ホスト）

```
fa8d326a2d544873f182571e1a0d306d2457f6dedb824d895743e138798b4e2a  skill-graph-x86_64-apple-darwin.tar.gz
0bfe893902473dbad78b6ef0cff86d552959e40fcdd9846bbfef312001625730  skill-graph-aarch64-apple-darwin.tar.gz
87a6cff463fde52b26068d0b2a839bfeccf80372981a6512e2841ff1e35fe07f  skill-graph-x86_64-unknown-linux-gnu.tar.gz
7f355a1195c08addb013305b4552d2816e33f087aa2bd440d78631f23a250baf  skill-graph-aarch64-unknown-linux-gnu.tar.gz
bdf30e7f4c9a4fe02b80706c7138a92d91d5ef20985cc7d11a94540d019df011  @rebuildup/skill-graph-opencode-0.6.0.tgz (registry)
```

Homebrew formula の 4 sha256 と上記 release tarball 4 件が一致。
manifest の `release`/`npm-opencode` channel digest とも一致。

## 未達と再開条件

G01 PASS には npm 5 package・crates.io の公開と registry/provenance
実検証が必要。いずれも owner 認証操作待ち:

1. npmjs.com で 5 package の Trusted Publisher 登録 → `NPM_TOKEN`
   secret 削除 → `npm-publish.yml` を tag=v0.6.0 /
   freeze_manifest_sha256 / ref=release-0-6-0（実 ref は #398 記載の
   手順に従う）で dispatch。
2. crates.io token で `verify-crate-artifact.sh 95089e99…` →
   `cargo publish --locked` → `verify-crates-published.sh 95089e99…`。
3. Claude plugin directory 申請（任意チャネル、契約上の必須性は
   #398 の判断に従う）。

これら完了後、registry 側 `npm view <pkg>@0.6.0 dist.attestations` /
digest 照合と `verify-crates-published.sh` の実行で G01 を閉じる。
