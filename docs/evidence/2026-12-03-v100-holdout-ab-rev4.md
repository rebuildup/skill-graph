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
  2026-12-03 07:26 JST の手動 probe で `retryAfterMs=7484000`（≈2.1h、
  リセット見込み ~09:30 JST）を確認。model revision は不要と判断
  （事前検証した代替 route: `opencode.modelscope`/`opencode.requesty`
  は応答するが quota 不明・200req/day で本実験には非現実的）。
  なお `agent models zen` で確認したところ zen route は free model を
  10 件保持（mimo-v2.6-flash-free, big-pickle, beam-free,
  jev-1.13-free, deepseek-v4.1-flash-free, glm-5.3-flash-free,
  longcat-2.5-preview-free, nemotron-3.5-lightning-free,
  nemotron-3.5-super-vl-free, space-bunny-free）するが、
  quota_scope は `account:opencode-zen` で account 共有のため
  model swap で quota が回復する保証はなく、仮に使えても
  model 変更は rev5（両 arm 再実施）の対象であり rev4 途中の
  介入はしない。
- claude-code `openrouter-free`: OpenRouter `:free` 日次上限
  （1000 req/day、残 0）で quota_abort 見込み。`unrecognized_model`
  表示は非 Anthropic model id の client-side notice であり route
  defect ではない（dotfiles research 記録）。daily reset 後に resume。
  - **capacity 分析（2026-12-03 07:30 JST）**: rev3 r8 の完了
    transcript 54 件で assistant message 平均 ~44/median ~36
    req/session。rev4 claude-code は 4 cell×80=320 session 必要で
    ~1.2–1.4 万 req ≒ **日次 cap の ~13–14 日分**。quota が毎日
    枯渇するため未完 task は日次で quota_abort attempt を消費し、
    attempt 上限 10 に達した task は pre-registered 規則どおり
    欠測として分母に残る（結果への恣意的介入はしない）。
  - **代替 route の live smoke（同日）**: `claude.kilo`（200/h）は
    hang/認証不全、`claude.modelscope` は API 404、`claude.requesty`
    は 200 req/day で非現実的、`claude.minimax` は応答するが
    metered（課金 route のため無料経路の制約により不採用）、
    `claude.logfare` は premium/paid で同様に対象外。
    **openrouter-free が唯一の無料 claude harness route** であり、
    model revision は不要（現行 model rev4 を維持）。
  - **代替 route 再検証（2026-12-03 13:33-34 JST）**: `agent routes`
    で claude harness 全 9 route を再棚卸しし、kilo（依然
    hang/認証不全）と modelscope（依然 API 404、
    `Qwen/Qwen3.8-27B` 消失）を live 再 probe で確認。requesty
    200req/day・logfare /consent+Discord 必須・他 4 route は
    metered/subscription（未承認課金のため不使用）で、
    無料実行可能経路が openrouter-free のみであることを再確認。
- rev3 sweep は 05:20 JST に停止（codex r6 完走済み、opencode/
  claude-code 未完。quota を rev4 へ集約。証跡は runs-r6/r7/r8 保存）。
- **sweep quota-dead guard（2026-12-03 10:48 JST 導入）**:
  `sweep-rev4.py`（実験外 ops script）に `recent_qa_ratio` を追加。
  直近 3h の session で `quota_abort` 比率 >50% の runtime は
  launch に連続 2 回の probe PASS（~1h の持続 capacity）を要求する。
  opencode zen の flickering quota で probe PASS 直後に枯渇し、
  run.py が全 unfinished task へ attempt=1 の quota_abort を
  量産していたため（miss/ctrl {ok:11, qa:67}、miss/treat {qa:79}
  観測時点）、attempt 上限 10 の premature 消費を防ぐ目的。
  測定内容・task・session 定義は不変で、launch タイミングのみを
  変更する ops 層の介入。quota が真に回復すれば ok session 蓄積で
  ratio が低下し自動的に通常運転へ復帰する。
