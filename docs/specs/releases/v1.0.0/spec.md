# v1.0.0 Spec — 完成形の確定

Date: 2026-11-26
Status: draft; standard-link scope amended by #534（機能・実装受入は関連 Issue と本 Spec。goal の完了判定・proof は [v1.0.0-goal.md](goal.md) を正本とする）
Base: v0.5.0 `release-0-5-0`（先行完成版: 全配布チャネル公開 + 実利用検証。
機能基盤は v0.4.0 `release-0-4-0` の package-manager distribution + 内包 adapter）

## 目的

skill-graph を「導入済み Agent Skills の発見・参照解決・根拠付き推薦・
利用観測」を、対応する全利用インターフェース（CLI / Hook / Plugin /
**MCP**）から一貫して提供する完成状態にする。#534 により、標準 Markdown
link の全 direct edge を意味検索の上位 skill 候補と独立して同じ面で伝達する。
v0.5.0 はこの完成形を
先行完成版として全配布チャネルへ正式公開し、v1.0.0 は v0.5.0 の
実利用・包括評価・最終監査を経た正式版とする。

## 完成形の要求

### 1. MCP server（新規・正式対象）

`skill-graph mcp` を stdio MCP server として実装する。単一バイナリの
一部であり、追加の配布成果物を持たない。

- transport: stdio（JSON-RPC 2.0 / MCP `initialize` lifecycle）
- tool surface は **read-only** に限定する（O02 の権限境界を継承）:
  - `recommend` — query / context / roots / max → CLI `recommend
    --format json` と同一 v2 envelope（任意 skill suggestions + direct references）
  - `references` — caller が既読の `source` + `markdown`、`skills`、または
    `all_skills` を受け、全 direct Markdown edge をページ返却
  - `discover` — roots → CLI `discover --format json` と同一 shape
  - `resolve` — target / source / roots → v2 `ResolveResult`。skill と一般
    Markdown locator の identity / availability を返す
- 書き込み・ファイル変更・network 取得・hook 有効化は行わない。
  package install だけでは何も有効化されず、MCP client への登録も
  各 client の設定で opt-in とする。
- event log / dedup state には触れない（MCP 呼び出しを擬似 session
  として混ぜない。`references` の戻り値を adapter delivery event と
  混同しない — 根拠は ADR-0005）。
- roots は tool 引数で明示指定可能。未指定時は CLI と同一の既定
  root 解決（`SKILL_GRAPH_ROOTS` → runtime 別既定 → cwd 系）を使う。
- fail-open: 内部エラーは tool error として返し、server は継続する。

### 2. 観測分析（observation-pilot の算出可能化）

`docs/specs/releases/v0.3.0/observation-pilot.md` が定義した指標を、イベント
ログから直接算出する `skill-graph observe --summary`（または同等の
集計入口）を実装する。

- delivery / recall（load-grade のみ、`mention` 除外）/ conversion /
  不要ロード率 / timeliness / context 消費 を runtime・session 単位で
  集計し JSON で返す。
- recommendation→skill_load の join は同一 `session_id` かつ
  recommendation 以後の load-grade load のうち `recommended[]` に
  合致する最初のものとする（v0.3.0 observation-pilot の定義に一致。
  無関係の load が間に挟まっても conversion を損なわない）。
  各 load は高々 1 件の recommendation に対応付ける。
- 集計は read-only。#534 でイベント契約は v2 に拡張する。`observe` は v1
  event log を受け入れ v2 に正規化する。

### 3. 動的推薦と direct reference の完成

既存の prompt-time / skill-load trigger に加え、session 内の推薦連続性を
持たせ、skill-load 起点の推薦を証拠クラス別に区別する（ADR-0008）。

- prompt mode で emitted recommendation がある場合、推薦した skill 名
  （名前のみ、prompt 本文は保存しない）を session state dir の
  `<sid>.recommended` に保持する。
