# v1.0.0 holdout A/B — 実利用効果の pre-registered 実験設計

Date: 2026-11-30
Status: **terminated 2026-12-03** — rev4 実験はユーザー指示により
中途終了（G03/G04/§4.1 の goal spec 改訂に伴う）。本書の
pre-registered 設計・判定規則・runner は rev4 branch（PR #514）と
`docs/evidence/` に保存。効果検証は goal spec 改訂版の
実利用観測 + offline bench + 部分実験結果の併記へ移行。
Issue: #337（G02/G03/G04）, #336（注入面知見）, #207
正本: `docs/specs/releases/v1.0.0/goal.md` G04、`docs/specs/evaluation.md`、
`docs/specs/releases/v0.3.0/observation-pilot.md`

## 1. 目的と位置づけ

v1.0.0 goal G04 は「出荷 adapter/plugin を用いる独立 holdout の
A/B」で、native discovery が必要 skill を見落とす条件での到達改善
（P1）と、native surface が十分な条件での非回帰（P2）を別命題と
して検証することを要求する。

既存証拠（再利用・再実験しない）:

- Devin 58 task × 2 arm（`docs/evidence/2026-11-29-v050-usage-effect-devin-ab-large.md`）:
  simulated prompt-prefix 注入で observed load 0.621→2.069/session、
  required reach 36.5%→94.2%。**出荷経路ではない**ため本実験の
  期待値・判定根拠には使わず、条件付き効果の存在確認として保存する。
- OpenCode null（`docs/evidence/2026-11-28-v050-usage-effect-ab.md`）:
  小 corpus・native surface 十分条件で差なし。P2 の背景条件として保存。
- OpenCode `SKILL_GRAPH_INJECT_PATHS=1` 単発確認
  （`docs/evidence/2026-11-29-v050-opencode-inject-paths.md`）:
  opt-in path 注入の配送経路確認。default 経路の効果ではない。
- H3 pilot（`docs/evidence/2026-11-29-v050-usage-effect-devin-ab.md` Phase C）:
  runtime 不可視 root では注入が唯一の到達経路で 23/24 vs 0/24。
  ただし simulated prefix であり出荷経路の証明ではない。

本実験は **default の出荷経路**（各 runtime の plugin/adapter が
実際に配送する注入文面・配送タイミング）だけを介入とし、実験用の
prompt 書き換え・模擬 prefix・未出荷 flag を介入に使わない。

## 2. 検証命題（falsifiable）

- **P1（改善命題）**: skill が runtime の native surface に載らない
  配置（MISS 条件）で、出荷 plugin/adapter の推薦配送が ctrl に対し
  required skill への実 load 到達を実質的に改善する。
- **P2（非回帰命題）**: skill が runtime の native surface に載る
  配置（SUFFICIENT 条件）で、同じ出荷経路の介入が required skill
  到達・不要/forbidden load・task 成功を実質的に悪化させない。

PASS は §6 の判定規則の成立を要求する。null・負効果・検出力不足は
正直に報告し、未達を PASS にしない。

## 3. 実験条件（実行前に固定）

### 3.1 Runtime / model / 配送経路

| runtime | treat 配送経路 | ctrl | 状態 |
|---|---|---|---|
| OpenCode | 出荷 plugin `src/assets/opencode-plugin.ts`（`scripts/check/plugin/source-sync.sh` が npm package 同梱物と同一性を保証）を project `opencode.json` の `plugins` に `file://` 登録。`SKILL_GRAPH_BIN`=候補 binary、`SKILL_GRAPH_EVENT_LOG`=実験用 log に分離。**default 注入（name のみ、`SKILL_GRAPH_INJECT_PATHS` なし）** | 同一 runtime/model/project で plugin 未登録 | 実施対象 |
| Codex | `skill-graph adapter enable codex` が生成する hook 配置を isolated `CODEX_HOME` へ適用（`--project` 相当の project 設定） | 同一条件で hook なし | 実施対象（quota/infra で不能なら NOT_RUN として理由記録） |
| Claude Code | 出荷 adapter hook（`adapter enable claude-code`） | 同上 | **owner の `/login` 待ちで現時点 NOT_RUN**。利用可能になった時点で同一 task set・判定規則で実施し、未実施のまま G04 を PASS にしない |

- Devin CLI は出荷 adapter/plugin を持たないため本実験の runtime に
  しない（G03 の実 runtime 証拠要件とも混同しない）。