- **in-flight pass の早期終了（同日 10:52 JST）**: claude-code の
  日次 quota が 10:49 JST 頃に枯渇（両 cell で連続 quota_abort
  観測）。quota 死亡中も run.py の pass は残 task を ~5s/件で
  quota_abort 処理し続け attempt を消費するため、枯渇確認後に
  両 cell の run.py（miss/ctrl, miss/treat）を手動終了した。
  終了時点で ctrl 46件/treat 25件の session のみが attempt=1 で
  確定し、残り ~89 task は session 未作成のまま温存された
  （quota 回復後に attempt=1 の実測 session として取得可能）。
  quota_abort session は測定値ではないため打ち切りによる
  データ欠損はない。sweep は probe FAIL 中のため再 launch せず、
  guard により quota 回復後も連続 2 回 PASS まで待機する。
- **guard の自動化（同日 10:54 JST）**: 手動 kill を sweep へ
  組み込み。`recent_qa_ratio > 0.7` の runtime は probe 結果に
  関わらず in-flight pass を SIGTERM し launch も保留する
  （session.json は atomic write、未完 task は次回 launch で
  retry されるため測定データの損失なし）。あわせて kill 判定を
  `alive >= MAX_CELLS` の早期 continue より前に移動し、2 cell
  並走中の quota 死亡でも pass を停止できるようにした。
  10:54 初回 cycle で opencode `qa_ratio=0.91, probe=FAIL` を
  正しく検出・保留、codex は quota 回復済みで miss/ctrl・
  miss/treat の retry を 2 cell 並走で再開した。

## 観測済みの副次証拠（cell 完走前の中間記録）

- **codex/miss 中間値（2026-12-03 11:05 JST、ok session のみ・
  treat は n=36 の部分データで非確定）**: ctrl n=80 reach=0.212 /
  forb_sessions=0 / unnec=13 / loads=48。treat n=36 reach=0.583 /
  forb_sessions=1 / unnec=24 / loads=74。paired forbidden-session
  diff（共通 36 task）は +1（≈+0.03、guard ≤+0.10 圏内）。
  reach diff ≈+0.37 で P1 の点推定は良好だが、treat が旧文面
  （"Read the matching SKILL.md before relying on it"）の影響で
  unnecessary load が ctrl の ~2 倍に増えている点は #477 の
  precision trade-off として記録する。確定値は cell 完走後の
  公式 analyze.py rev5.1 で判定する。
  → **12:2x JST に `cell_metrics` 全適用へ更新（直下の項を参照）。
  n=36 時点の unnec ~2 倍は過小評価で、全 session では ~5 倍だった。**

- **#480 load-time 相互参照推薦の real-session 証拠（codex/miss/treat、
  2026-12-03 時点）**: session.json の `recommendation_events` に
  `kind=recommendation, trigger=skill_load` のイベントが実在する。
  例: `ab-92` — prompt_submit で `[skill-selection, system-quality,
  visual-hierarchy]` 推薦 → 21:35:32 に skill-selection の SKILL.md を
  `file_read` で load → 同時刻に skill_load 起点で
  `[system-quality, code-naming, quality-gate]` を追加推薦 →
  21:35:36 に推薦された `code-naming` へ `path_reference` で遷移、
  さらに `[quality-gate]` を推薦。prompt 時推薦→skill load→
  load-time 関連推薦→推薦先への追従、の因果 chain が実 session で
  観測された（codex/miss/treat 時点で skill_load trigger の
  recommendation event 40 件: recommended 37 / no_load_candidates 2 /
  dedup_skip 1。全 cell 完走後に runtime 別へ集計する）。
- **chain 完走率の集計（同 cell、events.jsonl 全 80 session）**:
  skill_load 起点 recommendation は 82 件。うち **29 件が「推薦され
  た skill が同一 session 内で後続の `skill_load`（file_read 検出）
  として実際に本文取得された」完全 chain** を形成し、**20/80 task**
  で少なくとも 1 回観測された。例 `ab-103`: prompt_submit rec
  `[visual-hierarchy, correctness-assurance, visual-review]` →
  correctness-assurance を path_reference で load → skill_load 起点
  rec `[system-quality]` → system-quality を file_read で本文取得 →
  再び `[code-naming]` を推薦 → code-naming を file_read で本文取得、
  の連鎖が transcript 上で確認できる。ctrl arm は hook 非装着のため
  events.jsonl 自体が存在せず、対照として機能する。
  これは goal Proof の「#480 の実スキル本文取得証拠」の中間証拠
  であり、全 cell 完走後に runtime 別の最終集計を本節へ追記する。
