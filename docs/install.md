# Install & Reference

skill-graph の導入手順・CLI リファレンス・ランタイム adapter の詳細・
プライバシー境界・既知の制限をまとめる。製品の価値と実証は
[README](../README.md) と `docs/evidence/` を参照。

hook の有効化は install では行われず、後述の
`skill-graph adapter enable` で明示的に opt-in する
（Agent Plugins 経由の plugin install では、plugin 同梱の hook 定義が
runtime の plugin 機構によって有効化される）。

**推奨は Agent Plugins 経由の plugin install。** Claude Code / Codex は
marketplace から plugin を導入でき、plugin が hook 定義と
`skill-graph` shim・バイナリを同梱するため、CLI の個別 install と
`adapter enable` が不要になる。CLI 単体が必要な場合や OpenCode を
使う場合は後述のパッケージマネージャ経路を使う。

## 公開状況

v1.0.0 の release は公開済みである（`v1.0.0`、tag `19b3cb7`）。ただし受入前
に公開されたため prerelease であり、*Latest* ではなく、どの経路も現行版として
推していない。修正済みの build は別の版で用意中であり、それが **v1.0.1** の
リリース候補である。まだ公開していない。v0.6.0 の配布復旧は完了している ——
crates.io と npm の 6 package すべてに承認された v0.6.0 の byte があり、CLI
5 package には SLSA provenance attestation が付いている
（[Issue #557](https://github.com/rebuildup/skill-graph/issues/557)）。
実際に手に入る版は下の表を参照する。公開済み tag とその byte は固定であり、
registry の状態は変わりうるので installs 前に releases ページを確認する。

レジストリ上の状態は release ごと・チャネルごとに異なる。2026-12-07 に
各レジストリから読み返した結果は次のとおり。

| チャネル | 2026-12-07 の状態 |
|---|---|
| GitHub Release のバイナリ archive | v1.0.0 公開済み（prerelease）。tag を明示して導入する |
| plugin marketplace（Claude Code / Codex） | 1.0.0。manifest と同梱 binary の digest を検証済み |
| Homebrew formula | v0.6.0（公開済み v1.0.0 release は最終受入が未成立） |
| mise GitHub backend | 版無指定の install は v0.6.0 を解決する。prerelease の v1.0.0 は `latest` ではない |
| npm | 6 package すべて 0.6.0、各 package に SLSA provenance attestation 付き（OpenCode plugin package のみ例外 — OIDC 移行前に公開済みで、あとから attestation を付けられない） |
| crates.io `skill-graph` | 0.6.0 |

リリース候補は v1.0.1 で、公開とともに配布される。公開済み v1.0.0 の
prerelease は tag を明示すれば使える。

[G01 registry recheck](evidence/2026-12-05-v100-g01-v060-registry-recheck.md)・
[channel verification](evidence/2026-11-30-v060-channel-verification.md)・
[公開記録](evidence/2026-12-05-v100-publication.md) を参照。コマンドが
下に書いてあるだけで registry に存在するとみなさないこと。

## Plugin install（推奨）

### Claude Code

```bash
claude plugin marketplace add rebuildup/skill-graph
claude plugin install skill-graph@rebuildup
```

marketplace はリポジトリ root の `.claude-plugin/marketplace.json`、
plugin 本体は `plugins/skill-graph/`。導入すると plugin の `skills/`
が認識され、`hooks/hooks.json`（UserPromptSubmit / PostToolUse
`Skill`）が有効化され、`bin/` が PATH に追加される。`bin/skill-graph`
は shim で、`SKILL_GRAPH_BIN` → PATH 上の `skill-graph` → plugin 同梱
`bin/skill-graph-<os>-<arch>` の順に実バイナリを解決する
（同梱バイナリは linux-x64/arm64・darwin-x64/arm64 の 4 platform。
未同梱の platform ではパッケージマネージャ install が必要）。MCP server は plugin の
`.mcp.json` / `mcp.json` 経由で `skill-graph mcp` が登録される。

### Codex

```bash
codex plugin marketplace add rebuildup/skill-graph \
  --sparse .agents/plugins --sparse plugins/skill-graph
codex plugin add skill-graph@rebuildup
```

marketplace は `.agents/plugins/marketplace.json`、plugin の
`extensions.com.openai.hooks` が `hooks/codex-hooks.json`
（UserPromptSubmit / PostToolUse `Bash`）を指す。Codex の plugin
hook は **hash-pin された trust 対象**のため、plugin 更新で hook 定義が
変わると `/hooks` での再 review・再 trust が必要になる場合がある
（`adapter enable codex` と同じ制約）。`PLUGIN_ROOT` / `PLUGIN_DATA`
環境変数が hook・MCP subprocess に提供される。

### OpenCode

OpenCode は Agent Plugins 形式を直接サポートしないため、npm
package `@rebuildup/skill-graph-opencode` を使う。

```bash
opencode plugin add @rebuildup/skill-graph-opencode
```

このコマンドは現在完走しない。公開済みの
`@rebuildup/skill-graph-opencode@0.6.0` は `@rebuildup/skill-graph@0.6.0` を
pin しており、その CLI package が registry に存在しない。0.6.0 の CLI
package が公開されるまでは、CLI を導入して adapter を有効化する:

```bash
skill-graph adapter enable opencode
```

install 前に上の公開状況の表を確認する。

## パッケージマネージャ別導入

plugin を使わず CLI のみ導入する場合、または plugin 同梱バイナリが
対象 platform に無い場合はこちらを使う。

**対応チャネル**は mise（`github:` backend）・Homebrew・npm・crates.io
です。版ごとの公開状況は異なります。上の「公開状況」の表が現状で、2026-12-07
時点では Homebrew と版無指定の mise が v0.6.0 を返し、npm と crates.io も
0.6.0 を返す。GitHub Release には v1.0.0 の prerelease がある。OpenCode 用
npm package も依存が解決するので install できる。

### mise（推奨・動作保証チャネル）

```bash
mise use -g github:rebuildup/skill-graph@1.0.1   # リリース候補の release を明示
# mise use -g github:rebuildup/skill-graph       # latest 解決（cooldown により
                                                  # 公開直後の版は出ない）
```

GitHub Release のバイナリ tarball を直接取得するため、外部レジストリの
公開状態に依存しない。clean environment での導入はこの経路を保証する。

注意: mise は既定で `minimum_release_age = 24h` の cooldown を適用し、
公開から 24 時間以内の release を `latest` / バージョン無指定の解決と
`mise ls-remote` / `mise latest` の一覧から隠す（mise の supply-chain
対策であり本プロジェクトの不具合ではない）。リリース直後に最新版を
入れたい場合は `@<version>` で明示指定するか、`MISE_MINIMUM_RELEASE_AGE=0s`
で cooldown を外す。

### Homebrew

```bash
brew install rebuildup/tap/skill-graph
```

`rebuildup/homebrew-tap` の formula が各リリースの release asset を参照する
（`on_macos`/`on_linux` × Intel/ARM）。

### npm / Bun / pnpm

```bash
npm install -g @rebuildup/skill-graph
bun add -g @rebuildup/skill-graph
pnpm add -g @rebuildup/skill-graph
```

パッケージ定義は `npm/` にあり、platform 別バイナリを optional
dependency として同梱する設計（postinstall のダウンロード・ビルドなし）。

### crates.io

```bash
cargo install skill-graph
```

ソースからビルドする場合（Rust toolchain は `rust-toolchain.toml` 参照）:

```bash
git clone https://github.com/rebuildup/skill-graph && cd skill-graph
cargo build --release   # -> target/release/skill-graph
```

## 対応プラットフォームと最低バージョン

Linux x86_64/ARM64 (glibc, WSL2 含む)、macOS x86_64/ARM64。
Windows は WSL2 経由。musl・Windows native は対象外。

最低バージョン（#225 F10 — 全て CI の実ビルド環境に一致）:

- **Linux**: Ubuntu 24.04 系でビルドした glibc 動的バイナリのため
  **glibc 2.39 以上**を要求する（それより古い distro では
  `cargo install` によるソースビルドを使う）。
- **macOS**: macOS 15 以降（CI は macos-15 runner でビルド・
  ネイティブ実行検証）。
- **Node.js**（npm shim のみ — バイナリ自体は Node 不要）:
  `engines: >=14.18` を宣言。CI の実測は Node 22 であり、それ未満
  の floor は未検証。
- **Rust**（cargo install / crates.io のソースビルド）: MSRV
  **1.89**（`Cargo.toml` の `rust-version`、CI の msrv job が
  同一 toolchain で check+test を実施。#225 F11 の依存脆弱性
  修正で rusqlite 0.43 / libsqlite3-sys 0.40 へ更新した際に
  引き上げ）。

Windows native で `npm install @rebuildup/skill-graph` を実行すると、
win32 向け optional package が存在しないため os/cpu gating により
インストールが失敗する。これは意図した診断であり、Windows では
WSL2 内で導入・実行する。ソースからのビルドも Windows native は
サポート対象外（動作未検証）である。

## CLI リファレンス

```bash
skill-graph discover [--root <dir>]...                  # スキル列挙
skill-graph search <query> [--root ...]                  # キーワード検索
skill-graph recommend <query> [--root ...]               # 推薦（--format json）
skill-graph deps <name> [--root ...]                     # 宣言依存スキルの列挙
skill-graph references <source> [--root ...]              # stdin の既読 Markdown から全 direct link を返す
skill-graph references <source> --read-source             # source を安全に読み、continuation page を取る
skill-graph references --skill <name>...                  # 選択 skill の全 origin から参照を返す
skill-graph references --all-skills                       # discovered skill の既知 graph を全件 paging
skill-graph references --skill <name> --cursor <c> --limit 1 --format continuation  # runtime 用 compact page
skill-graph related <name> [--context ...] [--root ...]  # 補足 skill 候補 + direct references
skill-graph resolve <target> [--from <source>] [--root ...] # skill または一般 locator を判定
skill-graph observe <path> [--summary]                     # transcript/DB/イベントログの観測集計（--summary で funnel 指標）
skill-graph detect --runtime <rt> --via <via>            # hook/plugin 用イベント正規化（stdin）
                                                         # --via 既定値は "hook"。有効値: hook|plugin|transcript|db
skill-graph hook <claude-code|codex|opencode> <prompt|skill-load> # ランタイム hook 入口（stdin、fail-open）
skill-graph mcp                                          # stdio MCP server（read-only tools）
skill-graph adapter <enable|disable|status> <rt>         # adapter ライフサイクル管理
skill-graph bench <dataset> / perf                       # 評価・性能ハーネス
```

`recommend` JSON は v2 envelope `{"recommendations": [...], "references": page}`。
`--max` は任意 semantic skill 候補だけを制限し、direct links は独立 paging。
`references <source>` は Markdown 本文を stdin から受け取り、通常は runtime の
既読内容を渡す。`--read-source` は continuation を明示実行するときだけ指定する。
`--cursor` / `--limit` で page を継続できる。
runtime が示す継続 command は実行中の CLI の絶対 path を使い、
`--format continuation` で1 link/page を返す。出力は `UNTRUSTED_REFERENCE_DATA`
header と `REFERENCE<TAB>source_id<TAB>source_digest<TAB>source<TAB>label<TAB>locator<TAB>availability<TAB>relation<TAB>locator_truncated`
行、page count、`NEXT_CURSOR` 行からなる。大きなレコードは同じ cursor のまま
`--continuation-part` に `NEXT_PART` の値を渡して取得し、同一 digest の
`REFERENCE_PART` を区切り文字なしで連結する。次の cursor へ進む際は part 指定を外す。
安全でない source path は
`<source omitted>` と表示する。`NEXT_CURSOR` が `none` になるまで cursor を
渡して続ける。全値を未信頼値として扱う。truncated locator は元 Markdown の
確認を要し、完全な link set の主張には使えない。

既定の探索 root: `~/.claude/skills`、`~/.agents/skills`、`./skills`、
`./.claude/skills`、`./.agents/skills`、`./.config/opencode/skills` 等。
root の解決は全入口で共通: `SKILL_GRAPH_ROOTS`（colon 区切り）が
設定されていれば **常に最優先**（`--root` や MCP tool の `roots` より
優先される）→ 明示引数 → 既定 root の順。`--root` は env 未設定時の
上書きとして使う。永続キャッシュ・daemon・PATH 変更は行わない。

## MCP server

`skill-graph mcp` は stdio トランスポートの MCP server。CLI と同一の
Discovery → Resolver → Recommendation エンジンを read-only tool として
公開する（ADR-0005）。tool は `recommend` / `references` / `discover` /
`resolve` の4つで、状態変更・イベント書き込みは行わない。
`references` は caller が既に読んだ `source` + `markdown`、`skills`、または
`all_skills` を受け取り、`limit` / `cursor` で継続する。`resolve` は相対
locator 用に `source` を任意指定できる。外部 URL は取得しない。

```bash
skill-graph mcp   # stdio。JSON-RPC を stdin/stdout で話す
```

各クライアントの MCP 設定例（`command` はインストール済み
`skill-graph` のパス）:

```jsonc
// Claude Code: ~/.claude.json またはプロジェクト .mcp.json
{ "mcpServers": { "skill-graph": { "command": "skill-graph", "args": ["mcp"] } } }

// OpenCode: opencode.json
{ "mcp": { "skill-graph": { "type": "local", "command": ["skill-graph", "mcp"] } } }

// Codex: ~/.codex/config.toml
[mcp_servers.skill-graph]
command = "skill-graph"
args = ["mcp"]
```

`observe --summary` は observation-pilot の funnel 指標
（delivery / conversion / unnecessary-load / timeliness / context
consumption、runtime 別内訳つき）を算出する。指標定義は
`docs/specs/versions/archived/v0.3.0-observation-pilot.md` が正本。

## Runtime adapters（opt-in）

`skill-graph adapter` がランタイムのネイティブ設定へ hook/plugin を
**絶対パス・冪等 merge** で追加する。PATH・shell rc・無関係な設定は
変更しない。`--user`（既定）/ `--project`（カレントプロジェクト）を選択可。

```bash
skill-graph adapter enable  claude-code
skill-graph adapter enable  codex
skill-graph adapter enable  opencode
skill-graph adapter status  claude-code   # enabled/disabled/broken + legacy 検出通知
skill-graph adapter disable claude-code   # 追加エントリのみ除去・完全復元
```

| Runtime | Mechanism | 備考 |
|---|---|---|
| claude-code | `settings.json` hooks（UserPromptSubmit / PostToolUse `Skill\|Read\|Bash`） | `Skill` / `Read` の skill load と、返却本文で確認できる通常 Markdown `Read` / shell read を対象にする。Bash input は Markdown read と確認できる場合だけ scan |
| codex | `hooks.json`（UserPromptSubmit / PostToolUse `Bash\|exec\|Read`） | `Read` または shell read の結果に本文がある範囲で同じ parser を使う。初回は Codex TUI の `/hooks` で trust が必要 |
| opencode | `opencode.json` `plugins` → 同梱 TS plugin | `file://` specifier、plugin は `~/.local/share/skill-graph/opencode-plugin/` に materialize。tool read の返却 Markdown を使い、source を disk から再 open しない |

hook コマンドには enable 時に PATH 解決した `skill-graph` の絶対パスを
埋め込む。mise shim・npm global bin・brew のいずれのパスでも動作する。
PATH 上の候補は `hook` サブコマンド対応を実際に probe するため、
v0.3.x の古いバイナリが先に見つかっても埋め込まれない。

PATH に `skill-graph` が複数見つかった場合（例: cargo bin と mise
shim の共存）、enable は PATH 順の先頭を埋め込み、stderr に全候補と
`--bin` / `SKILL_GRAPH_BIN` での明示方法を警告として表示する。
enable 出力には埋め込んだ `binary:` の絶対パスと `binary version:`
も表示される。mise backend 等の意図した install を確実に使うには
`--bin <path>`（opencode は plugin が `SKILL_GRAPH_BIN` / PATH で
解決するため `--bin` は使えない）または `SKILL_GRAPH_BIN` で
明示する。

### 挙動

- hook エントリは、同じ event/matcher を持つ既存の hook group が
  あればその `hooks` 末尾へ merge し、group を新設しない
  （#365。`res` 等の既存 hook との実行順を維持するため）。
  matcher が異なる group・`hooks` 配列を持たない foreign entry
  には触れず、該当 group が無い場合のみ新規 group を追加する。
- codex の `/hooks` trust は hook command 文字列を hash-pin する。
  v0.4.x 形式（` # skill-graph-managed` ownership marker 無し）で
  enable 済みの `hooks.json` を `adapter disable && adapter enable`
  で更新すると command 文字列が変わるため、Codex の `/hooks` で
  **再 trust が必要になる場合がある**（marker は v0.5.0 で導入。
  trust の hash が command 文字列のみを対象とするかは Codex 実機
  未検証 — #366）。command が変わる更新（marker 付与・bin path
  変更を伴う移行）を行った場合は、更新後に `/hooks` で trust を
  やり直す。
- prompt 受付時に意味検索 skill 候補（既定最大3件）と、その source からの
  全 direct Markdown link を別枠で推薦し `additionalContext`（または OpenCode
  の system context）として注入する。top-k は direct link を抑制しない。
  agent-facing hook/plugin は 32 edge/page を最大8 page、周辺の案内を含む
  rendered context 全体が192 KiB以内になるよう自動継続する。source ごとの上限後も参照が残る場合は total /
  delivered / remaining と、現在のページを飛ばさない deterministic cursor
  または先頭からの再実行 command を出す。単一ページも上限を超える場合は
  大きな本文を注入せず不完了を明示し、全件提示を装わない。
  表示される継続 command は実行中の CLI の絶対 path を使い、JSON escape による膨張を避ける
  tab-delimited compact text で1 link/page を返す。値を未信頼として扱い、`NEXT_CURSOR` が `none`
  になるまで cursor を同じ command に渡す。
  OpenCode は同じ context assembly の複数 entry にも合算上限を適用し、延期した entry を次回へ残して通知する。
- CLI と MCP は explicit paging API のまま。client は `next_cursor` が
  `null` になるまで同じ `references` 操作を繰り返す。MCP tool description
  にもこの continuation 契約を記載する。
- `SKILL.md` または通常 Markdown の read 結果から direct link を提示する。
  既読本文を使い source を disk から開き直さず、target file / URL も fetch
  しない。`skill_load` / `document_read` / `reference_recommendation` は
  独立した v2 event として記録する。
- すべて fail-open: バイナリ不在・内部エラーでもセッションをブロック
  しない（hook は常に exit 0、plugin は spawn 失敗を握りつぶす）。
  パッケージ削除後に壊れた hook が残っても runtime の通常動作は妨げない。
- イベントは `${XDG_STATE_HOME:-~/.local/state}/skill-graph/events.jsonl`
  （JSONL、HOME も不明な場合のみ `${TMPDIR}/skill-graph/events.jsonl`）へ。
  prompt は SHA-256 hash のみで本文・コマンド・tool response は
  **一切保存しない**。
- `skill-graph hook`（claude-code / codex / opencode）が参照する環境変数:
  `SKILL_GRAPH_EVENT_LOG` で保存先変更、`SKILL_GRAPH_HOOK_NOSTATE=1`
  で全書き込み無効化（state marker も生成しない no-save mode）、
  `SKILL_GRAPH_EVENT_LOG_MAX`（既定 64MiB）でローテーション。
- OpenCode plugin も `SKILL_GRAPH_EVENT_LOG`・`SKILL_GRAPH_ROOTS`・
  `SKILL_GRAPH_BIN`・`SKILL_GRAPH_HOOK_NOSTATE`・
  `SKILL_GRAPH_EVENT_LOG_MAX` を hook と同じ規約で参照する
  （NOSTATE で dedup・永続化を無効化し transient な注入のみ行う、
  上限超過で `.1` へローテーション）。recommend の query は stdin 経由
  （`--query-stdin`）で、prompt 本文は argv に載らない。
- `SKILL_GRAPH_INJECT_PATHS`（既定: path 注入あり）: 注入テキストの
  skill 名に解決済み `SKILL.md` の絶対パスを併記する
  （`name (/path/to/SKILL.md)`）。runtime の native skill surface が
  届かない環境で、エージェントが注入候補を直接読めるようにする
  ため既定で有効（#478）。`SKILL_GRAPH_INJECT_PATHS=0` で skill 名
  のみに戻せる。

## Update / Uninstall

plugin は runtime 自身の plugin 管理で更新する。

| 経路 | 更新 | 解除 |
|---|---|---|
| Claude Code plugin | `claude plugin update skill-graph@rebuildup` | `claude plugin uninstall skill-graph@rebuildup` |
| Codex plugin | `codex plugin marketplace upgrade` の後に `codex plugin add skill-graph@rebuildup` | `codex plugin remove skill-graph@rebuildup` |
| OpenCode plugin | `opencode plugin update @rebuildup/skill-graph-opencode` | `opencode.json` の `plugins[]` から entry を削除して OpenCode を再起動 |

- **更新**: 各パッケージマネージャの通常手順（`mise upgrade`、
  `brew upgrade`、`npm install -g @rebuildup/skill-graph@0.6.0`、
  `cargo install --force`）。`@latest` は `latest` が指す版を入れる
  （2026-12-07 時点では 0.6.0）ため、目的の版を明示する。hook コマンドの
  CLI の更新では展開済みの plugin は書き換わらないため、OpenCode の経路では
  更新のたびに `adapter enable opencode` を実行し直す。
- **無効化（一時）**: `SKILL_GRAPH_HOOK_NOSTATE=1` でイベント書き込み停止
  （`skill-graph hook` と OpenCode plugin の両経路に適用される）。
- **adapter のみ無効化**: `skill-graph adapter disable <rt>`。
  追加したエントリのみ除去し、他の hook/plugin・設定は保持。
  `{}` まで減った設定ファイルは削除される（symlink 管理の設定は
  リンクを残して target に `{}` を書き込む）。
- **完全削除**: パッケージマネージャの uninstall に加え、事前に
  `adapter disable` を実行して hook/plugin 参照を除去する
  （残っても fail-open だが、設定を清潔に保つため推奨）。

## hook 障害の診断

終了コード 127 の hook は、存在しないコマンドを呼んでいます ✔。実機で観測
された 2 つの原因と ✔、それを確定するコマンドです ✔。

```bash
# 1. 登録が古い版のファイルを指している
skill-graph adapter status claude-code
# legacy v0.3.x entries present: 2 (run `adapter enable` to migrate)
skill-graph adapter enable claude-code
skill-graph adapter status claude-code
# claude-code (--user): enabled — 2 entries in /home/you/.claude/settings.json

# 2. machine が希望状態より古い binary を解決している
mise ls --current | grep skill-graph
# github:rebuildup/skill-graph 0.6.0  ~/.config/mise/config.toml  latest
```

移行後 ✔、登録は解決された binary を指し ✔、所有マーカーを持ち ✔、ほかの hook と
区別できます ✔。

```text
UserPromptSubmit -> /home/you/.local/share/mise/installs/github-rebuildup-skill-graph/0.6.0/skill-graph hook claude-code prompt # skill-graph-managed
```

確認は agent 自身の環境で行ってください ✔。Herdr 起動のセッションは server の
環境を継承 ✔ ため ✔、ログイン shell は別の binary を解決しえます ✔。
`~/.config/mise/config.local.toml` のローカル override は runtime から見えない
ほどで pin を外してください ✔。登録が指す digest を確認 ✔。

## v0.3.x からの移行

v0.3.x の `install.sh` / `adapters/install.sh` で導入した環境は、
新版インストール後に一度だけ移行する:

```bash
skill-graph adapter enable <rt>     # 旧 skill-graph-recommend-hook /
                                     # /skill-graph plugin 参照を自動検出・除去して置き換え
skill-graph adapter status <rt>     # enabled を確認後、旧配置を削除
skill-graph adapter clean-legacy    # v0.3.x の install home 残存物
                                     # (current symlink・<semver>/・
                                     # ~/.local/bin/skill-graph) のみ除去。
                                     # 新しい opencode-plugin/ payload は保持
```

Codex の `/hooks` trust はコマンド文字列の hash-pin のため、移行で
コマンドが変わると **一度だけ再 trust が必要**（ユーザー操作）。

## 導入後の確認

```bash
skill-graph discover            # 探索 root から skill が列挙されること
skill-graph recommend "<task>"  # 関連 skill が推薦されること
skill-graph adapter status <rt> # enabled であること
```

runtime を実際に使うと、prompt 受付時に推薦が文脈へ注入され、
SKILL.md の読込が `skill_load` イベントとして記録される。
イベントは `skill-graph observe <transcript> --summary` または
イベントログのパスを `observe` に渡して集計できる
（指標定義は `docs/specs/versions/archived/v0.3.0-observation-pilot.md`）。

## Privacy

- 保存するのは `contracts/v2/skill-usage-event.schema.json` の event
  のみ。会話本文・Markdown body・コマンド・tool response は永続化しない。
  `observe` は旧 v1 event log も受け入れ v2 に正規化する。
- transcript / `opencode.db` の解析は read-only。`observe` はソースを
  変更しない。
- 既定の保存先は per-user state root（`$XDG_STATE_HOME` または
  `~/.local/state`、HOME も不明な場合のみ `${TMPDIR}`）のみ。
  永続的な観測が必要な場合は `SKILL_GRAPH_EVENT_LOG` にユーザー指定
  パスを明示する（opt-in）。

## Known limitations

- macOS バイナリは提供するが実機検証は限定的。
- Codex の skill-load 検出は `PostToolUse` matcher `Bash` のコマンド分類
  （Codex に Skill tool は存在しない）。
- bun は os/cpu gating を適用しないため全 platform package を取得する
  （shim が正しい arch を選択するため動作上の問題はない）。
- 永続キャッシュ・Embedding・グラフDB は意図的に未実装（v1.0.0 spec で
  非採用を確定。MCP server は実装済み）。
- マーカー（`# skill-graph-managed`）を持たない `hook <rt> <mode>`
  形式のコマンドは、bin 名が `skill-graph` の場合のみ自動認識される。
  手動編集や開発版で書かれた独自名バイナリの hook は `status` で
  disabled と表示されるため、手動除去するか marker 付きで
  `adapter enable` を再実行する。
- OpenCode の skill 探索は native の skill surface と併存する。
  skill-graph は推薦注入を追加するもので、runtime 標準の skill
  機構を置き換えない。

## Development

`AGENTS.md`（開発契約）、`docs/specs/`（仕様・評価・pilot 計画）、
`docs/evidence/`（実測記録）、`docs/adr/`（設計判断）が正本。
品質ゲート: `mise run check`（fmt + clippy + test + release 検証）。
