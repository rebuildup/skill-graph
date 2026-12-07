# v0.6.0 復旧の実行記録 — 2026-12-06

Subject: `28adcceb9bef3fa6c3be6f40d77574fd6a9b3255`（v0.6.0 の tag commit）

## 対象

| 項目 | 値 |
| --- | --- |
| 復旧する version | `v0.6.0`（承認済み。tag・asset・byte は不変） |
| 承認された manifest | sha256 `f9221af0076548ca2c045aa594640776304edc356add39542f14a817c049df28` |
| freeze run / attempt | `46262077529` / 1（event `push`, head `28adcceb…`） |
| 承認コメント | #557、owner authored、`scope: authorized-recovery` ✔ |
| policy ref | `release-1-0-0`（gate と publish script の供給元） |

復旧は最終版の公開とは別 transaction である。最終版の publish は別承認 ✔。

## crates.io: 完了

| 項目 | 値 |
| --- | --- |
| dispatch | run `47665553624`（`crates_auth=token`、owner の credential を使用） |
| gate | 通過 ✔（承認・scope・candidate・manifest・proof revision が一致） |
| publish 前の byte 同一性 | `PASS: local crate == approved freeze digest (95089e99…)` ✔ |
| registry 照合（publish 前） | 404（未公開）→ publish 経路 ✔ |
| publish | `cargo publish --locked` 成功 ✔ |
| registry 照合（publish 後） | crates.io が承認 digest と同一の byte を配信 ✔ |

`https://crates.io/api/v1/crates/skill-graph/versions` は `0.6.0` と `0.5.0` を
返す ✔。配信される byte の sha256 は
`95089e99c6f0bf8cf0685e486802b120d7251fa431eeb0d9e7273059cba9bc38` — 承認
manifest の crates channel digest と一致 ✔。

## npm: registry 側の登録待ち

| dispatch | 結果 |
| --- | --- |
| run `47665698773`（trusted publishing） | publish が `ENEEDAUTH` で停止 ✔ |
| run `47666045885`（token mode） | publish が `EUSAGE` で停止 ✔（provenance の id-token 不足） |
| run `47666908572`（trusted publishing、診断付き） | publish が `ENEEDAUTH` で停止 ✔。診断が registry の答えを出力 ✔ |

診断ステップは OIDC exchange を package ごとに明示し、6 package すべてで
HTTP 404 `OIDC token exchange error - package not found` を得る ✔。すなわち
**trusted publisher が 1 package も登録されていない**。これは registry 側の
設定であり、job からは見えない ✔。

publish は凍結済み .tgz の byte そのものを対象とする（再 pack はしない）✔。

### npm 復旧: 完了

owner が browser ログインして 6 package すべてに trusted publisher を登録し、
承認コメントを更新した上で、再 dispatch した ✔。

| dispatch | 結果 |
| --- | --- |
| run `47745854305` | 登録直後の publish。`npm publish` は成功したが、npm が upload 直後に新 version を読む部分で registry の反映待ちに当たり 404 → 停止 ✔。upload 自体は成功していた ✔ |
| run `47747502789` | 反映待ちを「失敗」と読んで止まった経路 ✔。修正して再実行 ✔ |
| run `47751100012` | **成功** ✔。5 package が公開され、6 package すべてに SLSA provenance ✔ |

registry が公開する 6 artifact の sha256 は承認 manifest の digest と
**一致** ✔（metapackage `3017c33e…`、linux-x64 `d6a6f396…`、
linux-arm64 `900a0ec2…`、darwin-x64 `85b0f498…`、darwin-arm64
`4e1cd4be…`、opencode `bdf30e7f…`）✔。公開後の依存関係も解決する ✔
（opencode plugin → metapackage `0.6.0` → platform package `0.6.0`）✔。

**復旧は完了**: crates.io に crate、npm に 5 CLI package、OpenCode plugin の
依存も揃った ✔。

## 復旧の経路で見つかった欠陥

復旧は最初から一度も通らなかった。10 件の欠陥を直し、その都度 `release-1-0-0`
へ統合した ✔。

| ID | 欠陥 | 症状 |
| --- | --- | --- |
| R13 | 承認チェックの GraphQL が union に直接 select していた | API が query を拒否し、承認を一度も読めなかった |
| R14 | gate が manifest の相対パスを policy checkout に対して解決していた | `freeze manifest not found` |
| R16 | registry の 2 workflow が gate に `issues: read` を与えていなかった | 承認も Issue も読めなかった |
| R17 | registry の 2 workflow が gate に GH_TOKEN を渡していない | `gh` が token 不足で停止 |
| R18 | policy checkout が depth-1 だった | proof revision を解決できず、承認が結ばない |
| R19 | crate を dirty な checkout から pack していた | cargo が `dirty` を埋め込み、byte が承認 digest と食い違う |
| R20 | crates.io が User-Agent なしの要求に 403 を返す | 「未公開」と「到達不能」を区別できず publish を拒否 |
| R15 | npm の token mode が id-token endpoint を外していた | provenance が作れず `EUSAGE` |
| R23 | npm の publish が upload 直後の version 読み取りの 404 を「失敗」と読んだ | registry の反映待ち（実測 3 分）で停止。upload 自体は成功していた |
| R24 | registry が公開する version を待つ窓が 1 分しかなかった | 実測の反映待ち 3 分に届かず、公開済みの package を「未公開」と判定 |

いずれも gate の suite に反例を用意している ✔（union 選択の再現は gh stub
が API と同じ規則で拒否する ✔）。

## 残件

- なし。復旧は完了した ✔。G01 / G05 は閉じ、K10 は satisfied になった ✔。
