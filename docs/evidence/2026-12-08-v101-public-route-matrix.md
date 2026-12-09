# 公開配布経路マトリクス — v1.0.1 候補の公開前検証（#606）

Date: 2026-12-08. Host: WSL2 Linux x86_64（glibc 2.43）。
正本: [link-effect-and-public-readme.md](../specs/link-effect-and-public-readme.md)
（FR3「Distribution claim admission」、受入 A3）と
[#606](https://github.com/rebuildup/skill-graph/issues/606)。

本記録は **FR3 が要求する route matrix** である。公開経路ごとに、
(a) 公開成果物の存在、(b) 公開の default/pinned ref からの clean install、
(c) runtime の活性化・trust、(d) prompt/read/reference の挙動、
(e) 通常手順での update/remove、(f) 主体の同一性を区別して、
実行コマンド・runtime 版・実際の ref/version/digest・結果を記録する。

本記録は evidence であり広告ではない。**行ごとに、実行されたコマンドと
その実出力値に追跡できるものだけを ✔ で記す**。実行されていない手順は
「未証明」と明記し、理由を添える。検証していない主張を事実として書かない。

## 1. 前提 — v1.0.1 は未公開

標準リンク中心の **v1.0.1 候補は公開されていない** ✔。したがって公開経路が
実際に配るのは v1.0.1 ではない。

| 経路 | 公開 版 | v1.0.1 到達 |
|---|---|---|
| npm（CLI 5 package + OpenCode plugin） | `0.6.0` | 到達不可 ✔ |
| crates.io（CLI） | `0.6.0` | 到達不可 ✔ |
| repo-hosted marketplace（Claude Code / Codex） | plugin `1.0.0` / 同梱 binary `1.0.0` | 到達不可 ✔ |

根拠 ✔: npm には `1.0.0` / `1.0.1` が存在しない（`npm view @rebuildup/skill-graph@1.0.0 version`
→ `npm error 404 No match found for version 1.0.0`、`1.0.1` も同じ）✔。crates.io は
`max_version = 0.6.0` で 1.x が無い ✔。marketplace は public の **default branch `main`**
を解決する ✔（§5、§6）。

この結果、**古い版の install は v1.0.1 の link 機能に関する主張を裏付けない** ✔。
v0.6.0 も v1.0.0 も、link-first の製品効果を示す evidence ではない ✔。§5・§6・§7 で
観測した hook の出力は「関連する skill の推薦」であり、link-first の reference
delivery ではない ✔（§9 に明記）。

## 2. 検証環境と隔離

二回の検証を実行した。いずれも install の起点に **ローカル checkout もローカル
キャッシュも手動差し替え binary も使っていない** ✔（public registry / public GitHub
のみから解決した）✔。

| 項目 | CLI 経路の検証 | runtime 経路の検証 |
|---|---|---|
| 隔離ディレクトリ | `/tmp/route-matrix-cli/` | `/tmp/rt/` |
| Node / npm | `v26.14.0` / `11.21.3` | `v26.14.0` / `11.21.3` |
| cargo / rustc | `cargo 1.100.0 (3acc79c0c 2026-11-05)` / `rustc 1.100.0 (0ef1bc386 2026-11-09)` | — |
| Claude Code | — | `2.1.335 (Claude Code)` ✔ |
| Codex | — | `codex-cli 0.173.0` ✔ |
| OpenCode | — | `opencode v2.4.4` ✔ |
| 隔離 | npm prefix/cache・`CARGO_HOME`・`HOME` すべて `/tmp` 配下 ✔ | `HOME=/tmp/rt/home`、OpenCode は XDG 4 種も隔離 ✔ |

いずれも **何も publish していない** ✔（publish・push・tag のいずれも無し ✔）。

CLI 経路の検証で `cargo` は mise shim を使えず `/home/basic/.cargo/bin/cargo` を
`RUSTUP_HOME=/home/basic/.rustup` 付きで起動した ✔。これはこの host の環境事実で
あり package の欠陥ではない ✔。

## 3. R1 — npm（CLI）

### 3.1 (a) 公開成果物の存在

`@rebuildup` scope 配下は 6 package ちょうど ✔（`GET https://registry.npmjs.org/-/org/rebuildup/package?format=cli`）。

| package @ 0.6.0 | `dist.shasum` (sha1) | SLSA attestation |
|---|---|---|
| `@rebuildup/skill-graph` | `db76ce984fd2f4bbf30ead8cece8204b24560f23` | あり ✔ |
| `@rebuildup/skill-graph-linux-x64` | `9c33342c395d972cceabc93c84564a6db72bd5d7` | あり ✔ |
| `@rebuildup/skill-graph-linux-arm64` | `07ce7ec6b917ff5f557a5c024bd3c4504ebf9342` | あり ✔ |
| `@rebuildup/skill-graph-darwin-x64` | `428ff5b5f6d2a4b330ec13a6e45c5c24ec1e306b` | あり ✔ |
| `@rebuildup/skill-graph-darwin-arm64` | `e7f6f1963d107e1f2d8ac4b27b88bea48064bc22` | あり ✔ |
| `@rebuildup/skill-graph-opencode` | `450cb5ce264c00186d76f80838e2a556fea8bd1c` | **無し** ✔ |

6 package とも registry signature を持つ ✔（keyid `SHA256:DhQ8wR5APBvFHLF/+Tc+AYvPOdTpcIDqOhxsBHRwC7U`）。
`dist-tags.latest = 0.6.0` ✔。published versions は `0.0.0-stage` / `0.5.0` / `0.6.0` のみ ✔。
`0.0.0-stage` は 344 byte の staging placeholder で `optionalDependencies` が無く、
tag を持たない ✔（版無指定 install が選ぶことはない ✔）。
metapackage の `dependencies` は空、`optionalDependencies` は 4 platform package を `0.6.0` で固定 ✔。

### 3.2 (b) clean install

```text
$ npm install --prefix /tmp/route-matrix-cli/npmroot --cache /tmp/route-matrix-cli/npmcache @rebuildup/skill-graph
added 2 packages in 879ms
```

metapackage と `@rebuildup/skill-graph-linux-x64` の 2 package が入った ✔。
非対応 platform の 3 package は `os`/`cpu` で正しく skip された ✔。
版を明示した global 形式も成功した ✔（`added 2 packages in 403ms`）。

```text
$ npm install -g --prefix /tmp/route-matrix-cli/npmglobal --cache /tmp/route-matrix-cli/npmcache @rebuildup/skill-graph@0.6.0
added 2 packages in 403ms
```

global install では mise の re-shim が走り、`mise ERROR Config files in
/home/basic/.config/mise/config.toml are not trusted.` が出た ✔。これは host の
設定条件であり package の欠陥ではない ✔（§10-10）。

### 3.3 (c)(d) 実行と参照面の挙動

```text
$ /tmp/route-matrix-cli/npmroot/node_modules/.bin/skill-graph --version
skill-graph 0.6.0
$ .../skill-graph discover --root /tmp/route-matrix-cli/emptyroot --format json
{ "skills": [], "errors": [] }
```

`bin/skill-graph.js` は Node script で、対応 platform package の native binary を
`spawnSync` する ✔。postinstall も download もない ✔。

runtime の prompt 面は CLI package には無い ✔（hook を持つのは plugin 経路 ✔）。
reference 面の link 機能は v0.6.0 では本記録の対象外で **未検証** ✔（§10-1）。

### 3.4 (f) 主体の同一性

```text
108edd3878f58993b1833699d79372ab9373ad303baf2c6833dd4383a4b32920  node_modules/@rebuildup/skill-graph-linux-x64/bin/skill-graph
```

registry tarball から独立に再計算した sha512 は、registry の `dist.integrity` と
**完全一致** ✔、attestation の publish predicate subject sha512 とも **完全一致** ✔。
registry 公開値（再計算値と同じ）:

| package @ 0.6.0 | `dist.integrity` = 再計算 sha512 = attestation subject |
|---|---|
| `@rebuildup/skill-graph` | `sha512-XrGhLSZ/pQZ9CKDyWICappyAkkRVOH0pqHiPCjzwd/762Glfr15QViNp6JIAh2adeabtbGX+rXB5qRuVv8qSAA==` ✔ |
| `@rebuildup/skill-graph-linux-x64` | `sha512-VJu8L+x+APg9ddajpYxdEHqhj4W2BRqmADRvKBm/goEEJSqnFZZDw6t73HJtYQxywoG/gU6zziaLNroxvuccbQ==` ✔ |
attestation は SLSA provenance v1 ✔、`buildDefinition.externalParameters.workflow.ref = refs/heads/release-1-0-0` ✔、
`repository = https://github.com/rebuildup/skill-graph` ✔、`path = .github/workflows/npm-publish.yml` ✔、
`resolvedDependencies` の git commit は linux-x64 が `c90726c57ce426ac360f6759b084e3d78f23f9a6` ✔、
metapackage が `8e0fe0e08a86d940589cbcacce6782da794a2676` ✔、
builder は `https://github.com/actions/runner/github-hosted` ✔。

install 済み tree は registry tarball と byte-for-byte 一致 ✔（`diff -r` で差分なし ✔）。

```text
$ npm audit signatures
audited 2 packages in 2s
2 packages have verified registry signatures
2 packages have verified attestations
```

### 3.5 (e) update / remove

update は 0.5.0 → `latest` の方向で通した ✔。

```text
$ npm install --prefix .../npmroot-old --cache ... @rebuildup/skill-graph@0.5.0
added 2 packages in 783ms        → skill-graph 0.5.0, sha256 63f2e5bd23019ba76511698b7337ff2ce6b64fb83372c17d0482e57e90a38768
$ npm install --prefix .../npmroot-old --cache ... @rebuildup/skill-graph@latest
changed 2 packages, and audited 3 packages in 971ms
                                 → skill-graph 0.6.0, sha256 108edd3878f58993b1833699d79372ab9373ad303baf2c6833dd4383a4b32920
```

remove も通った ✔。

```text
$ npm uninstall --prefix .../npmroot --cache ... @rebuildup/skill-graph
removed 2 packages, and audited 1 package in 136ms
```

binary・platform package・lock entry は残っていない ✔（`package-lock.json` は
`"packages": {}` ✔）。空の `@rebuildup/` directory だけが残る ✔（npm の通常挙動 ✔）。

### 3.6 v0.6.0 を指定した再検証

新しい一時ディレクトリと空の npm キャッシュで、公開 npm から v0.6.0 を取得した。

```sh
npm install --prefix "$prefix" --cache "$prefix/cache" --registry https://registry.npmjs.org --fetch-retries 0 @rebuildup/skill-graph@0.6.0
"$prefix/node_modules/.bin/skill-graph" --version
sha256sum "$prefix/node_modules/@rebuildup/skill-graph-linux-x64/bin/skill-graph"
npm uninstall --prefix "$prefix" --cache "$prefix/cache" @rebuildup/skill-graph
test ! -e "$prefix/node_modules/.bin/skill-graph"
```

追加は 2 パッケージ。実行結果は `skill-graph 0.6.0`、実行ファイルの SHA-256 は
`108edd3878f58993b1833699d79372ab9373ad303baf2c6833dd4383a4b32920`。
削除後に実行ファイルが残っていないことを確認した。

## 4. R2 — crates.io（CLI）

### 4.1 (a) 公開成果物の存在

```text
$ cargo info skill-graph
version: 0.6.0 / license: MIT / rust-version: 1.89
crates.io: https://crates.io/crates/skill-graph/0.6.0
```

published versions は `0.5.0`（2026-11-29）と `0.6.0`（2026-12-06）✔、どちらも yanked ではない ✔、
`max_stable_version = 0.6.0` ✔、`default_version = 0.6.0` ✔、`crate_size = 220393` ✔。

**注意 ✔**: repository checkout を cwd にすると `cargo info skill-graph` は
`version: 1.0.1 (from ./)` と返す ✔（Cargo が local `Cargo.toml` を読むため ✔）。
registry 照会はすべて `/tmp/route-matrix-cli` を作業 directory として行った ✔。

### 4.2 (b) clean install

```text
$ CARGO_HOME=/tmp/route-matrix-cli/cargo-home cargo install skill-graph --version 0.6.0 \
    --root /tmp/route-matrix-cli/cargoroot --locked
   Compiling skill-graph v0.6.0
    Finished `release` profile [optimized] target(s) in 1m 00s
  Installing /tmp/route-matrix-cli/cargoroot/bin/skill-graph
EXIT=0
```

`--locked` は **一発で成功した** ✔（published `.crate` が `Cargo.lock` を含み ✔、
Cargo がそれに従った ✔）。`--locked` を外した fallback は一度も行使されていない ✔。

### 4.3 (f) 主体の同一性 — source 整合性であって binary 整合性ではない

```text
$ sha256sum .../cargo-home/registry/cache/index.crates.io-*/skill-graph-0.6.0.crate
95089e99c6f0bf8cf0685e486802b120d7251fa431eeb0d9e7273059cba9bc38
```

registry が公開する 0.6.0 の `checksum` と **一致する** ✔。published crate は
`.cargo_vcs_info.json` として `{"git":{"sha1":"28adcceb9bef3fa6c3be6f40d77574fd6a9b3255"}}`
を持つ ✔。

install された binary ✔:

```text
$ /tmp/route-matrix-cli/cargoroot/bin/skill-graph --version
skill-graph 0.6.0
1c3b99ef018cd4b9e0c29ffcc8c4f485dc896f48bc090a0f91528daf2c75eb08  (bin/skill-graph)
```

この digest は **ローカル build 固有** ✔。crates.io は binary を配布せず
attestation も公開しない ✔（`audit_actions` は `publish` 1 件のみ ✔、
`trustpub_data` は `null` ✔）。したがってこの経路が証明するのは
**source 整合性であって binary 整合性ではない** ✔ — npm 経路（署名付き registry
artifact による binary 整合性）と逆である ✔。npm の linux-x64 binary
(`108edd38…`) と digest が違うのは改変ではなく build 環境の違い ✔。

### 4.4 (c)(d)(e) 実行・update・remove

```text
$ cargo install skill-graph --version 0.5.0 --root .../cargoroot-old --locked
  → skill-graph 0.5.0, sha256 245ee189154fbca90a17a73a38dcebb2d3e327acb18d397694143cca295db17a
$ cargo install skill-graph --version 0.6.0 --root .../cargoroot-old --locked
  → skill-graph 0.6.0, sha256 1c3b99ef018cd4b9e0c29ffcc8c4f485dc896f48bc090a0f91528daf2c75eb08
$ cargo uninstall --root .../cargoroot skill-graph
    Removing /tmp/route-matrix-cli/cargoroot/bin/skill-graph
```

update は 0.5.0 → 0.6.0 の方向で通した ✔。remove 後 binary は無い ✔
（cargo 自身の `.crates.toml` / `.crates2.json` と空の `bin/` だけが残る ✔）。

## 5. R3 — Claude Code（GitHub repo-hosted marketplace）

**この marketplace は「ユーザーが追加した GitHub repo-hosted の custom
marketplace」であり、Anthropic の curated catalog listing ではない** ✔。
`claude plugin marketplace list` の出力 ✔:

```text
  ❯ anthropic-plugin-directory
    Source: Built in (Anthropic Directory)
  ❯ rebuildup
    Source: GitHub (rebuildup/skill-graph)
```

**checked negative ✔**: `anthropic-plugin-directory` の中に `skill-graph` の
entry は **無い** ✔。**Anthropic の catalog listing は見つかっていない** ✔。
`~/.claude/settings.json` の `extraKnownMarketplaces` に載るのは user 追加の
marketplace である ✔。公式 catalog への掲載は主張しない ✔。

### 5.1 (a)(b) marketplace add と install

```text
$ HOME=/tmp/rt/home claude plugin marketplace add rebuildup/skill-graph
Adding marketplace…SSH not configured, cloning via HTTPS: https://github.com/rebuildup/skill-graph.git
✔ Successfully added marketplace: rebuildup (declared in user settings)
$ HOME=/tmp/rt/home claude plugin install skill-graph@rebuildup
✔ Successfully installed plugin: skill-graph@rebuildup (scope: user)
$ claude plugin list
  ❯ skill-graph@rebuildup
    Version: 1.0.0
    Scope: user
    Status: ✔ enabled
```

clone は **shallow/grafted checkout** で、**tag ではなく default branch `main`** ✔
（`commit=25a432e48f113e590009c7ad6a0f9f27f9462cdf` ✔、
`ref=grafted, HEAD -> main, origin/main, origin/HEAD` ✔、
subject = `Merge pull request #592 from rebuildup/release-1-0-0` ✔、
author_date `2026-12-07T15:23:35+09:00` ✔）。
`refs/tags/v1.0.0^{}` は `19b3cb7e…` だが、**marketplace が解いたのは `main` である** ✔。

### 5.2 (f) 主体の同一性

`~/.claude/plugins/installed_plugins.json` ✔:

```text
installPath: /tmp/rt/home/.claude/plugins/cache/rebuildup/skill-graph/1.0.0
version: 1.0.0
gitCommitSha: 25a432e48f113e590009c7ad6a0f9f27f9462cdf
```

同梱 binary ✔:

| ファイル | sha256 |
|---|---|
| `bin/skill-graph-linux-x64` | `d379341351b78761d86b3ce84e34d1b30257df385c74f7f79de14a99d003a1e1` |
| `bin/skill-graph-linux-arm64` | `ae3e8749ad31643ac92bbfb255c9dd7434f430ff4485a9cb605530c7da2bd486` |
| `bin/skill-graph`（shim） | `6a64e2fbeda02b6bb3e7b5bcb9f72186c19c7843e00655cf7591ed1e9cfe7d03` |

public copy 同梱の `bin/SHA256SUMS` ✔:

```text
d379341351b78761d86b3ce84e34d1b30257df385c74f7f79de14a99d003a1e1  skill-graph-linux-x64
ae3e8749ad31643ac92bbfb255c9dd7434f430ff4485a9cb605530c7da2bd486  skill-graph-linux-arm64
7ef876e94534b3fb898e9213c4cdbd709953ee7692c56e2c201246923d04a2cf  skill-graph-darwin-x64
37c873b355fee4d9fd48e095bde3279941e4b2676fb8abf35fb6dd7e04a05af1  skill-graph-darwin-arm64
```

linux-x64 の digest は公開 copy の `SHA256SUMS` と一致 ✔、
install 済み cache copy は marketplace clone の file と `cmp` で IDENTICAL ✔、
`--version` は `skill-graph 1.0.0` ✔。

### 5.3 (c) 活性化

```text
$ claude plugin details skill-graph@rebuildup
skill-graph 1.0.0
  Component inventory
    Skills (1)  skill-graph
    Agents (0)
    Hooks (2)  UserPromptSubmit, PostToolUse  (harness-only — no model context cost)
    MCP servers (1)  skill-graph  (tool schemas resolved at runtime; not counted)
    LSP servers (0)
```

同梱 hook は `hooks/hooks.json` から
`"${CLAUDE_PLUGIN_ROOT}/bin/skill-graph" hook claude-code prompt|skill-load` を呼ぶ ✔。
MCP server は `.mcp.json` の `"${CLAUDE_PLUGIN_ROOT}/bin/skill-graph" mcp` ✔。

### 5.4 (d) prompt 面の挙動

実際に hook を起動した ✔（`.claude/skills/demo-skill/SKILL.md` を含む project で）:

```text
$ printf '{"prompt":"what is demo-skill"}' | CLAUDE_PLUGIN_ROOT=$P $P/bin/skill-graph hook claude-code prompt
{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"skill-graph: skills relevant to this task — demo-skill (/tmp/rt/proj/.claude/skills/demo-skill/SKILL.md). Read the matching SKILL.md files if the task needs them."}}
exit=0
```

この出力は **意味検索による skill 推薦** であり、v1.0.1 候補の link-first
reference delivery ではない ✔。したがってこの経路は link 効果の主張を
裏付けない ✔（§9）。

### 5.5 (e) update / remove

```text
$ claude plugin marketplace update rebuildup
✔ Successfully updated marketplace: rebuildup      → clone は 25a432e… のまま
$ claude plugin update skill-graph@rebuildup
✔ skill-graph is already at the latest version (1.0.0).
$ claude plugin uninstall skill-graph@rebuildup
✔ Successfully uninstalled plugin: skill-graph (scope: user)
$ claude plugin marketplace remove rebuildup
✔ Successfully removed marketplace: rebuildup
```

remove 後は `installed_plugins.json` が `{"version": 2, "plugins": {}}` ✔、
`~/.claude/settings.json` が `{"enabledPlugins": {}, "extraKnownMarketplaces": {}}` ✔、
marketplace clone directory も削除された ✔。

**残存状態の観測 ✔**: uninstall 直後（再 install 前）に cache directory は
**14 file ごと残っていた** ✔（binary を含む ✔）＋ 新規の `.orphaned_at` marker ✔。
uninstall は *登録* を外す ✔。cache file は in-use sweep
（`~/.claude/plugins/.last_inuse_sweep`）待ちで disk に残る ✔。

## 6. R4 — Codex（GitHub repo-hosted marketplace）

marketplace の性質は §5 と同じ（user 追加の GitHub repo-hosted custom
marketplace ✔、Anthropic catalog listing は無し ✔）。

### 6.1 (a)(b) 実際の CLI 構文（0.173.0 の `--help` 出力そのまま）

```text
codex plugin marketplace add [OPTIONS] <SOURCE>
  <SOURCE>  Marketplace source: a local path, owner/repo[@ref], HTTPS Git URL, or SSH Git URL
  --ref <REF>        Git ref to fetch for Git marketplace sources
  --sparse <PATH>    Sparse checkout path for Git marketplace sources. Can be repeated

codex plugin add [OPTIONS] <PLUGIN[@MARKETPLACE]>
codex plugin remove [OPTIONS] <PLUGIN[@MARKETPLACE]>
  "Uninstall a plugin and remove its local cache."
codex plugin list / codex plugin marketplace list|upgrade|remove
```

**`codex plugin uninstall` は存在しない** ✔。実体のある解除コマンドは
`codex plugin remove` ✔。

```text
$ codex plugin marketplace add rebuildup/skill-graph --sparse .agents/plugins --sparse plugins/skill-graph
Added marketplace `rebuildup` from https://github.com/rebuildup/skill-graph.git.
Installed marketplace root: /tmp/rt/home/.codex/.tmp/marketplaces/rebuildup
$ codex plugin add skill-graph@rebuildup
Added plugin `skill-graph` from marketplace `rebuildup`.
Installed plugin root: /tmp/rt/home/.codex/plugins/cache/rebuildup/skill-graph/1.0.0
```

`--sparse` は repeatable ✔。Codex は Claude Code と **別の manifest** を読む ✔
（Codex は `<root>/.agents/plugins/marketplace.json` ✔、Claude Code は
`<root>/.claude-plugin/marketplace.json` ✔）。
clone は R3 と同じ public commit `25a432e48f113e590009c7ad6a0f9f27f9462cdf` ✔。

隔離 `CODEX_HOME` が `/tmp` 配下であることから、Codex は毎回
`WARNING: proceeding, even though we could not create PATH aliases: Refusing to create
helper binaries under temporary dir "/tmp"` を出す ✔。これは隔離構成の副産物であり
経路の失敗ではない ✔。

### 6.2 (c) 活性化と trust

hook は `hooks/codex-hooks.json`（`plugin.json` の `extensions.com.openai.hooks`）✔ で
`UserPromptSubmit` と `PostToolUse` を登録する ✔、
コマンドは `"${PLUGIN_ROOT}/bin/skill-graph" hook codex prompt|skill-load` ✔。

**Codex hook の trust は未証明** ✔。隔離 `CODEX_HOME` に trust store も
`hooks.json` その他の trust 成果物も **作られなかった** ✔（`config.toml` / `plugins/` /
`.tmp/` のみ ✔）。TUI の `/hooks` は対話画面であり headless では行使できない ✔。
Codex が hook を block するかは未検証 ✔。

追試では Codex 0.174.0 の独立した `CODEX_HOME` に、同じ公開 ref から再導入した。
空の検証用プロジェクトを TUI で信頼し、新規セッションでも確認した。
`/hooks` の `PostToolUse` と `UserPromptSubmit` はどちらも登録0件、稼働0件だった。
この版の Codex は portable Agent Plugin として読み込んだ場合に
同梱 hook の登録を省く。公開 v1.0.0 の `mcp.json` は別途、
実行ファイルのパスを理由に拒否された。
[Codex 0.174.0 のローダー](https://github.com/openai/codex/blob/rust-v0.174.0/codex-rs/core-plugins/src/loader.rs#L942)

候補の portable MCP マニフェストで `./bin/skill-graph` を指定し、
ローカル marketplace から新規導入すると、同じ版の Codex の `/mcp` で
`skill-graph` が接続済みとなり、4ツールが表示された。`/hooks` は引き続き
登録0件だった。この試験ではモデルへの通信を行っていない。
[OpenAI の plugin パッケージ仕様](https://developers.openai.com/plugins/build/plugins)

同じ隔離環境で候補の CLI を `adapter enable codex --user --bin <絶対パス>` で
登録すると、`/hooks` に両 hook が各1件表示された。TUI で承認後は両方とも
稼働1件となった。新規の `codex exec` で診断用プロンプトを送ると
`UserPromptSubmit` が完了し、分離したログに `prompt_submit` と
`recommendation` が記録された。モデル接続先をループバックにした診断のため、
文書読み取りや実タスクでの活用はこの試験の範囲外。

### 6.3 (d) prompt 面の挙動

```text
$ printf '{"prompt":"what is demo-skill2"}' | PLUGIN_ROOT=$P $P/bin/skill-graph hook codex prompt
{"hookSpecificOutput":{"hookEventName":"UserPromptSubmit","additionalContext":"skill-graph: skills relevant to this task — demo-skill2 (/tmp/rt/proj/.agents/skills/demo-skill2/SKILL.md). Read the matching SKILL.md files if the task needs them."}}
exit=0
```

Claude Code 版と同じ binary で、Codex hook は `.agents/skills`、Claude Code hook は
`.claude/skills` を解決する ✔。これも semantic skill 推薦であり link delivery ではない ✔。

### 6.4 (f) 主体の同一性

| 項目 | 実測 |
|---|---|
| install root | `~/.codex/plugins/cache/rebuildup/skill-graph/1.0.0` |
| `plugins/skill-graph/plugin.json` version | `1.0.0` ✔ |
| `plugins/skill-graph/.claude-plugin/plugin.json` version | `1.0.0` ✔ |
| `bin/skill-graph-linux-x64` sha256 | `d379341351b78761d86b3ce84e34d1b30257df385c74f7f79de14a99d003a1e1` ✔ |
| binary `--version` | `skill-graph 1.0.0` ✔ |

Codex 側 cache copy と marketplace clone copy は `cmp` で IDENTICAL ✔。

### 6.5 (e) update / remove

```text
$ codex plugin marketplace upgrade
Upgraded 1 marketplace(s).                    → clone は 25a432e… のまま
$ codex plugin add skill-graph@rebuildup      → 同じ digest・同じ version
$ codex plugin remove skill-graph@rebuildup
Removed plugin `skill-graph` from marketplace `rebuildup`.
$ codex plugin marketplace remove rebuildup
Removed marketplace `rebuildup`.
Removed installed marketplace root: /tmp/rt/home/.codex/.tmp/marketplaces/rebuildup
```

remove 後は `~/.codex/config.toml` が **空** ✔、plugin cache directory は削除 ✔、
`codex plugin marketplace list` は `No plugin marketplaces in scope.` ✔。
R3 と違い Codex 側では cache file の残存が無い ✔。

## 7. R5 — OpenCode（npm plugin）

### 7.1 (a) 公開成果物の存在

```text
$ npm view @rebuildup/skill-graph-opencode versions --json
[ "0.0.0-stage", "0.6.0" ]          → dist-tags.latest = 0.6.0
$ npm view @rebuildup/skill-graph-opencode@0.6.0 dependencies --json
{ "@opencode/plugin": "2.4.2", "@rebuildup/skill-graph": "0.6.0" }
```

依存の CLI metapackage と 4 platform package はすべて public registry に 0.6.0 で
存在する ✔。**解決に欠ける依存は無い** ✔。

### 7.2 (b) clean install と (c) 活性化

```text
$ opencode plugin add @rebuildup/skill-graph-opencode
Plugin "@rebuildup/skill-graph-opencode" installed and added to /tmp/rt/home-oc/.config/opencode/opencode.json
```

`opencode.json` の `plugins[]` に entry が追加された ✔。
隔離 npm cache 配下に materialize された ✔（`~/.cache/opencode/npm/@rebuildup/skill-graph-opencode@latest/<timestamp>/` ✔）、
CLI metapackage と linux-x64 platform package も解決された ✔。

server log ✔:

```text
level=INFO msg="loading plugin" id=@rebuildup/skill-graph-opencode
  entrypoint=file:///tmp/rt/home-oc/.cache/opencode/npm/@rebuildup/skill-graph-opencode@latest/1796692386858/node_modules/@rebuildup/skill-graph-opencode/index.ts
```

plugin は PATH に `skill-graph` が無いとき **npm install された native binary** を
解決する ✔（PATH を落とした状態で確認 ✔）:

```text
resolveSkillGraphBin(): .../node_modules/@rebuildup/skill-graph-linux-x64/bin/skill-graph
skill-graph 0.6.0
```

### 7.3 (d) prompt 面の挙動

plugin の `setup()` を mock host context で駆動した ✔:

```text
registered hooks: prompt(1), execute.after(1), context(1)
[skill-graph] recommended: demo-skill2, demo-skill
```

recommendation は **npm install された 0.6.0 CLI** が `/tmp/rt/proj/.agents/skills/`
に対して生成した ✔。link delivery ではなく semantic recommendation ✔。

### 7.4 (f) 主体の同一性

```text
$ node_modules/@rebuildup/skill-graph-linux-x64/bin/skill-graph --version
skill-graph 0.6.0
108edd3878f58993b1833699d79372ab9373ad303baf2c6833dd4383a4b32920  (bin/skill-graph)
```

この digest は npm の linux-x64 0.6.0 package と一致 ✔（§3.4 と同一 ✔）。
shim 経由でも `skill-graph 0.6.0` ✔。

### 7.5 (e) list / check / update / remove

```text
$ opencode plugin list --server http://127.0.0.1:5599
ID           VERSION  SOURCE
skill-graph  0.6.0    @rebuildup/skill-graph-opencode
$ opencode plugin check @rebuildup/skill-graph-opencode --server http://127.0.0.1:5599
Server
  skill-graph 0.6.0 (current)
$ opencode plugin update @rebuildup/skill-graph-opencode --server http://127.0.0.1:5599
No plugin updates available
$ opencode plugin remove @rebuildup/skill-graph-opencode
Plugin "@rebuildup/skill-graph-opencode" removed from /tmp/rt/home-oc/.config/opencode/opencode.json
$ opencode plugin list --server http://127.0.0.1:5599
No plugins found
```

**残存の観測 ✔**: `opencode plugin remove` は `plugins[]` entry を消す ✔ が、
npm cache copy は **disk に残る** ✔（`~/.cache/opencode/npm/@rebuildup/skill-graph-opencode@latest/<ts>/` ✔）。

**OpenCode 2.4.4 の挙動上の注意 ✔**: plugin を *server 未起動のまま* add した場合、
server は config から plugin を load した ✔ が *package-plugin registry* が空のまま ✔ で、
`opencode plugin list` → `No plugins found` ✔、
`opencode plugin check @rebuildup/skill-graph-opencode` →
`Error: Plugin is not configured: @rebuildup/skill-graph-opencode` ✔ となった ✔。
**server 起動中に add し直すと** registry が populate され ✔ 以降 list/check/update/remove が
上のとおりに振る舞う ✔。これは package の問題ではなく OpenCode 2.4.4 の挙動 ✔。

### 7.6 Apple Silicon Mac での公開パッケージ導入と削除

OpenCode v2.4.5 の実行ファイルを指定し、空の `HOME` と XDG 4ディレクトリを
使って `opencode plugin add @rebuildup/skill-graph-opencode` を実行した。
キャッシュのパッケージ定義は v0.6.0 を示し、入手した macOS arm64 用 CLI は
`skill-graph 0.6.0` として起動した。CLI の SHA-256 は
`2c78b24c3eb1949df093486366d0bd4dc68ba89deb5e9c930d5d3ef2ca0efe`。
`opencode plugin remove @rebuildup/skill-graph-opencode` で隔離設定から登録が
消えることを確認した。この試行でのランタイム起動とツール呼び出しは未検証。

### R6 — mise の GitHub バックエンド

WSL2 x86_64 の新規ディレクトリで、mise 2026.12.0 のデータ、キャッシュ、設定、
状態を一時ディレクトリ配下に指定した。公開 GitHub Release から v0.5.0 を導入し、
同じプロジェクト設定を v0.6.0 に更新した。公開 Release の Latest は v0.6.0 だった。

```sh
mise use github:rebuildup/skill-graph@0.5.0
mise exec -- skill-graph --version
mise use github:rebuildup/skill-graph@0.6.0
mise exec -- skill-graph --version
mise unuse github:rebuildup/skill-graph
mise uninstall github:rebuildup/skill-graph@0.5.0 github:rebuildup/skill-graph@0.6.0
```

起動結果は順に `skill-graph 0.5.0` と `skill-graph 0.6.0`。
更新後の `mise.toml` は v0.6.0 を指定し、削除後に両版の実行ファイルが残って
いないことを確認した。別の空キャッシュで同じ版を取得して算出した Linux x86_64
の実行ファイルの SHA-256 は、v0.5.0 が
`63f2e5bd23019ba76511698b7337ff2ce6b64fb83372c17d0482e57e90a38768`、
v0.6.0 が
`108edd3878f58993b1833699d79372ab9373ad303baf2c6833dd4383a4b32920` だった。
Apple Silicon Mac の隔離プロジェクトでも、mise 2026.11.16 で同じ導入、
設定更新、起動、削除を確認した。v0.6.0 バイナリの SHA-256 は
`2c78b24c3eb1949df093486366d0bd4dc68ba89deb5e9c930d5d3ef2ca0efe`。
対話で対象2版の削除を確認し、隔離ディレクトリに実行ファイルが残っていないことを確認した。

[公開 Release v0.6.0](https://github.com/rebuildup/skill-graph/releases/tag/v0.6.0)

### R7 — GitHub の公開 prerelease

`gh release view v1.0.0` で prerelease であることを確認し、空の一時ディレクトリに
公開アーカイブ `skill-graph-x86_64-unknown-linux-gnu.tar.gz` と
`sha256sums.txt` を取得した。掲載チェックサムと一致したアーカイブを展開し、
WSL2 x86_64 で `./skill-graph --version` を実行すると `skill-graph 1.0.0` と表示された。
[公開 prerelease v1.0.0](https://github.com/rebuildup/skill-graph/releases/tag/v1.0.0)

### R8 — Homebrew の公開 tap

公開 tap の `main`（`9d44da2`）から取得した formula は v0.6.0 を指定していた。
Linux と macOS の各 x86_64・arm64 アーカイブを GitHub Release から取得し、
4件すべての SHA-256 が formula と公開チェックサムの両方に一致することを確認した。
Apple Silicon Mac の隔離 prefix で Homebrew `7.0.20-4-g43c4352` を使い、
`brew tap rebuildup/tap` と `brew install rebuildup/tap/skill-graph` を実行した。
導入した CLI は `skill-graph 0.6.0` と表示し、実行ファイルの SHA-256 は
`2c78b24c3eb1949df093486366d0bd4dc68ba89deb5e9c930d5d7d3ef2ca0efe` で、
公開アーカイブの実行ファイルと一致した。`brew upgrade rebuildup/tap/skill-graph`
は同じ版が導入済みと報告した。`brew uninstall skill-graph` 後に実行ファイルが
なくなったことを確認し、`brew untap rebuildup/tap` も完了した。既存の
`/opt/homebrew` には導入していない。異なる版への更新は未検証。
[確認した formula](https://github.com/rebuildup/homebrew-tap/blob/9d44da2aa23f7b346f5c8e45d561ff97b309dfaa/Formula/skill-graph.rb)

## 8. 公開 plugin の実ランタイム診断

WSL2 で設定とログを分離し、Claude Code 2.1.337 から公開 marketplace の
`25a432e` を新規に導入した。ローカルの応答サーバーから `Read` を要求し、
`guide.md` の読み取りと結果の返却を実際の Claude Code セッションで行った。
同じセッションに `prompt_submit`、`document_read` と
`reference_recommendation` が記録され、`guide.md` から `details.md` への
標準リンク1件が提示された。公開 v1.0.0 のイベント契約は v2 だった。

公開 marketplace を追加し直した追試では、ローカル応答サーバーから
`guide.md` と `details.md` の読み取りを順に要求した。実ランタイムは両方を読み、
候補の `observe --summary` は、提示した観測可能なリンク先1件への後続到達を
1件と集計した。ログのスキップは0件で、v2 イベントからは提示の網羅率を
算出できなかった。読み取り順は診断側で指定した。

OpenCode 2.4.5 でも、空の設定へ
`opencode plugin add @rebuildup/skill-graph-opencode` で公開 v0.6.0 を導入した。
`opencode run --standalone` から同じ診断を行い、実セッションで
`prompt_submit` と `recommendation` を記録した。Markdown の `read` は正常に
完了したが、その後のリンク提示イベントは記録されなかった。実行時の PATH に
skill-graph はなく、npm のネイティブ依存は §7.4 と同じ SHA-256 だった。

いずれも合成文書とローカル応答で行った診断。実開発のレビューや到達率の集計には
含めていない。

### 経路別サマリ

| 経路 | 解決した ref / version | (a) 公開成果物 | (b) clean install | (c) 活性化 | (d) prompt 挙動 | (e) update/remove | (f) 主体同一性 |
|---|---|---|---|---|---|---|---|
| R1 npm | `0.6.0` | ✔ | ✔ | n/a | 未検証（link 面） | ✔（0.5.0→0.6.0） | 部分確認（linux-x64 の digest 一致。linux-arm64 は §11-4 参照） |
| R2 crates.io | `0.6.0` | ✔ | ✔（`--locked` 一発成功） | n/a | 未検証（link 面） | ✔（0.5.0→0.6.0） | 部分 ✔ — source checksum 一致、binary はローカル build |
| R3 Claude Code | `main` @ `25a432e…` / plugin `1.0.0` | ✔ | ✔ | ✔（実ランタイムの診断） | Markdown 読み取り後に標準リンク1件を提示 | ✔（同一 commit に idempotent） | ✔（binary digest = 公開 SHA256SUMS） |
| R4 Codex | `main` @ `25a432e…` / plugin `1.0.0` | ✔ | ✔ | Codex 0.174.0 で hook 登録0件、MCP パス拒否 | hook の直接起動で semantic 推薦のみ | ✔（同一 commit に idempotent） | ✔（binary digest = 公開 SHA256SUMS） |
| R5 OpenCode | npm `0.6.0` | ✔ | ✔ | ✔（実ランタイムの診断） | prompt イベントあり、Markdown 読み取り後の提示イベントなし | ✔（更新なし・remove 成功） | ✔（binary digest = npm linux-x64 0.6.0） |
| R6 mise / GitHub Release | `v0.6.0` | ✔ | ✔（WSL2 x86_64、macOS arm64） | n/a | CLI 起動 | ✔（0.5.0→0.6.0・解除・削除） | ✔（Linux x86_64 の SHA-256 を照合） |
| R7 GitHub prerelease | `v1.0.0` | ✔ | ✔（WSL2 x86_64 に展開） | n/a | CLI 起動 | 未検証 | ✔（公開チェックサム一致） |
| R8 Homebrew tap | `v0.6.0` | ✔ | ✔（macOS arm64、隔離 prefix） | n/a | CLI 起動 | ✔（同版の再確認・削除） | ✔（4アーカイブと macOS arm64 実行ファイルの SHA-256 一致） |

## 9. 検証した挙動の範囲

公開経路で取得した v0.6.0 と v1.0.0 では、関連スキルの推薦を確認した。
Claude Code の公開 v1.0.0 は §8 の診断で標準リンクを提示した。
公開版での提示後の知識到達や活用は未検証。
v1.0.1 は公開前のため、これらの経路からは取得できなかった。

## 10. 各経路で未証明・未検証の事項

1. **v1.0.1 candidate の公開経路** — 未証明（未公開のため検証不能 ✔）。
2. **公開 plugin での実タスク** — R3 と R5 では実ランタイムがプロンプトと
   Markdown の読み取りを処理した。公開 plugin での実タスク完了と知識の活用は
   未検証（§8）。R4 の hook は登録されなかった。
3. **Codex の marketplace hook** — 0.174.0 の隔離 TUI で登録0件を確認。
   この公開経路では hook の承認と稼働を確認できなかった（§6.2）。
4. **検証時点で解決した版から、より新しい版への update** — R1〜R5 は未検証。
   R1・R2 の v0.5.0 → v0.6.0 は §3.5・§4.4 で検証済み。
   0.6.0 より新しい版が npm / crates.io に存在せず ✔、public `main` が 1.0.0 を
   serve しており ✔、update は同一 commit への idempotent 再解決 ✔ に留まった ✔。
   update を 0.6.0 → より新しい版という方向に検証したものは無い ✔。
5. **Anthropic curated catalog listing** — **checked negative** ✔。
   `anthropic-plugin-directory` に `skill-graph` entry は無い ✔。掲載の主張は
   しない ✔。
6. **linux-x64 以外の platform の実行** — 未証明 ✔。darwin-x64 / darwin-arm64 /
   linux-arm64 の binary は download と hash までで ✔、この host には実行環境が無かった ✔。
   §11-4 の arm64 digest 差異は digest level の報告であり ✔、機能差の比較は
   できていない ✔。
7. **Homebrew 経路** — Apple Silicon Mac の隔離 prefix で導入・起動・同版の再確認・削除を確認。異なる版への更新は未検証（R8）。
8. **`bun add -g` / `pnpm add -g`** — 実行していない ✔。
9. **`npm install -g` を実 global prefix に対して行っていない** ✔。
   `--prefix /tmp/route-matrix-cli/npmglobal` への redirect でのみ確認 ✔。
10. **global install の mise re-shim error** — host の設定条件 ✔（§3.2）。

## 11. 検証時点の公開文書との差異

### 11-1. 検証前の導入ガイドにあった OpenCode の依存解決エラー

`docs/install.en.md` の OpenCode section ✔:

> "That command does not complete today. The published
> `@rebuildup/skill-graph-opencode@0.6.0` pins `@rebuildup/skill-graph@0.6.0`,
> and that CLI package is not in the registry. Until the 0.6.0 CLI packages are
> published, install the CLI and enable the adapter instead:
> `skill-graph adapter enable opencode`"

`docs/install.md` の同節（JA）✔:

> 「このコマンドは現在完走しない。公開済みの `@rebuildup/skill-graph-opencode@0.6.0` は
> `@rebuildup/skill-graph@0.6.0` を pin しており、その CLI package が registry に存在しない。
> 0.6.0 の CLI package が公開されるまでは、CLI を導入して adapter を有効化する」

**実測（2026-12-08）✔**: `opencode plugin add @rebuildup/skill-graph-opencode` は
**完走する** ✔（§7.2 ✔）。`@rebuildup/skill-graph@0.6.0` は registry に **存在する** ✔
（`npm view @rebuildup/skill-graph versions --json` → `["0.0.0-stage","0.5.0","0.6.0"]` ✔）。
依存チェーン全体が解決し ✔、install でき ✔、plugin は load され ✔、hook は発火した ✔。
`skill-graph adapter enable opencode` という代替手順は、この経路では
**不要** ✔。

なお `docs/install.md` は同じファイル内で「パッケージマネージャ別導入」の節と矛盾する ✔:
「OpenCode 用 npm package も依存が解決するので install できる。」と書きながら ✔、
OpenCode section では「完走しない」と書いている ✔。JA 版は内部でも不整合 ✔。

### 11-2. `docs/install.en.md` / `docs/install.md` は OpenCode の解除コマンドを載せていない

`docs/install.en.md` の update/uninstall 表 ✔:

> "| OpenCode plugin | `opencode plugin update @rebuildup/skill-graph-opencode` | remove the
> entry from `plugins[]` in `opencode.json` and restart OpenCode |"

`docs/install.md` の同表 ✔:

> 「| OpenCode plugin | `opencode plugin update @rebuildup/skill-graph-opencode` |
> `opencode.json` の `plugins[]` から entry を削除して OpenCode を再起動 |」

**実測 ✔**: OpenCode 2.4.4 には `opencode plugin remove <package>` が存在し ✔、
実際に `opencode plugin remove @rebuildup/skill-graph-opencode` が成功した ✔
（`plugins[]` が空になり ✔、`opencode plugin list` が `No plugins found` になる ✔）。
文書が載せる手順（手編集で entry を削り再起動）も依然として可能だが ✔、
実在する CLI コマンドが記載されていない ✔。残存は npm cache copy のみ ✔。

### 11-3. Codex の解除 subcommand 名

Codex 0.173.0 の実 `--help` に **`codex plugin uninstall` は無い** ✔。
実体のあるのは `codex plugin remove` ✔（`"Uninstall a plugin and remove its local
cache."` ✔）。`codex plugin remove skill-graph@rebuildup` は実行して成功した ✔
（§6.5 ✔）。

本リポジトリの公開文書は既に `codex plugin remove` を使っており ✔
（`docs/install.en.md` / `docs/install.md` の update/uninstall 表 ✔）、
`codex plugin uninstall` を要求する記述は **リポジトリの公開文書には無い** ✔。
ただし Claude Code の行と並べて読むと「uninstall」という語が Codex にも
適用されると誤読しうる ✔。Codex の解除語は `remove` である ✔。

### 11-4. `@rebuildup/skill-graph-linux-arm64@0.6.0` の binary は承認 digest と一致しない

`docs/install.en.md` の release status ✔:

> "The v0.6.0 distribution recovery is complete: crates.io and all six npm packages carry the
> approved v0.6.0 bytes, with an SLSA provenance attestation on the five CLI packages"

`docs/install.md`（JA）✔:

> 「v0.6.0 の配布復旧は完了している —— crates.io と npm の 6 package すべてに承認された v0.6.0 の
> byte があり、CLI 5 package には SLSA provenance attestation が付いている」

**実測 ✔**: approval digest list（metapackage 内 `plugin/bin/SHA256SUMS`）は
`e0a78d109f5c26ff084680bdc89c0022d4d2606b9b7b92bcaffa11ab9d3d378c  skill-graph-linux-arm64` ✔ だが ✔、
**実際に `@rebuildup/skill-graph-linux-arm64@0.6.0` から配布されている binary** は ✔:

```text
329360641e1bf58d05f8eb10e8eae86ee34712584a27ecc2752998cc9e93dfe7
```

| | platform package の `bin/skill-graph` | metapackage 同梱の `plugin/bin/skill-graph-linux-arm64` |
|---|---|---|
| sha256 | `329360641e1bf58d05f8eb10e8eae86ee34712584a27ecc2752998cc9e93dfe7` | `e0a78d109f5c26ff084680bdc89c0022d4d2606b9b7b92bcaffa11ab9d3d378c` |
| size | 6 707 264 byte | 6 838 192 byte |
| ELF BuildID | `e4983cda9fd7b74037b98bcde0ce78bc15ff2d1f` | `e39d3c0a7c10c950c370455e6475c58f0419f6c7` |

両者とも `ELF 64-bit LSB pie executable, ARM aarch64` ✔、どちらも version `0.6.0` ✔
（`0.6.0` を 1 回、`0.5.0` を含まない ✔）。つまり v0.6.0 の別 build が 2 つある ✔。

**downstream corruption ではない** ✔: download した linux-arm64 tarball の sha512 を
再計算した値は registry の `dist.integrity` と **一致する** ✔
（`sha512-i/ufjmjPeEgZVjHgqaKldvWmDRr0GsWCQvePHxJxujsNzIY7SuGqJPNQgHN7InSgmleiD8gg62FoUjfxMz0FsQ==` ✔）。

残る 3 platform package は approval list と **一致する** ✔:

| platform package @ 0.6.0 | binary sha256 | approval list と一致 |
|---|---|---|
| linux-x64 | `108edd3878f58993b1833699d79372ab9373ad303baf2c6833dd4383a4b32920` | ✔ |
| linux-arm64 | `329360641e1bf58d05f8eb10e8eae86ee34712584a27ecc2752998cc9e93dfe7` | **一致しない** ✔ |
| darwin-x64 | `241b99f19a76796040aeea195a10655f2b8ecec369c3af67ee5a67e53389f013` | ✔ |
| darwin-arm64 | `2c78b24c3eb1949df093486366d0bd4dc68ba89deb5e9c930d5d7d3ef2ca0efe` | ✔ |

帰結 ✔: linux-arm64 の利用者が `@rebuildup/skill-graph` から受け取る binary の digest は、
project が承認済みとして公開している digest と **一致しない** ✔。
arm64 binary の実行環境が無いため ✔、機能差の主張ではなく digest 差異の報告である ✔。

### 11-5. crates.io 経路が証明するのは source 整合性であって binary 整合性ではない

`docs/install.en.md` の release 表 ✔:

> "| npm | all six packages at 0.6.0, each with an SLSA provenance attestation (the OpenCode
> plugin package excepted: …) |"
> "| crates.io `skill-graph` | 0.6.0 |"

npm 側は 5 CLI package に attestation があり ✔、`skill-graph-opencode` に無い ✔、
文書と一致 ✔。

crates.io 側は **attestation が無い** ✔。registry の `audit_actions` は `publish` 1 件 ✔、
`trustpub_data` は `null` ✔。crates.io が checksum を公開するのは **`.crate` の
source tarball** について ✔。install された binary は local build であり ✔、
registry に紐づく digest を持たない ✔。したがって crates.io 経路は
**source 整合性**を証明する ✔。npm 経路（署名付き registry artifact による
**binary 整合性**）とは逆である ✔。両者を同じ「integrity verified」として
並べることはできない ✔。

### 11-6. 一致を確認した記述

| 文書の記述 | 実測 | 判定 |
|---|---|---|
| 「crates.io `skill-graph` → 0.6.0」 | `max_stable_version = 0.6.0` | 一致 ✔ |
| 「as of 2026-12-07 that is 0.6.0 for npm and crates.io」 | 2026-12-08 時点で 0.6.0 のまま | 一致 ✔ |
| 「npm … all six npm packages at 0.6.0」 | scope 配下 6 package すべて latest = 0.6.0 | 一致 ✔ |
| 「5 CLI package に SLSA provenance attestation」 | metapackage + 4 platform package に attestation あり | 一致 ✔ |
| 「Node.js 14.18 or later is declared for the npm shim」 | install 済み `package.json` の `engines.node = ">=14.18"` | 一致 ✔ |
| 「Rust 1.89 is the minimum supported version」 | crates.io `rust_version = "1.89"` | 一致 ✔ |
| 「Native Windows npm installation fails because there is no Windows optional binary package」 | `optionalDependencies` は linux/darwin の 4 package のみ | 一致 ✔（実行は未検証 ✔） |
| 「Plugin marketplace (Claude Code, Codex) → 1.0.0; manifest and bundled binary digests verified」 | plugin `1.0.0`、binary `d3793413…`、同梱 `SHA256SUMS` と一致 | 一致 ✔ |
| README「The link-first v1.0.1 candidate is not released」 | npm 404・crates.io に 1.x 無し・marketplace は 1.0.0 | 一致 ✔ |
| README「The current candidate has been exercised in local development environments; that is distinct from a clean install through a public marketplace or registry.」 | 今回の clean install は **publish 済み版**（0.6.0 / 1.0.0）で成功 ✔。候補 1.0.1 は未到達 ✔ | 記載は正確 ✔。ただし「public install は成功した」と読める書き方 ✔（§1、§9） |

## 12. 隔離からの逸脱（CLI 経路の検証が記録したもの）

「実 `~/.npm`・`~/.cargo`・`~/.claude`・`~/.codex`・repository tree を変更しない」
という制約に対して、CLI 経路の検証は **逸脱した** ✔。明示して記録する。

- `~/.cargo` は **無変更** ✔（`~/.rustup` も ✔）。registry cache と build state は
  隔離 `CARGO_HOME` にある ✔。
- `~/.claude`・`~/.codex` は **未使用** ✔。
- repository working tree は **未変更** ✔（`git status --short --branch` は
  `## 606-link-effect` で clean、前後とも ✔）。
- **`~/.npm` には 10 個の付随ファイルが作られた** ✔。内訳 ✔:
  `~/.npm/_logs/` 配下の npm debug log **7 個** ✔
  （例 `2026-12-08T01_10_16_640Z-debug-0.log` ✔）と ✔、
  `~/.npm/_cacache/index-v5/` 配下の registry metadata cache index entry **3 個** ✔
  （`@rebuildup/skill-graph` ✔、`@rebuildup/skill-graph-opencode` ✔、
  `@rebuildup/skill-graph-linux-x64` ✔。いずれも packument JSON のみ ✔）。
- **tarball 本体は書かれていない** ✔（`_cacache/content-v2` の新規 file 0 個 ✔）✔、
  **package が install されたことも無い** ✔。
- 原因 ✔: 初期の read-only `npm view` 実行時点では `HOME` も隔離されておらず ✔、
  npm の `logs-dir` と `make-fetch-happen` の metadata cache が隔離 cache 設定に
  従わなかった ✔。`HOME` も隔離した後は ✔、log と cache entry は
  `/tmp/route-matrix-cli/npmcache/_logs` と `/tmp/route-matrix-cli/npmcache/_cacache`
  へ移行した ✔（control test で確認 ✔）。
- **削除・修復はしていない** ✔（temp dir 外を触らない指示に従った ✔）。
  npm 自身の log/metadata であり無害だが ✔、逸脱としてここで記録する ✔。

runtime 経路の検証側は、隔離 `HOME` を使った上で ✔、`/home/basic/.codex`
（mtime 2026-12-06）✔、`/home/basic/.config/opencode`（mtime 2026-12-07）✔、
`/home/basic/.local/state/opencode/service.json`（mtime 2026-12-07 10:56）✔ が
いずれも不変であることを確認した ✔。ただし `HOME` を隔離しても CLI が host の
既存 service（port 49374, PID 944659）を発見した ✔ ため ✔、`--standalone` と
private な `opencode serve --port 5599`（`OPENCODE_PASSWORD` 経由 ✔）で隔離し ✔、
いずれも停止した ✔。host 側の service は終了時に稼働中だった ✔。

## 13. 参照した証跡

本記録の一次ソースは次の 2 件の検証レポート ✔:

- CLI 経路（npm / crates.io）: `/tmp/route-matrix-cli.md` ✔。
  実行コマンドと実出力 ✔、isolation ✔、差異 ✔、未証明 ✔、隔離逸脱 ✔ を含む ✔。
- runtime 経路（Claude Code / Codex / OpenCode）: `/tmp/route-matrix-runtimes.md` ✔。
  marketplace add/install/update/remove ✔、hook payload ✔、digest ✔ を含む ✔。

どちらも publish を含む操作は一切行っていない ✔。

参照した spec: [link-effect-and-public-readme.md](../specs/link-effect-and-public-readme.md) ✔。
比較した公開文書: `docs/install.en.md` ✔、`docs/install.md` ✔、`README.md` ✔、
`README.ja.md` ✔。いずれも本記録の作成では変更していない ✔。
