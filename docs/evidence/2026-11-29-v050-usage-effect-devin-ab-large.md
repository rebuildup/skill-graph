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

Primary: **successful skill load** = native skill invocation、または
既存する `SKILL.md` に対する body 取得を意図した read。具体的には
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
call を `analyze_devin_ab.py` で経路非依存に parse した
（`out/devin/analysis.json`）。再現用の runner / analyzer /
task 生成 script / 58 case snapshot / 最小 template は
`evals/experiments/devin-ab-large/` に保存し、skillbank 複製・
Devin export・runner log は実験時の `SG_AB_HOME` 配下の ephemeral
artifact とした。

| arm | sessions | successful loads | loads/session | sessions with load | required reach |
|---|---:|---:|---:|---:|---:|
| ctrl | 58 | 36 | 0.621 | 19/58 (32.8%) | 19/52 (36.5%) |
| treat | 58 | 120 | 2.069 | 52/58 (89.7%) | 49/52 (94.2%) |

相対増加（treat vs ctrl）: successful skill loads/session **+233%**、
session with load **+174%**、required-skill reach **+158%**
（+57.7pt）。session-level の二値比較は Fisher exact で
session-with-load p≈2.4e-10、required-hit p≈3.1e-10。

内訳（両群同一定義）:

- route: ほぼ全てが直接 `SKILL.md` read。ctrl `read=34/native=2`、
  treat `read=119/native=1`。detection は `file_read` が主で、
  `shell_read` は ctrl 8 / treat 3、`native_invocation` は ctrl 2 /
  treat 1。partial read・missing file・path mention/list/stat は
  load に計上していない（nonload events は ctrl 1 / treat 2）。
- treat の recommendation→load: recommended skill を 1 件以上 load
  した session は 52/58。recommendation 総数は 138（空 rec を含む
  task 平均約 2.4 件/ session）。
- 副作用: unnecessary load events（required/optional のどちらにも
  無い distinct skill）は ctrl 11 / treat 53。注入は関連 skill だけで
  なく周辺 skill の探索も増やすため、load 総量には optional/周辺
  skill が含まれる。required reach の改善とは別に読む。
- rereads（同一 session 内の同一 skill 再読）は ctrl 2 / treat 2。

解釈上の注意: workdir を `/tmp/sg-exp-large/work/<arm>/<task>` に
置いたため、ctrl も parent 配下の `skillbank/` を filesystem 探索で
発見し得た。実際 ctrl load の 34/36 は `/tmp/sg-exp-large/skillbank`
配下であり、真の skill-blind baseline より ctrl が有利な条件だった。
それでも inject 群が loads/session で約 3.3 倍、required reach で
約 2.6 倍になったため、効果は保守的な下限として読むのが妥当。

推薦入力の補足: treat の recommendation は task `prompt`
（`query` + `Context:` 行を含む全文）を `recommend --query-stdin`
へ流して生成した。dataset を structured `query`/`context` で評価
する `bench` では required recall@3 は 52/52 だが、prompt 全文入力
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
prompt-style 出力を使っているため、報告する load 効果は保守的な
下限として読む。

結論: native invocation ではなく route-independent successful
`SKILL.md` load を主指標にすると、skill-graph の path 注入は
実利用の skill load を大幅に増やす。OpenCode で見えた null は
「runtime が既に surface する条件」での結果であり、surface されない
skill 集合への注入では Devin 大規模 A/B で正の効果を確認した。
