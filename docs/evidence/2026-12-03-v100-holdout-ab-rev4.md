# v1.0.0 holdout A/B rev4 — post-#509 製品再検証（進行中）

spec: `docs/specs/v1.0.0-holdout-ab.md` §8（rev4 事前登録）。
本書は rev4 の実施記録と verdict を集約する。**判定確定前の中間記録であり、G04 の証拠として未確定**。

## 固定条件（manifest: `evals/experiments/v1-holdout-ab/rev4-manifest.md`）

- binary: release-1-0-0 @ `9edb934` release build（`/tmp/sg-rel75`、sha256 `3997f037a1a8f0d3…`、rebuild 禁止）
- corpus: `.agents/skills` = aude-skills `a826771` + `404df00`（release skills-lock 同一）
- task set: ab-81..ab-160（T=80、新規 authoring）
- runner rev5 / parser rev7 / analyze rev5.1 / model rev4 を継承
- sweep: `sweep-rev4.py`（30 分 probe 周期）、runs `sg-v1-holdout-ab-rev4-runs-*`

## 経緯

- 2026-12-03 05:54 JST launch。codex probe PASS → `codex/miss/ctrl` 開始。
- opencode `zen` free: `provider.free-limit` 継続（probe FAIL、retry 待ち）。
- claude-code `openrouter-free`: OpenRouter `:free` 日次上限
  （1000 req/day、残 0）で quota_abort 見込み。`unrecognized_model`
  表示は非 Anthropic model id の client-side notice であり route
  defect ではない（dotfiles research 記録）。daily reset 後に resume。
- rev3 sweep は 05:20 JST に停止（codex r6 完走済み、opencode/
  claude-code 未完。quota を rev4 へ集約。証跡は runs-r6/r7/r8 保存）。

## 結果（確定後に記入）

（pending — cell 完走後に observe.py rev7 / analyze.py rev5.1 の
公式出力を転記）