- model は runtime ごとに両群同一のものを固定し、model id・runtime
  version・実行日時を run manifest に記録する。無料枠 model を使う
  場合はその旨を記録し、quota による中断は §5 の retry 規則に従う。
- treat の配送が `emitted=true`（model context 到達）であることを
  event log で session ごとに確認する。配送失敗 session は
  delivery=fail として記録し、効果判定からは除外せず失敗として数える
  （§6 の guard に反映）。

### 3.2 Corpus と配置条件

- corpus: 本 repo の `.agents/skills`（実利用 skill 24件）を唯一の
  skill 集合とする。fixture skill・架空 skill は追加しない
  （「実用 corpus」の要求）。SKILL.md 本文は改変しない。
- **MISS 条件**: corpus を `<project>/skills/<name>/SKILL.md` に配置。
  skill-graph の既定 root（cwd `skills/`）では発見されるが、各
  runtime の native surface（OpenCode: `.agents/skills` 等、Codex:
  実機 smoke で確定）が列挙しないことを setup smoke で実証する。
  native surface が `skills/` を拾う runtime では当該 runtime の
  P1 を NOT_APPLICABLE とし理由を記録する。
- **SUFFICIENT 条件**: 同一 corpus を各 runtime の native surface
  配置（OpenCode: `<project>/.agents/skills/`、Codex: smoke で確定）
  に置く。skill-graph の root 解決でも同一 skill が見えることを
  setup smoke で確認する。
- 両条件で ctrl は skill-graph を一切介さない（plugin/hook なし、
  `SKILL_GRAPH_*` env なし、event log なし）。

### 3.3 Task set（独立 holdout）

- `evals/experiments/v1-holdout-ab/tasks.jsonl` に **T=40** task を
  実験前に commit する。canonical dataset（`evals/dataset/cases.jsonl`
  の 60 case、holdout-* 15件を含む）の query/context/語彙を再利用
  せず、skill description の語彙を prompt に含めない
  （dataset schema の holdout 規則を継承）。
- 各 task は `id` / `prompt` / `expected_required` / `expected_optional` /
  `forbidden` / `check`（機械判定可能な成功条件、または `null`）/
  `rationale` を持つ。ground truth は task 作者が corpus の
  description を読んで独立に付与し、観測済み呼出履歴を label に
  しない。
- corpus 24 skill に対し required/optional/forbidden が偏らないよう
  配置し、負例（required 空・forbidden のみ到達しうる task）を
  最低 4 件含める。

### 3.4 群構成と session 分離

- cell = runtime × 条件（MISS/SUFFICIENT）× arm（ctrl/treat）× task。
  1 cell あたり T=40 session、runtime あたり計 160 session。
- 各 session は fresh な project copy（template を git init した
  使い捨て repo）・session 専用 event log で実行する。出力・
  project は skill-graph repo の外（`/tmp/sg-v1-holdout-ab/`）に
  置き、runtime の project discovery が本 repo の skill/config を
  拾わないようにする。前 session の state・cache・会話履歴を
  持ち越さない。
- OpenCode の user-global config（`~/.config/opencode/opencode.json`）
  は OS user DB 由来の固定 path で env による退避が効かず、かつ
  本ホストでは skill-graph plugin/MCP が登録済みのため、実験中は
  runner が file を一時退避し ctrl/treat 双方に対して neutralize
  する（`run.py`、終了時に復元。中断時は `.exp-bak` から復旧）。
  provider auth は data dir（`~/.local/share/opencode`）側にあり
  HOME 分離では失われるため、HOME は実値を使い config のみを
  統制する。treat の discovery は `SKILL_GRAPH_ROOTS` で実験
  corpus に pin し、host 側 skill の混入を防ぐ。
- task 実行順は両群で同一順序とし、実行日時・quota 状態を記録する
  （時間帯バイアスを隠さない）。
- model 出力・runtime の非決定性は試行として全て記録し、成功のみを
  選択しない。

## 4. 観測定義

route-independent load の定義は
`2026-11-29-v050-usage-effect-devin-ab-large.md` を継承する:
native skill tool 呼出、または既存 `SKILL.md` への read-like access
（read 系 tool の file_path、または read 系動詞を含む shell command
が実在する `*/SKILL.md` を対象）。partial read・存在しない path・
path 言及のみ・write/edit・grep/find/ls/stat 等の非本文取得は load
に計上しない。runtime ごとの transcript 形式に対応する parser を
実験前に commit し、合成 fixture で positive/negative control を
検証する。

