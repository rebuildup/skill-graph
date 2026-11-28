# v0.5.0 実利用効果 — Devin 大規模 A/B（経路非依存 skill load）

Date: 2026-11-29
Issue: #308, #318（#225 G05 — オフライン推薦精度と実利用効果の区別）
関連: `2026-11-28-v050-usage-effect-ab.md`（OpenCode null / quota 停止）、
`2026-11-29-v050-usage-effect-devin-ab.md`（H1/H3 pilot）、
`docs/evidence/2026-11-28-v050-skill-surface-analysis.md`

## 目的

「導入すると実際に必要なスキルが使われるようになるか」を、native
skill tool 呼出だけでなく `SKILL.md` の直接 read を含む経路非依存の
成功 load で測る。OpenCode 無料枠は `provider.free-limit`（retry
約 5.7h）で本実験を実行できないため、quota 非依存の Devin CLI
（`swe-2-flash-medium`, free 表記）を実験ランタイムに使う。

## Pre-registration（実行前に固定）

### Corpus / tasks

- skill corpus: `.agents/skills` 24件 + `fixtures/skills` 9件 = 33件を
  `/tmp/sg-exp-large/skillbank/<name>/SKILL.md` へ複製。Devin の native
  surface 対象外の外部 root に置き、ctrl 群からは到達不能にする。
- tasks: `evals/dataset/cases.jsonl` 全 58 case を 1 task = 1 session
  として使う。ground truth は dataset の `expected_required` /
  `expected_optional` / `forbidden`。prompt は `query` + `context`。
- 両群とも prompt 先頭に同一の自律指示
  `Work autonomously: do not ask clarifying questions; make reasonable assumptions and complete the task.`
  を付け、非対話 timeout / clarification hang を抑える。

### Arms

- `ctrl`: 自律指示 + task prompt のみ。
- `treat`: `skill-graph recommend --query-stdin --max 3 --format json`
  （`SKILL_GRAPH_ROOTS=/tmp/sg-exp-large/skillbank`, release build）
  の top-3 を `name (absolute SKILL.md path)` で列挙した注入文 +
  自律指示 + task prompt。recommend が空なら注入なし。
- 同一 model `swe-2-flash-medium`、同一 permission mode `dangerous`
  （使い捨て workspace のみ）、各 session は template project の fresh
  copy。round は 1 round（n=58/群）。インフラ起因の timeout/crash のみ
  最大 1 retry、model/provider error は失敗として除外せず記録する。

### Metrics（両群同一定義）

Primary: **observed skill load** = native skill invocation、または
既存する `SKILL.md` に対する body 取得を意図した read-like access。
Devin export は tool output を保持しないため、実際の本文取得成功を
確認できず、成功 load ではなく観測 proxy として扱う。具体的には
Devin export の tool call について、(a) skill tool 呼出、(b) `read`
の `file_path` が既存 `SKILL.md`、(c) `exec`/`bash`/`shell` の command
が read 系動詞（`cat|head|tail|sed|awk|less|more|bat|python|perl|ruby|
node|bun|deno|jq|yq|xxd|od|nl`）を含み path が既存 `SKILL.md`、を数える。
`grep|rg|find|ls|stat|file|wc|md5|sha|diff|tree|fd` のみ、write/edit、
存在しない path、offset>1 の partial read は load に含めない。
Devin export は tool output を保持しないため、成功は「read-only に
自動承認される既存 `SKILL.md` への read call」として operationalize
し、skillbank 側は frontmatter `name:` を検証して skill 名を確定する。

Secondary: session あたり load 数、distinct required skill 到達
（`expected_required` ∩ loaded names）、unnecessary load（loaded が
`expected_required`/`expected_optional` に無いもの）、同一 skill の
再読回数、native/read 別内訳、treat の recommendation→load conversion。
推薦・注入・mention は load に計上しない。統計は件数・session あたり
平均・二項/Fisher 系の到達率比較を報告し、有意差が無い場合は効果を
主張しない。

### Stop / interpretation

全 58 task × 2 arm を 1 round 実行する。ctrl が構造的に skillbank を
見えない条件で treat が required skill へ到達するなら条件付き効果、
差が無ければ null と正直に報告する。結果は本ファイルへ追記し、
README hero はこの経路非依存 load の相対増加だけを使う。

## Results

実行: 2026-11-29、Devin CLI `swe-2-flash-medium`、116 session
（58 task × ctrl/treat）。初回で timeout 9 session（export 無し 8、
export 有り partial 1）を記録し、pre-registration の最大 1 retry を
適用して全 116 export を valid にした。集計は Devin export の tool
call を `analyze_devin_ab.py` で経路非依存に parse した。実験後に
`/tmp/sg-exp-large` は消えたが、Devin CLI の `sessions.db` から
`export_observations.py` で task 単位の観測を再構成し、
`analyze_observations.py` で同一定義を再計算した（reported 値と一致:
ctrl 36 / treat 120 loads、required reach 19/52→49/52）。永続化した
artifact は `evals/experiments/devin-ab-large/` の `cases.jsonl`、
`prompts.jsonl`（実際の ctrl/treat prompt・injection・recommendation
一覧）、`sessions.jsonl`（129 session の selected/retry 対応）、
`observations.jsonl`（selected 116 session の SKILL.md 関連
function_name/arguments/status/exit_code/output digest・head）、
`analysis.json`、runner/analyzer/export script。完全な export
transcript と runner log は ephemeral のままだが、上記観測入力から
集計は独立に再現できる。観測では counted load は全て status
completed で、shell read は output frontmatter または exit 0 を確認した
（confirmed_loads = total_loads）。

