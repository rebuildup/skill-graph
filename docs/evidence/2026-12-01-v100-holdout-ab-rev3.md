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

## 進行状況追記（2026-12-03 03:0x JST）— runner rev5 と実験/製品同一性の照合

### runner rev5（本 commit、`77da78e`）

#339 独立確認の指摘を受け、結果確定前に実験基盤の欠陥を修正:

- `run.py`: harness の stdout/stderr を `capture_output` ではなく `transcript.jsonl`/`stderr.log` へ直接 stream 化。run.py 自体の SIGKILL でも部分 transcript が残り、attempt 証跡の喪失を防ぐ（timeout 時も部分出力が残る）。
- `run.py`: `session.json` を tmp+`os.replace` で atomic 書込み。書込み途中 kill で壊れた JSON が resume 時に新規 attempt 扱いされるのを防止。
- `run.py`: `preserve_attempt` が既存 `.aN` artifact を上書きしないよう一意名を選択（rename 連鎖が中断した場合の二重改名で証跡を潰さない）。
- `run.py`: stale な `opencode.json.exp-bak` を **runtime 不問**で起動時に復元。従来は opencode cell の起動時のみで、SIGKILL 後にユーザーの global opencode config が退避されたまま次の opencode run まで残り得た。
- `analyze.py` rev5.1: `timely` の `first_req and total_events` を `first_req is not None` 判定へ（falsy-seq 罠。seq=0 の load が `None` に落ちる）。

### 実験対象と release-1-0-0 の同一性照合（`1ceaaf8` vs `f3fc5c8`）

実験が測る product surface と最終候補の差分を全件分類した。実験側 product = `target/release/skill-graph`（2026-12-01 build、intervention rev3 文言を `strings` で確認済み）+ rev3 worktree の `src/assets/opencode-plugin.ts`（`materialize_plugin` が毎 run bytes 比較で再配置）+ `.agents/skills` corpus。

| surface | 実験（rev3） | release-1-0-0 `f3fc5c8` | 計測への影響 |
|---|---|---|---|
| `src/hook.rs` prompt 注入文 | "candidate skills for this task — … safe to ignore"（#477 fix） | "skills relevant to this task — … relying on it"（旧文） | **あり**。treat arm の注入文が製品で異なる。rev3 が検証するのは新文面であり、release は旧文面のまま。→ **PR #489 merge で rev3 intervention が release へ載り同一化する前提**。merge 後は実験と製品の注入文が一致 |
| `src/assets/opencode-plugin.ts` 同上の注入文 | 新文面 | 旧文面 | 同上（opencode treat arm） |
| `opencode-plugin.ts` `acquireProc` | 旧実装（race あり、bounded） | #506 slot handoff 修正済み | 実質なし。race は 4 並列超過時の稀な経路で、修正は cap を正す方向。実験 session あたりの skill-graph 子プロセス並列度では未観測領域 |
| `opencode-plugin.ts` 定数名 `MAX_INJECTED_DEPS`→`MAX_LOAD_RECOMMENDATIONS` + parity test | 旧名 | 新名+test | なし（rename と test のみ、runtime 不変） |
| `src/search.rs` | `first_readable_copy` 抽出前 | 抽出後+コメント | なし（pure refactor、推薦集合は同一） |
| `.agents/skills` corpus | 旧 prose | github-delivery/quality-gate/skill-selection の 3 file 微修正 | **小**。3 skill は task の expected set に含まれるが、diff は frontmatter（name/description=推薦 metadata）に触れず本文 prose のみ。推薦集合は不変、load される SKILL.md 本文が微差。accept する差分として記録し、freeze 時に再評価 |
| `skills/*` symlink、`skills-lock.json` | なし | あり | なし（実験 CORPUS は `.agents/skills` のみを読む） |

### 結論と残る条件