記録する指標（両群同一定義）:

- **required reach**: task あたり ≥1 件の `expected_required` skill
  を load した割合（primary、task 単位）。session 単位の
  ≥1 required load も併記。
- **observed loads/session**、distinct loaded skills、rereads
  （同一 session 内の同一 skill 再読）。
- **unnecessary load**: load されたが `expected_required` /
  `expected_optional` のいずれにも無い skill。**forbidden load**:
  `forbidden` に含まれる skill の load。
- **delivery / conversion**（treat のみ）: `emitted=true` の
  recommendation session 割合、および emitted に含まれた skill の
  同 session load 率。推薦・注入・mention は load に計上しない。
- **timeliness**: session 内で最初の required load が現れた位置
  （tool call イベント index / 全イベント数）。参考指標。
- **context / latency**: 注入文面の byte 数/件、`skill-graph
  recommend` の warm p95（`perf`/`bench` を corpus で実測）、
  hook/plugin の session あたり追加遅延（計測可能な範囲で記録、
  不可能なら未計測と明記）。
- **task outcome**: `check` がある task は機械判定の pass/fail、
  `null` は unknown。群間で比較し、効果判定の主指標にはしない
  （load 行動と成果物品質を混同しない）。

## 5. 実行・retry・除外規則

- runner / aggregator / parser は `evals/experiments/v1-holdout-ab/`
  に commit し、全 session の prompt・injection・recommendation・
  観測イベントを `prompts.jsonl` / `sessions.jsonl` /
  `observations.jsonl` / `analysis.json` として保存する。
  transcript 全文は ephemeral とし、durable には観測 JSONL と
  digest を残す（会話本文・tool response を repo に commit しない）。
- retry: infrastructure 起因の timeout/crash/export 欠落、および
  **provider capacity abort**（`quota_abort`: transcript が provider
  の quota/rate-limit 失敗を示し、model の完了済み作業 item を
  1件も含まない session）のみ **task×arm あたり最大 1 回**。
  model が作業を開始した後の provider 失敗・その他の
  model/provider error・判定不能は失敗として記録し、除外しない。
  retry の発生と理由を `sessions.jsonl` に記録する。失敗試行の
  artifact は `.a<N>` suffix で退避し全試行を保存する。
  - **2026-11-30 revision**: codex cell で provider usage-limit
    abort を 81 session 確認。うち model 作業 item を含まない
    79 session を `quota_abort`（infra・retry 可）、作業後に
    quota で落ちた 2 session は `error`（失敗・retry 不可）の
    まま分類した。model 未作動の quota abort は製品の効果・回帰を
    一切含まない infra 失敗であり、これを失敗試行として分母に
    残すと provider capacity outage を製品特性として計上する
    計測誤差になるため、timeout/crash と同じ infra 分類へ
    狭く拡張する。判定規則・task・閾値・観測定義は不変。
    適用は分類・retry 規則のみで、実施済み ok/error 試行の
    判定への遡及はない（quota_abort/error の分類のみ既存
    session.json を補正する）。
- 除外: §3.2 の smoke で native surface 前提が成立しなかった
  runtime×条件 cell は NOT_APPLICABLE として理由を記録する。
  個別 session の除外は認めない（全試行を報告する）。

## 6. 判定規則（pre-registered）

統計: task を paired unit とし、session-level の二値指標には
Fisher exact と McNemar exact を併記、率には Wilson 95% CI を付す。
全試行・retry・失敗を分母に含める。

- **P1 PASS**（MISS 条件、runtime ごと）: 以下を全て満たす。
  1. treat required reach − ctrl required reach ≥ **+0.25**、かつ
     treat required reach ≥ **0.50**。
  2. 上記差について Fisher exact p < 0.05。
  3. forbidden load を含む session 割合が ctrl を **+0.10** 以上
     上回らない。
  - ctrl が setup smoke で構造的に skill 到達不能（reach ≈ 0）と
    確認できた場合も、1–3 を省略しない（絶対到達と有意差で判定）。
- **P1 FAIL/INSUFFICIENT**: 上記未達。効果なし・配送は届くが load
  に至らない・検出力不足のいずれかを観測値で区別して報告する。
