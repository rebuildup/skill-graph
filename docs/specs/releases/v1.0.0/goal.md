# v1.0.0 — Goal and acceptance proof contract

Status: #469 による #207 の実行・受入契約。**2026-12-03 改訂（ユーザー指示）**: G03/G04/§4.1 を実利用証拠ベースへ改訂し、人工 holdout A/B 実験（rev4）と quota 待ちは中途終了。既存証跡は全て保存し、効果検証は実プロジェクト常用の観測・offline bench・部分実験結果の正直な併記で行う。機能仕様は [v1.0.0.md](spec.md)、公開契約は [contracts.md](contracts.md) と既存 ADR、実装単位は #337–340/#398 および子 Issue を参照する。従来の要求・非目標は維持する。この文書は完了判定と証拠の契約を一元化するものであり、既存の機能仕様の複製ではない。

## 1. Goal

公開済み v0.5.0/v0.6.0 の成果と実利用から得た問題を収束させ、skill-graph v1.0.0 を **実際に導入・利用でき、必要なスキルに到達させ、公開契約を守ることが検証された完成版の release-ready candidate** にする。

開始時観測: release-1-0-0 = f248376beed9bb39839d9d32307eeab95a92ffd7。#451/#467 等の修正と #337–340 の最新受入マッピングを継承する。これは着手基準であり freeze SHA ではない。最新 remote を再取得し、既存の成果・open PR・依存を保全する。採用済み skills-lock.json を正本とする（開始時 aude-skills 2ac7951c01cdce3a59dade7eb6434e9b13382cb8、design-skills 3d1480e754f24a884fb7a94620c10885120310de、writing-skills c631933e5799fa1a1c418053557fd2cce1800076、code-review d65391149dbb5fe76478e76fa8d5122b2aa5a70e）。

## 2. Completion predicates

各 ID は下記の性質と既存受入の両方を満たす。単なる Issue close、CI green、インストール済み、予定の記載を証拠としない。必要な証拠がなければ未達。既存証拠は対象 inputs/環境/契約の同一性が示せる範囲で再利用する。