- skill-load mode は loaded skill の推薦に、同 session で既に
  推薦済みの skill 名を session task signal として使い、session 内で
  一貫した推薦面を維持する。保持するのは公開 skill 名のみで、契約の
  non-persistence 境界（prompt 本文・コマンド・response 非保存）を
  破らない。OpenCode plugin は同等の signal を bounded な in-memory
  state として保持し、NOSTATE / 帰属不能 session では bypass する。
- skill-load の supplemental skill candidates は **dependency**（解決済み
  `requires`、常に dependencies として提示）、**conditional**（body mention
  由来、session signal 下で `recommend()` が独立に admit した場合のみ）、
  **related**（同 signal の `recommend()` admit で上記に含まれない任意候補）
  に分類する。dependency は loaded skill 自体が根拠なので signal が空でも
  提示し、conditional/related は signal が空なら abstain する。
- 標準 Markdown direct-reference page は skill candidate set から独立する。
  selected / loaded source の全 direct edge を、未導入・外部・通常文書・
  unresolved・unsafe を含めて提示する。skill/readability gate・max=3・skill
  candidate cap で抑制しない。source/label/original locator/availability を保持し、
  target body は読まない。CLI/MCP page API は `next_cursor` を明示する。
  agent-facing hook/plugin は normal continuation を最大8 page・周辺の説明文と
  継続案内を含む rendered context 全体で192 KiB まで自動消費し、source ごとの残りがあれば正確な total/delivered/remaining と
  cursor/continuation command を提示する。OpenCode の一回の context assembly に複数 entry が集まる場合も合計上限を守り、収まらない entry は次回へ延期して pending 件数と既知 link 数を示す。1 edge でも bound を超える場合は
  explicit incomplete diagnostic を出し、全件提示を装わない。ordinary Markdown
  read では caller が既に得た本文を parser に渡し、source を開き直さず target を
  fetch しない。
- 補足 skill candidates は readable target のみ・self 除外・name dedup
  （dependency > conditional > related）・決定的順序・per-skill 注入上限を適用する。
- 注入ラベルは既定で解決済み `SKILL.md` path を含み、
  `SKILL_GRAPH_INJECT_PATHS=0` で skill-path label を name のみに戻す。
  Event `recommended[]` は注入した skill name/digest 集合を表し、直接参照は
  privacy-safe `reference_recommendation` event で別に観測する。「declares
  dependencies」の文言は dependency class のみに使う。
- `skill-graph deps` CLI は declared-requires のみの意味を維持し、
  load-time skill candidates は `skill-graph related` が返す。`related` と
  `recommend` は同一 ReferencePage を併せて返し、`references` CLI/MCP は
  ordinary document と全既知 skill-source graph を直接閲覧できる。
- `SKILL_GRAPH_HOOK_NOSTATE=1` では context も保持しない。

### 4. パッケージマネージャ配布の完遂

> Status（2026-11-27 改訂）: 全チャネルへの正式公開は **v0.5.0
> （先行完成版、`docs/specs/releases/v0.5.0.md` / Issue #130）の責務**。
> v0.4.0 時点で npm / crates.io が未公開だったため、v0.5.0 で
> publish を完遂し実利用検証を行う。本節は v1.0.0 時点で全
> チャネル公開済み・実利用検証済みであることを要求する
> （公開自体は v0.5.0 の acceptance であり、ここでは完了を前提とする）。

- npm: `@rebuildup/skill-graph` + 4 platform packages を npm-publish
  workflow で公開。認証は npm Trusted Publishing（OIDC）を正規経路とし、
  `NPM_TOKEN` は fallback（#367）。provenance 付き。
- Homebrew: `rebuildup/homebrew-tap` formula の sha256 を release
  assets に合わせて確定し merge。
- crates.io: `cargo install skill-graph` で公開（registry token 要）。
- mise: `github:rebuildup/skill-graph` backend（pc-setup 経路）。
- 全チャネルが同一 tag / 同一 SHA の release tarball から生成される
  ことを release 検証で確認する。

