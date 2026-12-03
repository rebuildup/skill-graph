# G03/G04 実利用観測 — baseline 記録（#207 改訂契約）

Date: 2026-12-03. Host: WSL2 Linux x86_64. Candidate: `release-1-0-0` @ `46887d2`（product code は `cd464a8` と同一、docs のみ差分）。Binary: `cargo build` dev profile（`target/debug/skill-graph`、version 0.6.0 表記は freeze 前のため）。

## 観測 window の定義

改訂 goal spec（PR #522）の G04(b) は「実プロジェクト常用期間中の `observe` 観測」を要求する。既存 `~/.local/state/skill-graph/events.jsonl`（593 events）は **実利用と人工実験 session が混在** しており、session_id・prompt_hash のみで両者を完全には分離できない:

- opencode の 168 session は全て prompt 1 回/session で holdout 実験の signature と一致（rev2/rev3/rev4 期の名残を含む可能性）
- claude-code には multi-prompt session が少数あるが、experiment/QA session（`test*`, `verify-*`）も混在

したがって **clean window = 2026-12-03T06:00Z 以降**（rev4 sweep/watcher 停止・goal spec 改訂 merge 確認後、人工 session 量産なし）と定義する。それ以前の event は履歴証跡として保存するが G04(b) の分母には使わない。

## baseline snapshot（window 開始時点）

- window 開始時点の post-06:00Z event 数: **0**（これから実利用で蓄積）
- 参考・全期間 aggregate（混在・分母に使わない）: `observe --summary` で sessions=284, emitted=78, load_grade_loads=4, converted=1, unnecessary=3

## transport-level 検証（candidate binary、実コマンド）

`SKILL_GRAPH_EVENT_LOG=/tmp/sg-smoke-events.jsonl` で本物の event log を汚染せず実施:

1. `hook claude-code prompt` — prompt "review this pull request for correctness and add tests" → `UserPromptSubmit` hookSpecificOutput で correctness-assurance / code-review / github-delivery を条件形文言（#477/#524）で注入。recommendation event `reason:"recommended"`, `emitted:true`, `recommend_ms:74`
2. `hook claude-code skill-load` — `Skill` tool で quality-gate load → dependency system-quality / reference code-naming / conditional github-delivery を注入、`skill_load` event `detection:"native_invocation"`, `confidence:"high"`
3. `hook codex prompt` — 無関係 prompt → 出力なし・exit 0（fail-open）
4. `observe` — smoke log に対し sessions/prompts/emitted/loads/conversion/unnecessary/timeliness を算出、collection_errors=0
5. `mcp` stdio — `initialize` → `tools/list` = recommend/discover/resolve の 3 read-only tools、`tools/call recommend` が実 corpus から推薦を返す

## adapter 状態（この host、--user scope）

- claude-code: enabled（`~/.claude/settings.json`、2 entries）
- codex: enabled（`~/.codex/hooks.json`、2 entries）
- opencode: enabled（`~/.config/opencode/opencode.json`、1 entry）
- Devin は出荷 runtime 対象外（contracts の runtime enum に非含有）。Devin session の skill 選択は Devin CLI 自身の skill 機構が担う

## 未検証範囲（正直な記録）

- 実モデル session での recommendation→skill_load end-to-end は window 内実利用の蓄積待ち。quota 非依存の transport-level は上記で検証済み
- インストール済み runtime adapter は公開版 0.6.0 を指す。candidate（1.0.0 freeze 後）での同等検証は G08 freeze 時に再実施する