| ID | 完了条件 | 必須 proof |
| --- | --- | --- |
| G01 / #398,#340 | v0.6.0 の全公開経路の収束 | GitHub Release と全6 npm package、crate、Homebrew、mise の実取得・版・承認 manifest との digest 対応。npm の v0.6.0 OpenCode 単一版 provenance 例外のみ既存決定を適用、他5 package の OIDC provenance を実検証。実際の marketplace install/disable/update と公開物を照合。認証のみ owner に依頼。 |
| G02 / #337,#534 | 公開版から v1 候補への全機能・契約の成立 | CLI の spec 記載全コマンドと JSON/schema、MCP 実 client の initialize/list/全4 tools（recommend/references/discover/resolve）、roots/鮮度/read-only/エラー復旧、hook/plugin/adapter の正常・異常・設定往復、observe v2 と v1 migration を既知 oracle と照合。候補の実バイナリで実施。 |
| G03 / #337,#451,#534 | 出荷経路の契約同等性と実利用での推薦→情報利用を確認 | CLI/hook/plugin/adapter の正常・異常・設定往復、payload schema、dedup、通常 Markdown read の早期除外、fail-open/disable、prompt-time/mid-task、native invocation・SKILL.md Read・通常 document Read の対応範囲、標準リンクの exact set + continuation を契約テストと実コマンドで検証する。実モデルセッションの証拠は人工実験ではなく実プロジェクト常用の観測で取る: 出荷経路を実プロジェクトへ導入し、実作業中の recommendation→skill_load / reference_recommendation / document_read を `observe` で収集する。各 runtime の出荷経路につき、無料 quota の範囲で少なくとも 1 件の実セッション end-to-end を目指し、quota が許さない場合は transport-level 検証（hook payload・plugin load・adapter roundtrip）と未検証範囲の明示記録で代替する。quota の回復・人工実験完走は完了 gate にしない。 |
| G04 / #337,#336 | 実利用に基づく効果の誠実な検証 | 既存証跡（Devin 58×2、OpenCode null、rev4 部分 A/B）をそのまま保存・報告する。rev4 は codex/miss のみ実質的に観測でき、sufficient cell 未実施・opencode/claude-code は quota 制約で部分的 — 人工 holdout A/B の完走は要求せず、中途終了の全試行（quota_abort 含む）を証跡として保持する。収束の判定材料は 3 系統: (a) freeze 候補の offline bench gate（required recall・forbidden_hits=0・negative abstention）、(b) 実プロジェクト常用期間中の `observe` 観測（delivery/conversion/unnecessary/forbidden/timeliness を分布と不確実性つきで報告）、(c) 観測された回帰・欠陥の修正完了。実利用観測に事前固定の合否閾値は課さず、観測値・部分 A/B 結果・bench を併記して正直に報告する。null・負効果も隠さない。既存評価条件での効果と新条件の効果を混同しない。 |
| G05 / #337,#410 | 対応環境・更新・移行が成立 | Linux/macOS x64/ARM64 の対象 matrix、WSL2、npm/bun/pnpm・cargo・brew・mise、marketplace を、各契約が適用される実環境と実配布形式で検証。旧版→候補の upgrade/rollback、旧 v0.3.x 設定移行、解除/削除後 fail-open、非対応 Windows での非破壊、pc-setup lock/dotfiles opt-in を確認。CI native runner はその OS 機能の実証に利用可。実機固有要件は実機で。適用されない組み合わせには契約上の理由を記録。 |
| G06 / #338 | 文書・導入体験完成 | 英語 README 正本と日本語別版、実データ図版の light/dark/狭幅レビュー、plugin-first Quick start と代替 PM、runtime 設定/trust/解除、英語詳細ガイドと MCP/observe 導線、公開版表記の正しさ。利用者向けコマンドの実行証拠と公開物の内容を確認。現在版と未公開候補を混同しない。 |
| G07 / #339,#225 | コード品質・安全性・契約の最終収束 | 全領域の既存 review coverage と修正 SHA を対応付け、最終差分を fresh-context 独立 Standards/Spec review。発見した実質的欠陥は Issue 化し再現/修正/回帰/独立確認を完了。型・命名・責務・依存方向・境界・競合・資源上限・安全性・互換性・失敗時の挙動・gate honesty を確認。未保守依存/advisory/license/MSRV/OS を再照合。形式検証が必要な性質は correctness-assurance に従い選定し、全称命題を有限テストから推定しない。 |
| G08 / #207,#340 | freeze・全配布物の release readiness | scope/版/候補 SHA を固定し、既存 check/eval/perf/contract と必要な全 stage-specific checks を実行。現行 eval の required recall@3=1.0、forbidden=0、negative cases abstention を維持し既存性能契約を満たす。全4 native target・全6 npm tgz・crate・plugin 同梱4 binaries の manifest/digest/attestation・build inputs 対応・install verification、promotion と部分失敗復旧を証明。公開前に可能な認証 preflight を済ませ、実公開にしか成立しない検証は G09 へ明示的に分離。 |
| G09 / #207,#340 | 正式公開後の受入（別承認） | 現在のやり取りにおける明示承認でのみ tag 作成・manifest pin dispatch・正式公開・release→main merge。全チャネル v1.0.0 の取得・実動作・registry bytes/provenance・更新・関連統合・証跡を確認し、実際の公開後に完了。 |

### #534 direct-link acceptance overlay

`docs/specs/standard-link-recommendation.md` の AC-01–AC-06 は、この v1.0.0
candidate に追加される G02/G03/G06/G07 の必須 sub-acceptance である。
固定コーパス上の全 direct link の完全性と runtime 上の実利用証拠は別に評価し、
旧 +233% skill-load 計測や人工 holdout は #534 の proof に流用しない。
quota が未提供なら、決定論的な contract / transport proof を完遂し、live
scope のみ未検証として明記する。回復待ちはしない。

