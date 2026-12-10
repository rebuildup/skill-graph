# 公開手順 — npm / crates.io の認証登録と dispatch 順序

この文書は release 候補を **実際に公開できる状態** にするための手順である。
GitHub Release / npm / crates.io / Homebrew / mise のうち、npm と crates.io は
レジストリ側の認証登録が前提になる。登録内容と dispatch 順をここに固定する。

## 1. チャネルの構成

| チャネル | 公開手段 | 認証 | 自動化 |
| --- | --- | --- | --- |
| GitHub Release（4 native tarball + manifest） | `release.yml` dispatch | `GITHUB_TOKEN` | あり |
| npm（6 package） | `npm-publish.yml` dispatch | npm Trusted Publishing（OIDC）または legacy token | あり |
| crates.io（1 crate） | `crates-publish.yml` dispatch | crates.io Trusted Publishing（OIDC） | あり |
| Homebrew / mise / marketplace | GitHub Release asset を消費 | 不要 | なし（release 公開後） |

公開 byte の正本は常に **承認済み freeze manifest** である。各 publish
workflow は dispatch 時に渡された `freeze_manifest_sha256` が GitHub Release
の `freeze-manifest.json` と一致することを要求し、その manifest が名指す
freeze run の artifact を取得して digest を照合してからだけ公開する。tag を
push しただけでは何も公開されない。

## 2. owner が一度だけ行う登録

### 2.1 npm Trusted Publisher（6 package）

npm アカウントの 2FA により、token 経由の publish は `EOTP`（one-time
password required）で失敗する。実測: run `47520866138`（2026-12-05、
v0.6.0 dispatch）は frozen artifact の検証と provenance 署名まで成功したが
`npm publish` が EOTP で失敗し、published byte は 0 件。

 registries 側では **Trusted Publishing** の登録が要件事。npmjs.com の
package 設定 → Trusted publishing → GitHub Actions で、次を package ごとに
登録する。

| 項目 | 値 |
| --- | --- |
| Organization or user | `rebuildup` |
| Repository | `skill-graph` |
| Workflow filename | `npm-publish.yml` |
| Environment name | （空） |
| Allowed actions | Direct publishing のみ（dist-tag 管理は不要） |

登録対象 package:

- `@rebuildup/skill-graph`
- `@rebuildup/skill-graph-linux-x64`
- `@rebuildup/skill-graph-linux-arm64`
- `@rebuildup/skill-graph-darwin-x64`
- `@rebuildup/skill-graph-darwin-arm64`
- `@rebuildup/skill-graph-opencode`

npm の制約:

- 1 package につき trusted publisher 設定は 1 件だけ。
- 登録後は 2 日以内に初回 publish を成功させる必要がある（未 publish の
  ままだと設定が失効する）。
- 登録には package への write 権限と 2FA による対話的確認が要る
  （bypass-2FA の granular token では設定を変更できない）。
- `package.json` の `repository.url` は GitHub の repository と一致している
  必要がある（6 package とも `https://github.com/rebuildup/skill-graph`）。

#### 登録は公式 npm CLI で行う

npm 11 は Trusted Publisher 設定を CLI から扱える（`npm trust`）。web UI
と同じ操作がコマンドラインにあり、npm が対応する経路なのでこちらを使う。

```text
# 1. 認証（ブラウザで 2FA を含む。OTP をチャットに載せない）
npm login --auth-type=web --registry=https://registry.npmjs.org --scope=@rebuildup

# 2. 既存設定の確認（読み取りのみ。削除はしない）
npm trust list @rebuildup/skill-graph --json

# 3. 未登録の package のみ登録する
npm trust github @rebuildup/skill-graph \
  --file npm-publish.yml --repository rebuildup/skill-graph --allow-publish
```

6 package すべてに同じ設定を作る（`@rebuildup/skill-graph` と
`@rebuildup/skill-graph-{linux-x64,linux-arm64,darwin-x64,darwin-arm64,
opencode}`）。

制約:

- **既存設定は自動で削除しない。** `npm trust list` で確認し、目標と一致
  する設定はそのまま残す。一致しない設定があった場合だけ owner が
  `npm trust revoke <package> --id=<trust-id>` で明示的に差し替える。
- 設定は package ごとに 1 件。`--allow-publish` は direct publish だけを
  許可する（dist-tag 管理は不要）。
- 登録後は 2 日以内に初回 publish を成功させる必要がある（未 publish の
  ままだと設定が失効する）。
- 登録には package への write 権限と 2FA による対話的確認が要る
  （bypass-2FA の granular token では設定を変更できない）。
- `package.json` の `repository.url` は GitHub の repository と一致している
  必要がある（6 package とも `https://github.com/rebuildup/skill-graph`）。

### 2.2 crates.io Trusted Publisher（1 crate）

crates.io は OIDC（trusted publishing）に対応済みで、token を保存せずに
publish できる。crates.io の crate 設定に publisher を 1 件登録する。

| 項目 | 値 |
| --- | --- |
| Crate | `skill-graph` |
| Provider | GitHub Actions |
| Owner | `rebuildup` |
| Repository | `skill-graph` |
| Workflow | `crates-publish.yml` |

workflow は `rust-lang/crates-io-auth-action@v1` で OIDC identity を
短命 token に交換する（数分のみ有効、job 終了時に失効）。長寿命 token は
不要。

crates.io の publisher 登録は web UI のみで API が無いので、ここだけは
owner の操作が要る。OIDC 登録が難しい場合の代替として、classic token を
`CARGO_REGISTRY_TOKEN` secret に置いて `crates_auth=token` で dispatch
する経路を用意している（token は crates.io の API token 画面で作る）。

