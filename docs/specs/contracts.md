# Machine-readable Contracts

`contracts/v1/` は既存 summary・search suggestion と旧 `resolve` の互換 schema。
#534 から CLI `recommend` / `related` と MCP `recommend` は direct reference
page を含む v2 envelope を返し、`resolve` は一般 Markdown locator の
metadata を v2 union に追加する。Event emitter は v2 を出力し、`observe`
は v1 を受け入れて v2 に正規化する。

| Schema | 対象 |
|---|---|
| `skill-summary.schema.json` | discovery / resolve / recommend が返す skill の公開 summary |
| `discovery-output.schema.json` | `discover --format json` |
| `recommendation.schema.json` | `recommend` / `search --format json` |
| `resolve-result.schema.json` | `resolve --format json` |
| `skill-usage-event.schema.json` | 旧 Skill Usage Event（JSONL, v1、observe は引き続き受理） |

| Schema (`contracts/v2/`) | 対象 |
|---|---|
| `recommendation-output.schema.json` | `recommend --format json` / MCP `recommend` の semantic skill suggestion + direct references envelope |
| `reference-page.schema.json` | CLI `references` / `related.references` / MCP `references` の paged direct-edge set |
| `reference-target-resolution.schema.json` | `resolve` の汎用 Markdown destination metadata |
| `resolve-result.schema.json` | `resolve --format json` / MCP `resolve`（v1 skill variants + v2 reference variant） |
| `skill-usage-event.schema.json` | hook/plugin の current Skill Usage Event（JSONL, v2） |

## 横断的な不変条件（#144 監査の構造的要件）

22 ラウンドの監査で反復発見された欠陥クラスを構造的に排除するため、
全実装が従う 3 つの不変条件をここに明文化する。監査は個別 bound の
有無ではなく、これらの不変条件が全入力経路で成立するかを検査する。

1. **保持量の有限性** — 外部入力 (ファイル、stdin、JSON payload、
   transcript、plugin event、dataset) から保持する全 collection
   (Vec/HashMap/String/PathBuf) は byte 数・要素数のいずれかの上限を
   持つ。上限超過時は detail を捨てて counter/診断のみ残すか、入力を
   reject する。retained 推定は実際の割当を過小評価してはならない
   (clone・展開・前処理を含む保守的見積)。
2. **charge-before-work** — 入力サイズに比例する仕事 (走査・比較・
   分類・正規化・直列化) は、実行前に保守的な上限を work/byte
   budget へ課金する。cap が保持量にしか効かず、保持ゼロのまま
   CPU だけ消費する経路を残してはならない。
3. **順序保存 truncation** — 件数・byte 上限による打ち切りは、定義
   された順序 (observe では feed-line seq、その他では決定的 sort)
   の真の prefix を emit する。category 順・発見順など入力順と
   異なる順での打ち切りは、優先順位の偏りを生むため禁止。
   打ち切り後の counter は全入力を集計し続ける (detail のみ欠落)。

## MCP tool surface（`skill-graph mcp`、ADR-0005）

MCP server は read-only 4 tools を公開し、戻り値は対応する CLI
`--format json` 出力と同一の JSON shape を `structuredContent` と
text content の両方で返す。ただし `structuredContent` は protocol
規約上 JSON object を要求される（legacy peer では非 object は
strip される）ため、recommend output は object envelope とする。
`recommendations[]` の要素は v1 `recommendation.schema.json`、
`references` は v2 `reference-page.schema.json` に従う。

| MCP tool | 対応 CLI | 返す contract |
|---|---|---|
| `recommend` | `recommend --format json` | `recommendation-output.schema.json` |
| `references` | `references --format json` | `{"references": <reference-page>}`（text already read / `skills` / `all_skills`） |
| `discover` | `discover --format json` | `discovery-output.schema.json` |
| `resolve` | `resolve --format json` | v2 `resolve-result.schema.json`; `source` supplies the origin for a relative locator |

CLI `references <source>` parses Markdown supplied on stdin; explicit
`--read-source` reads only that named source under its parent root. `--skill`
selects installed skill origins; `--all-skills` pages the complete known
direct graph. MCP `references` accepts already-read `source` + `markdown`,
`skills`, or `all_skills`. None of these operations fetches a destination.
`related` keeps its supplemental skill candidate list under
`recommendations[]` and adds an independent `references` page.

Runtime shell continuations use `references --limit 1 --format continuation`.
This internal output format emits a compact tab-delimited
`UNTRUSTED_REFERENCE_DATA` record. Each row preserves source identity/digest,
a safe source path (or an explicit `<source omitted>` marker), the exact label
and locator, availability, relation, and the `locator_truncated` flag; page
counts and a cursor follow. The reference parser removes control/format
characters and caps source, label, and locator lengths. If a record exceeds
24 KiB, each invocation emits one UTF-8-safe `REFERENCE_PART` with a `PART`
index and SHA-256 of the full row. Repeat the same cursor with
`--continuation-part` set to `NEXT_PART` and concatenate payloads sharing
that digest, without separators. The final part emits `NEXT_CURSOR`.
Remove the part option before following the next cursor. Each response
fits OpenCode's 50 KiB shell output bound. A truncated locator never supports a complete-link-set
claim. Ordinary CLI and MCP paging retains the JSON contract above.

引数 `roots` は tool ごとに optional。未指定時は `SKILL_GRAPH_ROOTS`
→ 既定 root の順で解決する（hook/plugin と同一規則）。`roots` を
明示した場合は配列であることが必須（非配列は `invalid_params`）。
配列が存在する場合、その配列が探索範囲を定義する: `[]` や全要素が
非文字列・32 件超過で落ちた場合でも既定 root へは拡大せず、
診断付きの空の走査に縮退する（#177 と同一規則）。tool は event
log・dedup state・設定を変更せず、Skill Usage Event を発行しない
（`observed_via` に `mcp` は存在しない）。tool 計算は 1 件ずつ
直列化される: client が call を pipeline しても同時に走る graph
構築は 1 つまでで、待機は async 側で行うため blocking pool を
消費しない（#144 r19）。待機 queue は持たない: permit は
`try_acquire` で取り、計算中の call がある間に届いた pipelined
call は `internal_error` ("skill-graph is busy") で即 reject する。
各 handler task は parse 済みの引数 `JsonObject` を保持するため、
queue 無制限は rmcp の 16 MiB/line 上限を Value 増幅 (~16-30×)
で迂回する OOM 経路になる（#144 R23）。逐次 request/response
の client は影響を受けない。引数 tree は clone せず blocking task
へ move する。

## observe 出力の扱い

- `observe <path>`（`--summary` なし）の出力は `Observation` envelope
  （files_scanned / sessions / skill_loads / loads / runtimes / errors
  等）であり、`contracts/v1/` のいずれの schema にも従わない
  **contract 対象外（exempt）**。ただし envelope 内の `events[]`
  要素は `skill-usage-event.schema.json` の contract 形式の
  Skill Usage Event である。
- `observe <path> --summary` の出力は delivery / conversion /
  unnecessary-load / timeliness / context consumption 等の **集計指標**
  （runtime 別 `by_runtime` 内訳つき）であり、同様に schema 対象外の
  派生出力。集計 shape は観測パイロット指標
  （`docs/specs/releases/v0.3.0/observation-pilot.md`）に対応し、公開 contract
  として schema 化する場合は別途 contract 改訂が必要。
- event log の JSONL 行は `kind` / `schema_version` を持つ行のみ
  contract イベントとして deserialize され、現行 schema v2 と互換 v1
  を受理する。v1 は v2 に正規化し、その他の version は
  `lines_skipped` に計上する。