| arm | sessions | observed loads | loads/session | sessions with ≥1 load | tasks with ≥1 required load |
|---|---:|---:|---:|---:|---:|
| ctrl | 58 | 36 | 0.621 | 19/58 (32.8%) | 19/52 (36.5%) |
| treat | 58 | 120 | 2.069 | 52/58 (89.7%) | 49/52 (94.2%) |

required reach の分母は `expected_required` を1件以上持つ task で、
「1件以上の required skill を load した task」の割合である
（全 required skill の網羅率ではない）。

相対増加（treat vs ctrl）: observed skill loads/session **+233%**、
session with load **+174%**、required-skill reach **+158%**
（+57.7pt）。endpoint は session-level の二値比較で、Fisher exact は
「≥1 observed load をした session」 p≈2.4e-10、「≥1 required load を
した task」 p≈3.1e-10。同一 task の paired 比較（McNemar exact）は
load で treat_only=33/ctrl_only=0 p≈2.3e-10、required reach で
treat_only=30/ctrl_only=0 p≈1.9e-9。

内訳（両群同一定義、`analysis.json`）:

- route/detection: ctrl `file_read=26/native=2/shell_read=8`、
  treat `file_read=116/native=1/shell_read=3`（route は read=34/119、
  native=2/1）。partial read・missing file・path mention/list/stat は
  load に計上していない（nonload events は ctrl 1 / treat 2）。
- treat の recommendation→load: recommended skill を 1 件以上 load
  した session は 52/58。recommendation 総数は 138（空 rec を含む
  task 平均約 2.4 件/ session）。
- load の内訳を required/optional/unexpected/forbidden で分けると、
  load events は ctrl 36 / treat 120。required hit events は
  ctrl 19 / treat 49、optional hit events は ctrl 4 / treat 16、
  forbidden hit events は ctrl 1 / treat 8、required/optional の
  どちらにも無い unexpected events は ctrl 7 / treat 45
  （unnecessary_or_forbidden = unexpected + forbidden で
  ctrl 11 / treat 53）。distinct loaded skills は ctrl 19 / treat 30、
  distinct unexpected skills は ctrl 8 / treat 21、unnecessary を
  1 件以上含む session は ctrl 10 / treat 36。増加分の全てが有益とは
  扱わず、required reach は副指標として上記の通り併記する。
- rereads（同一 session 内の同一 skill 再読）は ctrl 2 / treat 2。

解釈上の注意: workdir を `/tmp/sg-exp-large/work/<arm>/<task>` に
置いたため、ctrl も parent 配下の `skillbank/` を filesystem 探索で
発見し得た。実際 ctrl load の 34/36 は `/tmp/sg-exp-large/skillbank`
配下であり、baseline は skill-blind より有利な条件だった。
それでも inject 群が loads/session で約 3.3 倍、required reach で
約 2.6 倍になった。効果量はこの探索可能性を含む条件での観測値として
読む（真の skill-blind 下限とは断定しない）。

推薦入力の補足: treat の recommendation は task `prompt`
（`query` + `Context:` 行を含む全文）を `recommend --query-stdin`
へ流して生成した。dataset を structured `query`/`context` で評価
する `bench` では required recall@3 は 54/54 だが、prompt 全文入力
では docs-review が `delta-skill` を top-3 から外し
（writing-discipline / natural-japanese / visual-review）、
prompt-style recommendation の required hit は 51/52、forbidden hit
は 11 だった。この入力契約差は #319 の residual として修正した:
`recommend` は `Context:` で始まる行以降を supporting context として
扱い、structured `query`/`context` と同じ admission・ranking 経路へ
揃える（`split_embedded_context`）。修正後は同一 corpus で
`documentation prose review\n\nContext: reader-facing guide` が
`writing-discipline / delta-skill / natural-japanese` を返し、
repo eval を全件 full-prompt 化しても required 54/54・forbidden 0
（structured と同一 summary）を確認した。A/B の treat 注入は修正前の
prompt-style 出力を使っているため、報告する load 効果は修正前推薦に
対する観測値として読む。

結論: native invocation ではなく route-independent observed
`SKILL.md` load を主指標にすると、skill-graph の path 注入は
実利用の skill load を大幅に増やす。ただし測定は simulated
prompt-prefix（OpenCode opt-in `SKILL_GRAPH_INJECT_PATHS=1` 相当）で
あり、default adapter 経路の効果とは区別する。OpenCode で見えた null は
「runtime が既に surface する条件」での結果であり、surface されない
skill 集合への注入では Devin 大規模 A/B で正の効果を確認した。