- 実験結果を最終候補へ適用する根拠: **PR #489（base `release-1-0-0`）の merge により intervention rev3（hook/plugin 注入文・runner・task set・parser/observe/analyze）が release へ統合され、実験が測った surface と出荷 surface が一致する**。search.rs/plugin の残差分は runtime 挙動を変えない refactor・rename・bounded race 修正のみ。
- corpus prose 差分は推薦 metadata 不変のため受容。verdict 確定後・freeze 前に「実験 corpus = 出荷 corpus」でない点を proof index へ明記する。
- binary provenance: `target/release/skill-graph` は 2026-12-01 build。`strings` で "candidate skills for this task"/"safe to ignore"（intervention rev3 文言）を確認。rev3 branch の src/ 変更は 184178c（当該文言）以降なく、binary = rev3 product code と一致。**実験完走まで `target/release` を rebuild しないこと**（途中で binary が変わると cell 間で product が混在する）。

## 進行状況追記（2026-12-03 03:4x JST）— codex cell 完走・暫定 verdict

- **codex 全 4 cell 完走**: r6 で 320 session 全て FINAL（ok=312 / error=8、各 cell ok=78+error=2）。quota_abort なし。
- **opencode**: r7 で ok=16 / error=3 / quota_abort=301（quota 待ち retry 中）。
- **claude-code**: r8 で ok=42 / error=4 / quota_abort=8 / 未着手≈266（`:free` 日次上限待ち）。
- **codex 暫定解析**（analyze.py rev5.1、`--runs r6` のみ、verdict 規則は `timely` 非依存のため確定値と同一）:
  - **P1(miss): FAIL** — diff=+0.250（閾値 ≥0.25 ちょうど）、treat_reach=0.375 < 必須 0.50、fisher p=0.00043、forbidden guard 0.0 で guard 自体は PASS。reach 絶対値不足で FAIL。
  - **P2(sufficient): FAIL** — noninferiority reach の upper95=0.10083 vs 閾値 <0.10 を **0.0008 だけ超過**（treat_only=6/ctrl_only=7, n=80）。load_guard・outcome・check_pass 差は全て PASS 圏。T=80 でも power が境界に乗る結果で、従来の「power-limited FAIL/INCONCLUSIVE 受容 or spec 改訂」判断がより鮮明になった。
  - miss cell の treat は unreachable+forbidden/session が ctrl 0.425→0.238 へ改善（#477 文面修正の guard-breach 抑止効果を示唆）。
- 公式 `analysis.json` は全 runtime cell 完走後に生成する（本暫定値は preview であり証跡の正本ではない）。

## P1 失敗段階別分析（2026-12-03、codex/miss 確定分）

analyze.py rev5.1 の per_task 出力を段階別に分解した（`/tmp/stage_analysis.py`、obs は observe.py rev7 の transcript parse、recommendation は session.json の recommendation_events）。

### 段階分類（treat, required_hit=False の 50 session）

| stage | 定義 | 件数 |
|---|---|---|
| gen | expected_required のいずれも recommendation event（prompt_submit/skill_load 全 trigger）に未出現 | **40** |
| present | 推薦されたが emitted=false（注入されず） | 0 |
| select | 推薦+注入されたが model が SKILL.md を load しなかった | **10** |

→ P1 の到達不足は **候補生成（retrieval/ranking）が支配的**。選択段階の損失は 20% に留まる。ctrl は推薦機構なしで reach 0.125（native discovery のみ）。

### gen 段階の offline 再現診断

各 gen-miss session について、hook と同一条件（同一 binary・同一 query=task prompt・同一 corpus root・context=""）で `recommend --max 64` を offline 実行:

- **39/40 で required skill が ranking に ABSENT**（cap 問題ですらなく score 圏外）
- 1/40（ab-03 code-naming）のみ rank 4–5（注入 top-3 の cap 圏外、ただし max=5 の recommend 自体には入る）

never-recommended required skill の頻度: code-naming 12, engineering-decisions 7, correctness-assurance 6, onboarding 6, system-quality 6, diagnosing-bugs 5, design-refinement 4, writing-discipline 4, github-delivery 2, quality-gate 2。

### 根本原因

推薦は name/description/keywords の **lexical term overlap** のみ（embedding 不使用、spec §6）。失敗 skill の多くは **日本語 description** で、英語 task prompt との語彙が一致しない。`keywords:` frontmatter を持つ skill は限られ（onboarding/quality-gate/diagnosing-bugs 等）、aude-skills 管理の code-naming/design-refinement/engineering-decisions/correctness-assurance/system-quality は **keywords 未整備**。例: ab-02（「週次レポートの件数が誤り」→ diagnosing-bugs 期待）は prompt 語彙（prints/completed/count）と description/keywords（diagnosis/bugs/crash/regression…）が完全非重複で score=0。