- passthrough event の `session_id` は**正規化済み contract 形のみ**
  受理される（`SessionId` の Deserialize が charset `[A-Za-z0-9._-]`・
  128 文字以内を検証し、不適合行は `lines_skipped`）。正規化の
  transform は ingest boundary（hook payload・plugin event・
  transcript/db row）で `SessionId::normalize` が**一度だけ**適用し、
  それ以降の全経路 — event constructor・state key・observe
  passthrough — は `SessionId` 型を持つため再変換が型レベルで
  不可能（#225 r6: 旧実装では正規化済み id を constructor が再度
  transform し、prompt 系と load 系で session_id が乖離して funnel
  が分裂した）。canonical な raw id（全て valid charset・128 文字
  以内・generated 形状でない）は素通しし、それ以外は valid 文字の
  先頭 95 文字 + `-` + 元 id の SHA-256 先頭 32 hex（計 ≤128 文字）
  に変換される。generated 形状（末尾が `-` + 32 桁 lowercase hex）は
  reserved であり literal id としても変換対象になるため、
  passthrough 名前空間と生成名前空間は構造的に衝突しない（#225 r5:
  旧 8 hex 接尾辞では literal id が別 id の変換結果と一致し得た）。
  charset フィルタで文字が除去された id・128 文字超の id・全滅 id
  （`u-<hash>`）はいずれも元 id の hash を含むため merge されない
  （`sess!1` と `sess?1`、および `sess!1` の変換結果に等しい
  literal id は別 id）。冪等性は契約ではない: charset 損失を伴う
  写像では冪等性と単射性は両立しないため、transform は ingest で
  一度だけ適用する。`skill-graph detect` の stdin payload
  （`session_id`/`sessionID`/`sessionId`）は **raw の外部識別子**を
  運ぶ契約であり、detect がこの境界で一度だけ正規化する。producer
  が正規化済み id を送ってはならない — OpenCode plugin は自身の
  state key 用に `safeSessionID` を適用しつつ、detect payload には
  生の `event.sessionID` を転送する（parity により
  `SessionId::normalize(raw) === safeSessionID(raw)` で相関は保た
  れる。#225 r7: 旧実装は正規化済み sid を送り、reserved shape に
  合致した変換結果が detect 側で**二度目の transform** を受け、
  plugin 発・detect 発の event で session_id が乖離した）。
  plugin は raw id を **UTF-8 先頭 32 KiB byte** に slice してから
  `safeSessionID` と detect payload の両方に使う（#225 r9: slice は
  identity domain 全体を必ず含む輸送境界 — 8192 chars × 最大 4
  byte/char = 32 KiB — であり、比較 domain そのものではない）。
  **identity domain は `SessionId::normalize`/`safeSessionID` が
  内部で一度だけ定義する「先頭 8192 code points」**で、head・hash
  の双方がこの domain のみから導出される（#225 r9: 旧実装は hash
  を全文に対して計算し仕事量が O(input) だった上、plugin 側の
  8 KiB slice が実効 domain を producer-local にずらしていた。
  domain を normalize 契約の内側に置くことで、hook・plugin・
  detect・observe の全 producer が同一 domain・同一結果を保証し、
  かつ任意長入力に対し O(8192) に有界化される）。同一 domain を
  共有する raw id は契約上同一 session であり、domain 内で異なる
  id は区別される。**identity domain（8192 code points）を超える
  raw id は帰属不能（空）へ収束する**（#225 C01: 超過 id は domain
  内で衝突し得るため、状態を共有しない unattributed namespace に
  落とす — session 分離を後退させない）。`skill_path` 1024、`tool`/`skill_name`/
  `recommended[].name` 256、
  `reason` 1024、`prompt_hash`/`skill_digest`/`recommended[].digest` 128、
  `timestamp` 64 文字。`recommended` は最大 32 件
  （`MAX_RECOMMENDED`）で打ち切られる。`skill_load.skill_name` は
  `recommended[].name` と同じ valid skill name 規則を要求し、違反行は
  `lines_skipped` に計上される（constructor が emit し得ない名前を
  funnel join キーに流入させない）。OpenCode plugin の `safeSessionID` は同一規則を
  実装し、`src/assets/opencode-plugin.test.ts` が parity を検証する。
  `recommended[].name` は
  schema の `minLength: 1` より厳しく valid skill name を要求する —
  schema 適合でも観測側の join キーにならない名前は `lines_skipped`
  に計上される。`recommend_ms` は schema 上 `integer` だが観測側は
  `u64` のみ受理し、負値・`u64` 超過は `lines_skipped` に計上される
  （schema より厳しい reject はこの項の定義済み動作）。
- `detect` は 1 payload あたり最大 64 event を emit する
  （`MAX_EVENTS_PER_PAYLOAD`）。超過分は打ち切られ、通知はない。
- dedup event の記録は adapter 固有: Rust hook は repeat を
  `emitted:false, reason:"dedup_skip"` の recommendation event として
  残すが、OpenCode plugin は dedup 時に event を出さない。`reason`
  語彙と dedup event の有無は runtime 間で一致せず、delivery_rate の
  分母構造が異なる（pilot spec は runtime 間比較を前提としない）。
  plugin の `emitted` は context hook での実注入成功時にのみ true
  として記録される（#225 C09: queue 投入時点ではなく drain 時点）。
  drain 前に queue から落ちた entry は `emitted:false` で終端記録
  される — 理由語彙は `evicted`（session/entry 上限超過）・
  `expired`（15 分超の未 drain）・`process_exit`（exit 時の未 drain
  flush）・`inject_failed`（system 注入失敗）の 4 種。
- `SKILL_GRAPH_HOOK_NOSTATE=1` は**保持される session state**（dedup
  marker・prompt dedup set・skill-load dedup set・event log）を抑止
  する。Rust hook は repeat prompt 毎に recommend を再実行し、
  OpenCode plugin も dedup map を bypass して同じ意味論を持つ
  （#225 C03 で旧契約「plugin の in-memory dedup は残る」を撤回）。
  prompt→context の pending queue は**一時輸送**であり保持 state
  ではない — NOSTATE 下でも帰属可能 session への注入は維持され、
  emit() は no-op のまま（event は記録されない）。process exit 時に
  未 drain の queue は `process_exit` として flush を試みるが、
  NOSTATE では emit が no-op のため記録は残らない。
- `observe --summary` の `by_session` は `(runtime, session_id)` キーの
  辞書順先頭 500 session まで。`collection_errors` / `errors` /
  `errors_omitted` / `by_session_omitted` で打ち切り・収集失敗を通知する。
- 集計の分母規則: `unnecessary_load_rate_pct` は session 帰属 load
  （`session_attributed_loads`）のみを分母・分子の対象とし、session id を
  持たない unattributable load は率から除外される（`load_grade_loads` との差が
  帰属不能分）。`loads_per_session` は全 load-grade load を session 数で
  割る top-level 指標であり、帰属不能 load を含む。
  `context_consumption.emitted_per_session_*` の分母は emitted
  recommendation を 1 件以上持つ session のみ（全 session ではない）。
  `Observation.sessions` は生の session id の distinct 数であり、
  funnel の `(runtime, session_id)` 集計とは sanitize 差異で一致しない
  ことがある（best-effort count）。