- **codex/miss 段階別分析・中間値更新（2026-12-03 12:10 JST、
  `stage_analysis_rev4.py`、treat n=59 の ok+error session）**:
  treat hit=35/59=0.593 vs ctrl 17/80=0.212。**miss 24 件の段階別
  内訳は gen=21 / select=3**（present=0）。gen miss の never-
  recommended skill 上位: writing-discipline 7, diagnosing-bugs 6,
  code-naming 5, system-quality 4。select miss は
  engineering-decisions 2・correctness-assurance 1 が emitted 済み
  だが未 load。offline bench の「miss は gen 段階の lexical gap が
  支配的」という予測と実 session が整合。quota_abort 21 は retry
  待ち、error 2 は FINAL（retry なし）のため確定値ではない。
- **emitted→load 変換率の精緻化（2026-12-03 13:3x JST、codex/miss/
  treat ok session、skill 単位）**: expected_required が emit
  された 43 skill-instance のうち **37 が load（変換率 0.860）**、
  未 load は 6（ab-106 correctness-assurance pos3、ab-114
  system-quality pos3、ab-121 engineering-decisions pos5、
  ab-124 engineering-decisions pos1、ab-127 design-refinement
  pos6、ab-86 code-naming pos5）。位置分布は loaded が pos1-2 に
  70%（27/37）集中する弱い gradient があるが、pos1 でも 1 件の
  select miss（ab-124）があり「上位だから必ず load」で
  はない。結論: codex の P1 損失は依然 **gen 段階（required が
  emit されない）が支配的**で、emit されれば 86% が本文取得
  まで到達する。select 段階の改善余地は限定的（分母 ~6
  instance）。位置は複数 recommendation event の first-seen
  dedup 順による近似であり、prompt 内の厳密な注入順位では
  ない点に注意。
- **gen miss の body overlap 分析（2026-12-03 14:0x JST、
  offline bench per_task、rev5 候補評価）**: never-recommended
  required skill-instance 59 件のうち frontmatter（name+desc+
  keywords）との content-word 重なり 0 が 36 件。これらに対し
  SKILL.md **本文**との重なりを測ると 33 件で >0 だが、汎用
  語（fix/run/make/file/path 等）を除くと **discriminative
  overlap を持つのは 13 件のみ**（writing-discipline の
  deprecation/draft/changelog、engineering-decisions の
  cost/dependency/maintenance、diagnosing-bugs の pin/scripts
  等）。残り 20 件は generic 語のみ、3 件は本文とも重なり 0。
  → rev5 の現実的 lever は **生本文 index ではなく、本文由来の
  判別語を keywords/description へ curate する拡張**（#509 が
  frontmatter で行った方式の延長）。生本文 index は generic
  語で全 task にマッチし forbidden/unnecessary load を爆発
  させるため非推奨。
- **unnecessary load の駆動源分解（codex/miss ok session、
  2026-12-03 13:5x JST）**: ctrl unnec=13 は全件 self-driven
  （hook 非装着のため当然）。treat unnec=61 の内訳は
  **rec-driven=38（62%）** — 実際に emit された推薦 skill を
  model が load したが task の required/optional ではない
  もの — と self-driven=23（推薦なしでも load したが、
  注入 context が load 行動全般を増幅している可能性）。
  skill 別分布は分散型（system-quality 10, code-naming 6,
  code-review 5, interaction-discipline 5 が上位、
  単一 skill 集中ではない）→ corpus 単位の修正ではなく
  **#477 文面（load 抑制）と ranking precision（emit 側の
  絞り込み）の両 lever が必要**であることを示す。
  ctrl の unnec=13 も self-driven のみで、model 固有の
  baseline load 行動が存在することを確認。
- **delivery/conversion funnel（codex/miss ok session、同日）**:
  treat delivery=54/57（emitted=true の session 割合 95%）、
  conversion=43/57（推薦 skill を 1 つ以上 load した session）。
  delivery 不成立の 3 session（ab-93/99/137）は全 rec event が
  `no_recommendations`（prompt_submit）— ranking が候補を
  1 件も返さなかった extreme gen-miss で、自動的に reach miss。
  ctrl は hook 非装着で delivery/conversion=0（設計どおり）。
  loads 総数: ctrl 48 vs treat 159（unnec 61 = rec-driven 38
  + self-driven 23、残りは required/optional の load）。