### #480 との関係

skill_load trigger の関連推薦（dependency/reference/conditional/related）は model が何かを load した後にしか発火しない。gen 段階で required skill が一度も候補に上がらない session では #480 経路でも救済不能 — 今回の miss の 80% がこの構造。

### 対応方針（要 spec 判断、Git 正本へ記録）

1. **corpus 側**: aude-skills の該当 skill に英語 trigger keywords を整備（onboarding/quality-gate 先例、#203 crosslingual 対応の延長）。実測 miss 語彙に限定せず各 skill の実際の適用条件を正直に列挙する。
2. **検証**: corpus 更新は実験途中の介入変更にあたるため rev3 には適用しない。採用時は corpus-level の offline bench（実 corpus root + 観測 prompt の required_recall 前後比較）を独立検証として事前確定し、必要なら holdout rev4 を別実験として事前登録する。rev3 結果を改善後 product へ流用しない。
3. **engine 側**: 英語 synonym/gloss 拡張は spec §6 の lexical-only 設計への変更を伴うため別判断。

## P1 改善の offline 検証（2026-12-03、第1弾: corpus keywords）

rebuildup/aude-skills PR #249（keywords-crosslingual-p1）で 9 skill に英語 trigger keywords を追加。検証用に vendored corpus（rev3 の `.agents/skills`）へ同一 keywords を適用した `/tmp/corpus-kw` を作り、gen-miss 40 session の required skill について `recommend --max 64` を前後比較:

- required skill の top3 出現: **0 → 10**、any-rank 出現: **1 → 14**（40 session 中の required-skill インスタンスベース）
- 残り absent は「Add `taskflow stats`」型の generic imperative prompt で、skill を識別する語彙を prompt が持たないものが大半

### 残差分の原因分解

- **屈折語尾の非対称**: `term_matches` の複数形 tolerance は field 側複数形にのみ効き、query 側の屈折形（crashes/tasks/prints）は singular keyword に一致しない。naive singularization の simulation では absent 49 件中 **2 件のみ救済** — morphology は副次的原因
- **EN_GLOSS**（#319 の curated synonym table）は flags/tests/migration 等 ~30 組をカバーするが一般的な語形変化は対象外
- **本質的限界**: lexical retrieval は prompt が skill 識別語彙を含まない限り候補を生成できない。spec §6 で embedding を不採用とした以上、残りを埋めるには (a) description 自体の語彙拡張（限界あり）、(b) engine の意味的拡張（spec 変更）、(c) P1 閾値の spec 判断、のいずれかが必要

### 暫定評価

keywords 整備は正当な改善で gen-miss の約 1/4 を回収する見込みだが、単独で treat reach 0.50 へ到達するには不足の可能性が高い。#509 に検証結果と残る判断点を記録済み。採用は実験完走後・独立検証（offline bench or holdout rev4）の枠組みで行う。

## #480 実スキル本文取得の実測証拠（codex treat cells、2026-12-03）

skill_load trigger の load-time 推薦（dependency/reference/conditional/related、#480 / ADR-0008）が実 session で本文取得へ繋がったかを r6 codex treat 全 session で集計:

- skill_load-triggered recommendation events: **127**（miss+sufficient、80 session×2 condition）
- emitted=true（実際に注入）: **82**、emitted=false: 45（内訳 `no_load_candidates`=43＝推薦候補なし、`dedup_skip`=2）
- recommended skill instances: **157**、うち session transcript で SKILL.md 本文 load が観測されたもの: **49（31%）**

注入→本文取得の conversion は prompt-time 推薦と同程度のオーダーで、#480 の契約（load 契機で依存/関連 skill を提示し、model が実際に本文を読む）が実機で機能していることの証跡。event の recommended[] は kind 別内訳を持たないため class 別の conversion は本集計の対象外（class 別は unit/plugin test が担保）。
