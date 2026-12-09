# Specs index — 正本と履歴の区別

`docs/specs/` には継続契約とリリース履歴がある。明示的に正本と指定された
仕様は要求・受入条件を規定し、Issue / PR は実装・受入の進捗と証拠を記録する。
特に #534 の正本は `standard-link-recommendation.md`（PR #535 / branch `534`）である。

> 旧称注記: 本文書群中の `project-init` は `rebuildup/project-init` の旧称であり、現行の canonical repository は `rebuildup/aude-skills`（改名追跡: rebuildup/aude-skills#212）。

## 継続正本（evergreen）

製品全体に効き続ける契約。変更時は実装と同時に更新する。

| File | 範囲 |
|---|---|
| `product.md` | 製品目的・最終要求・非目標（MVP 記述は v0.1.0〜v0.2.x 時点の履歴的文脈を含む。現行スコープは `docs/specs/releases/v1.0.0/spec.md` を参照） |
| `core-contract.md` | コアエンジン（Discovery / Parser / Resolver / Search / Recommendation）の互換契約 |
| `contracts.md` | legacy `contracts/v1/` と current `contracts/v2/` JSON Schema への入口 |
| `standard-link-recommendation.md` | #534 標準 Markdown direct link の完全推薦・全利用経路の継続契約 |
| `evaluation.md` | 評価方法の恒常仕様 |
| `standards.md` | 依拠する外部標準の調査記録（証拠であり policy を上書きしない） |

## リリース scoped spec（版ごとの履歴）

`vX.Y.Z*.md` はそのリリースサイクルの要求・境界・判定を記録したもので、
リリース完了後は**履歴として保持し、内容を遡及変更しない**。後続版で
覆された記述が残ることがあるため、現行の要求を判断するときは次の順で
現行要求と判定対象を確認する。

1. 該当要件で正本として指定された仕様（#534 は `standard-link-recommendation.md`）
2. Issue / PR（実装進捗、レビュー、受入証拠）
3. `docs/adr/`（確定した設計判断。後続の正本で superseded と明記された箇所は履歴）
4. 最新の版 spec（現行チェーン: 先行完成版 `docs/specs/releases/v0.5.0.md` → 正式完成版 `docs/specs/releases/v1.0.0/spec.md`）
5. その他の evergreen spec

| File | 対象 |
|---|---|
| `docs/specs/releases/v0.2.0/spec.md` | v0.2.0 リリース仕様 |
| `docs/specs/releases/v0.2.0/evaluation.md` | v0.2.0 評価設計（#57） |
| `docs/specs/releases/v0.2.0/project-init.md` | v0.2.0 project-init 統合境界（#56） |
| `docs/specs/releases/v0.3.0/spec.md` | v0.3.0 リリース仕様 |
| `docs/specs/releases/v0.3.0/boundaries.md` | v0.3.0 4者責務境界（#80） |
| `docs/specs/releases/v0.3.0/observation-pilot.md` | v0.3.0 観測パイロット指標 |
| `docs/specs/releases/v0.4.0-package-manager-distribution.md` | v0.4.0 パッケージ配布仕様 |
| `docs/specs/releases/v0.5.0.md` | v0.5.0 先行完成版仕様（全配布チャネル正式公開 + 実利用検証） |
| `docs/specs/releases/v1.0.0/spec.md` | v1.0.0 正式完成版仕様（Status: draft。v0.5.0 実利用結果を踏まえ完成を確定。現行リリース統合基線は release-1-0-0） |
| `docs/specs/releases/v1.0.0/goal.md` | v1.0.0 goal・完了 predicate・proof 契約（#469。GOAL_REACHED の判定正本） |
| `docs/specs/releases/v1.0.0/holdout-ab.md` | v1.0.0 holdout A/B 実利用効果の pre-registered 実験設計（#337 G04。実験前に判定規則を固定） |