**GOAL_REACHED = G01–G08 のすべてが PASS（個別に根拠付き NOT_APPLICABLE の対象を除く）かつ、既知の欠陥・改善残件・未解決の実質的 review がゼロで、最終候補と proof index が固定され、下記 #557 の最終公開前 gate が成立すること。** G09 は goal 達成後に別途明示承認を必要とする。公開前に公開後の結果を要求する循環を作らない。release-ready と released を区別する。

### Final-release closure overlay (#557, 2026-12-06 owner decision)

This overlay is normative and supersedes any interpretation of G01–G09, previous approval, or stopping rules that permits a final release with outstanding work. v1.0.0 is intended to be the completed final product, not a milestone followed by a backlog. An existing published tag or successful artifact freeze does not establish final acceptance.

- **Scope completeness:** inventory every open repository Issue, unresolved substantive review, backlog item, known defect, actionable improvement, outstanding verification condition and relevant external dependency. Map each to a concrete resolution and proof. Resolve all of them, including documentation, usability, distribution, safety, performance, maintainability and actual-use findings. An independently substantiated finding that a proposed change is unnecessary is a resolution, not a deferred improvement. No arbitrary out-of-scope reclassification, label manipulation, close-without-proof, or later-version deferral. Do not assert that unknown defects are mathematically impossible.
- **Pre-promotion hard gate:** G01–G08 PASS, complete authorization and channel preflight, all known findings resolved, no open repository Issues and no unresolved substantive review threads. Close development tracking Issues only against their verified pre-promotion acceptance; use the release PR to track the explicitly separate G09 promotion and post-publication checks, rather than creating a circular Issue that can only close after publication. Capture a fresh, complete GitHub issue/review inventory, exact candidate SHA, manifest and proof revision; deny on missing evidence, failed query, stale candidate, or nonzero unresolved work. Never bypass the gate merely because an owner credential is missing or a freeze is green. Owner approval remains necessary but not sufficient.
- **Public documentation gate (G06, failed at the premature release):** both `README.md` and `README.ja.md` at the published tag and main still call v1.0.0 an unpublished candidate, describe v0.6.0 as current, and present install paths whose required registry artifacts are missing. The historical +233% simulated-prefix load proxy is not proof of the standard-link product's actual effect. Before any final promotion, rewrite and independently review the public README, install guides, diagrams, marketplace instructions, release notes and packaged documentation as one coherent final-product presentation. Explain the actual standard-link behavior, practical usage, supported runtime/OS, exact installation/update/removal routes and evidence limits. Validate all public routes against the actual candidate or approved distribution, distinguish prepublication rehearsal from public availability, and prohibit stale version/status or unsupported performance/effect claims. Do not fix by replacing version strings or passing an asset freshness test alone. Reopen G06 until this acceptance is proved. The actual public-facing state of a premature release must be clearly identified as unaccepted, not silently represented as complete.
- **Final acceptance:** G09 PASS on the actual public artifacts for every required channel; zero open Issues, zero known unresolved improvement items, zero substantive unresolved reviews, all implementation and evidence integrated, and main/release tree equality. Record the final state in the release PR and durable proof. New findings before final acceptance reopen the gate. No artificial experiment or quota wait is required, but G04 natural-use evidence cannot be replaced by fabricated measurements or deemed passed merely because a session was unavailable.
- **Recovery of premature publication:** v1.0.0 was already published on GitHub on 2026-12-05 at tag commit 19b3cb7e853579e2f727addcb554746e87c82bc8 while GOAL_REACHED was unestablished. Preserve the existing tag, immutable registry bytes and published manifest. Treat the release as not finally accepted. Do not dispatch remaining v1.0.0 promotions or claim completion until the owner has reviewed the actual closure proof and authorized the next release action. Previously approved v0.6.0 dependency recovery remains separate. If fixes change published artifact inputs, do not move the tag or replace bytes; prepare a correctly versioned corrective candidate and obtain the owner's explicit release decision. No automatic yank, unpublish or new release.
- **Enforcement and proof:** reconcile the release procedure, ADRs, Issue acceptance and actual release gate configuration; use existing delivery mechanisms, not a parallel framework. Prove negative cases (open Issue, unresolved known finding, missing G evidence, unavailable API, mismatched candidate, missing approval) fail closed. Preserve historical evidence and ensure no already-approved historical artifact recovery is mistaken for a new final release. #557 is the corrective tracking Issue, not a substitute for the other outstanding Issues.

