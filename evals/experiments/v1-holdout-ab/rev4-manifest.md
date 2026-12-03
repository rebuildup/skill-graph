# rev4 run manifest（spec §8.2 固定条件の記録）

- 実験枝: `337-holdout-ab-rev4` @ `799dc63`（+ 本 manifest commit）
- binary: release-1-0-0 @ `9edb934`（#512 merge 後 HEAD）を
  `/tmp/sg-rel75` worktree で `cargo build --release` した
  `target/release/skill-graph`。実験中の rebuild 禁止。
  - **2026-12-03 binary 喪失・再構築の記録**: `/tmp/sg-rel75` が
    消失（/tmp 清掃と推定、他の `/tmp/sg-*` worktree は残存）。
    同一 commit `9edb934`・同一 toolchain（rustc 1.100.0、
    Cargo.lock 固定）で `/tmp/sg-rel75-rebuild` worktree に
    `cargo build --release` を再実行し、生成物を
    `/home/basic/sg-v1-holdout-ab/bin/skill-graph`（永続領域）へ
    配置した。sha256 `3997f037a1a8f0d3881bc859478122e0df68ec0b1a026deb8b03bba0be6a62d1`、
    version 表示 0.6.0（原本と同一）、`adapter enable` + `hook`
    の smoke で推薦注入を確認。source・toolchain・依存が同一の
    ため製品動作は同一と判断するが、digest は原本と異なりうる
    （比較対象の原本 digest は未記録）。本 addendum 以前の session
    は喪失 binary、以後の session は再構築 binary で実行される。
    sweep-rev4.py の `BIN` を新 path へ更新済み（2026-12-03
    12:33 JST 再起動）。
  - **2026-12-03 13:30 JST worktree 永続化**: binary 喪失と同型の
    /tmp 清掃リスクを排除するため、実験 checkout を
    `/home/basic/sg-v1-holdout-ab/sg-rev4-src`（branch
    `337-holdout-ab-rev4` @ `8615da4`、内容同一）へ、rebuild
    source を `/home/basic/sg-v1-holdout-ab/sg-rel75-rebuild-src`
    （detached @ `9edb934`）へ移設した。sweep-rev4.py の `EXP`・
    tools/ 配下の分析 script・finalize runbook の path を更新し
    sweep を再起動（pid 1026296、13:28 JST）。run.py が参照する
    `/tmp/sg-v1-holdout-ab/{plugin-opencode,codex-plugins-shared}`
    は session ごとに自己再生成される scratch dir であり、
    実験内容に影響しないため /tmp のまま維持（清掃されても
    次 session で自動再作成される）。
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
