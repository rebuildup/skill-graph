# skill-graph

[English](README.md) · **日本語**

現在のタスクに本当に必要な Agent Skills を見つけ、エージェントの文脈へ
届けるランタイム非依存 CLI。Claude Code / Codex / OpenCode で opt-in
adapter 経由で使え、runtime の native discovery が届かないスキルも
推薦で届けられる。標準の Agent Skills 仕様は変更しない。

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
で release branch に統合済み。

## 何を測ったか、何を測っていないか

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/usage-effect-dark.svg">
    <img alt="制御された A/B で、skill-graph なし 0.621 に対し あり 2.069 の observed skill loads per session — skill 推薦注入の proxy 指標であり、標準リンク配送の測定ではない" src="assets/readme/usage-effect-light.svg" width="880">
  </picture>
</p>

Devin CLI 上の制御された A/B 実験（`swe-2-flash-medium`、両群で同一
model・同一 task・同一 corpus）で、top-3 semantic skill suggestion を
prompt prefix として注入すると、観測された `SKILL.md` load が session あたり
0.621→2.069 に増えた。58 task/群・計 116 session で load 総数は
36→120。load が 1 件以上あった session は 32.8%→89.7%、required
skill に 1 件以上到達した task は 36.5%→94.2%
（McNemar p≈2.3e-10）。

**この実験が測ったものは skill 推薦の注入である。** 上で説明した標準リンク
配送の測定ではなく、default adapter 経路の実測効果でもない。条件は狭い。
テスト用 skill corpus（skillbank）は runtime の native skill surface の外に置き、
注入は simulated prompt-prefix（注入名に解決済み `SKILL.md` パスを併記 — 現在は既定）、
指標は経路非依存の proxy — 既存 `SKILL.md` への read-like access であり、
本文取得の成功を証明するものではない。runtime が既に全スキルを surface する環境では差は
有意でなかった（OpenCode plugin on/off、n=24/群）。注入で不要 load も
増えており、証跡は両側を記録している。現製品に対する実利用の測定はまだ存在しない。
したがって、ここに示す数値を出荷する adapter 経路の効果として読むべきではない。

手法・分母・生観測・限界:
[Devin 大規模記録](docs/evidence/2026-11-29-v050-usage-effect-devin-ab-large.md)・
[Devin パイロット](docs/evidence/2026-11-29-v050-usage-effect-devin-ab.md)・
[OpenCode 記録](docs/evidence/2026-11-28-v050-usage-effect-ab.md)・
[surface 分析](docs/evidence/2026-11-28-v050-skill-surface-analysis.md)。

v1.0.0 候補自身の holdout A/B（出荷する adapter 経路）は**判定に届いて
いない**。OpenCode 群は測定不能で、Codex 群は 2 つの判定を満たさなかった
（[holdout A/B](docs/evidence/2026-12-01-v100-holdout-ab-rev2.md)）。この
実験は人工 session であり、自然実利用の測定でも合格でもない。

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
  オンメモリ処理。50–500 skills で CLI process p95 2.54–14.97ms、warm
  recommendation p95 0.16–1.13ms（synthetic corpus。process p95 は
  プロセス起動と command の所要時間の指標で、セッション全体ではない。
  [evidence](docs/evidence/2026-12-05-v100-freeze-run-47509444577.md)）。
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

使っている runtime の **plugin** として導入するのが推奨パス。plugin は
platform binary を同梱するため、CLI の別途導入は不要。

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

公開済みの npm plugin は導入できる（pin している CLI package の版も
registry に存在する）。CLI を導入して adapter を有効化する経路もある:

```bash
npm install -g @rebuildup/skill-graph
skill-graph adapter enable opencode
```

plugin に関する注意:

- Claude Code / Codex の plugin は platform binary を同梱する。OpenCode plugin は
  npm dependency として `@rebuildup/skill-graph`（binary 同梱）を導入するが、
  公開済み plugin が pin している版はまだ registry にない — 下の表を参照。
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
CLI 配布が存在する環境ではこちらが fallback になる（musl・Windows native には CLI 配布もない）。

