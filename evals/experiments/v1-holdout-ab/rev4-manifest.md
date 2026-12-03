# rev4 run manifest（spec §8.2 固定条件の記録）

- 実験枝: `337-holdout-ab-rev4` @ `799dc63`（+ 本 manifest commit）
- binary: release-1-0-0 @ `9edb934`（#512 merge 後 HEAD）を
  `/tmp/sg-rel75` worktree で `cargo build --release` した
  `target/release/skill-graph`。実験中の rebuild 禁止。
- corpus: `.agents/skills` = aude-skills upstream `a826771` 同期 +
  code-naming 修正 `404df00`（aude-skills#250）。skills-lock.json は
  release-1-0-0 @ 9edb934 と同一内容。design-skills は
  `3d1480e` lock 維持。
- task set: `tasks.jsonl` = ab-81..ab-160（T=80）。ab-01..80 は
  rev3 枝履歴に保存、rev4 解析対象外。
- runtime/model/route: §3.1 + model rev4 を継承（sweep-rev4.py の
  MODELS と同一）。
- sweep: `/home/basic/sg-v1-holdout-ab/sweep-rev4.py`、state
  `/home/basic/sg-v1-holdout-ab-rev4`、runs `sg-v1-holdout-ab-rev4-runs-*`。
- rev3 sweep は 2026-12-03 に停止（codex r6 完走済み、opencode/
  claude-code は quota 枯渇のまま未完。rev4 が G04 正本のため
  quota を rev4 へ集約。rev3 証跡は §8.4 により保存）。
- contingency task pool: `tasks-contingency-ab161-240.jsonl`（80件、
  §8.3 P2 power contingency 用）。**rev4 の task set ではなく、
  判定値確定前の事前 authoring**。trigger（runtime 別
  `ctrl_minus_treat_upper95 ∈ [0.10,0.15)`）が確定した runtime の
  SUFFICIENT 条件に限り使用し、未 trigger では実施しない。
  `tasks.jsonl` とは disjoint（sweep/analyze の対象外）。