### Real-environment adoption overlay (#600, 2026-12-07 owner request)

The [real-environment adoption contract](real-environment-adoption.md) is mandatory before final-release approval. The owner reports recurring hook failures during normal development. Reopen G03/G05/G06 until the actual Herdr/pc-setup/dotfiles adoption, root-cause repair and public product documentation are proved. An isolated freeze, fixture or registry publication does not satisfy this gate. #600 and its linked downstream work must have no outstanding prepromotion acceptance items. Preserve previous proof and assess only the affected gates; final publication remains separate.

### Link-first product effect and public README overlay (#606, 2026-12-08)

The [link-first effect and public README contract](link-effect-and-public-readme.md) is mandatory. G04 and G06 are reopened; re-admit impacted G03/G05/G07/G08 only on the applicable candidate evidence. Skill-load metrics are supplemental historical/semantic evidence, not proof of standard-link reach or use. Public distribution claims require exact public-route verification; repository manifests, patched caches and candidate installs are not interchangeable with public availability. Preserve earlier incident recovery and observations without treating them as completion of this contract. #600 and #606 must be resolved before final approval.

## 3. Proof admission

proof は「何が、どの対象で、どの前提の下、どの手段で成立したか」を示す検証可能な証拠。数学的 proof は必要な性質にだけ適用し、全製品の完全性を宣言しない。少なくとも以下を満たす。

- **Requirement identity:** G-ID/既存 acceptance 項目/検証する property、契約・テスト・評価計画の revision。
- **Subject identity:** 検証した完全な commit SHA、実行 binary/package の版・digest、設定・corpus/fixture/runner の revision、host OS/arch・runtime/model・toolchain version。実データが機密なら匿名化した fixture/hash/集計入力と再現手順を残す。
- **Procedure and oracle:** 再現できる command、入力条件、期待値・判定閾値（既存 spec または実行前に固定した計画）、実行結果。テストでは実行・成功・失敗・skip 件数、exit code、negative controls を記録し、0 件や no-op の green を排除。
- **Evidence:** commit 固定 path、Actions run/job/attempt、digest/attestation、匿名化済み観測・集計コード・実行ログ/レンダリング・レビュー結果を必要に応じ参照。期限付き artifact のみに依存せず、再検証できる最小証拠を durable に保存。機密、token、会話本文、tool response を公開 Git に残さない。
- **Assessment:** PASS / FAIL / NOT_RUN / DEFERRED / BLOCKED / NOT_APPLICABLE の明示、成立した範囲と未保証範囲、失敗/再試行とその理由、独立 reviewer の根拠。複数試行から成功だけを選ばない。
- **Validity:** 修正後は変更入力と影響範囲を照合。候補が変わったら関連 proof は失効し、再検証または同一性証拠が必要。過去版・別 OS・mock の結果を現候補の実経路 PASS に転用しない。

proof index は docs/evidence/ 配下の v1.0.0 専用記録に G-ID × acceptance × evidence × status を集約する。静的な完了チェックの自己申告で代替しない。既存 runner/manifest/schema を再利用し、機械判定できる gate は実出力と照合する。新たな汎用 proof framework は不要。必要な欠損チェックだけを追加する。freeze 後に生成した index/証跡は候補 SHA を明示し、候補を変更しない別の固定 Git ref/commit または durable artifact を参照する（proof commit と被検証 commit を混同しない）。最終提出に両 SHA と manifest digest を含める。

## 4. Autonomous execution / stopping rule

