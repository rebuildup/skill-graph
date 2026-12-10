# v1.0.1 正式公開記録 (G09)

承認: Issue #600 コメント `7549729115`(owner `rebuildup`、`scope: final-release`)。
凍結対象: candidate `e352516730f437f9d4e3726fb721dc96ba52c3aa`、manifest digest
`76a3b0f7f10d07046e2d43c8442b0154c9e6bf0f9979bae8875a5feffe70bc19`(freeze run
`48282271822`)、proof revision `6a3da5dfc36293b3272407fe4b0ae45b1066c419`。

## 正式 Release

- annotated tag `v1.0.1` → `e352516`(v1.0.0 系と同じ `skill-graph vX.Y.Z` 命名)。
- `release.yml` run `48439062252` が closure gate 全 5 節を通過し、GitHub Release
  `v1.0.1` を作成。4 プラットフォーム tarball + `sha256sums.txt` +
  `freeze-manifest.json` を公開。ダウンロードした全 tarball が manifest の
  sha256 と一致(`sha256sum -c` 全件 OK)。

## 配布チャネル

- **npm**(run `48439774049`、`npm_auth=trusted-publishing` + `--provenance`):
  `@rebuildup/skill-graph@1.0.1`、4 platform package、`@rebuildup/skill-graph-opencode@1.0.1`
  の計 6 件を公開。opencode plugin の依存 `@rebuildup/skill-graph: 1.0.1` が解決。
- **crates.io**(run `48440439281`、`crates_auth=token`): `skill-graph@1.0.1` 公開、
  registry checksum `5ec8037b71903b658fe4eeb5fc441b27705c415a4b3a49100e4b626c4de47d9d`
  が manifest の `crates` channel と一致。trusted publishing はこの repository 向けの
  crates.io 設定が存在しないため(初回 dispatch で `No Trusted Publishing config found`
  を確認)、workflow 既定の token 経路を使用した。

## 公開時に修正した release machinery

- `closure-gate.sh` は `--evidence-root` 引数を parse 前に binding していたため、
  evidence file は常に policy checkout 側を参照し、candidate 内への containment
  判定で doc-relative link が一切 resolve できなかった(run `48436028080` が
  proof-index check で deny)。binding を arg parse 後へ移す修正を #618 / PR #619 で
  release-1-0-0 に適用。修正後の gate は CI と同一引数で 5 節すべて PASS。

## main との整合

- 1 回目: PR #617 が release-1-0-0(`e352516`)を main へ統合(merge `e49982e`)。
  `delete_branch_on_merge` で一度 release branch が削除されたため、同一 candidate
  head `e352516` で再作成した。
- 2 回目: machinery 修正(`f8e28b1` + merge `f466465`)を含む release-1-0-0 を
  main へ統合。

## 公開後の通常管理更新経路への移行

- mise の GitHub backend が Release asset を取得・attestation 検証して
  `~/.local/share/mise/installs/github-rebuildup-skill-graph/1.0.1/` へ導入可能
  (WSL2 実機で確認、`skill-graph-x86_64-unknown-linux-gnu.tar.gz`)。
- 管理 install が 1.0.1 になった時点で candidate 1.0.1 は strictly-newer を満たさず、
  `sg-candidate reconcile` が candidate dir を自動撤去。dotfiles overlay `refresh` が
  dead path の登録を stable 管理 binary へ repair(WSL2 で `adapter status codex` が
  broken → enabled に遷移することを確認)。
- `version = "latest"` の解決は mise の version mirror(mise-versions.jdx.dev)経由の
  ため、公開直後は mirror の index 反映まで latest 解決が旧版を指し得る。これは
  transient であり、repo 管理の update train が lock を通常手順で更新する。

## 範囲外

- 下流 repository(dotfiles / pc-setup)の release→main 統合は別承認。
- macOS 側の同一遷移は同一コード経路であり、WSL2 の実機確認を代表証跡とする。
