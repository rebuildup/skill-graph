# skill-graph

**プロジェクトの知識に張られたリンクを、開発エージェントがたどれるようにする。**

[English](README.md) · [導入ガイド](docs/install.md) · [検証記録](docs/evidence/)

スキルには仕様書や設計判断、ガイドへのリンクが書かれています。しかし、エージェントが適切なスキルを見つけても、その先の文書まで読めるとは限りません。

skill-graph は、**選択・読み込みが観測された文書のすべての直接的な標準Markdownリンクを推薦**します。リンク先が通常文書でも、未導入のスキルでも、未解決の参照でも対象です。独自の依存形式や、参照先すべてのスキル導入は不要です。

- タスク開始時に関連する知識を発見する。
- 作業中に参照先の仕様書やガイドへ到達できるようにする。
- 参照元・リンク先・到達可能性を維持し、長い参照集合も継続取得で扱う。

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/architecture-dark.svg">
    <img alt="タスク、スキル探索、文書の読み込み、直接Markdownリンクと継続取得" src="assets/readme/architecture-light.svg" width="880">
  </picture>
</p>

## タスクで何が変わるのか

例えばデザインスキルにレイアウト仕様へのリンクがあり、その仕様からアクセシビリティガイドにリンクしている場合、各文書を読むことで次の参照先が推薦されます。リンク先がスキルである必要はありません。エージェントは必要な文書を判断し、通常のツールで読みます。

これは[標準リンクの仕様](docs/specs/standard-link-recommendation.md)であり、自動取得や強制的なコンテキスト読み込みではありません。過去の契約テストでは、無改変の実在デザインスキルに記載された7件のリンク先すべてを照合しています。現候補での実タスクにおけるリンク到達・活用は検証中であり、旧方式のスキル呼び出し実験はその効果を示しません。[現在の評価仕様](docs/specs/link-effect-and-public-readme.md)を参照してください。

## 提供状況

標準リンク中心の **v1.0.1候補は未公開**です。従来の安定版v0.6.0はnpm・crates.ioから入手できますが、その導入は現候補のリンク機能の実証にはなりません。[Releases](https://github.com/rebuildup/skill-graph/releases)

リポジトリにはClaude Code、Codex、OpenCode向けの連携実装があります。現候補は実開発環境で試験されていますが、公開marketplaceやレジストリからの新規導入とは別です。最終版の導入手順は実際の配布経路に基づいて確定します。[導入ガイド](docs/install.md)には版ごとの詳細があります。

## 仕組み

関連スキルの探索と直接リンクの配信を分離しています。対応runtimeが返したMarkdown文書やスキル読み込みを起点に、参照先と由来を保持して推薦します。長い出力はページ化し、継続取得を明示します。CLIとread-only MCPも同じモデルを提供します。

常駐サービス・DB・Embedding・独自スキルメタデータは不要です。runtimeの権限を維持し、推薦による自動インストール・取得・実行は行いません。

## 検証記録

[標準リンクの契約とテスト](docs/specs/standard-link-recommendation.md) · [実機障害と導入の記録](docs/evidence/2026-12-07-v100-real-environment-incidents.md) · [過去の評価](docs/evidence/v1.0.0-proof-index.md)

旧方式のスキル呼び出しA/B、意味検索の評価、配信件数はそれぞれ異なる指標です。現在のリンク中心の製品が作業成果をどれほど改善するかを示す値ではありません。

## 開発

[仕様](docs/specs/) · [設計判断](docs/adr/) · [開発契約](AGENTS.md)

ライセンス: [MIT](LICENSE)。