```bash
mise use -g github:rebuildup/skill-graph@1.0.0   # GitHub Release バイナリ
npm install -g @rebuildup/skill-graph              # bun add -g / pnpm add -g も可
brew install rebuildup/tap/skill-graph             # Homebrew tap
cargo install skill-graph                          # crates.io ソースビルド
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

## 経路ごとに現在入手できる版

配布チャネルはそれぞれ別に公開されるため、版がそろっているとは限らない。
下表は 2026-12-06 に各レジストリから読み返した状態である。

| 経路 | 入ってくる版 | 備考 |
| --- | --- | --- |
| Claude Code plugin | 1.0.0 | marketplace、binary 同梱 |
| Codex plugin | 1.0.0 | marketplace、binary 同梱。更新ごとに hook trust |
| OpenCode plugin（npm） | 0.6.0 | 依存の `@rebuildup/skill-graph@0.6.0` も公開済みで導入できる。CLI + `adapter enable opencode` も使える |
| CLI（GitHub Release） | 1.0.0 | prerelease。最終受入前に公開された版なので *Latest* ではない。tag を明示して導入する |
| CLI（mise・版無指定） | 0.6.0 | prerelease は跨がれない。特定の版は `@<version>` で指定する |
| CLI（Homebrew） | 0.6.0 | `rebuildup/homebrew-tap` の formula |
| CLI（npm） | 0.6.0 | metapackage と 4 つの platform package |
| CLI（crates.io） | 0.6.0 | `cargo install skill-graph` |

## 公開状況

**v1.0.0** の成果物は公開済みである。GitHub Release（`v1.0.0`、tag
`19b3cb7`）と plugin marketplace がともにそれを配っている。ただし v1.0.0 の
最終受入はまだ開いている（[Issue #557](https://github.com/rebuildup/skill-graph/issues/557)）。
その release は受入前に公開されたため、prerelease として示されている ——
*Latest* ではなく、どの経路も現行版としてこれを推していない（Homebrew と
版無指定の mise は v0.6.0 を返す）。marketplace が配す 1.0.0 の binary は
公開済み release の byte とは別の、修正済み候補の build ✔。修正済みの build
は別の版で用意中だが、まだ公開していない。実際に手に入る版は上の表を参照
する。

この状況は公開済み成果物そのものを変えない。

公開済み tag とその byte は固定であり、release note は
[docs/release/v1.0.0.md](docs/release/v1.0.0.md) に置いた。各チャネルが
今日解決する先と、既定の推奨を最後に検証済みの配布へ戻すための変更は
[disposition plan](docs/evidence/2026-12-06-v100-disposition-plan.md) に
まとめた。

## 更新と解除

各チャネルはそれぞれの導入コマンドの再実行で更新し、各自の解除手順で削除する。

| 経路 | 更新 | 解除 |
| --- | --- | --- |
| Claude Code plugin | `claude plugin update skill-graph@rebuildup` | `claude plugin uninstall skill-graph@rebuildup` |
| Codex plugin | `codex plugin marketplace upgrade` の後に `codex plugin add skill-graph@rebuildup` | `codex plugin remove skill-graph@rebuildup` |
| OpenCode plugin | `opencode plugin update @rebuildup/skill-graph-opencode` | `opencode.json` の `plugins[]` から entry を削除して OpenCode を再起動 |
| CLI + adapter | パッケージマネージャの導入コマンドを再実行 | `skill-graph adapter disable <runtime>` のあとパッケージマネージャで uninstall |

v0.6.0 から v1.0.0 で hook と adapter の設定形式は変わっていない ✔。ただし
CLI の更新では展開済みの plugin は書き換わらないため、OpenCode の経路では
更新のたびに `skill-graph adapter enable opencode` を実行し直す ✔。`adapter
status` で現在の状態を確認できる ✔。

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
