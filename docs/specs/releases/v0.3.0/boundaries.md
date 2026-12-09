# v0.3.0 W05 — project-init / dotfiles / pc-setup / skill-graph 責務境界

Date: 2026-11-26
Issue: #80
前提: `docs/specs/releases/v0.2.0/project-init.md`（#56）の共有規格のみ・
相互依存なし方針を3者へ拡張する。

> 旧称注記: upstream の `rebuildup/project-init` は 2026-11-27 に同一
> repository のまま `rebuildup/aude-skills` へ改名された（追跡:
> rebuildup/aude-skills#212）。本文中の `project-init` は旧称として読む。

## 責務表

| 領域 | project-init | dotfiles | pc-setup | skill-graph |
|---|---|---|---|---|
| 所有するもの | project-local の開発組織環境（constitution / operating model / skills / catalog / 検査） | user-level 設定（`~` への link、agent 設定合成、Infisical、user canonical skills `~/.agents/skills` + `skills-lock.json`） | OS・ソフトウェア導入（Nix/Home Manager/mise global baseline、bootstrap） | 推薦エンジン（discover/search/recommend/resolve/observe）+ runtime adapter（hook/plugin）+ install.sh |
| skill との接続点 | `.agents/skills` へ skill を配置・管理 | `~/.agents/skills` の user canonical 配置と lock 管理 | なし（skill 内容は扱わない） | `.agents/skills`・`~/.agents/skills` 等を既定 root として read-only discovery |
| skill-graph との接続点 | なし（自動 hook 注入しない。利用時はユーザーが `install.sh --project` を実行） | user canonical skills を供給するのみ。adapter 有効化は user opt-in | skill-graph **binary** の provisioning 候補（後述の判断基準） | adapter 設定 merge/unmerge（`adapters/install.sh`）、イベント発行（`SKILL_GRAPH_EVENT_LOG`） |
| やってはいけないこと | 相手 repo の設定ファイルを直接書き換える / skill-graph を必須依存にする | pc-setup の責務（OS package）を dotfiles で代行 / skill-graph 内部形式への依存 | project-local な agent hook を machine provisioning に混ぜる / skill-graph adapter を暗黙有効化する | project-init / dotfiles / pc-setup の管理ファイルを変更する・lock schema を読む・PATH/shell rc を変更する |

## skill-graph binary の導入経路: pc-setup 管理の判断基準

分離案を採用する:

- **導入（binary provisioning）**: pc-setup の管理対象に**してよい**。
  条件は (a) 配布物が version 固定で再現可能（release archive +
  `sha256sums.txt`、または mise backend）、(b) `mise.global.toml` 等の
  既存 tool baseline に1エントリ追加するだけで済む、(c) 導入しても
  adapter は有効化されない（binary があるだけでは何も起きない）。
  現時点では release artifact が未整備のため、pc-setup 側の変更は
  v0.3.0 release 後に `rebuildup/pc-setup` へ Issue として切り出す
  （本 doc 末尾「切り出した Issue」参照）。
- **adapter 有効化**: pc-setup に**含めない**。`install.sh` の実行は
  project-init 実行後の user/project opt-in、または user が直接実行する
  運用とする。machine provisioning が project-local hook を黙って
  有効化すると「opt-in」契約（adapters/README.md）を破るため。
- **project-init**: skill-graph の導入・有効化を init 手順に**含めない**。
  project-init が生成する repo で skill-graph を使う場合の推奨経路は
  v0.2.0 doc 通り `adapters/install.sh --project` の手動実行のみ。

## dotfiles の skills-lock.json / skills CLI との整合

- `skills-lock.json` は skills CLI（vercel-labs/skills）が管理する
  source/freshness metadata であり、**skill-graph は一切読まない**
  （v0.2.0 doc の方針を維持）。recommend の同名衝突は digest ベースで
  独立に機能する。
- `keywords` の upstream 提案経路: skill-graph 側の組み込み glossary
  （W03, `src/search.rs`）は配布辞書であり、個別 skill の frontmatter を
  変更しない。標準 Agent Skills の `keywords` を充実させたい場合の
  提案先は **skill の upstream repo / project-init catalog** であり、
  skill-graph 内に skill 固有の語彙をハードコードしない。
  具体的な skill が不足を示した場合は、その skill を管理する repo に
  Issue/PR を切る（現時点で対象 skill は未特定のため Issue 化は保留）。

## 非接続点の確認

- skill-graph 単体で discover/search/recommend/resolve/observe/detect が
  全機能動作する（adapter 未導入でも CLI は完結）。`mise run check`・
  `tests/` が外部 repo なしで通ることを確認済み。
- project-init / dotfiles / pc-setup のいずれも skill-graph を必須依存に
  しない。本 doc は skill-graph repo 内の設計記録であり、相手 repo への
  変更は「切り出した Issue」のみ。

## 切り出した Issue

- `rebuildup/pc-setup#241`: skill-graph binary の mise/provisioning エントリ
  追加提案（v0.3.0 release artifact 公開後に実施）— 起票済み。

## 検証

- 責務表の各「接続点」は実装済み機構（既定 root、install.sh、イベント
  ログ）に対応し、「非接続点」はコード上の依存が存在しないことを
  `Cargo.toml` / `src/` に外部 repo 参照がないことで確認。
