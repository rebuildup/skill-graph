# v1.0.0 holdout A/B 実験パッケージ

`docs/specs/releases/v1.0.0/holdout-ab.md`（pre-registered）の実行物。
判定規則・task set・観測定義は spec を正本とし、本ディレクトリの
ファイルはその実装である。実験開始後に spec と矛盾する変更を
ここへ入れない。

## 構成

- `tasks.jsonl` — holdout task set（T=40、`holdout` 規則適合）
- `template-project/` — 実験用の使い捨て project（taskflow, Python CLI）
- `run.py` — cell runner。`runtime × condition × arm × task` ごとに
  fresh project copy・isolated state・専用 event log で 1 session を実行
- `observe.py` — OpenCode transcript JSONL → candidate load events
- `analyze.py` — observations + ground truth → 指標・判定

## 実行

```sh
cargo build --release   # repo root。--bin で候補 binary を指定

# OpenCode、MISS 条件、treat arm、全 task
# （session 出力は /tmp/sg-v1-holdout-ab/runs。repo 外必須）
python3 run.py --runtime opencode --condition miss --arm treat

# ctrl / sufficient も同様に。cell ごとに
# /tmp/sg-v1-holdout-ab/runs/<rt>/<cond>/<arm>/<task>/
# session.json, transcript.jsonl, events.jsonl, work/proj/ が残る

python3 analyze.py      # runs/ 全体を集計し analysis.json + verdict 出力
```

## 分離の実際（run.py 実装）

- project は template の fresh copy を `git init` して使い捨てる。
  session 出力は `/tmp/sg-v1-holdout-ab/runs`（repo 外）— repo 内に
  置くと opencode の project discovery が skill-graph 本体の
  `.agents/skills`・`AGENTS.md`・global config を拾い両群を
  汚染する（実測済み）。
- 実行中は `~/.config/opencode/opencode.json` を `.exp-bak` へ退避
  して neutralize し、終了時に復元する。この config には導入済み
  skill-graph plugin/MCP があり、env では退避できないため。
- `XDG_CONFIG_HOME` は session ごとに分離。`SKILL_GRAPH_ROOTS` で
  treat の discovery を実験 corpus に pin。`opencode run` は
  `--standalone` で private server を使う。

## 実験条件の再現

- **MISS**: corpus（repo `.agents/skills` 24件）を
  `<proj>/skills/<name>/` に配置。runtime native surface 対象外、
  skill-graph 既定 root（cwd `skills/`）では発見される。
- **SUFFICIENT**: 同一 corpus を `<proj>/.agents/skills/<name>/` に配置
  （OpenCode native surface + skill-graph root の双方で見える）。
- **treat (opencode)**: project `opencode.json` に shipped plugin
  `src/assets/opencode-plugin.ts` を `file://` 登録。
  `SKILL_GRAPH_BIN`=候補 binary、`SKILL_GRAPH_EVENT_LOG`=session 専用。
  default 注入（`SKILL_GRAPH_INJECT_PATHS` なし）。
- **ctrl**: plugin なし・`SKILL_GRAPH_*` env なし・isolated HOME。
- 両群とも model は `--model` で固定（default
  `opencode-go/hy4-flash-free`）。HOME/XDG_* は session ごとに分離。

## ファイル形式

- `session.json` — cell/task メタ・exit code・elapsed・recommendation
  events（event log の内容を転記）
- `transcript.jsonl` — `opencode run --format json` の生出力
- `events.jsonl` — skill-graph が書いた Skill Usage Events
  （treat のみ存在しうる）
- `work/proj/` — session 終了時の project 状態（`check` の実行対象）
- `analysis.json` — cell 別指標と P1/P2 verdict

## check フィールド

`tasks.jsonl` の `check.cmd` は session 終了後に `work/proj` を
cwd として `bash -c` で実行する。exit 0 = pass。機械判定不能な
task は `null`。

## 未実装・既知の範囲

- `codex` / `claude-code` runtime の runner は未実装。Codex は
  `codex exec --json` の transcript parser と isolated `CODEX_HOME`
  （`adapter enable codex` 生成物 + trust 要件の smoke 確認）が必要。
  Claude Code は owner `/login` 待ち。
- opencode transcript parser は `tool_use` イベントの
  `skill`/`read`/`bash` 系のみを対象とする。その他 tool の
  SKILL.md アクセスは `shell_nonload`/未記録として扱う
  （positive/negative control で検証する）。