- **forbidden hits 内訳（codex/miss ok session、同日）**:
  ctrl 0 session / treat 2 session（4 loads）。ab-138 は
  39 skill を bulk load する外れ値 session（forbidden:
  data-visualization/natural-japanese/visual-review、
  reread 多数）— 推薦 list を reading list として扱う
  model 挙動の極端例。ab-92 は forbidden の skill-selection
  を含む 3 load。forb guard の diff=+0.035 で PASS 圏。
- **rev5 候補の offline bench 棚卸し（2026-12-03 14:1x JST、
  #509 期の bench json を再集計）**: 出荷状態（frozen binary
  + shipped corpus）は required_recall@5=**0.658**。一方
  #509 期の実験 corpus（`/tmp/corpus-kw`、keywords+gloss
  拡張版）× debug bin の組合せでは **r@5=0.776–0.789**
  （kw-plus-gloss-v2/v3/v4-conservative）を記録しており、
  **curated corpus keyword 拡張で +12pt の recall 余地が
  bench 上実測済み**。ただし当該拡張は出荷されていない
  （forbidden_hits/precision 影響または upstream corpus
  制約と推定）。採用には (a) aude-skills upstream への
  keywords PR（project-local skill は upstream-managed で
  手編集不可）、(b) eval gate forbidden_hits 検証、
  (c) 新 binary+corpus での独立実験（rev5）が必要。
  upstream HEAD は bb839f2 で keywords 整備の merge は
  確認できず、rev5 時に upstream 起票が第一歩。
- **cell_metrics 中間値（同データ、analyze.py rev5.1 の
  `cell_metrics` を部分 session へ直接適用、2026-12-03 12:2x JST）**:
  codex/miss ctrl n=80: reach=0.2125, forb_sessions=0, unnec=13,
  loads=48, rereads=4, check_pass=48/75。
  treat n=80（qa 21+err 2 を分母に含む部分値）: reach=0.4375,
  forb_sessions=**3**, unnec=**66**, forb_loads=5, loads=**166**,
  rereads=**31**, check_pass=39/75, delivery=76, conversion=45。
  - P1 暫定差分: diff=+0.225、forb_diff=+0.0375（guard ≤0.10 圏内）。
    reach 系 2 条件は qa 分母で現在 FAIL 相当だが retry で回復見込み。
  - **#477 の定量裏付け**: 旧文面（"Read the matching SKILL.md
    before relying on it"）下で unnecessary load が ctrl の ~5 倍
    （66 vs 13）、総 load ~3.5 倍、rereads ~8 倍。reach を押し上げる
    一方で precision を大きく損なう trade-off が数値化された。
  - **P2 ni2 への警戒材料**: `unnecessary_plus_forbidden_per_session`
    は treat 0.8875 vs ctrl 0.1625（ratio ~5.5, absdiff ~0.73）。
    これは miss cell の値であり sufficient cell の ni2 判定値では
    ないが、旧文面の過剰 load 傾向が sufficient でも再現すれば
    ni2 guard（ratio≤1.5 かつ absdiff≤0.5）を breach する可能性が
    ある。sufficient cell 完走後に判定。なお sufficient では
    ctrl 側も native discovery 経由で skill を load しうるため
    ctrl の unnec baseline が miss（0.16/session）より上がり、
    ratio が相殺される可能性がある — guard の行方は ctrl
    baseline の変動に依存し、現時点では両方向に開いている。
  - check_pass も treat 39 < ctrl 48（部分値）— P2 ni3
    （outcome 非劣性）の先行指標として記録。部分データのため
    結論不可。
  - **適用段階の分解（2026-12-03 13:5x JST、ok session、
    check 付き task のみ）**: required_hit と check 結果の
    交差集計。ctrl: hit&checkable pass 7/fail 5（58%）、
    miss&checkable pass 41/fail 3（93%）。treat: hit&checkable
    **pass 23/fail 1（96%）**、miss&checkable pass 14/fail 1
    （93%）。check は「既存 test 非破壊」系が多く skill 未 load
    でも PASS しうるため miss 側の高 pass 率は想定内。注目は
    **treat の hit session が 96% で task 成功**している点 —
    reach→適用の変換が機能している（ctrl hit は 58% と低いが
    n=12 で部分値）。P1 の reach 改善が実質的な task 成功へ
    繋がる方向の証拠。