- `observe` の保持量には集約上限がある: 入力ファイル数 4096、
  ディレクトリ再帰深さ 64、走査ディレクトリ数 65,536・
  ディレクトリエントリ総数 1,000,000、走査エラー 1024 件
  （収集・ファイル毎の双方を含む。latched な打ち切り通知
  数件を別途含みうる）、ファイル毎 256 MiB
  （`.db` は `-wal` 込み）、JSONL 行・`.db` 行の `data` ペイロード毎
  4 MiB（文字数・UTF-8 byte 数の双方で判定。`session_id`/`type` 列も
  substr + length で同上限を適用し、超過行は skip する。
  `serde_json::Value` は入力の ~16-30 倍を占めるため、
  ファイル上限だけでは 1 行で数 GB を確保しうる）、retained
  events/loads 各 1,000,000、retained detail 合計 64 MiB
  （イベント/ロードの推定バイト数 —
  count 上限だけでは contract 適合の巨大イベントでメモリを
  尽くしうるため。`skill_load.file` は走査後に backfill されるため、
  走査中のファイルパス長を事前に課金して過小計上を防ぐ）。
  `sessions` 集計は生の session id を保持せず hash のみを保持し、
  cardinality 1,000,000 で打ち切る。`skill_loads` の name-keyed
  カウンタは 65,536 件で打ち切り、以降の新規 name は計上しない
  （既存 name の加算は継続）。
  observables として受理するのは regular file のみで、FIFO・
  device・socket は拡張子に関わらず走査対象外（FIFO の
  `read_to_string` による永久ブロックを防ぐ）。JSONL の読み取りは
  `O_NOFOLLOW | O_NONBLOCK` + fd 再検証 + `take()` 上限で行い、
  収集時検査との間の FIFO 差し替え・サイズ超過を防ぐ。Codex
  rollout の pending access 集約はファイル毎 65,536 件までで、
  超過分は path を持たない compact record（`MAX_OVERFLOW_ACCESSES`
  65,536 件）として counters/funnel の正確さを保ったまま保持する。
  いずれの打ち切りも `errors` に latched 通知が入り、
  `runtimes`/`skill_loads` の集計カウンタは正確なまま維持される
  （`skill_loads` の name cardinality 打ち切りを除く）。
  なお走査中は canonical 化した dir path（最大 ~4 KiB ×
  65,536 dir ≒ worst case ~270 MB）を visited set として保持する
  — 256 MiB ファイル上限と同程度の transient であり、dir 数上限が
  そのまま memory 暗黙上限になる点は既知の residual。
  transcript scanner（Claude/Codex）が finish まで保持する
  record にも count+byte の共有予算がある（`MAX_SCAN_ITEMS`
  65,536・`MAX_SCAN_BYTES` 64 MiB/ scanner）: tool_use input は
  `value_bytes` 推定で課金（node overhead を多めに見積もるが
  あくまで推定であり、実保持量は名目値の数倍になりうる）、
  tool output は先頭 256 KiB のみ保持
  （frontmatter 検証は head のみを読む）、session_id は ingest で
  sanitize・timestamp は 64 chars・call_id は 1,024 bytes・
  access path は 4,096 bytes に丸め、Codex の
  PendingCall/OverflowAccess が保持する session/timestamp/call_id
  は `Rc<str>` で共有する（1 record あたりの複製を O(1) にする）。
  予算超過分は drop され `errors` に件数が通知される。
  `.db` の open も JSONL と同じ fd 検証（`O_NOFOLLOW|O_NONBLOCK` +
  fstat で regular file・256 MiB 以下）を SQLite open の直前に
  行うが、検査と rusqlite の path open の間の差し替え窓は残る
  （fd ベースの SQLite open は `-wal` sibling を解決できないため
  採用しない。project config の TOCTOU residual と同じ受容区分）。
  canonical 化した JSONL path も同じ区分: `O_NOFOLLOW` は最終
  component のみを守り、収集後に directory component が symlink
  へ差し替えられる窓は残る（`.db` と同じ受容 TOCTOU）。
  hardlink で `.jsonl` と `.db` が同一 inode を指す場合、format
  判定は traversal が先に見た名前の拡張子に依存する
  （1 file は 1 形式として走査される）。
  `skill-graph detect` の stdin も hook と同じ 4 MiB parse 前
  閾値と bounded drain を持つ。OpenCode plugin の
  `prompt.skills` 由来 skill_load は 1 prompt あたり 1,024 entry・
  session あたり 4,096 name で打ち切る。plugin が扱う外部 payload
  には上限がある（全て UTF-8 byte 数で計測 — UTF-16 code unit
  数では multibyte 文字を過小計上する）: `resultText` は 64 KiB
  までに code point を壊さず切り詰めて保持（join の改行分も
  課金）、`tool_input` の JSON parse は 1 MiB 以下のみ（超過は
  event 化を skip）、`skill-graph` への spawn は stdin payload が
  1 MiB 以下の時のみ（fail-open: 上限超過時は注入なしで継続）、
  `prompt.text` は 1 MiB に切り詰めて hash/dedup/query に使用、
  `detect` 子プロセスの stdout から parse する event は
  1 payload あたり 64 件まで（Rust 側 `MAX_EVENTS_PER_PAYLOAD`
  と同じ）。pending 注入キューは session あたり 64 entry で
  打ち切る。session id を帰属不能（sanitize 結果が空）とする
  prompt/tool event は per-session state を一切共有しない:
  dedup・recommendation queue・session continuity（`sessionCtx`）
  を bypass し、context hook は空 id で早期 return する
  （Rust hook の `state_disabled` と同じ契約 — 匿名 session 同士が
  状態を merge・漏洩しない）。`detect` spawn 予算のみ、帰属不能
  session 全体で共有する単一の fail-closed 上限を持つ
  （resource bound であり recommendation state ではない。
  枯渇時は匿名 session の detection のみ止まる）。
- `observe --summary` の conversion 集計は決定的に制限される:
  name 別 load リストの cursor で通常時はほぼ線形だが、timestamp
  欠落時の encounter-order fallback は rec×load の組合せ検査を
  最大 8,000,000 回で打ち切る。この予算は `summary()` の全
  funnel pass（全体・runtime 別・session 別）で共有され、pass 毎に
  リセットされない（超過後の rec は convert しない。
  rec 順序は固定なので結果は決定的）。timestamp を持たない rec が
  1 件でも混在する session では、timestamp による cursor kill を
  無効化する（encounter-order fallback が timestamp-dead 判定済みの
  load を位置的に eligible としうるため。消費済み load の kill は
  有効のまま）。timestamp を持たない rec の変換勝者は timestamp
  sort 位置ではなく encounter order で選ぶ（eligibility と同じ
  順序で「最初」を定義するため）。transcript 由来 event と
  contract-log passthrough event は file 内の feed line index を
  共有して merge され、`obs.events` は feed line 順を保持する
  （timestamp sort は `funnel_for` の下流 (timestamp, index) sort が
  担う）。timestamp が欠落・同値の場合も真の出現順が保たれ、
  untimestamped rec の `li > ri` fallback は encounter order を
  比較する。transcript scanner の emit は `emit_runs()` が生成する
  seq-ordered lazy run を `merge_emit_runs` が feed line index で
  k-way merge し、共有 budget（`MAX_OBSERVE_EVENTS` 件・
  `MAX_OBSERVE_RETAINED_BYTES` 推定 byte、両 scanner 合算）で
  feed 順に制限する。budget が最初に event を拒否した時点で
  `closed` latch が立ち、以降の event は全て detail を捨てて
  counter map のみ更新するため、emit される event 列は常に feed
  順の真の prefix になる（passthrough pending buffer も同一の
  `closed` latch 意味論: `PendingBuffer` が count+byte 予算の
  初回拒否で latch し、以降の event は counter のみ更新する）。
  tool_use 1 件あたりの classification 数も
  `MAX_EVENTS_PER_PAYLOAD`（64）で打ち切る（hook の per-payload
  cap と同じ上限）。1 file scan 中の transient 保持は pending
  buffer・両 scanner の内部状態・emit runs・`obs.retained` の各段が
  独立に `MAX_OBSERVE_EVENTS`/`MAX_OBSERVE_RETAINED_BYTES` または
  `MAX_SCAN_BYTES`（scanner 毎）で bound されるため、peak は推定
  ~320 MiB — 各段の予算は同一定数を再利用する受容 residual
  （#144 R25 LOW）。`--summary` の `session_events`/`funnel_for`
  は集計用の transient map（`runtime:session_id` キー等）を
  event 数比例で構築するため、最悪入力では retained
  `MAX_OBSERVE_RETAINED_BYTES` budget の数倍の peak memory に
  なる — CPU は共有 pair-check 予算で有限であり、memory 増幅は
  受容 residual として記録する（#144 R23 LOW）。
- `timeliness_ms` は RFC 3339 timestamp のミリ秒精度（小数秒は ms に
  丸め）で rec→load の差分を取る。offset は必須（`Z`/`z` または
  `±hh:mm`、コロン必須）で、小文字 `t`/`z` は RFC 3339 が許容する
  ため受理する。offset なし・コロンなし offset・暦上不正な値は
  "unknown time" 扱いで timeliness から除外される。

## Skill Usage Event（v2 emitter / v1 passthrough）

`kind` は `prompt_submit` / `recommendation` / `skill_load` /
`document_read` / `reference_recommendation` の5種。prompt 本文・
document body・command・tool response・locator・label は保存せず、
prompt/document/source/target は SHA-256 resource ID のみで相関する。
v1 event log は受け入れて current v2 へ正規化する。

`skill_load.detection` は観測の強さを表す:

| detection | 意味 |
|---|---|
| `native_invocation` | ランタイム標準の skill 起動機構が発火（Claude `Skill` tool 等） |
| `file_read` | SKILL.md 本文の読み取りを内容（frontmatter 等）で裏付け |
| `path_reference` | read 系アクセスが SKILL.md パスを参照したが内容未検証 |
| `inferred` | 弱いヒューリスティック（例: OpenCode `prompt.skills` 選択） |
| `mention` | 読み取り証拠のない名前・パスへの言及。load 集計から除外 |
| `applied` | 適用確認。現行 emitter は未使用（予約） |

`observed_via` は `hook` / `plugin` / `transcript` / `db`。emit 元は
`${TMPDIR}/skill-graph-events.jsonl`（`SKILL_GRAPH_EVENT_LOG` で変更可）に
JSONL で追記し、`observe <path>` が contract 形式の行を deserialize
検証（`kind`/`schema_version` 確認・v2 current または互換 v1）したうえで
パススルー集計する（詳細は上記「observe 出力の扱い」）。旧
`SKILL_GRAPH_HOOK_LOG` の独自形式ログは廃止
（`${TMPDIR}` 配下の揮発領域のみで永続データなし。移行: 新しい
`SKILL_GRAPH_EVENT_LOG` を参照）。

## hook/plugin の共有 TMPDIR 書き込み安全契約

イベントログ・dedup marker・session state は共有 TMPDIR 配下に置かれうるため、
Rust hook（`src/hook.rs`）と OpenCode plugin（`src/assets/opencode-plugin.ts`）は
同一の安全契約に従う（issue #169、監査 D-01/D-02）:

- open は `O_NOFOLLOW | O_NONBLOCK` + 作成時 mode `0600`（TS も同じ
  flag を渡す）。
  symlink・FIFO・socket は open 段階で拒否され、FIFO による hook 停止を防ぐ。
- ローテーション前のサイズ判定は symlink を辿らない
  （Rust: `symlink_metadata`、TS: `lstatSync`）。symlink は rename しない。
- open 済み fd の metadata で `uid == euid`・regular file を検証し、
  書き込み対象はさらに `nlink == 1` を要求する。不一致・非 regular・
  hardlink は fail-open で書き込まない（plugin も `nlink` を検査し
  Rust と parity を保つ）。
- Rust の state dir（`${TMPDIR}/skill-graph-hook-state`）は open 時に
  `O_NOFOLLOW|O_DIRECTORY` で dirfd を取得し euid 所有を検証したうえで、
  全 state file 操作を `openat`/`fstatat` でその fd 相対に行う。
  dir 自体の permission tightening も検証済み dirfd への `fchmod` で
  行い、dirfd 確立前後を通じて path 再解決に依存する操作を残さない。
  検査と操作の間に state dir エントリを差し替える競合は構造的に
  不可能（#225）。state file 名は `<runtime>-<session>` を含み、
  runtime 間・未知 session 間で dedup/recommended state を共有しない
  （session id が sanitize で空になる場合は state 自体を無効化）。
- `<runtime>-<session>.recommended`（v1.0.0 spec §3、#353、ADR-0008
  で拡張）は prompt mode が実際に注入した skill の**名前のみ**を
  1 行 1 名・dedup 済み・最大 32 件（`MAX_RECOMMENDED` と同じ上限）で
  保持する session 連続性 state である。「実際に注入」は transport
  ごとの配信 semantics に従う: hook adapter は response emit が
  注入そのものであるため emit 時に記録し、OpenCode plugin は
  context drain 成功後に記録する（model が実際に見た名前のみ）。
  prompt 本文・コマンド・
  tool response は書き込まない。skill-load mode はこれを 2 用途で
  使う: (a) dependency 候補の `recommend()` **順序**付けの
  `context`、(b) conditional / related 候補を admit 判定する
  **session task signal**。集合の増減ルールは変わらず、保持するのは
  公開 skill 名のみである。読み取りは他の state file と同じ trust
  契約（regular・euid 所有・nlink==1・64 KiB 上限・valid skill
  name のみ採用）を通り、信用できない・oversized な file は空と
  して扱う。`SKILL_GRAPH_HOOK_NOSTATE=1` では read/write ともに
  行わない。OpenCode plugin は同等の signal を bounded な
  in-memory map（帰属可能 session のみ・prompt 注入 drain 時に記録・
  NOSTATE/anonymous bypass）として保持し、`.recommended` file は
  作らない。
- 権限 tightening は fd ベース（`fchmod` / `File::set_permissions`）のみ。
  path ベースの chmod は TOCTOU で symlink 先を変更しうるため禁止。
- 読み取り側も同じ fd 検査を通し、信用できない state は空として扱う。
- `SKILL_GRAPH_HOOK_NOSTATE=1` は event log・marker・session state・
  debug 出力を含む一切の書き込みを抑止する。debug 出力は stderr
  （`console.error`）のみで、ファイルへは書かない。

## 状態区分

- `availability` は discovery 時点の `available` / `parse_error` のみを表す。
- installed / available / loaded / applied / unobservable の区別のうち、loaded・applied・観測不能は runtime 側の観測が必要であり、この v1 contract では `availability` に混ぜない。
- Agent Skills 規格適合は `availability` とは独立の軸で、`spec_violations`
  （string array、skill-summary schema の required field）が担う
  （#225 B07）。3 層を区別する:
  - **valid**: `spec_violations == []` かつ `parse_error` なし。
  - **compatibility（互換受理）**: frontmatter は parse できるが
    規格違反がある（name の charset/長/連続ハイフン/dir 名一致、
    description の欠損・空・1024 超、frontmatter 自体の欠落）。
    name は規格適合名へ sanitize した上で skill は推薦可能のまま
    残し、違反内容を `spec_violations` に記録する — 正当な既存
    skill を規格違反だけで拒否しない。
  - **parse error**: YAML 破損・hazard・oversized・非 regular file
    等の hard failure。`availability: parse_error` で推薦対象外。
  - name の規格判定は `valid_skill_name`（`[a-z0-9-]`、1–64、
    先頭/末尾 `-` 禁止、**連続ハイフン `--` 禁止** — 現行
    agentskills.io specification に一致）と、dir 名一致の2規則。
    dir 名一致は declared name が規格適合かつ dir 名も規格適合な
    場合のみ検査する。

## 本文アクセスと Progressive Disclosure（#225 B04）

core-contract の「全 `SKILL.md` 本文を常時読み込まない」は
**モデルへの注入**を制約する規則であり、内部解析の禁止ではない。
両者を区別する:

- **注入面**: semantic skill suggestion は `SkillSummary` 以下の
  metadata のみを運び、`body_text` を含まない。ReferencePage は
  source ID/path・label・original locator・availability を運ぶが、
  Markdown body は含まない。Event log はさらに path/locator/label を
  hash ID と status/count のみに縮約する。
- **内部解析**: parser は ≤1 MiB（`MAX_SKILL_FILE_BYTES`）の body を読み、
  link 抽出・resolver の mention 派生・search の weak-signal
  scoring（`MAX_BODY_SCAN_BYTES`/`MAX_BODY_TERM_WORK` で bound）に
  使う。これは agent context への注入ではなく、保持量は discovery
  512 MiB / resolve 128 MiB の budget で bound 済み。
- したがって「本文を常時注入しない」は「本文を推薦根拠テキストとして
  モデルへ渡さない」の意味であり、bounded な内部走査や caller が
  既に読んだ本文からの link 解析は契約違反ではない。参照先 file は
  status/identity 判定に必要な metadata 以外を読まず、本文を open
  しない。外部 URI は取得しない。

## link 解決の意味論（#225 B06）

`SkillLink.resolved_name` / `resolved_path` の意味を固定する:

- `resolved_name`: link target が**発見済み skill に解決**した
  場合のみ設定される（Markdown/dir link は `by_path`、Requires/
  Mention は `by_name`）。実在しない target・範囲外 target では
  設定されない。
- `resolved_path`: Markdown link の target を正規化した path を
  記録する。by_path による skill 解決に加え、`.md` target が
  **link 元 skill のディレクトリ配下に字句的に収まる**場合にも
  設定される — この場合は**実在確認を行わない字句解決の記録**で
  あり、file の存在・skill であることを主張しない（link 先本文は
  読まない）。skill dir 外への `..` 脱出・絶対 path・root 外は
  `resolved_path` を持たない。