### 5. 既存環境の移行完遂

- v0.3.x install.sh 由来の配置・hook 参照を `adapter enable` で
  v0.4.x 形式へ移行（WSL2・macOS 実機）。
- Codex `/hooks` trust はユーザー操作として残し、迂回しない。
- pc-setup#242 merge 後に mise pin を正式管理へ戻す。
- dotfiles 側の adapter opt-in 状態の再現経路を文書化する
  （`adapter enable` は冪等なので runbook 化で足りる。dotfiles が
  hook 設定を直接管理しない境界は維持）。

### 6. deferred 項目の最終判定

| 項目 | 判定 | 根拠 |
|---|---|---|
| O01 永続キャッシュ | **不採用** | warm recommend p95 0.68ms・process p95 13.1ms（release, 500 skills。根拠: `docs/evidence/2026-11-25-c03-performance-benchmark.md`）で性能要件を充足。cache key 無効化・意味同値性の複雑さに見合う利益がない。MCP server も tool call ごとに in-memory graph を再構築し（cold discover+build ~7.7ms / 500 skills）、process 内キャッシュ・永続キャッシュのいずれも持たない。これにより常駐 stdio server でも SKILL.md の追加・更新・削除が次の呼び出しに即時反映される（#173 / 監査 I-01） |
| O02 MCP | **採用** | 本 spec §1。stdio・read-only・opt-in 登録 |
| Embedding | **不採用** | glossary + text search で eval（required_recall 1.0, forbidden 0）を充足。意味的曖昧さの残課題は dataset 拡張で対処し、外部モデル依存・runtime 依存を増やさない |
| グラフ DB / 常駐 service | **不採用** | in-memory resolver で対象規模（〜500 skills）を充足。永続化が必要な状態は event log のみで契約済み |
| I01 上流標準化 | **v1.0.0 対象外（判定確定）** | 実装・運用実績が前提条件であり、v1.0.0 時点で pilot 実績が不足。Skill Usage Event v1 contract と Agent Plugins v1.0.0 準拠 package は既に標準形で配布しており、上流提案は pilot データ蓄積後の別判断とする（先送りではなく前提条件未達の確定判定） |

### 7. 仕上げ

- experiment 用 `src/bin/x0*.rs` を `cargo install` / crates.io 同梱物から
  除外（`examples/` へ移動）。
- 公開契約（CLI JSON shape、event contract、adapter 状態機械、hook
  fail-open）の最終監査と `contracts/` schema 検証の CI 化。
- README を完成形（全インターフェース・MCP 登録例・観測分析）に更新。

## 非目標（v1.0.0 でも維持）

- Windows native 対応（WSL が対象）。musl libc バイナリ（glibc のみ）。
  実利用環境を根拠とした再評価と optional 依存境界は ADR-0007 に記録。
- 永続キャッシュ・グラフ DB・Embedding・常駐サービス（§6 の判定）。
- hook trust・権限境界の迂回。
- package install による暗黙の hook/MCP 有効化。
- prompt 本文・コマンド・tool response の永続保存。

## リリース構成

- **v0.5.0（先行完成版）**: 本 spec §1–§5 の機能をすべて含むリリース
  （`docs/specs/releases/v0.5.0.md`）。npm・crates.io・Homebrew・mise の全
  配布チャネルへの正式公開と、公開成果物の実環境導入・利用・更新・
  削除・統合の検証まで実施する。
- **v1.0.0（正式完成版）**: v0.5.0 の実利用・包括評価（bench/perf/
  contract/ocr 相当の最終監査）で発見された問題をすべて解消した状態。
  公開契約・互換性・配布・設定管理・更新・ドキュメント・テスト・
  リリース工程を含めて完成を確定する。既知問題の次期送り出しを
  前提にしない。
