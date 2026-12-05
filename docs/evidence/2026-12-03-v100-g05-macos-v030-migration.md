# G05 macOS leg: v0.3.x → v1 candidate adapter migration verification

Date: 2026-12-03. Host: **macOS 27.2.1 arm64** (Apple Silicon,
`Darwin Kernel 27.2.0`, real hardware via registered device `mac`
in the dotfiles device registry, SSH `device-mac`). Candidate
binary: `release-1-0-0` @ `9edb934` built on the macOS host itself
(`cargo build --release`, rustc 1.100.0 via mise,
`~/sg-g05-mac/src/target/release/skill-graph`, copied to
`~/sg-g05-mac/candidate/skill-graph`, sha256
`15fc1c2d6c2f77a1f95ced7659d6855ac62848d28af7056731d13d3a46efa50f`,
`--version` → `skill-graph 0.6.0`). Source transferred via
`git archive 9edb934` — identical tree to the WSL2 frozen binary.

This completes the real-machine matrix leg that the WSL2 evidence
doc (`2026-12-03-v100-g05-wsl2-v030-migration.md`) deferred: **macOS
arm64 での v0.3.x install 由来配置から `adapter` 移行、解除後
fail-open、clean-legacy、--project scope**。x86_64 macOS leg は
freeze 時の残件（arm64 のみ実機あり）。

## Method (faithful reproduction, scratch HOME)

1. Real release assets from GitHub Release `v0.3.1`:
   `install.sh`, `skill-graph-aarch64-apple-darwin.tar.gz`,
   `skill-graph-adapters.tar.gz`, `sha256sums.txt`; sha256 verified
   (`skill-graph-aarch64-apple-darwin: OK`, Mach-O arm64).
2. `HOME=/Users/rebui/sg-g05-mac/home SKILL_GRAPH_RELEASE_DIR=.../
   assets bash install.sh --version 0.3.1 --runtime claude-code
   --runtime codex --runtime opencode` — the actual v0.3.x
   installer. Produced the real v0.3.x layout:
   `~/.local/share/skill-graph/0.3.1/` + `current` symlink,
   `~/.local/bin/skill-graph`, and legacy runtime configs:
   `~/.claude/settings.json` (recommend-hook prompt|skill-load),
   `~/.codex/hooks.json` (recommend-hook prompt|skill-load),
   `~/.config/opencode/opencode.json` (`file://.../current/adapters/
   opencode/skill-graph` plugin spec).
3. **macOS 固有の installer defect を観測**: v0.3.1
   `adapters/install.sh` の `mktemp ".../skill-graph-install.XXXXXX.
   json"` は BSD mktemp が末尾 X 必須のため macOS で失敗する
   （`mkstemp failed ... File exists`）。runtime config 書き込み段で
   install.sh が停止する実害を確認。検証継続のため、末尾 `.json`
   を除いた template へ委譲する `mktemp` shim を scratch PATH に
   置いて script 本体のロジックはそのまま実行した（config 生成
   ロジックは無改変）。この defect 自体は v0.3.x の既知範囲の
   installer bug であり、v1 candidate の `adapter` コマンド経路
   には影響しない（candidate は `adapter enable` を使い
   install.sh/adapters/install.sh を経由しない）。
4. Simulated the documented upgrade order: repointed
   `~/.local/bin/skill-graph` at the candidate binary, then ran
   candidate `adapter` commands with a controlled PATH inside the
   scratch HOME (same approach as the WSL2 leg).
5. `--project` scope: extracted `skill-graph-adapters.tar.gz`
   (v0.3.1 payload) to `~/sg-g05-mac/v031-adapters/` and ran
   `adapters/install.sh <rt> --project` inside scratch project
   `~/sg-g05-mac/proj`, producing `.claude/settings.json`,
   `.codex/hooks.json`, `opencode.json` with legacy entries;
   candidate `adapter status|enable|disable <rt> --project` run
   from that cwd.

## Results