- したがって `resolved_name.is_some()` ⟺ skill への解決、
  `resolved_path.is_some() && resolved_name.is_none()` ⟺
  skill dir 内の字句解決（dangling を含みうる）、両方 None ⟺
  解決なし（外部・範囲外・未解決）。backlink 集計は
  `resolved_path` を `by_path` で再照合するため、実在しない
  字句 path は backlink を生成しない。

## skill-load 推薦の分類（#480 / ADR-0008、#534 補足）

skill-load 起点の注入候補は証拠クラス別に分類し、Rust hook と
OpenCode plugin が同一の resolver 定義（`skill-graph related` CLI が
plugin 用の入口）を共有する。`skill-graph deps` は declared-requires
のみを返す従来契約を維持する。

- **dependency**: 解決済み `requires` link。常に提示し、文言は
  "declares dependencies" に限定する（#225 B08 / #257 の negative
  control を維持 — Markdown link・mention・推薦結果を dependencies
  と呼ばない）。
- **conditional**: mention 由来の候補。session task signal
  （`.recommended` 相当の名前集合）を query とする `recommend()` が
  その候補を独立に admit した場合のみ提示する。signal が空なら
  abstain。
- **related**: 同じ signal の `recommend()` admit のうち、上記
  候補と loaded skill 自身を除いた任意候補。さらに signal の
  名前集合（prompt mode で既に提示済みの skill）を除外する。
  弱い signal では abstain し、無関係候補を注入しない。
  related は最も弱いクラスのため、loaded skill あたりの注入上限
  とは別に 2 件へ絞る（evidence-backed な他クラスを圧迫しない
  ため。ADR-0008）。

補足 skill candidate の共通規則: `resolved_name` が readable な skill
（`parse_error` なし）を指すこと、self 除外、name dedup（強い
クラス優先: dependency > conditional > related）、
決定的順序、loaded skill あたりの注入上限（8、related は 2）。

Standard Markdown direct links はこの skill candidate set とは別の
完全な ReferencePage として提示する。resolved readable skill のみへ
絞らず、external/uninstalled/unresolved/unsafe target も locator と
availability を保って提示する。これは dependency ではなく、skill
candidate cap も消費しない。`references --all-skills` / MCP
`all_skills` は既知の全 skill-source edge を返す。ordinary document の
edge は caller が既読本文を渡したときに既知になる。

注入ラベルは既定で解決済み `SKILL.md` path を含む
（`SKILL_GRAPH_INJECT_PATHS=0` で skill name だけに戻す）。event
`recommended[]` は注入した skill name/digest 集合と一致する。
Direct references use `references` event payloads with hashed source/target IDs,
status, relation, and page counts; they are not represented as skill loads.
skill-load の recommendation event の
`reason` は注入ありで `recommended`、候補ゼロで
`no_load_candidates`（旧 `no_declared_dependencies` を置き換え）、
dedup で `dedup_skip`、root 不在で `no_roots`。永続 state・cache・
embedding・daemon は追加しない。

## 曖昧性と no-output

- `ResolveResult` v1 は `name` / `path` / `unresolved` の union を維持する。v2 は `reference` variant を追加し、一般 Markdown locator の origin / identity / availability を返す。同名 skill が複数ある場合は `kind=name` かつ `ambiguous=true` とし、勝手に一意化しない。
- `recommendations[]` の skill 候補がなければ空配列になる。reference page は独立し、選択 source の明示リンクが 0 件の時だけ空になる。Skill suggestion の推薦理由と観測根拠は各要素の `reasons` / `observation` に必須で含める。
- cache・高度な graph algorithm はこの contract の対象外。MCP tool surface は ADR-0005 / `docs/specs/releases/v1.0.0/spec.md` を参照。

## Skill root の解決

CLI・hook・MCP・plugin の全入口で同一規則を使う（`src/discovery.rs::resolve_roots`）:

1. `SKILL_GRAPH_ROOTS`（プラットフォームの path-list 区切り）— **非空値が設定されていれば常に最優先**で、設定値が探索範囲の全体を定義する。存在しない・ファイル・権限不足の entry は `discover` の `errors` で診断され、有効 entry のみが走査される。**有効 entry が 0 件でも explicit 引数や既定 root へは拡大しない**（空の走査 + 診断に縮退する）。空文字列は未設定と同等。非 UTF-8 値も `var_os` で「設定済み」と判定される。operator が agent 供給の引数より優先されることを保証する（ADR-0005）。OpenCode plugin のみ `:` 区切りで split し、空 entry を drop する
（Rust `split_paths` は空要素を保持して診断に回すが、plugin は
`--root ""` を spawn できないため drop する。Windows は非対応の
ため実害なし）。
2. 明示引数（CLI `--root`、MCP tool `roots`。いずれも 32 件上限
   — CLI は超過分を捨てて stderr に通知、MCP は診断付きで drop）—
env 未設定時のみ
3. 呼び出し側の既定 root（CLI/plugin 既定、hook は runtime 別 fallback）— env 未設定かつ明示引数なしのときのみ

`discover` は canonical 化した SKILL.md パスで重複を除くため、包含・重複する root を渡しても同一 skill を二重計上しない。

## adapter の compose overlay（opt-in）

`skill-graph adapter` は管理対象 config（`~/.claude/settings.json` 等）
以外のファイルを既定では一切読み書きしない。dotfiles 管理の
`settings.local.json` のように、compose 時に user config を再 import
して古い skill-graph hook が復活しうる環境では、operator が
`SKILL_GRAPH_EXTRA_OVERLAY=<path>` を明示設定した場合に限り、
`enable` / `disable` / `status`（claude-code `--user`）がその overlay
内の skill-graph 所有 hook を除去・計上する。env 未設定時は overlay
機構は完全に無効であり、個人環境固有のパスはバイナリに埋め込まない
（#174 / I-04）。

`adapter status` の `broken` 判定は、config 内の全所有 v0.4.x hook
command が埋め込む bin パスについて存在・実行ビットを非実行で検査
する（#167: config 由来パスは信頼できない入力であり実行しない）。
`enabled` は「エントリ存在 + bin 存在/実行可能」のみを意味し、
bin のバージョン能力は status では未検証である。

bin 解決経路の非対称は既知の仕様: hook 系 runtime は enable 時に
`resolve_bin`（`--bin` → `SKILL_GRAPH_BIN` → PATH probe）で解決した
絶対パスを config に埋め込むのに対し、opencode plugin は実行時に
`SKILL_GRAPH_BIN` → PATH の順で解決する。enable 後に
`SKILL_GRAPH_BIN` を変更しても hook command の埋め込みパスは
変わらない（plugin のみ追従する）。`SKILL_GRAPH_BIN` が
path 形式（separator 含有）の相対値の場合、adapter の存在検査は
adapter 自身の cwd 基準、plugin の spawn は session の working
directory（#388 以降、project tree 相当）基準で解決する。
hook の cwd も project tree であるため、plugin と hook で解決基準は
一致する。session directory の解決は session record の
`location.directory` → plugin instance の `ctx.location.directory`
の順で、両方得られない場合のみ child は server process の cwd を
継承する（fail-open の床）。
（operator 制御の env であり既知の非対称は enable 時の絶対パス
埋め込みのみ）。
`SKILL_GRAPH_BIN` の空文字列は両側で未設定と同等に扱う。

## adapter/plugin の信頼できない入力境界

- adapter が読む config（`settings.json` / `opencode.json` /
  `hooks.json`）は regular file のみ受理し、`O_NONBLOCK` open +
  open 後 fstat で型を再検証、読み取りは 4 MiB 上限
  （`MAX_CONFIG_BYTES`）。FIFO・`/dev/zero` 等の symlink 先・
  巨大ファイルは `status`/`disable` 経路でも hang/OOM しない。
  parse は strict JSON（`serde_json`）であり、JSONC の `//`
  コメントや trailing comma を含む config は `invalid json`
  エラーになる — fail-closed で書き換えは起きないが、comment 入り
  config では adapter が使えない（書き込み側は常に strict JSON を
  出力し、comment は保存されない）。