- **P2 PASS**（SUFFICIENT 条件、runtime ごと）: 以下を全て満たす。
  1. paired 差（treat − ctrl）の required reach について、
     **ctrl − treat の 95% CI 上限 < +0.10**（非劣性マージン 10pt
     = 40 task 中 4 task 分。根拠: OpenCode 先行実験の null 条件で
     観測された群間変動 ±4pt の約 2.5 倍であり、それ以上の回帰は
     「native surface が十分な環境で skill-graph が害になる」実質的
     回帰として扱う）。
  2. unnecessary+forbidden load/session が treat ≤ ctrl×1.5 かつ
     絶対差 ≤ +0.5 件/session。
  3. task outcome の pass 率が ctrl を **−0.10** 以上下回らない
     （check 付き task のみ、unknown は分母から除く）。
- **P2 FAIL**: 非劣性が示せない、または guard 超過。回帰として
  Issue 化し修正→影響範囲の限定再評価を行う。
- **総合**: G04 は本書で実施対象とした runtime 全てで P1・P2 が
  PASS の場合に PASS。owner 依存で実施不能な runtime は BLOCKED
  として未達 ID・必要操作・再開条件を記録し、PASS に算入しない。
  Claude Code が owner login 待ちのままの場合、OpenCode/Codex が
  PASS でも G04 は BLOCKED（部分証拠は保存する）。

## 7. 実施前チェックリスト（全て commit 済みであること）

- [ ] 本書（判定規則・task set・観測定義の固定）
- [ ] `tasks.jsonl`（T=40、holdout 規則適合）
- [ ] runtime 別 transcript parser + positive/negative control
- [ ] runner script（cell 分離・retry・記録）
- [ ] setup smoke 記録（MISS/SUFFICIENT の native surface 判定、
      ctrl の到達不能確認、emitted delivery 確認）

実験開始後に判定規則・task・parser を変更しない。変更が必要な
場合は本書を改訂した新 revision とし、変更理由と影響範囲を記録
する（実施済み試行への遡及適用は禁止）。

### Parser revision log

- **rev1 → rev2（2026-11-30、分析前）**: `observe.py` の shell
  command 走査を「最初の `SKILL.md` 言及のみ」から「全言及・brace
  展開・`*`/`?` glob の session project 解決」へ修正。1 command で
  複数 SKILL.md を読む一般的な形（`cat a/SKILL.md b/SKILL.md`、
  `cat skills/{a,b,c}/SKILL.md`）で load を過小計上し required
  帰属を落としうる欠陥を smoke transcript で確認したため。観測の
  完全性のみの修正であり、両 arm・全 condition に対称に適用される
  （parser は transcript に post-hoc 適用されるため、完了済み
  session を含む全試行が同一 rev2 で再解析される）。判定規則・
  task・閾値は不変。
- **rev2 → rev3（2026-11-30、分析前）**: event に tool output の
  先頭 400 byte を保持し、非 completed status の read 系 event を
  「output に `name:` frontmatter が確認できる場合のみ load 計上」
  に変更。compound command が末尾コマンドの exit code で failed に
  なっても SKILL.md 本文が配送済みのケース（観測 5/47 件）を救う
  ため。配送未確認の failed read（存在しない path への cat 等）は
  従来どおり計上しない。対称適用・判定規則不変。
- **rev3 → rev4（2026-11-30、分析前）**: shell event の kind 判定から
  `NONLOAD_VERBS` 除外を撤廃。`ls; rg --files; cat skills/x/SKILL.md`
  のような発見動詞を併記する compound command（観測の過半数）が
  shell_nonload に落ち、実配送を過小計上していたため。read verb を
  含む command は shell_read、含まないもの（find/rg/ls のみ）は
  shell_nonload のまま。target 抽出は従来どおり literal
  `<dir>/SKILL.md` を要求するため、文字列検索は load に計上されない。
  対称適用・判定規則不変。
- **rev5 → rev6（2026-12-01、rev2 codex 分析前）**: `READ_VERBS` の
  動詞前置 delimiter に `'` `"` `(` を追加。codex は全 command を
  `/bin/bash -lc '<cmd>'` / `"<cmd>"` で wrap するため、read 動詞が
  quote 直後に来る形（`bash -lc 'cat skills/x/SKILL.md; ...'`、
  analysis 対象 codex cell で SKILL.md 言及 command の約 19%・
  41/215 件、
  例: `cat skills/code-review/SKILL.md CONTRIBUTING.md`）が
  shell_nonload に落ち、実配送済み load を過小計上していた。
  flip した command を全件確認し、実 read（cat/sed/python 等）と
  判断した。`grep "cat x/SKILL.md"` のような検索文字列を read と
  誤認する残余リスクは両 arm 対称であり、観測完全性のみの修正と
  して全試行・全 arm に同一 rev6 で再解析する。判定規則・task・
  閾値・観測定義は不変。

