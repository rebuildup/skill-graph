# v1.0.1 最終候補の管理経路と実機 adapter 証跡

Date: 2026-12-09, updated for the current candidate. 対象の製品 subject は
`5f46fe96f41d3850b3a298b5fc8e676a6e35605e`。
[#606](https://github.com/rebuildup/skill-graph/issues/606) /
[#600](https://github.com/rebuildup/skill-graph/issues/600) の残存受入条件を
閉じるため、WSL2 x86_64 と Apple Silicon Mac で、統合済みの下流 source が
解決する候補 binary と adapter 経路を確認した。

## 凍結成果物

[artifact-verify run 48245613754](https://github.com/rebuildup/skill-graph/actions/runs/48245613754)
（attempt 1, event `push`, ref `refs/heads/release-1-0-0`）は5 job すべて成功した。
`approved-manifest/freeze-manifest.json` 自体の SHA-256 は
`2e749095a66ff7d21baee93288f9ed8606e4338c3d6a455fa70d73b5de960a42`。
manifest の `head_sha` は `5f46fe96f41d3850b3a298b5fc8e676a6e35605e`。
同じ run, attempt, commit, ref に対する sigstore attestation を検証し、
Rekor でも同 digest の entry（`108e9186…2111`）を確認した。
この run の platform tarball は以前の run と byte-identical で、両 host の
adopted binary digest（下表）は変わらない。

この manifest は、この証跡を追加する docs commit を含まない最終製品
subject を固定したものである。この証跡自体を統合した後の release head は
`5f46fe9` の子孫になり、その head に対する最終 freeze manifest と
proof revision は自己参照できないため、#600 の closure comment で
candidate / manifest / proof revision の3者を束縛する。

## 管理経路と導入 binary

両 host の既定 dotfiles checkout は、release integration source
`release-sot-reconciliation` の `9df5ea2a8a69ebe44c0d388bb35ac01e6362febf`
にある。WSL2 では tracked な差分は host-local の `home/git/gitconfig` と
`rules/personal/structure/file-limit.json` のみ、Mac ではそれらに加えて
`root-file-limit.json` のみであり、どちらも checkout 切替後に残った。
`script/bootstrap` は link, submodule, skill-graph overlay refresh/reconcile,
settings compose を実行し、`script/check` は green だった。`guard-sync` は
upstream catalog asset が無いため既存の designed degradation で pending を保持し、
Infisical / res plugin の server-side 未到達は host の外部境界として残った。
いずれも skill-graph の登録更新や binary 解決を妨げない。

候補の supported provisioning route は pc-setup ticket branch `445` の
`scripts/toolchain/skillGraphCandidate.sh`（PR #467、`release-0-16-0` 向け）
である。`install --run <artifact-verify run>` が `approved-manifest` と
host の `frozen-*` tarball を取得し、manifest の Sigstore attestation を
検証した上で、manifest が記録する release-channel の filename・sha256・
target triple と binary `--version` を順に確認してから atomic に install
する。配置先は dotfiles launcher の trial 契約と同じ管理 state path
`~/.local/state/pc-setup/skill-graph-candidate/<version>/skill-graph`。
候補は常に最新1件で、install は別 version を残さず replace する。
converge の `sg-candidate` step が `mise-apply` 直後に `reconcile` を
実行し、managed install に追いつかれた候補を自動 prune するため、
古い候補が後続の published update を shadow することはない。

| Host | adopted binary SHA-256 | registration state |
|---|---|---|
| WSL2 x86_64 | `233b32285b5d52d6c534b5fd45e9280abbaa637de8700818cf94dcf2aed16b9d` | Codex `hooks.json` に2件、OpenCode `opencode.json` に1件。Claude Code の CLI adapter は0件で、こちらの host は marketplace plugin 経路 |
| Apple Silicon Mac | `ee4ca09dae3402aa05c0f3dbef789e249a15bdc371c505c994aba6bd305a112e` | Codex `hooks.json` に2件、OpenCode `opencode.json` に1件、Claude Code `settings.json` に2件。いずれも候補 binary を指す |

## Codex — 実 Herdr 経路

WSL2 では Codex TUI の `/hooks` で `Trust all` を選び、候補 binary の
`UserPromptSubmit` と `PostToolUse` を trusted にした。その後、Herdr
workspace の agent `sg606-codex-wsl` から実 session を開始した。
session `01a2594b-bcc7-7812-9ff3-e27b747dd7b0` は 2026-12-09 05:34:32 UTC に
`prompt_submit`、`recommendation`（onboarding / quality-gate /
github-delivery, `recommend_ms=15`）、`reference_recommendation`
（total 30, delivered 30, remaining 0, context 6,232 bytes）を記録した。
3 source すべて `eligible_edges` / `authored_occurrences` /
`distinct_locators` / `complete` を返した。model 応答は ChatGPT plan quota
（2026-12-12 まで）で止まったが、prompt submit 時の trusted hook 経路は
実 session で成立した。

Mac では Herdr workspace `wPA`、pane `wPA:p1`、cwd `/Users/rebui/work` で
Codex 0.174.0 を起動した。起動直後に runtime が hooks review prompt
（`Hooks need review — 2 hooks are new or changed`）を出し、review 画面で
候補 binary の `UserPromptSubmit` と `PostToolUse` が承認待ちと表示された。
`Trust all` を選択すると runtime が config.toml の `hooks.state` に自ら
`trusted_hash` を書き込み（`edc644c4…`、`8543efaa…`）、両 hook が active
になった。persisted hash は `{event_name, matcher, hooks}` の正規化 identity
digest であり、agent が手計算した `sha256(command)` では再現できない —
runtime 自身の trust 記録である。その後 `Say ok.` を submit すると候補
binary が schema 3 の `prompt_submit` / `recommendation` event を記録した。

また、convergence で登録が stable→candidate→stable→candidate と往復した
場合、command が以前承認した形に戻ると persisted `trusted_hash` がそのまま
適用し re-prompt しないことを `codex exec` 経路で確認した
（`hook: UserPromptSubmit Completed`、events +2）。候補の lifecycle 変更は
通常の trust 経路を壊さない。

Codex marketplace plugin の制限は切り分ける。Codex 0.174.0 は公開 repo
hosted plugin を install しても bundled hooks を `/hooks` に登録しない。
実証された Codex 経路は direct adapter (`adapter enable codex`) であり、
marketplace route の未成立は v1.0.1 の direct-adapter 証跡を否定しない。

## OpenCode — adopted plugin と census 修正

WSL2 の adopted materialized plugin
`~/.local/share/skill-graph/opencode-plugin/index.ts` の SHA-256 は
`76606687f683dca736d51a7ff8125e30f9e4e6fc7ec3e2e9527de79c1a3586b6`。
OpenCode host API の `Plugin.define` だけを stub に差し替えた harness で、
adopted plugin の `setup`、tool `execute.after` hook、`session.context`
hook を実行した。この harness copy は adopted file との差分が先頭の
`import { Plugin }` を stub へ置き換える1行だけである（`cmp=1`）。
注入された system context は2件の参照を含み、
`reference_recommendation` event は `eligible_edges=2`,
`authored_occurrences=2`, `distinct_locators=true`, `complete=true` を
記録した。後続 page が同じ source census を繰り返す場合に最初の census を
保持する修正が、adopted route で機能した。

この検証は OpenCode runtime 全体の再実行に及ばず、adopted plugin 本体を
host API stub に通した scoped proof である。前回の Herdr OpenCode
sessions は網羅率を算出できなかったため、この修正で `sources` が保持
されることを実装済み payload から直接確認した。

## Claude Code の適用範囲

Claude の実 Herdr link-reach trace は `9f1b940` の候補で取得済みである。
今回の最終 subject では、Mac の managed adapter registration が候補
binary の prompt / skill-load 両 hook を指すことを確認した。WSL2 は
marketplace plugin 経路を使うため、CLI adapter が disabled / 0 entries
なのは欠陥ではなく route の違いである。`9f1b940` 以降の差分で Claude
hook の contract tests、adapter lifecycle、hook smoke、最終 freeze の
interface suites が `05b146d` の bytes に対して green なので、既存 trace は
この binary family に適用できる。ただし、新たな Claude model session を
今回の証跡としては主張しない。

## 候補 lifecycle の実機検証

WSL2 と macOS の両方で、supported path のみを使って次を確認した
（dotfiles ticket branch `326`、PR #343 の overlay resolver を使用）。

| 操作 | 結果 |
|---|---|
| `install --run 48245613754` | manifest attestation + artifact digest + `--version` を検証して install。再実行は installed-binary digest で idempotent |
| `overlay.sh refresh`（trial 中） | `SKILL_GRAPH_BIN` 解決で候補を選び、Codex / Claude Code / OpenCode の登録が候補 path に converge |
| `remove` + refresh | 登録が managed install `0.6.0` へ rollback。broken となった自前登録を repair |
| 再 install + refresh | 登録が候補 path に復帰（上記の auto-retrust で hook 実行も即座に復帰） |
| `reconcile` | `1.0.1 > 0.6.0` のため候補を保持。`current` は候補 binary を返す |

candidate install の検証に手動の digest 入力は不要で、freeze manifest が
唯一の approval record になる。launcher（`exec.ts`）と overlay refresh は
同じ resolution contract を共有する — 候補が managed install より新しい
間だけ選ばれ、公開版が追いつくと managed path へ戻る。

## 残存する scope

- Codex の model completion は WSL2 の plan quota と Mac の TLS retry で未完了。
  証跡の対象は prompt submit hook の実行と event 記録に限定する。
- OpenCode npm package `0.6.0` の provenance 例外は旧公開版に限る。
  v1.0.1 の plugin package は未公開であり、G09 で publish されるまで
  public route proof は成立しない。
- 旧 freeze の Linux arm64 discrepancy は、refresh build を native
  `ubuntu-24.04-arm` runner に切り替えて解消済み。現在の freeze は bundled
  plugin binary と native artifact の byte compare を通過する。

## 下流統合の対象

この managed route に対応する downstream release-to-main PR は次の通り。

- dotfiles [#274](https://github.com/rebuildup/dotfiles/pull/274):
  `release-sot-reconciliation -> main`, head
  `a69708bf8a226de600ff9ed622267c5140dd1d67`。
  同 release 向け ticket PR [#343](https://github.com/rebuildup/dotfiles/pull/343)
  が candidate-aware resolver・broken repair・`SKILL_GRAPH_BIN` 伝播を含む。
- pc-setup [#458](https://github.com/rebuildup/pc-setup/pull/458):
  `release-0-16-0 -> main`, head
  `bd93592ad9d0f69303d3d15abbaf548dfb640cb0`。
  同 release 向け ticket PR [#467](https://github.com/rebuildup/pc-setup/pull/467)
  が candidate provisioning と `sg-candidate` converge step を含む。

これらは skill-graph v1.0.1 の公開承認とは別の統合承認が必要な場合に
明示する対象であり、ここでは merge していない。
