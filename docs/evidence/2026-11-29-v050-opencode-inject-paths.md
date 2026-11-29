# v0.5.0 OpenCode `SKILL_GRAPH_INJECT_PATHS=1` 実経路確認

#308 / #318 レビュー残件: 大規模 A/B の介入（simulated prompt-prefix
相当）が、出荷される OpenCode plugin 経路で等価に delivery され、
実際の SKILL.md load に至ることを限定確認した記録。58×2 の大規模
実験は再実施していない。

## 構成

- opencode v2.3.2（`--standalone`、model `opencode/deepseek-v4.1-flash-free`）
- plugin: `src/assets/opencode-plugin.ts`（release-0-5-0 head、project
  `opencode.json` の `plugins` に `file://` 指定。adapter materialize
  と同一ソース）
- skill-graph binary: `target/debug/skill-graph`（`SKILL_GRAPH_BIN`）
- skill corpus: `/tmp/sg-oc-proj/skills/csv-formatter/SKILL.md`
  （`skills/` 直下 — OpenCode の native skill surface
  （`.agents/skills` 等）には載らないが `discovery.rs` の
  `cwd/skills` root では発見される配置）
- 環境変数: `SKILL_GRAPH_INJECT_PATHS=1`、
  `SKILL_GRAPH_EVENT_LOG=/tmp/sg-oc-events.jsonl`

## 結果

prompt「Convert app/data.tsv into app/out2.csv using semicolon as
the delimiter.」に対し:

1. `recommendation` event: `recommended=[csv-formatter]`,
   `emitted=true, reason=recommended` — 推薦注入が model context に
   到達（#225 C09 の emitted 契約どおり）。
2. runtime transcript: `Skill "csv-formatter" failed / Unable to load
   skill`（native surface に無いことを確認）→ `Glob
   "**/csv-formatter/**"` → `Read skills/csv-formatter/SKILL.md`。
   注入された path 指示に従い SKILL.md を直接読み、タスクを完了。
3. `skill_load` event: `detection=file_read, tool=read,
   skill_name=csv-formatter` — 観測経路でも実ロードとして記録。

## 限界

- 注入テキスト自体（`name (path)` ラベル）は runtime が永続化しない
  ため、transcript には残らない。ラベル生成は
  `opencode-plugin.test.ts` の `recommendationLabel` テストで
  検証済みで、実経路では「注入到達（emitted:true）→ native 失敗 →
  filesystem 経由の SKILL.md read → file_read 検出」の一連を確認した。
- n=1 session・1 model・1 task。大規模 A/B の +233% をこの経路の
  保証値としては扱わない（README も同条件の観測値として表記）。
- `SKILL_GRAPH_INJECT_PATHS` は opt-in であり default adapter 経路の
  挙動ではない。有効化手順は `docs/install.md` に記載。