### Runner revision log

- **runner rev1（2026-11-30、codex quota abort 対応）**: §5 revision
  に伴い `run.py` に `quota_abort` 分類（quota 署名 + model 作業
  item なし）・attempt 記録・失敗試行の `.a<N>` artifact 退避・
  FINAL/infra status による resume 規則を追加。`analyze.py` に
  cell ごとの status_counts/attempt_total 出力を追加（全試行は
  従来どおり分母に含める）。既存 codex session.json 81件を
  quota_abort 79 / error 2 に補正済み。

### Analysis revision log

- **analysis rev5（2026-11-30、再分析前）**: `analyze.py` の
  `session_observation` が session.json 記録の transcript 絶対 path
  のみを参照し、実行後に runs を別 dir へ移設した session
  （codex cell 約 30%）で transcript を発見できず load が 0 計上
  されていた欠陥を修正。記録 path が存在しない場合は session
  dir 同梱の `transcript.jsonl` へ fallback する。観測の完全性
  のみの修正であり、parser rev2–4 と同じく全試行・全 arm に
  対称適用される。判定規則・task・閾値・観測定義は不変。
  修正前の codex verdict（P1 FAIL / P2 PASS）は load 欠落を
  含むため失効し、rev5 で再分析した値を正本とする。

### Model revision log

- **model rev1（2026-12-01、rev2 treat 再評価）**: rev1 実験で固定した
  OpenCode model `opencode-go/hy4-flash-free` が provider 側で
  `provider.no-route`（Model unavailable）となり再現不能になった。
  同名 model の無料経路 `opencode/hy4-flash-free`（cost=0 を smoke
  で確認）へ model id を変更する。model id が変わるため ctrl の
  再利用は成立せず、OpenCode は **両 arm を新 model で再実施**する
  （rev2 runs は独立 cell として保存し、rev5 解析の ctrl とは
  混ぜない）。Codex は `gpt-6.2-sol` が稼働中のため model 不変・
  ctrl 再利用のまま treat のみ再実施する。判定規則・task・閾値・
  観測定義は不変。

### Intervention revision log

- **intervention rev1（2026-11-30、#478）**: 出荷 default 注入が
  names-only で codex の推薦→load 変換が ~26% に留まった P1 FAIL
  （analysis rev5）を受け、prompt 注入 label を `name (abspath)`
  既定へ変更（`SKILL_GRAPH_INJECT_PATHS=0` で opt-out、Rust hook・
  OpenCode plugin で parity）。deps 注入は両面とも names-only の
  まま。イベント契約（recommended[] = name/digest）は不変。
  これは shipped default の変更であり、本 spec の「default 注入
  （name のみ）」という介入定義は旧 default を指す。rev1 以前の
  treat 試行（names-only）は遡及適用せず保存し、新 default での
  treat cell 再評価を別途実施する。ctrl cell は製品非依存のため
  再利用する。
- **intervention rev2（2026-12-01、#480 / ADR-0008）**: skill-load
  起点の推薦を declared requires のみから四クラス（dependency /
  reference / conditional / related）へ拡張した。conditional /
  related は session の既推薦名 signal で gate され、signal 空では
  abstain する。reason `no_declared_dependencies` は
  `no_load_candidates` に改名。`deps` CLI は declared-requires
  のみの契約を維持する。shipped default の変更であり、rev2 以前の
  treat 試行（rev1 path label + declared-deps load path を含む
  binary）は遡及適用せず保存し、rev1+rev2 の新 default で treat
  cell を再評価する。ctrl cell は引き続き再利用する。

## 8. 限界（正直な申告）

- T=40/条件・arm の検出力は限定的。P2 の非劣性 CI がマージンを
  上回る場合は INCONCLUSIVE であり、PASS とはしない。
- 無料枠 model は能力・quota が変動しうる。model id を固定しても
  provider 側の非決定性は残る。
- headless 非対話 session であり、対話的修正・長期 session の
  行動は対象外。
- OpenCode free model では task outcome の機械判定可能な成功が
  限られる場合があり、outcome は副指標に留める。
- 実験用 project は使い捨てであり、実プロジェクトの skill 配置・
  運用を代表しない。
