# v1.0.0 holdout A/B rev3 実施記録（G04、進行中）

Date: 2026-12-01
Issue: #337 / #207 / G04 / #477 / #480（正本: `docs/specs/v1.0.0-goal.md`、実験設計: `docs/specs/v1.0.0-holdout-ab.md`）
対象 binary: `release-1-0-0` の `target/release/skill-graph`（intervention rev3 rebuild 済み）

## rev3 で確定した revision（全て分析前に spec へ記録済み）

- task rev1: T=40→T=80（paired unit を倍にして Codex P2 の非劣性 CI を半減させるため）。ab-41..ab-80 を追加。
- parser rev7: Claude Code stream-json の tool_use/tool_result pairing を load 観測へ追加。
- runner rev2: claude-code runtime 追加、Agent Router route 経由の無料 model 実行、`CLAUDE_CONFIG_DIR` による session 隔離。
- model rev2→rev3: ModelScope `Qwen/Qwen3.8-27B` は account 無料残高枯渇（OpenCode `provider.quota insufficient balance` 429、Claude Code `unrecognized_model`/429）で失効。OpenCode は Agent Router `zen` の `deepseek-v4.1-flash-free`（cost=0 smoke 済み）へ変更。Claude Code は claude 対応無料 route が枯渇しているため保留（確定時 rev4）。Codex は `gpt-6.2-sol` 不変だが ChatGPT usage limit 到達で繰延べ。
- intervention rev3（#477）: prompt-time 注入文を「skills relevant to this task」から「candidate skills for this task — Load a SKILL.md only when the task actually needs it」へ変更し、recommend が task の forbidden 制約を知り得ないことに起因する guard breach を抑止する shipped default 変更。Rust hook・OpenCode plugin・vendored npm copy を同期済み（`check-opencode-plugin-sync.sh` OK）。

## 中断した attempt（証跡として保存、解析対象外）

- `sg-v1-holdout-ab-runs-r4-contaminated`: T=80 ctrl 4 cell を ModelScope で開始したが、開始直後に `template-project` が作業 tree 上で改変され（ab-01 の timezone bug 修正 + regression test が template 本体へ混入）、task 基盤が session ごとに不統一になったため全破棄。原因は session agent の逸脱ではなく transcript に repo path 言及なし。template は HEAD へ revert 済み。
- `sg-v1-holdout-ab-runs-r5-modelscope-dead`: ModelScope 枯渇判明後に Claude Code ctrl を再試行したが `unrecognized_model`/429 で error のみ。破棄。

## 現在の cell 状態（2026-12-01 13:00 JST 時点）

- OpenCode ctrl（zen / deepseek-v4.1-flash-free、T=80、miss+sufficient）: `sg-v1-holdout-ab-runs-r7` の第1 pass 完了。miss/sufficient 各 ok 6・error 1・quota_abort 73（計160 session）。zen free limit 到達のため quota_abort は attempt 2 として recovery watcher が resume し、その後 treat cell を実施する（`/tmp/sg-zen-watch.sh`、20分間隔 probe）。
- Codex（gpt-6.2-sol、T=80、ctrl+treat×miss+sufficient）: `sg-v1-holdout-ab-runs-r6` 第1 pass は全320 session が quota_abort。provider 表示の復旧時刻 15:48 JST に `/tmp/sg-codex-resume.sh` が自動 resume する。
- Claude Code: ModelScope は断続的に応答するが安定せず。`/tmp/sg-ms-watch.sh` が30分間隔で2連続成功を確認した時点で `sg-v1-holdout-ab-runs-r8` に ctrl→treat を自動実施する。安定 route が得られない場合は rev4 として記録する。

## 残件

1. OpenCode treat cell（新 intervention rev3 binary）を ctrl 完了後に実施。
2. Codex の quota 復旧確認後に r6 を resume。
3. Claude Code の route 確定（rev4 記録）後に ctrl/treat を実施。
4. 全 cell 完了後に `observe.py` rev7 / `analyze.py` rev5 で解析し verdict を確定。
