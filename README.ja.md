# skill-graph

**必要な知識を、必要になったときに開発エージェントへ届ける。**

[English](README.md) · [導入ガイド](docs/install.md) · [検証記録](docs/evidence/)

skill-graph は Agent Skills と通常の Markdown 文書を、エージェントの作業に接続するツールです。タスク開始時に関連するスキルを推薦し、作業中に読まれた文書から標準リンクを届けます。独自のスキル形式・Embedding・データベース・常駐サービスは不要です。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/architecture-dark.svg">
    <img alt="タスク → スキル推薦 → 文書の読み込み → 標準Markdownリンクと継続取得" src="assets/readme/architecture-light.svg" width="880">
  </picture>
</p>

## なぜ skill-graph が必要なのか

スキルをインストールしても、エージェントが必要なスキルを読むとは限りません。プロジェクトに蓄積された仕様書や設計判断も、タスクの文脈に届かないことがあります。

- **タスク開始時:** 関連するインストール済みスキルを見つけ、パスと直接参照を提示します。
- **作業中:** 対応するツールが返したスキルや Markdown 文書を起点に、その標準リンクを推薦します。通常文書や未解決リンクも対象です。

リンクは参照であり、強制的なスキル読み込みではありません。既存の権限・ツールを維持し、長い参照集合はページと継続取得で扱います。[標準リンクの仕様](docs/specs/standard-link-recommendation.md)を参照してください。

例えばパネルの実装を依頼した際、デザインスキルがレイアウト仕様とアクセシビリティガイドをリンクしていれば、関連スキルの推薦から両文書への到達につながります。独自依存宣言は不要です。

### 実セッションの样子

以下は WSL2 開発機での実セッションです ✔。runtime が実行した hook の出力 ✔ と
agent の実際の回答 ✔ をそのまま載せます ✔。パスは短縮 ✔。再現した Dolly ✔
（模拟 UI ではない ✔）。

```text
$ claude -p "List the top-level files of this repository and state what each one is for. Do not change anything."

# UserPromptSubmit hook（runtime が実行したそのまま）:
{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"skill-graph: skills relevant to this task — code-review (…/code-review/SKILL.md), github-delivery (…/github-delivery/SKILL.md), writing-discipline (…/writing-discipline/SKILL.md). Read the matching SKILL.md files if the task needs them. Direct Markdown references: … Delivered all 10 references."}}

# agent の回答:
| File | Purpose |
| --- | --- |
| README.md | English product README: what skill-graph is, the install route per runtime, the links to the guide and the evidence. |
| Cargo.toml | Rust crate manifest (v1.0.1): dependencies, the publish set, dev/test profiles. |

# その/events ログ:
sessions 9 / prompt submits 10 / recommendations 9 / document reads 43
reference recommendations 14 / delivered reference edges 390 / remaining 0
emitted 5 (delivery 55.6%) / skill loads 2 (conversion 20%) / unnecessary loads 0
```

macOS の同じ経路 ✔（plugin ではなく managed adapter ✔）では prompt submit 4 ✔、
recommendation 4 ✔、skill load 1 ✔ を記録し ✔、エラーはなかった ✔。

そのセッションが実行した binary は ✔、machine 自身の setup 経路で導入し ✔、
承認した freeze manifest と照合 ✔ したリリース候補です ✔。

| 機械 | 候補の binary | sha256 |
| --- | --- | --- |
| macOS 27.2.1 (arm64) | `~/.local/state/pc-setup/skill-graph-candidate/1.0.1/skill-graph` | `a379805f040661efdf78fbb9e0b9e1f008913a3170dc55a67e1a8845dd744f7f` |
| WSL2 (x86_64) | `~/.local/state/pc-setup/skill-graph-candidate/1.0.1/skill-graph` | `984a5fcd434734eb8d1272c1cdb58a26740b0f998f1d9b750234f951d2d38faa` |

setup と更新をもう一度走らせても ✔、登録は同じ候補を指したまま ✔、drift も
backup の追加も 없고 ✔、hook は答え続けます ✔。
[実機障害とその解消](docs/evidence/2026-12-07-v100-real-environment-incidents.md)に
コマンド ✔・digest ✔・修正前後の記録 ✔ を残しています ✔。

## 導入

runtime ごとに **1つの経路**を選択します。通常はプラグインが最短です。ソフトウェア導入とhookを個別に管理する環境ではCLIとadapterを利用できます。