- adapter の env 由来パス（`HOME`、`CODEX_HOME`、`XDG_CONFIG_HOME`、
  `XDG_DATA_HOME`、`SKILL_GRAPH_EXTRA_OVERLAY`）は絶対パスのみ有効。
  相対値は未設定として既定解決に縮退し、`file://` spec
  には絶対パスのみを使う。hook 側も同規則で `TMPDIR`・
  `SKILL_GRAPH_EVENT_LOG`・`SKILL_GRAPH_HOOK_STATE` の相対値を
  未設定として扱う（hook の cwd は project tree でありうるため）。
  OpenCode plugin 側も `SKILL_GRAPH_EVENT_LOG` と `tmpdir()` の
  戻り値に同じ absolute-only 規則を適用する（server の cwd は
  任意の project tree でありうるため）。
  なお非 UTF-8 の絶対パスは adapter の env について Unix の
  `var_os` 経由で受理される（path bytes を失わないため）。
  `file://` spec は Unix では path の raw bytes を percent-encode
  するため非 UTF-8 dir でも spec が実 path を指す。
  hook/plugin の env（`TMPDIR`・`SKILL_GRAPH_EVENT_LOG`・
  `SKILL_GRAPH_HOOK_STATE`）は UTF-8 のみ受理し、非 UTF-8 値は
  未設定として縮退する（hook は `var` の UTF-8 検証で、plugin は
  Node/Bun が非 UTF-8 byte を U+FFFD に decode するためその
  置換文字を含む値を拒否する。完全 parity は不可能 — plugin は
  valid UTF-8 の U+FFFD を含む正当な path も拒否しうるが、
  hook 側は `var` で受理するため、その環境では両入口の event log
  が分かれうる。raw-bytes env access がない以上の受容差異）。
  UTF-8 を
  要求するのは hook command へ埋め込む
  `--bin`/`SKILL_GRAPH_BIN`/`PATH` 解決結果のみで、
  その場合は `enable` がエラーを返す。
- legacy hook 検出の shell 解析は quote/escape を考慮する:
  `'FOO=bar'` や `FOO\=bar` のように quote・escape された `NAME=`
  は env assignment ではなく command word であり、foreign hook と
  誤認して削除しない。`env` コマンドの `name=value` operand は
  quote 除去後の text で判定する。`;`/`&&`/`||`/`|` 等の command
  separator は word 解析の対象外であり、compound command 内の
  hook 呼出しは所有権検出・除去の対象にならない（under-claim で
  あり foreign command を巻き込まない方向に倒す既知の制限）。
  同様に v0.4.x hook command の所有権検出は command word が
  literal first word であることを要求し、`FOO=bar` 前置や
  `env -u NAME` のような env 前置を持つ v0.4.x hook は認識
  しない（under-claim：既存 entry を残したまま新規追加しうる）。
  なお `'FOO'=bar` のように name を quote した代入は POSIX shell
  では有効な assignment だが、本 parser は command word とみなす
  （under-claim 方向）。path 修飾された `env`（`/usr/bin/env`）は
  file name 判定で認識するが、`nice env`/`command env` のような
  さらに外側の wrapper は対象外。
  v0.4.x hook command の parse は binary path の single/double
  quote と引数の quote を受理する。
- transcript/exec の read 判定 heuristic（`segment_has_read_verb`）
  は quote/escape を考慮しない: `'FOO=bar' cat x/SKILL.md` のように
  quote された `NAME=` を env assignment とみなして read verb を
  skip しうる。detection の over/under-claim 双方向の既知制限で
  あり、foreign 設定を壊す方向には働かない。
- plugin specifier の境界判定で、marker 直後の `%` は follower と
  みなさない（`file_url_encode` は marker 直後に raw `%` を出力
  せず、`%2F` 等の percent-encoding で path が継続しうるため）。
  逆に marker 判定は suffix 一致のため、`skill-graph/opencode-plugin`
  を含む別 prefix の spec（vendor 配下の copy 等）も我々の
  plugin とみなして enable/disable の対象になりうる。versioned
  path を literal 一致で判定できない設計上の trade-off であり、
  境界規則は `opencode-plugin-fork`・`my-skill-graph/…`・
  `%2F` 継続を正しく拒否する。
- project scope の enable/disable は write 直前に
  `check_project_symlink` を再検査するが、検査と rename の間の
  symlink 差し替え（TOCTOU）は完全には閉じない。影響は project
  ディレクトリ内 config の置換に限定される設計（dirfd pin や
  `openat2(RESOLVE_BENEATH)` は採用しない）。この残余 race は
  既知の制限として記録する。
- `adapter status`/`disable` は payload dir を env
  （XDG_DATA_HOME/HOME）から再解決せず、config 内 `file://` spec を
  percent-decode して解決する。enable 後に env が変わっても spec が
  指す実 payload を検査・削除するため、状態報告と削除対象が
  OpenCode の実挙動と一致する（#144 r17）。enable は config write
  失敗時に今回作成した payload のみを rollback する。
- payload 削除の対象は「managed layout」（絶対パス・`.`/`..`
  なし・`skill-graph/opencode-plugin` で終端）かつ canonicalize
  後に data-home base（現在の `XDG_DATA_HOME` または
  `~/.local/share` の canonical path）の配下にある dir に限定
  される。spec decode だけでは任意の `*/skill-graph/opencode-plugin`
  を削除対象にできない（#144 r19）。最終 component が symlink の
  場合は canonicalize した **parent** が managed parent
  （`<canonical base>/skill-graph`）に一致する時のみ link 自体を
  unlink し、target は削除しない — foreign dir の symlink も
  attacker-directed deletion になりうるため同じ base-membership
  gate を通す（#144 r22）。残余: enable
  当時の custom `XDG_DATA_HOME` が unset 等で base 集合から外れた
  payload は orphan として残る（削除を拒否する方向の fail-safe）。
- materialize される OpenCode plugin payload は XDG data dir 配下に
  置かれ、最終 component の symlink は拒否するが、中間 component
  （例: `$XDG_DATA_HOME/skill-graph` 自体の symlink）は user 所有
  領域の自己影響に留まるため祖先 walk の対象外（project config の
  ような他者が書き換えうる経路ではない）。
- plugin の `detect` spawn 予算（session 毎 512 回）は
  SKILL.md prefilter を通過した呼出しにのみ課金する —
  無関係な tool 実行が budget を消費して検出を無効化することはない。
  plugin が spawn する子プロセスの stdout は 4 MiB 上限で打ち切り、
  20 秒 timeout + drain 後 SIGKILL で回収する。

## discovery の保持量境界

- `discover` の byte 会計は pre-read の `metadata().len()` ではなく、
  parse 後の retained フィールド量（body/name/description/keywords/
  metadata key+value/links/path/digest/parse_error/root + 固定
  overhead）と file bytes の大きい方を課金する。
  `from_utf8_lossy` の UTF-8 置換拡大（最大 ~3x）と metadata〜read 間の
  file 成長による過小計上を防ぐ。
- この 512 MiB 境界は **discovery phase の `Skill` データのみ**を
  対象とする。Graph phase（`resolver::build`）で追加される保持量は
  別の global budget（`MAX_RESOLVE_BYTES` = 128 MiB）で bound する:
  link 解決の `resolved_name`/`resolved_path` clone と skill 毎最大
  64 件の derived Mention link は discovery の per-link 課金を
  通らないため、budget 尽きた場合は link を未解決のまま残す
  （backlink/requires の証拠が落ちるだけの graceful degradation）。
  backlinks は name-resolved link を name 毎・path-resolved link を
  target 毎の source 集合として集約し、最終的には target 毎の
  dedup 済み source **件数**のみを保持する（消費側は件数のみ使用）。
  同名 copy への fan-out は発生せず O(links + skills) に留まる
  （#144 r18）。MCP `recommend`/`resolve` は call 毎にこの Graph を
  再構築するため、実メモリは名目値を超えうる既知の residual として
  記録する（`discover` tool は resolver を通らずこの上乗せを持たない）。
- WalkDir は `sort_by_file_name` を使わない: per-directory の全
  dentry を buffer してから yield するため、敵対 corpus の巨大な
  単一 directory で entry cap 到達前に memory を枯渇させうる
  （#144 r19）。代わりに entry を stream し SKILL.md candidate のみ
  bounded に collect、path component 単位の sort で
  `sort_by_file_name` と同一の DFS 順序を再現する。entry cap
  （100,000）超過時の candidate **集合**は filesystem 順序依存に
  なる — cap 超過 corpus は既に truncated 報告される受容 residual。
