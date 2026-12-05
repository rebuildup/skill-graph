# skill-graph

[English](README.md) · **日本語**

現在のタスクに本当に必要な Agent Skills を見つけ、エージェントの文脈へ
届けるランタイム非依存 CLI。Claude Code / Codex / OpenCode で opt-in
adapter 経由で使え、runtime の native discovery が届かないスキルも
推薦で届けられる。標準の Agent Skills 仕様は変更しない。

## 実測: observed skill loads/session +233%

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/usage-effect-dark.svg">
    <img alt="observed skill loads per session が +233% — skill-graph なし 0.621 に対し あり 2.069（Devin A/B、各群 58 task・計 116 session、simulated prompt-prefix、proxy 指標）" src="assets/readme/usage-effect-light.svg" width="880">
  </picture>
</p>

実ランタイム A/B 実験（Devin CLI、`swe-2-flash-medium`、両群で同一
model・同一 task・同一 corpus）で、top-3 semantic skill suggestion を simulated prompt
prefix として注入すると、観測された `SKILL.md` load が session あたり
0.621→2.069 に増えた。58 task/群・計 116 session で load 総数は
36→120。load が 1 件以上あった session は 32.8%→89.7%、required
skill に 1 件以上到達した task は 36.5%→94.2%
（McNemar p≈2.3e-10）。

この数値を引用する前に条件を確認してほしい。テスト用 skill corpus
（skillbank）は runtime の native skill surface の外に置き、注入は simulated prompt-prefix
（注入名に解決済み `SKILL.md` パスを併記 — 現在は既定）、指標は
経路非依存の proxy — 既存 `SKILL.md` への read-like access であり、
本文取得の成功を証明するものではない。これは **default adapter 経路の
実測効果でも #534 の direct-link 完全性の計測でもない**。runtime が既に全スキルを surface する環境では差は
有意でなかった（OpenCode plugin on/off、n=24/群）。注入で不要 load も
増えており、証跡は両側を記録している。手法・分母・生観測・限界:
[Devin 大規模記録](docs/evidence/2026-11-29-v050-usage-effect-devin-ab-large.md)・
[Devin パイロット](docs/evidence/2026-11-29-v050-usage-effect-devin-ab.md)・
[OpenCode 記録](docs/evidence/2026-11-28-v050-usage-effect-ab.md)・
[surface 分析](docs/evidence/2026-11-28-v050-skill-surface-analysis.md)。

## 課題: スキルは入れたのに使われない

Agent Skills を導入しても、今回のタスクに必要な skill と文書内の標準 link に
気づけなければ、関連情報へ到達できない。corpus が増えるほど必要な情報を
見落としやすくなる。

skill-graph は prompt 時に最大3件の意味検索 skill candidate と、選択された
source の標準 Markdown link を別枠で届ける。agent-facing hook/plugin は最大8 page・
周辺の説明文と継続案内を含む context 全体で192 KiB以内に収まるよう自動継続し、source 単位の上限に達した場合は件数と正確な
cursor または先頭からの再実行 command を示す。OpenCode は同じ context assembly 内の複数 entry を合算し、延期した entry を次回へ残して通知する。CLI/MCP は明示的な page API を提供し、
`next_cursor` がなくなるまで続けられる。skill や通常 Markdown 文書の読込後も、
runtime が返した本文に同じ契約を適用する。単一 edge が安全な context 上限を超える
場合は不完了を明示し、全件提示を装わない。外部 link は取得せず、参照提示を
skill load / 適用と混同しない。