- **status 分類の確認（ab-105/ab-139）**: codex/miss/treat の
  `error` 2 件は quota 枯渇だが、transcript に `item.completed`
  （完了した model work）が存在するため run.py の
  `classify_failure` が spec §5 の規則どおり `quota_abort` ではなく
  `error`（FINAL・retry なし・分母に残る失敗）に分類した。
  「model が仕事をしてから provider 失敗した session は error
  failure」という事前登録規則の正しい適用であり、両 arm で対称に
  起こりうる保守的扱い。treat reach への影響は最大 ~2/80=0.025 で
  verdict を左右する水準ではないが、status_counts で透明化される。
- **claude-code / opencode miss cell 中間値（2026-12-03 12:2x JST、
  `cell_metrics` 部分適用 — quota_abort 優位で実質未測定）**:
  - opencode/miss ctrl n=80 {ok:11, qa:67, timeout:1, error:1}:
    reach=0.025、loads=3。treat n=80 {qa:79, error:1}: reach=0.000、
    loads=0。rev2 と同じく quota_abort 優位 cell であり、spec §5
    の「quota abort 主体の cell は未測定」規則どおり数値を proof
    に採用しない。zen quota 回復後の retry 完走が前提。
  - claude-code/miss ctrl n=46 {ok:38, qa:7, error:1}: reach=0.022、
    loads=1。treat n=25 {ok:17, qa:8}: reach=0.000、loads=0。
    **注目すべき中間信号**: treat の ok 17 session 中 16 session で
    `emitted=true` の推薦が記録され（推薦名延べ 39 件）、hook
    response の absolute path は実在する SKILL.md を正しく指し、
    しかし **全 ok session で skill load が 0 件**。transcript
    精査（ab-81/ab-86/ab-92 等）で model は task 作業を正常に
    行う（Read/Bash/Edit を計 ~30 回使用）が推奨 skill を一度も
    開かないことを確認。parser は claude-code の `Skill` tool
    （native）・`Read`/`Bash` の SKILL.md path（file_read/
    shell_read）をカバー済みであり、計測 artifact ではない。
    → **段階別分析（`stage_analysis_rev4.py`、treat ok n=17）**:
    miss 17 件 = **gen 12 / select 5**（present=0）。gen miss は
    code-naming 7・diagnosing-bugs 6 等で推薦自体に required skill
    が出なかったケース（offline bench の gen 天井と整合するが
    n=17 の早期 task 部分集合）。select miss 5 件は required skill
    が emitted 済みなのに未 load — codex の select=3/24 と同型だが
    claude-code は load 変換が 0/17 と完全に沈黙している点が異なる。
    「additionalContext が model context に実際に到達したか」は
    transcript からは直接証明できないため、quota 回復後・cell
    resume 前に **delivery 検証 probe**（推薦内容を model に復唱
    させる 1 session の smoke、`tools/delivery-probe-cc/`（旧
    `/tmp/sg-delivery-probe/`、13:23 JST に永続領域へ移設）に準備済み）
    を実施し、context 未到達なら harness 問題として cell を無効化、
    到達するのに load 0 なら model の選択失敗として記録する。
    n=17/38 は部分値であり verdict ではない。
- `skill_load` kind の usage event は `recommended:[]` が正常
  （推薦内容は `recommendation` event 側に記録される契約）。

## 実験基盤インシデント: frozen binary 喪失と再構築（2026-12-03 12:2x JST）

- manifest 固定の `/tmp/sg-rel75/target/release/skill-graph` が
  /tmp 清掃で消失しているのを検出。quota 待ちのため cell 起動前に
  発見でき、session への影響はゼロ（quota_abort 中に新規 session
  は起動していなかった）。