- discovery の `errors` は収集時点で 1024 件（`MAX_DISCOVER_ERRORS`）に
  制限され、打ち切りは latched notice で通知される。parse 失敗は
  skill/byte cap を消費しないが、error エントリ自体は bounded。
  MCP `discover` は全 error を collect してから truncate せず、
  残り枠分のみを保持する。
- frontmatter `metadata` map は信頼できない入力として bounded:
  128 entry・value 1024 文字・合計 8,192 文字まで。retained byte
  会計には metadata の key+value も含まれる。打ち切りの生存 key は
  `requires-skills`/`requires_skills` を優先し・残りを key sort で
  決定的に選ぶ（HashMap 反復順は process 毎に random なため、
  requires-link の admit 結果が run 間で変わらないようにする）。
- frontmatter に YAML alias（`*name`）を 1 件でも含む document は
  parse_error として reject する。serde_yaml は alias を anchor
  subtree の event 再走査で展開し、その回数制限は jump 数のみを
  bound するため、flat な anchor/alias 対で ~10^10 node の materialize
  （OOM）に至りうる（#144 r17）。anchor 定義のみ・alias 非含有の
  document は影響を受けない。判定は serde_yaml と同一の libyaml
  event stream で行うため parser と乖離しない。同一 scan で
  container nesting depth 128 を超える document も reject する:
  serde_yaml の再帰 deserializer は深い nesting で call stack を
  使い切り（≤1 MiB の `[[[[…` で ~50 万 frame）、他の bound が
  効く前に stack overflow しうる（#144 structural）。
- `parse_skill` の `O_NOFOLLOW` は最終 component のみを守る。
  WalkDir 収集後に skill ディレクトリや祖先 component が symlink
  へ差し替えられる窓は残るが、影響は ≤1 MiB の untrusted parse
  入力に限定され、project config / `.db` open と同じ受容 TOCTOU
  区分として記録する。
- link・requires の target は description と同じ control+Cf strip を
  経てから保持する: target は `Recommendation.reasons` に verbatim
  で載るため、bidi override 等の不可視文字を agent context へ
  到達させない。strip により `requires`照合も正直になる — 不可視
  文字で name 解決を潜らせることはできない（#144 r19）。
- frontmatter `keywords` は sequence を 1 要素ずつ stream して
  32 件・各 128 文字に bound する。全 `serde_yaml::Value` を先に
  materialize すると ~50 万 entry の sequence が bound 適用前に
  全木を allocate する（#144 r19）。`metadata` map は sorted-key
  の決定的 truncation を保つため全 Value を materialize したまま
  — 影響は frontmatter ≤1 MiB に比例する transient に限定される
  受容 residual。
- `bench`（eval::run）は dataset 64 MiB・case 10,000 件に加え、
  graph build の総数 256・recommend cutoff `--max` 64・収集する
  discovery error 合計 4,096 件で bound する。LRU（bench 内部の
  計測用 cache — 製品 runtime は call 毎に graph を再構築し
  永続 cache を持たない）は保持 graph を
  32 に抑えるが総 build work・error 蓄積・case 毎 result 膨張は
  別系統の bound が必要（#144 r19）。CLI `search`/`recommend` の
  `--max` も 64 に clamp する（MCP tool と同じ出力上限）。

## 保証と検証の対応（#225）

各保証対象について「不変条件 → 構造的機構 → 検証」を対応付ける。
検証は性質（正常系だけでなく境界値・敵対的入力・異常系を含む）に
対して行い、修正前実装で失敗することを確認した回帰テストを伴う。

