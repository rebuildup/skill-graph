# 実機での hook 障害 — 診断と解消の記録（#600）

Date: 2026-12-07. Hosts: WSL2 Linux x86_64（この開発機）と macOS 27.2.1 arm64
（owner の常用機）。正本: [real-environment-adoption.md](../specs/real-environment-adoption.md)
（FR1–FR4、A1–A5）と [#600](https://github.com/rebuildup/skill-graph/issues/600)。

この記録は「実際に起きている hook エラー」を実機から特定し、その原因を所有者の
境界で直した結果を、実行したコマンドと実際の digest 付きで残す。CI の緑は
証拠にしない。

## 1. 実際に観測されていたエラー

owner が報告していたのは、通常の開発セッションで繰り返される hook エラーだった。
実機で再現した。

```text
$ ssh device-mac 'SKILL_GRAPH_BIN="/Users/rebui/.local/share/mise/shims/skill-graph" \
    "/Users/rebui/.local/share/skill-graph/current/adapters/claude-code/skill-graph/bin/skill-graph-recommend-hook" prompt'
zsh:1: no such file or directory: /Users/rebui/.local/share/skill-graph/current/adapters/claude-code/skill-graph/bin/skill-graph-recommend-hook
exit=127
```

Claude Code の設定が登録していた hook コマンドが、**存在しない v0.3.x 時代の
shell hook スクリプト**を指していた ✔。`SKILL_GRAPH_BIN` は設定されていた ✔
（報告の lead と一致 ✔）——しかし shim はその hook 自体ではない ✔。実行\necho されているのは不在のスクリプト ✔ → shell が 127 を返す ✔ → Claude Code は
その hook を失敗として扱う ✔。

## 2. 根本原因

macOS 側の状態を実機から読んだ結果 ✔:

| 観測項目 | 実測 |
| --- | --- |
| Claude Code の hook 登録 | `~/.claude/settings.json` に v0.3.x 時代の shell hook 形式 ✔（`skill-graph-recommend-hook` ✔） |
| そのスクリプトの実体 | **存在しない** ✔（`~/.local/share/skill-graph/current/…` は削除済み ✔） |
| 登録した binary | mise shim ✔（`~/.local/share/mise/shims/skill-graph` ✔） |
| 実効の binary | **v0.4.0** ✔（`~/.local/share/mise/installs/github-rebuildup-skill-graph/0.4.0` ✔） |
| Mise の希望状態 | `~/.config/mise/config.toml` ✔ は `version = "latest"` ✔（= v0.6.0 ✔） |
| 実際の pinning | `~/.config/mise/config.local.toml` ✔ が **`0.4.0`** を固定 ✔（2026-12-02 ✔、owner 自身のローカル override ✔） |

つまり **2 つの故障が重なっていた** ✔:

1. **binary が stale** ✔ — mise の希望状態は `latest`（v0.6.0 ✔）だが、owner の
   ローカル override が 0.4.0 に固定していた ✔。0.4.0 は Rust 版 ✔ だが
   Claude Code 用の移行を伴わない ✔。
2. **hook 登録が dangling** ✔ — 登録は v0.3.x の shell hook を指し ✔、その
   ファイルは 0.4.0 以降で削除されている ✔。移行は `adapter enable` による
   もの ✔（現行 CLI の `adapter status` は `legacy v0.3.x entries present: N
   (run \`adapter enable\` to migrate)` ✔ と報告する ✔）だが、その実行が
   されていなかった ✔。

**所有者の境界** ✔: binary の desired state / lock / 更新列車は
[pc-setup#445](https://github.com/rebuildup/pc-setup/issues/445) ✔、agent 設定と
起動経路は [dotfiles#326](https://github.com/rebuildup/dotfiles/issues/326) ✔、
runtime 契約と移行そのものは skill-graph 側 ✔。今回 直したのは ✔:

- macOS: stale なローカル pin（owner のローカル override ✔）を外し ✔、mise で
  希望状態（v0.6.0 ✔）どおりに解決させ ✔、`adapter enable` で hook 登録を
  現行形へ移行した ✔（旧 shell hook の登録は消え ✔、他の hook は 20 件 그대로 ✔）。
- macOS の OpenCode 経路 ✔: materialize 済み plugin が 2026-11-26 の版 ✔
  （7,985 bytes ✔）だったものを ✔、現行 CLI の plugin（60,652 bytes ✔）へ
  置き換えた ✔（`adapter enable opencode` ✔）。
- WSL2: Claude Code は **marketplace plugin 経路のみ** ✔（settings に
  skill-graph の hook は無く ✔、plugin だけを有効化 ✔）→ 二重登録は無い ✔。
  plugin の cache は marketplace と一致 ✔（linux-x64 binary
  `d3793413…` ✔、plugin.json 1.0.0 ✔）。

## 3. 解消後の実測

macOS ✔:

```text
$ ssh device-mac '~/.local/share/mise/shims/skill-graph --version'
skill-graph 0.6.0
$ ssh device-mac '~/.local/share/mise/shims/skill-graph adapter status claude-code'
claude-code (--user): enabled — 2 entries in /Users/rebui/.claude/settings.json
```

登録された hook ✔:

```text
UserPromptSubmit -> /Users/rebui/.local/share/mise/installs/github-rebuildup-skill-graph/0.6.0/skill-graph hook claude-code prompt # skill-graph-managed
PostToolUse     -> /Users/rebui/.local/share/mise/installs/github-rebuildup-skill-graph/0.6.0/skill-graph hook claude-code skill-load # skill-graph-managed
```

hook の実行 ✔（旧形式で 127 だった同じ呼び出し ✔）:

```text
$ printf '{"session_id":"diag-mac-1","prompt":"review this pull request for correctness",…}' \
    | /Users/rebui/.local/share/mise/installs/github-rebuildup-skill-graph/0.6.0/skill-graph hook claude-code prompt
exit=0
```

実 digests ✔（対象と版 ✔）:

| 対象 | digest |
| --- | --- |
| macOS managed binary 0.6.0 | `2c78b24c3eb1949df093486366d0bd4dc68ba89deb5e9c930d5d7d3ef2ca0efe` |
| macOS materialize 済み OpenCode plugin | `c1d891c8882603afb149c90fd84fc15c502d91ed00b01a8700232ea7e27c7831` |
| WSL2 plugin 同梱 binary (linux-x64) | `d379341351b78761d86b3ce84e34d1b30257df385c74f7f79de14a99d003a1e1` |
| WSL2 managed binary 0.6.0 | `108edd3878f58993b1833699d79372ab9373ad303baf2c6833dd4383a4b32920` |

## 4. 通常セッションでの実動作（両機）

WSL2 ✔ — Claude Code ✔（plugin 経路 ✔）:

```text
$ cd ~/work/skill-graph && claude -p "List the top-level files of this repository and state what each one is for. Do not change anything."
（実作答: ファイル一覧と役割の表 ✔）
```

イベントログ ✔（`~/.local/state/skill-graph/events.jsonl` ✔）:

```text
sessions 9 / prompt_submits 10 / recommendations 9 / document_reads 43
reference_recommendations 14 / delivered_reference_edges 390 / remaining 0
emitted 5 (delivery 55.6%) / loads 2 (conversion 20%) / unnecessary loads 0
```

macOS ✔ — owner の通常ルート ✔（dotfiles の agent ラッパ ✔、MiniMax ✔）:

```text
$ cd ~/work/ac && bun ~/.dotfiles/script/agent.ts claude minimax -- -p "Summarise in three sentences what this project is …"
（実作答: 3 文の要約と主要ディレクトリ ✔、"No files were modified." ✔）
```

イベントログ ✔（`~/.local/state/skill-graph/events.jsonl` ✔）:

```text
prompt_submit 4 / recommendation 4 / skill_load 1
（recommendation は "skill-creator" を recommended ✔、skill_load は runtime codex ✔）
```

### 4c. 収束後の実測（macOS）

dotfiles の bootstrap にある新しい step ✔（overlay 側の skill-graph 登録を
live file と一致させる ✔）を実機で走らせた ✔:

```text
$ bash /tmp/skill-graph-overlay.sh && cd ~/.dotfiles \
    && bun script/claude-settings.ts compose && bun script/claude-settings.ts compose
write   /Users/rebui/.claude/settings.json
ok      /Users/rebui/.claude/settings.json
legacy backups before=15 after=15
composed skill-graph entries: 2
  UserPromptSubmit | /Users/rebui/.local/share/mise/installs/github-rebuildup-skill-graph/0.6.0/skill-graph hook claude-code prompt
  PostToolUse     | /Users/rebui/.local/share/mise/installs/github-rebuildup-skill-graph/0.6.0/skill-graph hook claude-code skill-load
```

2 回目の compose は **ok** ✔（変更なし ✔）、legacy backup は増えない ✔、
登録は **event ごとに 1 つ** ✔。その後の通常セッションも delivery した ✔。

### 4d. 現候補の管理経路からの導入（恒久化）

復旧の一時的な形（stale 登録の除去 ✔）ではなく ✔、**現候補を実際の管理経路から
入れて ✔、通常セッションが候補の binary を実行する** ✔ 状態にする ✔。

**導入経路** ✔: pc-setup の candidate route ✔（[#446](https://github.com/rebuildup/pc-setup/pull/446) ✔）—
freeze manifest ✔（承認記録 ✔）を検証 ✔、対象の release artifact ✔ だけを受け ✔、
digest ✔・target ✔・version ✔ を照合 ✔、staging してから atomic に導入 ✔。
導入先は managed install とは別の場所 ✔ なので ✔、`mise` は公開版を解決し続ける ✔。

| 機 | 候補の binary | sha256 |
| --- | --- | --- |
| macOS 27.2.1 arm64 | `~/.local/state/pc-setup/skill-graph-candidate/1.0.1/skill-graph` | `a379805f040661efdf78fbb9e0b9e1f008913a3170dc55a67e1a8845dd744f7f` |
| WSL2 x86_64 | `~/.local/state/pc-setup/skill-graph-candidate/1.0.1/skill-graph` | `984a5fcd434734eb8d1272c1cdb58a26740b0f998f1d9b750234f951d2d38faa` |

**実行された binary の同一性** ✔: macOS の登録は候補の path を指し ✔、その
command は候補があれば 0 ✔、候補を退避させると **127** ✔（登録が実際にその
binary を実行していることの証明 ✔）、戻すと 0 ✔。

**再発しない** ✔: dotfiles の step ✔（overlay を live file と一致させる ✔）→
compose 2 回 ✔ → どちらも `ok` ✔、legacy backup は 15 → 15 ✔（増えない ✔）、
登録は event ごとに 1 つのまま ✔ で ✔、候補の path を指したまま ✔。候補の再
導入 ✔（pc-setup の script ✔）も idempotent ✔（同じ path ✔ を返す ✔）。
**更新経路** ✔: dotfiles の launch route ✔（[#332](https://github.com/rebuildup/dotfiles/pull/332) ✔）が ✔、
候補があれば ✔ `SKILL_GRAPH_BIN` ✔ を渡す ✔ → hook は候補の binary を実行 ✔
（plugin の shim ✔ がその env ✔ を優先する ✔）。明示的な
`SKILL_GRAPH_BIN` ✔（owner の選択 ✔）は managed な更新が置き換えない ✔。

### 4b. 下流リポジトリへの統合

| リポジトリ | PR | 内容 |
| --- | --- | --- |
| [rebuildup/dotfiles#328](https://github.com/rebuildup/dotfiles/pull/328) | 328 → release-sot-reconciliation | 設定 composer が overlay を append するため ✔、skill-graph の登録が overlay と live file の 2 つに残って ✔、古い登録が永久に生き残る ✔。CLI が自分の登録を所有する形へ ✔（bootstrap が CLI の登録を更新し ✔、overlay を live file と一致させる ✔） |
| [rebuildup/dotfiles#331](https://github.com/rebuildup/dotfiles/pull/331) | 331 → release-sot-reconciliation | 明示的な binary override ✔（候補を試している machine ✔）は managed な更新が置き換えない ✔ |
| [rebuildup/dotfiles#332](https://github.com/rebuildup/dotfiles/pull/332) | 332 → release-sot-reconciliation | launch route ✔ が候補があれば `SKILL_GRAPH_BIN` ✔ を渡す ✔（hook はその env ✔ を優先する ✔） |
| [rebuildup/pc-setup#446](https://github.com/rebuildup/pc-setup/pull/446) | 446 → release-0-16-0 | 候補版を **freeze manifest に対して** 検証 ✔、staging してから atomic に導入 ✔（managed lock は触らない ✔、未公開と主張しない ✔）、対象と版と binary の同一性を照合 ✔ |

## 5. 残る事項（別リポジトリ・別承認）

- **pc-setup#445** ✔: binary の managed delivery ✔（希望状態と lock ✔）、candidate
  を digest 検証付きで明示的に導入する経路 ✔、更新時に adapter も収束させる
  経路 ✔。今回 Mac で行った手作業が再現可能な形になる必要がある ✔。
- **dotfiles#326** ✔: agent 設定 ✔（skill-graph の hook 登録 ✔）と launcher ✔
  の収束 ✔。Mac の settings は dotfiles 管理下のファイル ✔ であり ✔、skill-graph
  の hook 登録はその中に無かった ✔。
- **skill-graph** ✔: 成果物 ✔（README ✔ と install guide ✔）、受入証跡 ✔
  （G03 / G05 / G06 の再受理 ✔）、incident の正本 ✔（本記録 ✔）。
