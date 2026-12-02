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

## 現在の cell 状態（2026-12-02 09:30 JST 時点、喪失後の再開状態）

- **Claude Code**: 新 r8 で 09:27 JST に全 4 cell を再開（下記「外部要因による run データ喪失」参照）。OpenRouter `:free` 日次 window ごとに sweep が resume する。
- **Codex / OpenCode**: 旧 r6/r7 は喪失。sweep が quota probe 成功時に同 path へ全 cell を新規実行する（attempt カウントは新 session として 1 から）。

## 外部要因による run データ喪失（2026-12-02 09:2x JST）

実験途中の `/home/basic/sg-v1-holdout-ab-runs-r6`（codex）・`r7`（opencode ctrl）・旧 `r8`（claude-code 第1 window 分）の run ディレクトリが host 上で外部削除された（本エージェントの操作ではない。`~/.bash_history` に `gdu` 等の disk 使用量操作の記録があり、同一 host で別 devin session `freckle-floss` の resume も観測される）。復旧不能を確認した（Trash・他 path への移動なし）。

喪失した確定試行: codex ok 78 / error 4 / quota_abort 234、opencode ctrl ok 12 / error 2 / quota_abort 146、claude-code ok 43 / quota_abort 18 / error 3（計約 133 ok session）。quota_abort は infra であり製品 signal を持たないが、ok/error の確定試行は transcript ごと失われたため **全て再実施が必要**である。spec の「全試行を報告」要件に対し、本喪失は計測の再現性を損なう外部事象としてここに記録し、解析時に喪失分は存在しないものとして扱う（分母は再実施後の session のみで構成される）。再実施は同一 task set・同一 model/route・同一判定規則で行い、喪失前後で条件は変わらない。

- 旧 r6/r7 の path は run.py が再作成するため sweep の設定変更は不要。
- 旧 r8 の claude-code cell は 2026-12-02 09:27 JST に新 r8 として自動再開済み（OpenRouter `:free` 日次 reset 後の最初の window）。

## 残件

1. 喪失分を含め全 cell の `ok`/`error` 分母を T=80×4 cell×3 runtime まで再実施で埋める。
2. 全 cell 完了後に `observe.py` rev7 / `analyze.py` rev5 で解析し verdict を確定。
3. aude-skills を実験 corpus 固定のため全 cell 完了まで更新しない。

## 進行状況追記（2026-12-02 22:15 JST）

### worktree branch 切替による task set 誤参照（修復済み）

20:20 JST に #492 対応のため worktree を `337-holdout-ab-rev3` から `492`（後に `release-1-0-0`）へ切替えた間、sweep.py の `cell_has_unfinished` が release 側の旧 40-task `tasks.jsonl` を読み、codex cell を「完了」と誤判定して probe/launch をスキップしていた。22:0x JST に `337-holdout-ab-rev3` へ復帰して修復。影響評価: ab-01..40 の task 定義は両版で同一のため既存 session の有効性は維持。誤版参照の window（20:20–21:5x）中に sweep が launch した cell はなく（probe が全 runtime で FAIL のため起動条件を満たさず）、wrong-revision の session は生成されていない。教訓: 実験 worktree を別 branch へ切替える際は sweep 停止または EXP を不変の worktree へ固定すること。

### provider quota 状態（22:15 JST 時点）

- codex `gpt-6.2-sol`: ChatGPT usage limit、retry 表記は Dec 3 00:25 JST。probe FAIL を確認（21:55 cycle で codex probe が復帰し quota を検出）。
- opencode `zen`/`deepseek-v4.1-flash-free`: `provider.free-limit` 429、retryAfterMs ≈ 11h。Infisical session は 22:0x JST に owner 再ログインで復旧済み（`infisical secrets` 注入確認）。
- claude-code `openrouter-free`/`nemotron-3-ultra-550b-a55b:free`: `free-models-per-day-high-balance` 429（日次上限）。API error 応答に約 175s 要し sweep の PROBE_TIMEOUT=150s を超過 — quota 枯渇時は probe が timeout kill で FAIL になるため判定への影響なし。quota 復旧後に応答が 150s を恒常的に超える場合は PROBE_TIMEOUT の引き上げを検討する。

3 provider 全てが quota 待ち。sweep（pid 生存確認済み）は 30 分周期で probe を継続し、復旧次第 cell を自動 resume する。