| 保証対象 | 不変条件 | 構造的機構 | 検証 |
|---|---|---|---|
| 入力境界（plugin） | 敵対的・巨大な host payload に対し、plugin が反復・読取する処理量が O(budget) で有界。**全 key 反復（own・継承 enumerable を含む）がグローバル node 予算を消費する** — per-object 計上だけでは nodes×keys の総量が bound を逸脱し得る。**明示的境界（#225 C02）**: JS には key 数を実体化せずに列挙する primitive がなく、Proxy の ownKeys/getOwnPropertyDescriptor trap が返す key 配列は host 側で一度 materialize される — この1回の host materialization は plugin の制御外であり trusted-host 境界として契約に明記する。plugin 自身が反復・保持・serialize する量は全て MAX_INPUT_NODES / MAX_INPUT_JSON_BYTES で cap される | `boundJsonValue`（depth 32 / nodes 8192 / 1 MiB、for..in 遅延走査＋early break、**yield された全 key が `n` と `st.nodes` の双方を消費**、array length は一度だけ読む — Proxy get trap の再読で確保量が検査をすり抜けない、clone は defineProperty で `__proto__` 等の特殊キーを own data property として保持）、`resultText`（全ノード計上・64 KiB）、`utf8Slice`（O(budget)）、`detectLoad` の事前 filter | `opencode-plugin.test.ts` の性質テスト: Proxy iterator/descriptor トラップで**走査量そのもの**を観測（旧実装で iters=200,001 / gopd≈50,000 を検出）、**継承 enumerable key がグローバル予算を消費することを検証**、2000 件 seeded sweep で safeSessionID 契約、200 件の乱数 result で byte budget、`__proto__` own-property 保持テスト（旧実装で key 喪失を検出） |
| session 識別・状態分離 | session_id の正規化は ingest boundary で**一度だけ**。正規化済み id と raw id は `SessionId` 型で分離され、再 transform は型レベルで不可能。producer→detect の payload は raw id を運ぶ契約（plugin は `safeSessionID` 済み値を送らない）。sanitize は衝突 Chances を減らすが排除しない（`-`+32hex suffix は reserved 形状を退避するが、`sess!1` の正規化結果と許可文字だけの literal `sess1-` は同じ形になり得る — 集計利用者は無衝突を前提にしない）。正規化結果が空の session は per-session state を共有しない。runtime・正規化済み id で dedup 名前空間を分離。session_id ≤128 chars | `SessionId::normalize` が唯一の transform 地点。event constructor は `&SessionId` のみ受付。hook `event_session_id`・observe の `Rc<SessionId>`・passthrough の Deserialize 検証（不適合は lines_skipped）。detect stdin は raw 契約で `detect_all_from_payload` が一度だけ normalize。plugin detect payload は raw session_id（UTF-8 先頭 32 KiB 輸送 slice — identity domain 全体を必ず内包）を転送。**identity domain = 先頭 8192 code points は normalize 契約の内側で一度だけ定義**され、head・hash がともに domain のみから導出されるため任意長入力で O(8192) に有界。Rust `state_disabled` + `<runtime>-<session>` state file 名。plugin は dedup/injection を分離する（#225 C03/C04）: **dedup**（prompt emitted set・loadDedup・promptSkillSeen）は STATE_ON かつ帰属可能 session のみ、**injection transport**（pending queue→context drain）は帰属可能 session なら NOSTATE 下でも動作し、drain 時に `emitted:true` を記録。dedup mark は recommend/declaredDeps 成功後にのみ立つ（失敗で retry を阻害しない）。queue entry は 15 分で expire・process exit で `process_exit` flush され、未 drain 損失は全て `emitted:false` で終端記録される。`emitted` は実際に注入成功した時のみ true | `SessionId::normalize` property sweep（3000 件 adversarial: ≤128・charset・決定性・非衝突）+ reserved-shape 衝突拒否 + `sanitize_session_id_identity_domain_is_first_8192_chars`（domain 共有 id の同一性・domain 内差異の区別・1 MiB+ 入力の有界性 — **旧実装の全文 hash で FAIL を実証**）+ `noncanonical_session_id_normalizes_once_across_entrypoints`（prompt/skill-load で同一 session_id — **旧実装で二重 transform を実際に検出**）+ `detect_normalizes_raw_session_id_once`/`detect_treats_reserved_shape_input_as_raw`（**実バイナリ**で normalize 出力と contract 形を検証）+ plugin の detect stdin が raw session_id を運ぶことを spawn capture で検証（**旧実装で normalized sid 送信を検出**）+ 20K-emoji session id が ≤32 KiB slice に制限され `safeSessionID(slice)===safeSessionID(full)` であることを spawn capture で検証 + passthrough reserved-shape verbatim + invalid session_id → lines_skipped、TS 側 parity、`anonymous session state isolation` |
| イベント観測（funnel） | `emitted` は「model が実際に見た注入」のみを表す。recommended[] は注入集合と一致 | plugin は匿名 session に注入経路を持たないため `emitted:false` を記録（Rust は同期 response で匿名注入可能なため true で正しい — 非対称は構造由来） | session 分離テストの `emitted` assertion（匿名 false / attributed true） |
| ファイル所有権・状態安全 | 検査と操作の間に path が差し替えられない。symlink・他人所有・hardlink を拒否。権限は 0700/0600 | state dir を `O_NOFOLLOW\|O_DIRECTORY` dirfd で anchor し全操作を openat/fstatat/fchmod 化。plugin `emit()` は O_NOFOLLOW+O_NONBLOCK+uid 検査 | `tests/` の hook/adapter 系 + contracts.md TMPDIR 契約。dirfd 確立前の path 操作は存在しないことをコード構造で保証 |
| clean-legacy 所有権 | v0.3.x 成果物のみ削除。`current` は payload 持ち X.Y.Z dir を指す symlink のみ。release dir は `skill-graph` file AND `adapters/` dir の両 marker 必須 | 二相化（全 entry を削除前 FS で classify→delete） | `tests/adapter.rs` clean_legacy 5 件（lookalike・dangling symlink・bin link・nonlegacy target）。旧実装で `current`/marker 無し dir の誤削除を実証 |
| 配布成果物同一性 | 公開経路の全分岐で「registry/ release が提供する内容」==「**承認済み freeze manifest が digest した固定成果物の bytes**」。**release は再ビルドしない**: artifact-verify.yml が唯一の build→native verify→install verify→digest→attest 経路であり、その最終 job `freeze-manifest` が**承認記録 `freeze-manifest.json` を公開前に一度だけ生成**する — schema・workflow・event(push)・ref・head_sha・run_id・run_attempt・全配布成果物（4 release tarball + 4 platform npm tgz + metapackage tgz + .crate、計 10 件）の sha256/channel/target を束縛。release.yml / npm-publish.yml / crates 検証は**この manifest を承認入力として消費**し、再生成も再解釈もしない: pin された freeze run（`freeze_run_id` dispatch input、または tag push が trigger した run のみ — event=push・head_sha=tag commit・completed/success・run_attempt 一致を API で検証）から artifact を download し、`scripts/verify/freeze-manifest.py` が identity 全フィールドと**全 artifact の存在・一意性・digest**を照合、不一致・欠落・重複は拒否。provenance は `gh attestation verify --repo <owner/repo> --signer-workflow rebuildup/skill-graph/.github/workflows/artifact-verify.yml --source-digest <tag_sha>` で承認 workflow・commit に拘束（`--signer-workflow` と `--signer-repo` は排他の identity flag であり併用しない — repo 結合は `--repo` と workflow path が担う）（run 結合は manifest の run_id+attempt が担う）。既公開 release では公開済み manifest と承認 manifest の **byte 一致**を要求（同 digest でも異なる identity は拒否）。部分公開（manifest のみ・tarball 0 件等）からは欠損分のみ additive に復旧し、不一致 asset は上書きせず拒否。**公開される npm bytes は frozen .tgz そのもの**（`scripts/publish/npm.sh` は .tgz 引数を re-pack せず、その bytes を publish → registry は byte-identical に serve）| `scripts/release/freeze-manifest.sh`: 全 frozen-*/freeze-meta.json が当該 run_id/run_attempt/head_sha/workflow に一致することを検査→全 digest 再計算→platform 非依存成果物（meta tgz・crate）を packaged-paths-clean 条件で一度だけ生成→manifest 出力。`scripts/verify/freeze-manifest.py`: identity 照合 + artifact dir 群を walk して各 manifest entry が**丁度 1 回・digest 一致**で存在することを証明。`scripts/publish/npm.sh`: .tgz 入力は archive gate→extract preflight のみで re-pack せず固定 artifact として Phase D/E を通す。`scripts/verify/crate-artifact.sh`（公開前）/`scripts/verify/crates-published.sh`（公開後）はともに manifest digest を権威として照合 | `scripts/test/freeze-manifest.sh`: valid 受理 + wrong run_id/attempt/sha/event・欠落 channel・corrupt/missing/duplicate artifact・foreign freeze-meta の全拒否。`scripts/test/npm-publish.sh`: .tgz 入力で registry が入力 bytes と byte-identical に serve することを実証。release/npm-publish 両 workflow が同一 `scripts/verify/freeze-manifest.py` を呼ぶ構造で経路間の契約ドリフトを排除 |
| 配布チャネル導入（auth-free local） | 全配布チャネルで、**凍結成果物を修復せずに** install → exec → version → **決定的コーパスに対する具体的な機能出力** → uninstall のライフサイクルを公開前に検証できる。検証対象は各チャネルが実際に公開する bytes と同一: crate は freeze-manifest の crates channel digest を持つ .crate で、`scripts/verify/crate-artifact.sh` が `cargo publish` 前に packaged bytes == manifest digest を要求（`cargo package` は決定的 — 同一 source/checkout で byte-identical、実測済み）、`scripts/verify/crates-published.sh` が公開後に static.crates.io の .crate を同 digest と比較（crates.io version は immutable で再 publish 不可のため、不一致時の復旧は同 version 再公開を前提としない — yank + 原因調査 + 必要なら新版）。npm は frozen .tgz をそのまま publish した bytes を install、brew/mise は frozen release tarball を消費。**npm-publish.yml にも chmod 修復は存在しない**（`cp -p` + `[ -x ]` assert — exec bit 喪失は修復ではなく失敗） | `scripts/verify/install-local.sh`: exec bit は artifact 由来のみ（chmod 修復なし — scripts/package/target.sh / scripts/verify/install-local.sh / npm-publish.yml の全経路で排除済み）。基本機能は **5 プロンプトの決定的コーパス**で、各プロンプトがこのリポジトリの skill 集合に対してエンジンが実際に推薦する skill リストと**完全一致**する `additionalContext` を要求（単一プロンプトの fail-open でも、常に同一出力を返す binary でも通らない。skill/ranking 変更時はコーパスを意識的に更新する）。`interface_smoke` が hook 以外の全公開 I/F を packaged binary 上で検証する: `discover`/`resolve`(name・unresolved)/`recommend`/`deps` の JSON contract、MCP stdio の initialize+tools/list と `references` paged call（4 tools 存在・ReferencePage fields）、`observe --summary` の funnel shape、`adapter status` + 隔離 HOME での enable→status→disable lifecycle（管理 hook の除去を JSON 検査）。upgrade は同 version の再 install（cargo/npm 双方で冪等に検証済み）、rollback は公開済み旧 version が前提のため公開前検証の対象外として明示する。cargo は freeze された .crate を展開して `cargo install --path`、npm は platform+metapackage の実 tgz を `npm install`（.bin shim→platform payload exec）、brew は `file://` frozen tarball を指す local tap formula で install/uninstall。mise の `github:` backend は release asset を取得するため lifecycle は公開後（asset 契約は本検証で証明済み） | artifact-verify.yml が全 4 target の native runner で `scripts/package/target.sh` → `scripts/package/npm-platform.sh` → `scripts/verify/install-local.sh` → freeze/upload の順に実行し、`freeze-manifest` job が manifest を集約（失敗 run は promotable artifact を残さない）。ローカル実測: crate/npm install・version・hook corpus・uninstall 全 PASS（linux-x64） |
| 性能 | 推薦・discovery・CLI の latency/throughput/memory が spec 範囲内 | オンメモリ engine（runtime は call 毎に graph を再構築 — 永続 cache・常駐なし。`bench`/`perf` 内部の LRU graph cache は計測専用で製品経路ではない）、全走査に上限 | `docs/evidence/` の測定記録（env/SHA/コーパス/再現コマンド）。process latency は 30 samples の p50/p95/max（p95 が max に退化しない件数）、RSS は `/usr/bin/time -v` を各点 20 回計測した最大値で `assets/data/memory.json` に一元化。README/SVG は `perf-500.json`/`bench-eval.json`/`memory.json` から `scripts/readme/gen-assets.py` で再生成 |
