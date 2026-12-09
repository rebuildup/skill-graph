# v1.0.1 最終候補の管理経路と実機 adapter 証跡

Date: 2026-12-09. 対象の製品 subject は
`05b146d1266b99368c83675f2908d0ce93297c27`。
[#606](https://github.com/rebuildup/skill-graph/issues/606) の残存受入条件を
閉じるため、WSL2 x86_64 と Apple Silicon Mac で、統合済みの下流 source が
解決する候補 binary と adapter 経路を確認した。

## 凍結成果物

[artifact-verify run 48220083365](https://github.com/rebuildup/skill-graph/actions/runs/48220083365)
（attempt 1, event `push`, ref `refs/heads/release-1-0-0`）は5 job すべて成功した。
`approved-manifest/freeze-manifest.json` 自体の SHA-256 は
`46630a35d971ef5fc8f85a766e8c6c8adddddb668104cb5713fab51b40c69135`。
manifest の `head_sha` は `05b146d1266b99368c83675f2908d0ce93297c27`。
同じ run, attempt, commit, ref に対する sigstore attestation を検証した。

この manifest は、この証跡を追加する docs commit を含まない最終製品
subject を固定したものである。この証跡自体を統合した後の release head は
`05b146d` の子孫になり、その head に対する最終 freeze manifest と
proof revision は自己参照できないため、#606 の closure comment で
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

現在の pc-setup release integration source `release-0-16-0`
`bd527997284d54c5dd1ff702ec782a824b489153` には candidate installer はない。
従ってこの証跡の「管理導入」は、freeze manifest と artifact の provenance を
検証した実行ファイルを、dotfiles launcher が trial binary として解決する
管理 state path `~/.local/state/pc-setup/skill-graph-candidate/1.0.1/skill-graph`
へ置いた状態を指す。dotfiles `script/agent/exec.ts` はこの path を選び、
`SKILL_GRAPH_BIN` として hook/plugin に渡す。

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

Mac では Herdr workspace `wP9`、pane `wP9:p1`、cwd
`/Users/rebui/work/skill-graph-sg606` で Codex 0.174.0 を起動し、
folder trust prompt を `herdr agent send-keys` で承認した。Codex の
`/hooks` trust 画面では trust 操作後の terminal-input cleanup で process が
終了し、runtime が persisted state に `enabled=false` と旧 hash を残した。
登録済み hook command から Codex の保存 hash を再計算して persisted state を
訂正したところ、次の起動では trust prompt なく trusted hook が実行された。
session `01a2594d-e702-7e82-8e4b-5af17df462e4` は 05:37:11 UTC に
同じ3種類の event を記録した。`recommend_ms=1472`、reference は total
30 / delivered 30 / remaining 0、context 6,442 bytes。3 source の census
は同じ digest で `complete=true`。model turn は TLS/network retry で未完に
なったが、hook の trusted 実行と event 記録は完了した。workspace は
終了時に close した。Mac の trust persistence 自体に一度の TUI 異常終了が
あったため、WSL2 の TUI trust を代表 proof、Mac の persisted-state 訂正を
runtime-specific caveat として扱う。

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
  `9df5ea2a8a69ebe44c0d388bb35ac01e6362febf`
- pc-setup [#458](https://github.com/rebuildup/pc-setup/pull/458):
  `release-0-16-0 -> main`, head
  `bd527997284d54c5dd1ff702ec782a824b489153`

これらは skill-graph v1.0.1 の公開承認とは別の統合承認が必要な場合に
明示する対象であり、ここでは merge していない。
