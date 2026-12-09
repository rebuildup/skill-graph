# Development

## Requirements

- Rust stable toolchain（`rust-toolchain.toml` で固定）
- mise（タスク実行）
- Git
- Bun は補助スクリプトが必要な場合のみ使用する

## Setup

```bash
mise install
cargo fetch
mise run check
```

## Repository layout

```text
src/                 CLI とコアエンジン（cli/hook/adapter/mcp/observe/events 等）
tests/               統合テスト（core/hook/adapter/mcp/observe/contract/security/cli/detect）
contracts/v1/        公開 JSON Schema（CLI 出力・Skill Usage Event）
fixtures/skills/     テスト・評価用の最小スキル群
evals/               評価データセットとハーネス
examples/            実験用バイナリ例（x02/x03 等、install 対象外。証跡再現用に保持）
plugins/skill-graph/ Agent Plugins v1.0.0 準拠 package（plugin.json + skills/ +
                      hooks/ + bin/ shim・同梱バイナリ + Claude/Codex 向け manifest）
.agents/plugins/      Codex marketplace（marketplace.json）
.claude-plugin/       Claude Code marketplace（marketplace.json）
npm/                 @rebuildup/skill-graph npm package 群（metapackage + platform optional deps + OpenCode plugin）
docs/specs/          製品・標準・評価・互換性仕様（正本と履歴の区別は specs/README.md）
docs/adr/            設計判断記録
docs/release/        リリースノート
docs/evidence/       実測結果と再現手順
quality/             品質契約・補助設定
.agents/skills/      Agent Skills の正本（skills CLI の canonical 配置）
skills/              openclaw 向け agent view（`.agents/skills` への per-skill symlink）
.claude/skills/      Claude Code 向け agent view（同上）
.devin/skills/       Devin 向け agent view（同上）
skills-lock.json     skills CLI の導入 revision / hash 記録
```

`experiments/` は廃止した。検証済みの Claude Code 実験資産は公式入口
`plugins/skill-graph/` と adapter 系実装に置き換わっており、内容は Git
履歴（`experiments/claude-code/`）を参照する。

### Agent Skills の配置

skills CLI（vercel-labs/skills）の配置契約に従い、canonical copy は
`.agents/skills/` のみが実ファイルを持つ。`skills/`・`.claude/skills/`・
`.devin/skills/` は skills CLI の symlink install と同じ形の per-skill
symlink（例: `.claude/skills/<name>` → `../../.agents/skills/<name>`）で、
各 runtime の project skill discovery path を満たす。discovery
（`src/discovery.rs`）は symlink を辿らないため、同一 skill が複数 root
から重複発見・重複 parse されることはない。

`skills-lock.json` の `installMode` は現在 `"copy"` であり、
`bunx skills update` / `experimental_install` を実行すると agent 向け
directory が実ファイルの複製に置き換わり、`.agents/skills/` の
`keywords:` augmentation（ADR-0006）も upstream 版へ巻き戻る。
`bunx skills` 系コマンドの後は commit 前に
`python3 scripts/skills-tree.py apply` を実行して symlink と
keywords を正本へ戻す（`mise run check` も `check` で同じ不変条件を
検査する）。複製をそのまま commit しない。

## Commands

| Command | Purpose |
|---|---|
| `mise run fmt` | `cargo fmt` |
| `mise run lint` | `cargo clippy` |
| `mise run test` | `cargo test` |
| `mise run bench` | 評価・性能ハーネス |
| `mise run check` | fmt + lint + test + release 系 shell suite + `scripts/check/plugin/bin.sh`（plugin 同梱バイナリの syntax/SHA256 検査。バイナリ未同梱時は warning で通過、`PLUGIN_BIN_REQUIRED=1` で hard fail） |
| `cargo run -- search <query>` | CLI の基本検索 |
| `cargo run -- recommend <query>` | 根拠付き推薦 |

## Plugin 同梱バイナリ（#398）

`plugins/skill-graph/bin/` は Agent Plugins 配布用の payload:

- `skill-graph` — POSIX sh shim。`SKILL_GRAPH_BIN` → PATH →
  `bin/skill-graph-<os>-<arch>`（linux/darwin × x64/arm64）の順に
  実バイナリを解決する。plugin bin/ が PATH 先頭に来ても自分自身を
  skip するため再帰しない。
- `skill-graph-<os>-<arch>` — `cargo build --release --target` の
  成果物を strip したもの。`scripts/package/plugin-bin.sh <target>...`
  で構築（darwin 向けは macOS runner でネイティブ build、Linux からの
  cross は osxcross が必要）。`--sums` で `SHA256SUMS` を再生成。
