# Core Contract Spec

## Compatibility

- 標準 Agent Skills を原則として変更せず解析できる。
- 独自 frontmatter、manifest、link syntax を必須にしない。
- Progressive Disclosure を維持し、全 `SKILL.md` 本文を常時読み込まない。
- 導入済み、利用可能、読み込み済み、適用済み、観測不能を区別する。
- 同名スキル、異なる配布元、異なる revision を誤って同一視しない。
- 明示的依存宣言と、単なる関連リンクを区別する。
- 第三者の標準 Markdown 文書を独自 metadata なしで扱い、選択・読込済み文書の全 direct link を skill の semantic top-k と独立して伝達する（[#534](standard-link-recommendation.md)）。

## Environment non-pollution

- 対象プロジェクト内に cache、log、management file を生成しない。
- 既存の Agent Skills、設定ファイル、session log を無断で変更しない。
- グローバル PATH 登録、shell 起動ファイル変更を必須にしない。
- plugin に実行機能を同梱しても、global CLI install を要求しない。
- 完全な no-save mode を提供する。
- 常駐 process を必須にしない。
- Hook は明示的に導入・有効化でき、利用者が選択できる。

## Security

- スキル文書を信頼できない解析データとして扱う。
- 解析対象の script を実行しない。
- 探索範囲外への path traversal と symlink 越境を防ぐ。
- Discovery は symlink 化した `SKILL.md` と symlink directory を辿らない。Reference eligibility は探索 root と独立し、全標準 link を記録する。ローカル target の状態確認は明示された許可 root 内に限り、symlink 越境・root 外の path は inert な `unsafe` として示す。reference target の本文を開かない。
- 外部 link を無断取得しない。
- 外部 API / network を中核機能の必須条件にしない。
- ユーザープロンプト、会話全文、秘密情報を永続保存・外部送信しない。
- エージェントの既存権限・承認・sandbox・Hook 信頼境界を迂回しない。

## Recommendation quality

- 推薦候補がなければ無出力とする。
- 推薦理由と観測根拠を提示する。
- 人気集中だけを強化する algorithm にしない。
- 不要な skill を大量に読み込ませない。
- 推薦処理の障害で通常開発を停止させない。
- skill の読み込みを成果物品質の保証として扱わない。
- 単一文字列の prompt 入力に `Context:` で始まる行がある場合、その行以降は supporting context として扱い、query evidence にはしない（`src/search.rs` の `split_embedded_context`）。structured `query`/`context` 呼び出しと同じ admission・ranking 経路へ揃える。
- **意味検索 skill 候補**の admission は direct relevance または explicit `requires` dependency に限定する。Markdown reference page は別契約で、source が選択・読込された時点で全 direct edge を提示する（後述）。direct relevance は以下のいずれかとする（`src/search.rs` の `directly_admitted` + exact-name admission）:
  - query が skill name に完全一致（exact name。parse-error skill は対象外）
  - query term が skill name に 2 語以上一致、または 1 語一致かつ corpus 内で低頻度（df ≤ max(2, distinct skill name 数の 10%)）かつ 4 文字以上
  - name hit 1 語以上 + description hit 2 語以上（name が identity を anchor し description が主題適合を確認する `name_plus_description`）
  - description hit 2 語以上、うち少なくとも 1 語が低頻度、かつ hit が **2 つ以上の独立した provenance source** から来ること（単一の CJK evidence unit が出す bigram cluster + glossary 展開を独立証拠と数えない）
  - description hit が **ちょうど 1 語**で、その語が ASCII・4 文字以上・corpus 内でその skill のみに出現（df == 1）すること（`single_rare_description_hit`。語彙のずれで 1 語しか一致しない実務 prompt の recall を救済しつつ、複数 skill に共有される曖昧語では admit しない — #319）
  - description hit が **1 つの curated 英語同意語 cluster**（`EN_GLOSS`、query term とその alias が同一 provenance source を共有）から **2 語以上の異なる term** で一致し、その source term が ASCII・4 文字以上・低頻度であること（`cluster_admitted`。alias は query 側のみに展開し context には適用しない — #319。df==1 経路が競合 skill 追加で消失する脆弱性を解消）
  - context term が description に 2 語以上一致し、同様に 2 つ以上の独立 source から来ること
  - 加えて、admitted skill の explicit `requires` link 先は necessity として伝播 admit される（parse-error skill は seed にも target にもならない）。伝播の (seed × link × 同名 copy) 組合せは 4,000,000 検査で打ち切り、伝播 reason も 1 skill 64 件の cap を共有する（#144 r17）。
  document frequency は name + description を対象に計算するが、description 側には frontmatter の `keywords` と組み込み glossary による CJK→英語展開（`expand_gloss`）を含む（`src/search.rs` の `document_frequency`）。Markdown link・名前言及・backlink・body text・link target の一致は semantic skill admission の根拠としては relatedness / weak evidence であり、単独では任意の skill を admit しない。明示された Markdown edge 自体は direct reference として別枠で必ず提示する。
  term 抽出の対象 script は ASCII 英数字と CJK（ひらがな・カタカナ・漢字・ハングル）のみ。それ以外の文字体系（キリル・アラビア・ギリシャ・アクセント付きラテン等）は現行実装では term を生成しない既知の境界であり、対応が必要になった場合は Unicode 対応の tokenization を別途設計する。

### Direct reference recommendation (#534)

- `recommend` / `related` は任意の skill 候補と独立した `references` page を返す。選ばれた source skill の全 Markdown edge を、標準リンク構文・target type・install/readability/status・`max` に関係なく含める。
- 通常 Markdown 文書は caller が既に読んだ本文を CLI `references` stdin / MCP `references` (`source` + `markdown`) / runtime read hook に渡して同じ parser を使う。本文の再 open や target の fetch はしない。
- `references --all-skills` / MCP `references` の `all_skills` は discovered skill sources の既知 direct graph を paged で返す。各 target を選択・read したときだけ、その target の outgoing edge を同じ規則で解析する。循環を自動展開しない。
- Page は total / delivered / remaining / deterministic cursor を持ち、cursor は source identity・digest・authorized roots・upstream alias に bind する。連続する page は full direct edge set を漏れなく返す。16 MiB/source、64 MiB aggregate の safe scan bound を超える source は明示的 incomplete-scan error とし、成功扱いの empty page にしない。`resolve --from` は同じ target identity/status classifier で一つの locator を判定し、content を返さない。
- Prompt/mid-work adapter は可読な locator と availability を直接文脈へ運び、本文・tool response は保存しない。直接参照の提示は skill load や適用の証拠ではなく、v2 event は delivery/read を別種で集計する。

## Storage modes

| Mode | 初期方針 |
|---|---|
| Stateless | 既定。メモリのみで解析・推薦。 |
| Session-scoped | 必要時のみ、runtime 管理領域または OS 一時領域に最小状態を保持。保存内容・境界・期限・削除方法を定義してから導入。 |
| Cached | on-memory benchmark で必要性が確認されるまで実装しない。 |
| Instrumented | 明示的に有効化した評価・統計記録のみ。 |
