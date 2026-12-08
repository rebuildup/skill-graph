# v1.0.1 候補の管理経路と Herdr での確認

2026-12-08。対象コミットは `16ecea3f286b8d2969ad4dedd47903fb2537f92f`。
[成果物検証 47972533415](https://github.com/rebuildup/skill-graph/actions/runs/47972533415)
は4対象のビルドとパッケージ検証、同梱バイナリの一致、インストール試験を完了した。
作成したマニフェストの SHA-256 は
`7e82a799187da60d4e9422b01b0fd63496b28e2a378d846a8c6a12e8b4bfd34e`。
この実行は `workflow_dispatch` による公開前の検証である。

## WSL2 x86_64

GitHub Actions の `approved-manifest` と `frozen-linux-x64` を取得し、
マニフェストと対象アーカイブのビルド証明を対象コミットで検証した。
[pc-setup の統合コミット](https://github.com/rebuildup/pc-setup/commit/1284e5b1cce9e403cfce7424f6b8b64da4c02ea3)
の `scripts/skill-graph-candidate.sh` を次の引数で実行した。

```sh
bash skill-graph-candidate.sh --manifest freeze-manifest.json \
  --artifact skill-graph-x86_64-unknown-linux-gnu.tar.gz \
  --target x86_64-unknown-linux-gnu --version 1.0.1
```

導入先は `~/.local/state/pc-setup/skill-graph-candidate/1.0.1/skill-graph`。
旧実行ファイルの SHA-256 は `984a5fcd434734eb8d1272c1cdb58a26740b0f998f1d9b750234f951d2d38faa`、
新実行ファイルは `0e5e15459f5c03af5eb8f1a5a1b3776b827163d2cc5ce72cd342c2ffc01110ff`。
新実行ファイルはアーカイブ内のものとバイト単位で一致し、同じ導入コマンドを
再実行してもパスと SHA-256 は一致した。起動結果は `skill-graph 1.0.1`。

Herdr の新規ペインで dotfiles の統合済み
[`f3f22aa`](https://github.com/rebuildup/dotfiles/commit/f3f22aa17ebb5f9150769e949028334f787c6b8e)
の `agent.ts` から Claude Code を起動した。Claude Code の既存登録は
公開リポジトリの marketplace plugin で、ランチャーが候補バイナリのパスを渡す。
`claude minimax` の試行では v3 のプロンプト送信、推薦、参照提示を観測した。
プロバイダーが 429 の利用上限を返したため、文書の読み取り前に試行を終了した。
同じレビュー作業は、設定済みの `claude openrouter-free` を別の新規ペインで起動して再開した。

## Apple Silicon Mac

WSL2 と同じマニフェストを使用し、`frozen-darwin-arm64` のアーカイブと
マニフェストのビルド証明を同じコミットで検証した。pc-setup の導入スクリプトには
`--artifact skill-graph-aarch64-apple-darwin.tar.gz --target aarch64-apple-darwin --version 1.0.1`
を渡した。旧実行ファイルの SHA-256 は
`a379805f040661efdf78fbb9e0b9e1f008913a3170dc55a67e1a8845dd744f7f`、
導入後は `cf7a65ad4364254a7e24ec6d5d094c505083949d11531ec2a903578491eb9505`。
アーカイブ内の実行ファイルと一致し、再実行後の SHA-256 も同じだった。
起動結果は `skill-graph 1.0.1`。既存の作業ツリーに変更を加えず、
同じ dotfiles 統合コミットを検証用作業ツリーで使用した。

## WSL2 のレビュー作業で観測したイベント

`claude openrouter-free` のレビューでは、まず
[計測・公開文書の受入仕様](../specs/link-effect-and-public-readme.md)を読み取った。
同じセッションで、その直後に4件のリンクが提示された。内訳は
[標準リンク推薦仕様](../specs/standard-link-recommendation.md)と
[最終リリースの要件](../specs/v1.0.0-goal.md)への内部リンク、および GitHub Issue
への外部リンク2件。観測した文書 ID と提示イベントの参照元 ID を照合した。

02:55:26–02:55:32 UTC の観測済みイベントでは、プロンプト時の提示も含めて、
把握した21件の一意な参照元・リンク先の組をすべて提示した。
未読かつ観測可能な7リンク先のうち、同じログ範囲で提示後に開いたと観測できた
ものは0件だった。レビュー処理はこの時点で進行中で、知識の活用を示す結果は
この集計に含まれない。

### 参照先を開いて指摘を更新

同じ Herdr ペインで、レビューの初稿にあった「異なる版の参照を同じ分母に
数える」という指摘を、提示済みの標準リンク推薦仕様に照らして確認するよう
依頼した。02:55:32 UTC の提示イベントのリンク先 ID と、03:00:01 UTC に
初めて観測した読み取りの文書 ID が一致した。レビューは FR-02 と FR-05 を
参照し、リンクの由来には参照元の版が含まれること、継続カーソルもその版に
結び付くことを指摘に追記した。この知見を受け、各配信ページで版を特定できる
参照だけを、その版の分母に数える修正と回帰テストを追加した。

1セッションの観測範囲は 02:55:26–03:00:01 UTC。把握できた一意な参照元・
リンク先の組は36件で、36件を提示した。提示の時点で未読かつ観測可能な
8リンク先のうち、同じセッションで後続の読み取りを観測したのは1件。
最初の提示から読み取りまでは269秒で、間に初回レビューと追加依頼がある。
比較試験による効果推定は行っていない。

[Herdr のレビュー出力（抜粋）](../../assets/readme/herdr-review-excerpt.png)は、
`herdr pane read` で取得した ANSI テキストのうち、リンク先の仕様を根拠にした箇所を
そのまま描画したもの。セッションの画面全体や操作の再現画像は含まない。

この観測の36件は `16ecea3` が用いた参照元・リンク先の組の単位で数えた。
後続の観測実装では、同じ文書を指しても別のリンク先表記や参照関係を持つ
リンクを区別する。収集済みのイベントを再集計すると、旧単位での36件と
到達の1/8は再現でき、参照部分のバイト数は不明と表示される。