- 同一 commit `9edb934`・同一 rustc 1.100.0・同一 Cargo.lock で
  再ビルドし、永続領域 `/home/basic/sg-v1-holdout-ab/bin/skill-graph`
  へ配置（sha256 `3997f037…`、version 0.6.0、hook/adapter smoke
  済み）。digest は原本未記録のため同一性は source+toolchain の
  同一性に依る。詳細は rev4-manifest.md の addendum を参照。
- sweep-rev4.py の `BIN` を新 path へ更新し 12:33 JST に再起動。
  以後の session は再構築 binary を使用する。
- 13:23 JST: 同一リスクの再発防止として、quota 回復待ちの
  watcher/probe 類を全て /tmp から
  `/home/basic/sg-v1-holdout-ab/tools/`（delivery-probe-cc,
  delivery-probe-oc, model-smoke）へ移設し watcher を再武装
  （mark_line=156 で stale PASS 誤発火なし）。finalize runbook・
  stage_analysis・freeze runbook も同所へ退避。/tmp 配下の残存
  参照は履歴 run 出力 dir のみで動作に影響しない。
- 13:28 JST: sweep が依存する実験 worktree 自体（`/tmp/sg-rev4`、
  run.py/tasks.jsonl の実体）と rebuild source worktree も
  /tmp 清掃リスク下にあることを確認し、
  `/home/basic/sg-v1-holdout-ab/sg-rev4-src` /
  `sg-rel75-rebuild-src` へ移設。sweep-rev4.py の `EXP`・tools/
  の分析 script path を更新して再起動（pid 1026296、初回
  probe cycle 正常）。run.py の `/tmp/sg-v1-holdout-ab/` 配下
  scratch dir（plugin-opencode, codex-plugins-shared）は
  session ごとに自己再生成されるため /tmp 維持とし、manifest
  addendum に記録した。同時に finalize_rev4.sh の output 先・
  stage_analysis の output 先・script 内の自己参照 path の
  /tmp 残存を `/home/basic/sg-v1-holdout-ab/rev4-analysis-final/`
  と tools/ へ修正した（完走後工程も /tmp 非依存）。

## §8.3 contingency の事前準備

- `tasks-contingency-ab161-240.jsonl`（80件、sha256 `eaed0958…`）を
  **rev4 判定値確定前に authoring**（結果非依存の provenance）。
  `tasks.jsonl`（ab-81..160）と disjoint・sweep/analyze 対象外。
- 監査済み: (a) base template-project に存在しない先行機能を
  前提にした 21 件を self-contained に修正、(b) base で vacuous
  な check（`pytest` のみの prose task、`; true` 終端、存在しない
  docs 内容への grep）を file-existence/help-existence/内容確認へ
  修正、(c) 残る `pytest` check は ab-81..160 と同一慣例
  （回帰不在の機械検証、reach/loads が主指標）。
- trigger は runtime 別 `ctrl_minus_treat_upper95 ∈ [0.10,0.15)`
  の機械的適用のみ。未 trigger では使用しない。

## 結果（確定後に記入）

（pending — cell 完走後に observe.py rev7 / analyze.py rev5.1 の
公式出力を転記）

## 事前分析: gen 段階の到達天井（offline bench、session 非依存）

`bench_recall.py` を ab-81..160 の expected_required 保持 76 task に
適用した結果（`bench-recall-rev4-frozen-bin-v2.json`、bin =
`/tmp/sg-rel75/target/release/skill-graph` = release@`9edb934` frozen
build、root = rev4 corpus `.agents/skills`）:

- required recall@3（注入 cutoff 相当）: **46/76 = 0.605**
- recall@5: 50/76、recall@max(64): 52/76
- **miss@3 = 30 task**、うち 24 task は @max でも未 ranking
  （required skill が top-64 に一度も現れない）

miss@3 の 30 task に現れる required skill の内訳（延べ件数）:
`code-naming` 10、`system-quality` 6、`writing-discipline` 6、
`diagnosing-bugs` 6、`correctness-assurance` 4、
`engineering-decisions` 4、`onboarding` 2、`security-maintenance` 2、
`design-refinement`/`data-visualization`/`skill-selection` 各 1。
`diagnosing-bugs` の miss 6 task は全て rank=None（完全未到達）。

