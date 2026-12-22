# skill-graph

**プロジェクトの知識に張られたリンクを、開発エージェントがたどれるようにする。**

[English](README.md) · [導入ガイド](docs/install.md) · [検証記録](docs/evidence/)

スキルからリンクされている仕様書や設計判断、ガイドには、エージェントが作業を進めるうえで必要な情報が含まれています。エージェントが Markdown 文書やスキルを読むと、skill-graph はそこに書かれたリンクを、参照元・リンク先・アクセス可否とともに提示します。エージェントは必要なリンク先を普段のツールで開けます。リンクが多い場合は、続きを取得できます。

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/explain/benefit/jaDark.svg">
  <img src="assets/explain/benefit/jaLight.svg" alt="模式図：文書を読み、skill-graphが標準リンクを提示し、エージェントが必要な仕様書を選んで作業に活用する。" width="720">
</picture>

## タスクで何が変わるのか

Claude Code で計測仕様をレビューした際、skill-graph は標準リンク推薦仕様への
リンクを提示しました。エージェントは2秒後にリンク先を開き、同じ文書を指す
異なるリンクを「リンク2件、到達先1件」と数える回帰テストの根拠を説明しました。

WSL2 のこの1セッションでは、集計対象のリンク33件すべてを提示しました。
提示時点で未読かつ観測可能だったリンク先11件のうち、1件で後続の読み取りを
観測しました。Apple Silicon Mac の別のレビューでは25件中25件を提示し、
同じ条件のリンク先14件のうち1件への到達を観測しました。
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/explain/observation/jaDark.svg">
  <img src="assets/explain/observation/jaLight.svg" alt="WSL2は33/33リンクを提示し、未読の観測可能な11文書中1件を後続で読んだ。macOSは25/25リンクを提示し、14文書中1件を後続で読んだ。各1セッション。" width="720">
</picture>

[レビューの経過と計測範囲](docs/evidence/2026-12-08-v101-link-candidate-adoption.md)

![エージェントがレビュー所見で、リンク先の仕様の規則（FR-02 の revision identity、FR-05 の edge 区別）を条項ごと引用している。](assets/herdr/excerpt.webp)

*エージェントは提示リンクから開いた文書をそのまま根拠に使い、
所見では仕様の edge identity 規則を条項で引用しています。*
[Herdr でのレビュー出力](assets/herdr/current.webp)

## Quick start

公開済みの CLI を導入し、使っている runtime の adapter を有効化します。

```bash
npm install @rebuildup/skill-graph
./node_modules/.bin/skill-graph adapter enable claude-code   # または codex / opencode
```

この文書が説明する標準リンク中心のリリース系列は v1.0.1 です。
`skill-graph --version` でその channel が解決した公開版を確認できます。
古い版が解決される場合、その channel にはまだ v1.0.1 が届いていません。
[導入ガイド](docs/install.md) · [公開経路の検証記録](docs/evidence/2026-12-08-v101-public-route-matrix.md)

## 仕組み

関連スキルの探索と直接リンクの配信を分離しています。対応runtimeが返したMarkdown文書やスキル読み込みを起点に、参照先と由来を保持して推薦します。長い出力はページ化し、継続取得を明示します。CLIとread-only MCPも同じモデルを提供します。

常駐サービス・DB・Embedding・独自スキルメタデータは不要です。runtimeの権限を維持し、推薦による自動インストール・取得・実行は行いません。

## 検証記録

[標準リンクの契約とテスト](docs/specs/standard-link-recommendation.md) · [実機障害と導入の記録](docs/evidence/2026-12-07-v100-real-environment-incidents.md) · [過去の評価](docs/evidence/v1.0.0-proof-index.md)

旧方式のスキル呼び出しA/B、意味検索の評価、配信件数はそれぞれ異なる指標です。現在のリンク中心の製品が作業成果をどれほど改善するかを示す値ではありません。

## 開発

[仕様](docs/specs/) · [設計判断](docs/adr/) · [開発契約](AGENTS.md)

ライセンス: [MIT](LICENSE)。