標準リンク契約は [Issue #534](https://github.com/rebuildup/skill-graph/issues/534)
で定義し、最初の実装を [PR #535](https://github.com/rebuildup/skill-graph/pull/535)
で release branch に統合済み。v1.0.0 candidate では agent-facing delivery が
bounded page を自動継続する。現行の公開リリース表記は v0.6.0 であり、
ここで説明する v1.0.0 candidate はまだ公開していない。

## 仕組み

```text
prompt → skill-graph recommend → skill candidate + bounded direct links and continuation
        → agent が skill/document を読む → skill_load/document_read event
        → 読んだ source の direct link を継続付きで推薦
```

- **fail-open**: バイナリ不在・内部エラーでもセッションをブロックしない。
  壊れた hook が残っても runtime の通常動作は妨げない。
- **プライバシー**: prompt は SHA-256 hash のみ保存。会話本文・コマンド・
  tool response は永続化しない。
- **常駐しない**: daemon・キャッシュ・インデックスを持たず、呼び出しごとの
  オンメモリ処理。500 skills で process p95 ≈ 17ms（synthetic corpus。
  [evidence](docs/evidence/2026-11-27-v050-readme-perf-eval.md)）。
- **推薦品質**: オフライン評価セット（60 cases、synthetic corpus）で
  required recall@3 = 54/54、forbidden hit 0、ネガティブ 6 件は全て棄権。
  実利用効果とは別のランキング指標として区別する。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/architecture-dark.svg">
    <img alt="推薦がエージェントへ届く流れ: prompt → hook → インメモリ graph → 最大3 skill候補と選択文書の全 direct link。daemon・DB・index・常駐プロセスなし" src="assets/readme/architecture-light.svg" width="880">
  </picture>
</p>

## Quick start

使っている runtime の **plugin** として導入するのが推奨パス。
plugin package は **v0.6.0** で公開済み:

**Claude Code**

```bash
claude plugin marketplace add rebuildup/skill-graph
claude plugin install skill-graph@rebuildup
```

**Codex**

```bash
codex plugin marketplace add rebuildup/skill-graph --sparse .agents/plugins --sparse plugins/skill-graph
codex plugin add skill-graph@rebuildup
```

**OpenCode**

```bash
opencode plugin add @rebuildup/skill-graph-opencode
```

（または `opencode.json` / `opencode.jsonc` の `plugins[]` に
`"@rebuildup/skill-graph-opencode"` を追加）

plugin に関する注意:

- Claude Code / Codex の plugin は platform binary を同梱するため、
  CLI の別途インストールは不要。OpenCode plugin は npm dependency
  として `@rebuildup/skill-graph`（binary 同梱）を導入する。
- **Codex**: plugin 更新時は hook の trust が再審査される。更新後に
  Codex TUI の `/hooks` で再度 approve する。
- 対応プラットフォーム: Linux x86_64/ARM64（glibc 2.39+、WSL2 含む）と
  macOS 15+（x86_64/ARM64）。Windows は WSL2 経由。musl・Windows
  native は全配布チャネル（plugin 同梱 binary・npm/mise/brew package
  を含む）の対象外 — WSL2/Linux/macOS 内で利用する。
  詳細と最低バージョンは
  [docs/install.md](docs/install.md#対応プラットフォームと最低バージョン)。
- **OpenCode**: 注入名には解決済み `SKILL.md` パスが既定で併記される。
  skill 名のみにするには `SKILL_GRAPH_INJECT_PATHS=0 opencode`。

### 代替: CLI + adapter

MCP server・`observe` 指標・スクリプト利用には CLI が必要で、
CLI 配布が存在する環境ではこちらが fallback になる（musl・Windows native には CLI 配布もない）。現在の公開版は
**v0.6.0**:

```bash
mise use -g github:rebuildup/skill-graph   # 推奨。GitHub Release バイナリ
npm install -g @rebuildup/skill-graph      # bun add -g / pnpm add -g も可
brew install rebuildup/tap/skill-graph     # Homebrew tap
cargo install skill-graph                  # crates.io ソースビルド
```

注意: mise は公開 24 時間未満の release を `latest` / バージョン無指定の
解決と `ls-remote` / `latest` 一覧から隠す（内蔵の
`minimum_release_age` cooldown）。公開直後の版は `@<version>` で明示指定する。

使う runtime の adapter を有効化する（すべて opt-in）:

```bash
skill-graph adapter enable claude-code    # codex / opencode も同様
skill-graph adapter status claude-code    # enabled を確認
skill-graph recommend "fix the failing test" --format json   # 動作確認
```

`adapter enable` は runtime 自身の設定ファイル（Claude Code
`settings.json`、Codex `hooks.json`、OpenCode `opencode.json`）へ
絶対パスで冪等に hook/plugin を追記する。`adapter disable` は追加分のみ
除去する。

runtime 別の注意:

- **Codex**: 有効化後、Codex TUI の `/hooks` で新しい hook を一度
  trust する（ユーザー操作）。
- **OpenCode**: `adapter enable opencode` は同じ plugin ソースを
  ローカルへ展開する。npm package が plugin-first の同等経路。

plugin の解除は各 runtime の plugin 管理（`claude plugin`、
`codex plugin`、または `opencode.json` の `plugins[]` から削除して
再起動）で行う。CLI 経路は `skill-graph adapter disable <runtime>` の
あと各パッケージマネージャで uninstall する。更新・完全削除・
v0.3.x からの移行は
[docs/install.md](docs/install.md#update--uninstall) を参照。

## その他のインターフェース

- **MCP server** — `skill-graph mcp` が `recommend` / `references` / `discover` /
  `resolve` を read-only の stdio tool として公開する（ADR-0005）。
  Claude Code / Codex / OpenCode 各クライアントの設定例は
  [docs/install.md](docs/install.md#mcp-server)。
- **CLI** — `discover`、`search`、`recommend`、`references`、`deps`、`related`、
  `resolve`、`hook`、`detect`、`observe`、`adapter`、`bench`、`perf`。
  [CLI リファレンス](docs/install.md#cli-リファレンス)を参照。
- **観測** — `skill-graph observe <transcript> --summary` が append-only
  のイベントログから runtime 別の funnel 指標（delivery・conversion・
  unnecessary load）を算出する。

## Documents

- [docs/install.md](docs/install.md) — 導入・CLI・adapter・privacy・制限
- [docs/evidence/](docs/evidence/) — 性能・推薦品質・実利用効果の実測記録
- [docs/specs/](docs/specs/) — 仕様・評価枠組み
- [docs/adr/](docs/adr/) — 設計判断

開発者向け: [AGENTS.md](AGENTS.md)（開発契約）、品質ゲート
`mise run check`。
