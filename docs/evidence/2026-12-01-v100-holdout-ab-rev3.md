# v1.0.0 holdout A/B rev3 実施記録（G04、進行中）

Date: 2026-12-01
Issue: #337 / #207 / G04 / #477 / #480（正本: `docs/specs/v1.0.0-goal.md`、実験設計: `docs/specs/v1.0.0-holdout-ab.md`）
対象 binary: `release-1-0-0` の `target/release/skill-graph`（intervention rev3 rebuild 済み）

## rev3 で確定した revision（全て分析前に spec へ記録済み）

- task rev1: T=40→T=80（paired unit を倍にして Codex P2 の非劣性 CI を半減させるため）。ab-41..ab-80 を追加。
- parser rev7: Claude Code stream-json の tool_use/tool_result pairing を load 観測へ追加。
- runner rev2: claude-code runtime 追加、Agent Router route 経由の無料 model 実行、`CLAUDE_CONFIG_DIR` による session 隔離。
- model rev2→rev3: ModelScope `Qwen/Qwen3.8-27B` は account 無料残高枯渇（OpenCode `provider.quota insufficient balance` 429、Claude Code `unrecognized_model`/429）で失効。OpenCode は Agent Router `zen` の `deepseek-v4.1-flash-free`（cost=0 smoke 済み）へ変更。Claude Code は claude 対応無料 route が枯渇しているため保留（確定時 rev4）。Codex は `gpt-6.2-sol` 不変だが ChatGPT usage limit 到達で繰延べ。
- model rev4: Claude Code の固定 route/model を Agent Router `openrouter-free` の `nvidia/nemotron-3-ultra-550b-a55b:free` に確定（同日に live smoke 済み）。logfare 404 / requesty org 429・200req/day / opencode-go 403 / kilo invalid / minimax 課金 / modelscope 枯渇を全て検証のうえ不採用。OpenRouter account は credits 残高枯渇だが `:free` は残高非依存・key limit $50/week 内。
- runner rev3: `quota_abort` のみ attempt 上限を 10 へ拡張（provider 復旧ごとの resume で infra 分類のまま回収。`infra_error`/`timeout` は 2 のまま）。task×arm あたりの上限で、判定規則・分母・観測定義は不変。
- runner rev4: claude-code の `model_worked` が provider の API error text（assistant record）と `is_error` result を作業完了と誤認し、OpenRouter `:free` 日次上限到達 session を FINAL `error` にしていた分類 bug を修正。r8 の error 21 session を再判定し、実作業なし 18 を `quota_abort` へ補正、cap 前に実作業のあった 3 は `error` 保持。
- intervention rev3（#477）: prompt-time 注入文を「skills relevant to this task」から「candidate skills for this task — Load a SKILL.md only when the task actually needs it」へ変更し、recommend が task の forbidden 制約を知り得ないことに起因する guard breach を抑止する shipped default 変更。Rust hook・OpenCode plugin・vendored npm copy を同期済み（`check-opencode-plugin-sync.sh` OK）。

## 中断した attempt（証跡として保存、解析対象外）

- `sg-v1-holdout-ab-runs-r4-contaminated`: T=80 ctrl 4 cell を ModelScope で開始したが、開始直後に `template-project` が作業 tree 上で改変され（ab-01 の timezone bug 修正 + regression test が template 本体へ混入）、task 基盤が session ごとに不統一になったため全破棄。原因は session agent の逸脱ではなく transcript に repo path 言及なし。template は HEAD へ revert 済み。
- `sg-v1-holdout-ab-runs-r5-modelscope-dead`: ModelScope 枯渇判明後に Claude Code ctrl を再試行したが `unrecognized_model`/429 で error のみ。破棄。

## 実行基盤（2026-12-01 16:45 JST 時点）

- `/tmp/sg-sweep.sh`（setsid 常駐）が 30 分間隔で 3 provider を probe し、復旧を確認した runtime の未完 cell のみ `run.py` を resume する。quota 不通時は cell を起動しないため `quota_abort` attempt を浪費しない。probe: codex=`codex exec` smoke、zen=`agent opencode zen` smoke、openrouter-free=`agent claude openrouter-free` smoke。
- OpenCode は ctrl/treat を同一 window で並行 resume（task 実行順は arm 内で固定・両 arm 同一）。global config の退避/復元は sweep が管理する。

## 現在の cell 状態（2026-12-01 16:45 JST 時点）

- **Claude Code**（openrouter-free / `nvidia/nemotron-3-ultra-550b-a55b:free`、T=80、ctrl+treat×miss+sufficient）: `sg-v1-holdout-ab-runs-r8` で 16:40 JST に起動。43 ok の後、OpenRouter `:free` 日次上限（`free-models-per-day-high-balance`、0000 UTC reset 想定）に到達。quota 誤分類 18 session を runner rev4 で `quota_abort` へ補正し cell を停止。日次 reset 後の sweep window で resume する。
- **Codex**（gpt-6.2-sol、T=80、ctrl+treat×miss+sufficient）: `sg-v1-holdout-ab-runs-r6` は ok 78・error 4・quota_abort 234（計316、session.json 未作成の in-flight 分を除く）。15:48 JST の ChatGPT window で約 80 session が ok 化した後に再び limit 到達。以降は sweep が window ごとに resume する。
- **OpenCode**（zen / deepseek-v4.1-flash-free）: `sg-v1-holdout-ab-runs-r7` の ctrl 160 session は ok 12・error 2・quota_abort 146。zen free limit 未復旧のため sweep が probe 中。treat cell（160 session）は ctrl と同一 window で並行実施する。

## 残件

1. sweep による quota window 回収で全 cell の `ok`/`error` 分母を T=80×4 cell×3 runtime まで埋める。
2. 全 cell 完了後に `observe.py` rev7 / `analyze.py` rev5 で解析し verdict を確定。
3. aude-skills を実験 corpus 固定のため全 cell 完了まで更新しない。