## 3. 登録が完了した後の dispatch 順

公開は 2 つの独立した作業に分かれる。**v0.6.0 の復旧**（欠損していた
レジストリ公開を補う）と**最終版の公開**（新しい version を出す）は別の
承認・別の dispatch で進め、片方を。もう片方の条件にはしない。

### 3.1 v0.6.0 の復旧（承認済み manifest に固定）

復旧は既に承認済みの v0.6.0 を registries に出すだけなので、manifest の
digest は確定している。publish 前に preflight で入力を検証する ——
preflight は version control 下の承認記録
（`quality/release-recovery.json`）と照合するので、取得した manifest が
自分自身を根拠に検証されることはない。

```text
# 0. preflight（何も publish しない。入力が健全であることを確かめる）
scripts/verify/recovery-inputs.sh --tag v0.6.0

# 1. npm（6 package、dependency order）
gh workflow run npm-publish.yml --ref release-1-0-0 \
  -f tag=v0.6.0 \
  -f freeze_manifest_sha256=f9221af0076548ca2c045aa594640776304edc356add39542f14a817c049df28 \
  -f approval_ref=557 \
  -f scope=authorized-recovery

# 2. crates.io（1 crate）
gh workflow run crates-publish.yml --ref release-1-0-0 \
  -f tag=v0.6.0 \
  -f freeze_manifest_sha256=f9221af0076548ca2c045aa594640776304edc356add39542f14a817c049df28 \
  -f approval_ref=557 \
  -f scope=authorized-recovery
```

復旧の dispatch には owner の承認コメントが要る（`scope:
authorized-recovery`）。承認は #557 に owner 本人がコメントとして残す。

### 3.2 最終版の公開（新しい version）

最終版は新しい version で出す。tag も manifest digest も、その version の
freeze と承認の後に確定する。ここに実値を書き足さない。

```text
# 0. release head（frozen candidate）へ tag を打つ
git tag -a <version> <release-head-sha> -m "<version>"
git push origin <version>

# 1. GitHub Release（frozen asset の promotion）
gh workflow run release.yml --ref <release-branch> \
  -f tag=<version> \
  -f freeze_run_id=<artifact-verify run id> \
  -f freeze_manifest_sha256=<approved manifest sha256>

# 2. npm（6 package、dependency order）
gh workflow run npm-publish.yml --ref <release-branch> \
  -f tag=<version> \
  -f freeze_manifest_sha256=<approved manifest sha256>

# 3. crates.io（1 crate）
gh workflow run crates-publish.yml --ref <release-branch> \
  -f tag=<version> \
  -f freeze_manifest_sha256=<approved manifest sha256>
```

この dispatch は closure gate を通る。gate は owner の承認コメント
（`scope: final-release`）が candidate・manifest digest・proof revision を
名指しで結ぶこと、Issue と review thread が残っていないこと、見つかり
残件が 0 であること、受入条件のすべてが満たされていることを要求する。
1 件でも欠けていれば deny される。

### 3.3 npm の trusted publisher を登録する（初回のみ、owner 作業）

```text
npm login --auth-type=web --registry=https://registry.npmjs.org --scope=@rebuildup
npm trust list <package> --json          # 既存設定の確認（削除しない）
npm trust github <package> --file npm-publish.yml \
  --repository rebuildup/skill-graph --allow-publish
```

`npm-publish.yml` の認証方式は dispatch input `npm_auth` で選ぶ。

- `trusted-publishing`（既定）— OIDC。2.1 の登録が前提。
- `token` — classic token fallback。2FA で OTP が要求されるアカウントでは
  EOTP で失敗するため、このアカウントでは使わない。

`crates-publish.yml` は crates.io の publisher 登録が前提。

### 3.4 公開順は v0.6.0 → 最終版

dispatch は run を開始するだけで、完了を待たない。npm の publish は `latest`
dist-tag を更新するため、次の dispatch は前の run が成功して `latest` を確認し
てから行う。

```text
gh run watch <v0.6.0-run-id> --exit-status
npm view @rebuildup/skill-graph dist-tags
```

npm の publish は `latest` dist-tag を更新する。先に最終版を publish すると、
後から publish した v0.6.0 が `latest` を巻き戻す。したがって必ず
**v0.6.0 の復旧 → 最終版** の順で dispatch する。crates.io も同じ順にする
（max version が最終版の version になる）。

## 4. 公開後の検証

publish 完了を「workflow が緑」で判定しない。レジストリ側から取得して
照合する。

```text
# npm: 6 package の version と provenance
for p in @rebuildup/skill-graph @rebuildup/skill-graph-opencode \
         @rebuildup/skill-graph-linux-x64 @rebuildup/skill-graph-linux-arm64 \
         @rebuildup/skill-graph-darwin-x64 @rebuildup/skill-graph-darwin-arm64; do
  npm view "$p@<version>" version
  npm view "$p@<version>" dist.attestations.provenance.predicateType
done

# crates.io: 公開 byte が承認 digest と一致するか
scripts/verify/crates-published.sh <crates-channel sha256> <version>
```

## 5. 実運用上の注意

- npm の version は immutable である。公開済みの version を上書き publish
  できない。digest 不一致が起きた場合は 同じ version を再 publish せず、原因を
  調べて新版を出す。
- crates.io も version ごとに 1 upload のみ。`scripts/verify/crate-artifact.sh` が
  publish 前に local pack と承認 digest の一致を証明する。post-publish の
  不一致は再 publish で回復しない。
- `plugin-bin/*` の同梱 4 binary は release asset の platform tarball から
  出るため、GitHub Release の promotion 後に初めて更新される。