- goal 起動時・再開時にこの文書の固定 revision と AGENTS.md、skills-lock.json、関連 Issue/PR/Spec/ADR、現 remote を照合する。次の作業は未達 predicate から選ぶ。局所 ticket の検証と統合は github-delivery・quality-gate に従って自律実行する。
- 実 runtime/host を必要とする場合は Agent Router・利用可能な認証済み環境・Devin・CI native runner・別ホストを適切に使う。Devin による模擬介入で Claude/Codex/OpenCode 実 runtime の proof を置換しない。既存権限、予算、環境を尊重し、認証迂回や未承認の従量課金は行わない。
- 所有者にしか実行できない操作は具体的な URL/設定/対象/影響/必要理由を一度に集約する。npm TP 登録（必要な publish 時点に合わせる）、認証/trust、実際に利用可能な host へのアクセス、最終公開承認等。既存 cargo 認証で実行できる公開作業を一律 owner 作業扱いしない。残りの独立作業・preflight・証跡整理を継続する。
- 人間の細かな進行判断を要求しない。新規 finding は既存要求に照らして自律処理し、要求変更・不可逆操作・権限外・予算超過・真に未解決の外部依存のみ escalation。選択肢を提示して通常作業を停止しない。
- 実装・調査・レビューは ticket PR に集約し、重い検証は固定候補に対して行う。通常 ticket landing のためだけに全体 E2E/配布ビルドを反復しない。検証不能を PASS にしない。
- goal を完了として停止できるのは §2 の GOAL_REACHED が成立した時だけ。全独立作業を尽くして必須外部 blocker のみ残る場合は BLOCKED として checkpoint を保存し、未達 ID、証拠、必要な最小 owner 操作、再開条件をまとめて返す。制約による停止は完了ではない。修正して解決可能な FAIL は Issue/PR にして継続する。
- release approval は goal の完了から導出しない。既承認 v0.6.0 の残り promotion は承認済み SHA/manifest に限定し、v1.0.0 は明示承認待ち。公開済み tag/bytes の変更禁止。

## 4.1. Recovery policy (#487, 2026-12-01)

- Claude公式directory掲載は有料契約を要するため今回の非目標。自前marketplace、独立plugin導入、Claude Codeを含む実runtimeのG03/G04は維持。公式掲載を待たない。他の公開経路は実際のregistry/権限/設定を確認し、成立していない手順を繰り返さない。
- 単一modelのquota・公式アカウントの未login・単一hostの不足だけではBLOCKEDを認めない。ただし人工 holdout A/B 実験（rev4）は 2026-12-03 のユーザー指示により中途終了したため、quota 回復を待つ継続的な provider 探索義務はもはや存在しない。G03 の最小 runtime 検証で実モデルセッションが必要な場合は、無料 provider/model・利用可能な認証済み経路・別host を優先して使い、短い実通信・tool-call smoke で実行可能性を確かめる。課金・権限迂回は禁止。実利用観測は実際の日常作業で自然に発生する session を対象とし、観測のためだけの人工 session 量産は行わない。
- rev4 実験の事前固定・途中経過・quota_abort を含む全試行は `docs/evidence/` と PR #514 の branch に保存済みであり、事後的な閾値緩和・FAIL 受容は禁止のまま証跡として保持する。#477 は原因分析と文面修正の要否判断まで実施済み、#480 は rev4 部分データで集計済み — いずれも実利用観測で継続確認する。実利用で観測された回帰・欠陥は Issue 化して修正する。
- npm/cratesの認証・公開権限は実際に使える既存経路を確認し、不足する本人操作だけを集約。macOS検証は利用可能hostまたは適用可能なnative CI runnerを使う。最終監査・候補準備・独立して成立する検証を認証待ちで止めない。freeze後に製品変更が入れば影響証拠を更新する。
- 着手・再開時には rebuildup/aude-skills の最新正式公開版を確認し、必要に応じて更新・適用する。採用版/SHAは証跡であり過去版への固定指示ではない。既存goalの必須条件・公開承認境界は緩和しない。

## 5. Final return

GOAL_REACHED または上記 BLOCKED の時だけ、人間への意思決定を求める。最終報告は (1) 候補 SHA / proof index commit / freeze run ID & attempt / manifest SHA256、(2) G01–G08 の判定と証拠リンク、(3) 残る不確実性・外部操作、(4) 承認後の G09 の具体手順。日々の進捗や session recovery は Git/Issue/PR に保存する。