| Runtime | 導入 |
| --- | --- |
| Claude Code | `claude plugin marketplace add rebuildup/skill-graph` → `claude plugin install skill-graph@rebuildup` |
| Codex | `codex plugin marketplace add rebuildup/skill-graph --sparse .agents/plugins --sparse plugins/skill-graph` → `codex plugin add skill-graph@rebuildup` |
| OpenCode | `opencode plugin add @rebuildup/skill-graph-opencode` |

Codexでは導入・hook定義変更後に `/hooks` から信頼確認が必要です。対応版や個別手順は[導入ガイド](docs/install.md)へ。

### CLI・管理された開発環境

いずれか1つのパッケージマネージャーで安定版を導入します。

```sh
mise use -g github:rebuildup/skill-graph
# 代替: npm install -g @rebuildup/skill-graph
# brew install rebuildup/tap/skill-graph
# cargo install skill-graph
```

対象runtimeでプラグインを既に使っていない場合のみadapterを有効にします。

```sh
skill-graph adapter enable codex
skill-graph adapter status codex
```

対象には `claude-code`、`opencode` も指定できます。Herdrのような常時稼働するセッションランチャーでは、ログインシェルだけでなく起動されたエージェントの環境で実行ファイルを解決できる必要があります。pc-setup/dotfilesとの管理統合は [#600](https://github.com/rebuildup/skill-graph/issues/600) で検証中です。

対応環境: Linux x64/ARM64（glibc 2.39+、WSL2を含む）、macOS 15+ x64/ARM64。Windows native・muslは配布対象外です。

## 利用

普段のエージェントセッションでプロジェクトの作業を開始します。専用のプロンプト構文は不要です。

CLIで明示的に確認する場合は、プロジェクトディレクトリから次を実行します。

```sh
skill-graph discover
skill-graph recommend "fix the failing test" --format json
skill-graph references --skill <installed-skill-name>
```

最後の引数は発見済みスキル名に置き換えます。CLI・read-only MCPも同じ推薦・参照機能を提供します。[CLIリファレンス](docs/install.md)にroots・出力形式・継続取得の詳細があります。

## 検証結果と限界

60ケースのオフライン評価では必要スキルのrecall@3 54/54、禁止hit 0、負例6/6棄権を記録しました。過去のDevin A/B（各群58タスク）の0.621対2.069 skill loads/sessionは、模擬prompt-prefixによる限定的なproxy指標です。標準リンク配送や既定adapterの効果を表すものではありません。後の通常レビュー2セッションではdelivery 100%、conversion 1/4、不要load 0でしたが、標本は小さく、観測対象buildの結果であり一般的な効果は断定できません。

[評価方法・限界](docs/evidence/v1.0.0-proof-index.md) · [制御A/B](docs/evidence/2026-11-29-v050-usage-effect-devin-ab-large.md)

## 更新・トラブルシューティング

更新・解除には導入時の経路を使用します。同一runtimeでプラグインとCLI adapterを併用しません。CLI更新時には展開済みOpenCode adapterを更新し、Codex hook変更時には信頼を再確認します。

hookが終了コード127を返す場合、そのコマンドが指すファイルが存在しません ✔。
多くの原因是、古い版の登録が残っていることです ✔。`skill-graph adapter status
<runtime>` は `legacy v0.3.x entries present` を報告し ✔、使う binary を
示します ✔。`skill-graph adapter enable <runtime>` で登録を移行 ✔ して、
解決される binary を確認してください ✔。別シェルでの実行成功は Herdr 経由の
動作証明ではありません ✔。別の hook を追加する前に既存登録と信頼設定を確認し ✔、
無関係な hook を無効化したり信頼を迂回したりしてエラーを隠さないでください ✔。

もう一方の根本原因は machine 側です ✔。パッケージマネージャの希望状態を上回る
古い binary ✔（ローカル override ✔）は runtime からは見えません ✔ — hook が
指すのはパスだけだからです ✔。更新のたびに、登録が指す binary とその版を
確認してください ✔。

[更新・解除・詳細診断](docs/install.md)

## 公開状況

安定版CLIとOpenCodeのnpm配布はv0.6.0です。Claude Code/Codex marketplaceのmainは修正後の1.0.0 buildを配布していますが、旧GitHub v1.0.0はprereleaseです。v1.0.1候補はまだ公開していません。旧タグの成果物とは区別してください。[リリースノート](docs/release/v1.0.1.md) · [Releases](https://github.com/rebuildup/skill-graph/releases)

## 開発

[仕様](docs/specs/) · [設計判断](docs/adr/) · [開発契約](AGENTS.md)

ライセンス: [MIT](LICENSE)。