- `SHA256SUMS` — commit 済みバイナリの digest。`scripts/check/plugin/bin.sh`
  が `mise run check` から呼ばれ、shim の `sh -n`・exec bit・
  checksum を検査する。バイナリ未同梱の branch では warning のみで
  通過し、`PLUGIN_BIN_REQUIRED=1` で hard fail にできる。

全 platform 分は `.github/workflows/plugin-bin.yml`
（workflow_dispatch / workflow_call）が matrix build して publish job
が bot commit で `plugins/skill-graph/bin/` に戻す。linux-x64 は
plugin-distribution PR で同梱済み。

## Release / npm publish

Release tag の指す commit は **release branch head の内容**であり、
`main` への merge commit とは限らない（#224）。`main` に未リリース
作業が残る間に patch release を切ると、tag tree と main merge tree
は乖離する — これは defect ではなく「tag = リリース対象内容の
凍結点」という convention である。tag は release branch の検証済み
head に打ち、その後 `release-x-y-z -> main` を merge commit で統合
する。公開済み tag は immutable であり、乖離の修復のために tag を
動かしてはならない。

`npm-publish.yml`（workflow_dispatch のみ）は承認済み freeze manifest
に紐づく frozen `.tgz` を dependency order で公開し、`--provenance`
で Sigstore provenance を付与する。認証は 2 経路をサポートする
（#367）:

- **npm Trusted Publishing（OIDC、推奨・v1.0.0 の正規経路）**:
  `NPM_TOKEN` secret が未設定なら、publish step は registry token
  設定を除去し、npm CLI ≥ 11.5.1 が Actions の OIDC token
  （`id-token: write`）を自動検出して publish する。workflow は
  publish 前に npm CLI / Node の下限（npm ≥ 11.5.1、Node ≥ 22.14）
  を検査する。
- **`NPM_TOKEN` fallback**: granular access token が設定されている
  場合は従来どおり token 認証で publish する。ただし publish に
  対話的 OTP を要求する 2FA 設定のアカウントでは `EOTP` で失敗する
  （v0.5.0 で実際に発生）。provenance は `--provenance` が付けるため
  token 経路でも付与されるが、OIDC 経路が spec の要求経路。

Trusted Publisher の登録は npmjs.com 上の人間作業（package 毎に
1 回、OTP が必要）。v0.6.0 の対象は 6 package
（`@rebuildup/skill-graph` meta + 4 platform
`@rebuildup/skill-graph-{linux,darwin}-{x64,arm64}` +
`@rebuildup/skill-graph-opencode` plugin、#398）で、各 package
の Settings → Trusted Publisher に以下を登録する:

| 項目 | 値 |
|---|---|
| Organization or user | `rebuildup` |
| Repository | `skill-graph` |
| Workflow filename | `npm-publish.yml` |
| Environment name | （空欄 — job は environment を使わない） |
| Allowed actions | `npm publish` のみ許可 |

登録は publish 対象 version が未公開の package にも既存 package
にも可能（v0.5.0 公開済みの package へ後付け登録できる）。ただし
npmjs.com の Trusted Publisher 設定は package が registry 上に
存在してから行う — **`@rebuildup/skill-graph-opencode` は新規
package 名のため、初回 publish だけは `NPM_TOKEN` 経路（または
手動 `npm publish`）で package を作成し、その後に Trusted
Publisher を登録する**。登録後は `NPM_TOKEN` secret を削除
（または空に）して OIDC 経路を既定にする。

### v0.6.0 publish 時の owner 作業（人間のみ可能）

1. `NPM_TOKEN` secret が設定済みであることを確認（新規
   `@rebuildup/skill-graph-opencode` の初回 publish に必要）。
2. npm-publish workflow を dispatch し、dependency order で 6
   package が publish されるのを確認（platform 4 → meta →
   opencode の順は workflow 側で固定）。
3. publish 完了後、npmjs.com で 6 package 全ての Settings →
   Trusted Publisher に上表の値を登録（各 package 1 回、OTP 必要）。
4. repository の `NPM_TOKEN` secret を削除または空にし、次回
   publish から OIDC 経路が使われることを確認する。

## Conventions

- コードとコメントは英語、内部ドキュメントと Issue は日本語。
- 新規 Python script は作らない。必要なら ADR で例外理由を記録する。
- 公開関数・モジュールには doc comment を付ける。
- 正本ドキュメントと実装がずれたら、実装を直すか Spec / ADR を先に更新する。