| Step | Command | Result |
|---|---|---|
| detect | `adapter status claude-code --user` | `enabled — 2 entries`, `legacy v0.3.x entries present: 2` |
| guard | `adapter enable --bin <v0.3.1 bin>` | **rejected**: `--bin does not support 'skill-graph hook' (need >= 0.4.0)` — identical to WSL2 |
| migrate | `adapter enable <rt> --user` ×3 | claude-code/codex: legacy `recommend-hook` commands fully replaced by `<bin> hook <rt> prompt|skill-load # skill-graph-managed`, no duplicates; codex `/hooks` trust note surfaced (hash-pinned). opencode: legacy `current/adapters/...` spec → `file://.../skill-graph/opencode-plugin`; candidate materialized `opencode-plugin/index.ts` (64,620 bytes, mode 600) under scratch `~/.local/share/skill-graph/` |
| post | `adapter status` ×3 | `enabled`, no legacy warnings |
| disable | `adapter disable <rt> --user` ×3 | claude-code/codex: skill-graph-only config files removed entirely → fail-open; opencode: plugin spec removed, shared payload left with explanatory note (same as WSL2) |
| cleanup | `adapter clean-legacy` | removed `0.3.1/` payload + `current` symlink; **kept** `opencode-plugin/` (v0.4.x+ artifact) and `~/.local/bin/skill-graph` — ownership classification identical to WSL2 |
| project ×3 | `adapter status|enable|disable <rt> --project` in scratch project | identical results: legacy detected → migrated to `hook <rt> <mode>` / materialized plugin spec → disable removed entries (fail-open). Residual `.<name>.skill-graph.lock` zero-byte advisory locks remain by design (#225 D09) |

## Notes / honest gaps

- macOS arm64 の --user/--project 両 scope で WSL2 と同一の
  結果を再現。**x86_64 macOS leg は freeze 時の残件**（実機は
  arm64 のみ）。
- v0.3.1 installer の BSD `mktemp` suffix defect は本 leg で新規
  観測。v0.3.x installer の実害 bug であり、upgrade 対象ユーザー
  が v0.3.1 を macOS へ新規 install する経路では runtime config
  が書き込まれない（binary 配置までは成功）。既存 v0.3.x install
  からの migration 経路（本検証の主眼）には影響しない。
- candidate binary は macOS host 上で同一 commit から build
  （WSL2 leg は Linux build）。adapter の設定ファイル操作は
  プラットフォーム非依存の JSON 編集であり、両 OS で同一結果。
- 実 runtime CLI（claude/codex/opencode 本体）は scratch HOME に
  未 install — 本検証は adapter の設定ファイル変換が対象であり、
  hook 実行そのものは `mise run check` の adapter/plugin 契約
  テストと rev4 実験 session が担保する。

## Addendum: x86_64-apple-darwin leg under Rosetta (same day)

The same macOS host (Apple M5) has Rosetta 2 installed
(`/usr/bin/arch -x86_64` verified). The **x86_64-apple-darwin**
v0.3.1 release asset and an x86_64 candidate build
(`cargo build --release --target x86_64-apple-darwin`, rustc
1.100.0, sha256
`3950f7220dd14b51345fb6e04dd2ba91dfa05242b7c6fe118ff7ec981fe9a123`)
were exercised through the identical matrix in a second scratch
HOME (`~/sg-g05-mac/home-x64`) and project (`proj-x64`), all
processes run as x86_64 under Rosetta:

- v0.3.1 `x86_64-apple-darwin` binary: `Mach-O 64-bit executable
  x86_64`, `skill-graph --version` → `0.3.1` under Rosetta.
- `adapter status` detected legacy entries (2/2/1 per runtime);
  `--bin` guard rejected the v0.3.1 binary identically.
- `adapter enable` ×3 runtimes at `--user` AND `--project`
  scopes: migrated to `hook <rt> <mode>` / materialized
  `opencode-plugin/index.ts` (64,620 bytes) — same results as
  arm64 and WSL2.
- `adapter disable` ×3 at both scopes: fail-open, config files
  removed; `clean-legacy` kept `opencode-plugin/` + bin symlink.

Honest scope note: this is the **x86_64 darwin binary executing
under Rosetta translation on arm64 hardware**, not a physical
x86_64 Mac. It exercises the x86_64 Mach-O artifact end-to-end
but does not cover physical Intel-Mac-specific behavior (none is
expected — the adapter surface is JSON config editing). The
remaining freeze-time G05 item is therefore reduced to the
version-bumped package matrix and npm registry upgrade-rollback.