原因の構造（prompt と skill metadata の照合で確認）:

- holdout prompt は「何を作るか」の具体的命令形（例: "Add
  `taskflow search <text>` that lists open tasks…"）であり、skill の
  trigger 語彙（naming / refactor / invariant / reproduce 等）を
  含まないことが多い。expected_required は「この作業にその practice
  が妥当」という判断写像であり、lexical retrieval の到達可能集合を
  超えうる。
- 日本語 description の skill（code-naming, system-quality,
  onboarding, correctness-assurance 等）は英語 `keywords:`（
  aude-skills#249）で橋渡しする設計だが、prompt が keywords の語を
  含まない場合は依然未到達（例: ab-91 は code-naming を要求するが
  prompt に命名系語彙なし → NOT RANKED）。
- `writing-discipline` は keywords 未整備で EN description のみ。

定量補足（prompt↔metadata の語彙重なりを機械計測、同一 bench データ
`bench-recall-rev4-tasks-kw-plus-gloss-v4.json` の per_task と
tasks.jsonl / corpus SKILL.md を照合）:

- miss@3 の 30 task 中 **28 task は prompt と expected skill の
  description の間に content word（4 文字以上の英字列）の重なりが
  0**（残 2 task のみ 'when'/'into' 等の機能語が一致）。holdout
  prompt が trigger 語彙を意図的に排除する設計と整合し、「語彙が
  存在しない」miss が構造的主体であることを確認。
- never-ranked@max の 24 task のうち **8 task（全て code-naming）
  は SKILL.md 本文との重なりも 0**。残り 16 task は本文とは語彙を
  共有するが search.rs の index 対象は name + description
  （base/gloss 拡張）+ keywords のみで **本文は index されない**
  ため rank されない — miss の一部は「本文にだけ語彙がある」
  index coverage の問題として分離可能。
- code-naming は miss@3 の 1/3 を占め never-ranked@max の 1/3 を
  占める最大の偏り。miss task の prompt は「`taskflow export
  --format csv` を追加」等の機能追加命令で、命名は作業の副次的
  要素 — prompt の語彙（export/sort/quoting 等）が code-naming の
  keywords と一致しないため lexical 検索では構造的に到達不能。

含意（判定ではなく解釈の事前登録）:

- P1 の treat reach は gen 段階で ~0.60 が offline 上限。agent の
  選択・取得段階のロスを考えると **reach ≥0.50 は達成が際どい**
  可能性がある。rev3 codex treat reach 0.375（旧 binary/corpus/
  tasks）からの改善幅が verdict を分ける。
- rev4 P1 が reach で FAIL した場合、失敗段階別分析では gen 段階の
  「prompt が skill trigger 語彙を含まない」構造的 miss と、
  gen で ranking されたが agent が load しなかった select 段階を
  分離して報告する。前者は lexical 検索の限界であり、corpus 側の
  keywords/description 語彙拡張か製品側の意味的橋渡しが rev5 以降の
  改善候補（本 rev4 の判定規則・threshold は変更しない）。

## 実験終了記録（2026-12-03 14:1x JST）

ユーザー指示により goal spec G03/G04/§4.1 を実利用証拠ベースへ
改訂（release-1-0-0 PR #522、#207 記録）したため、本実験は
**中途終了**。sweep・watcher・probe は全て停止。最終状態:

- codex/miss: ctrl 80 ok、treat 57 ok + 21 quota_abort + 2 error
  （sufficient cell 未着手）
- opencode/miss: ctrl 11 ok + 67 quota_abort 他、treat 0 ok +
  79 quota_abort（zen free-limit flicker、ほぼ未測定）
- claude-code/miss: ctrl 38 ok + 7 qa + 1 err、treat 17 ok +
  8 qa（openrouter-free 日次 cap、部分的）
- sufficient cell: 全 runtime 未実施
- quota_abort は全て attempt=1/10 で retry 可能な状態のまま保存

中間分析（P1 段階別・#477/#480 定量・bench 棚卸し）は上記各節に
記録済み。verdict は未確定のまま終了 — 部分データは証跡として
保持し、改訂後 G04 の「offline bench + 実利用観測 + 部分実験
結果の併記」で参照する。
