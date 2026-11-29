# skill-graph

導入済みの Agent Skills の中から、**いまのタスクに本当に必要な
スキルを見つけてエージェントに届ける**ランタイム非依存 CLI。
Claude Code / Codex / OpenCode で同じ仕組みが使え
（opt-in adapter）、runtime の native discovery が届かない
スキルも推薦経由でエージェントへ届けられる。
標準の Agent Skills 仕様は変更しない。

## 実測: +233% observed skill loads/session

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/readme/usage-effect-dark.svg">
    <img alt="+233% observed skill loads/session — ctrl 0.621 to treat 2.069 (Devin A/B, 58 tasks/arm, 116 sessions; simulated prompt-prefix conditions)" src="assets/readme/usage-effect-light.svg" width="880">
  </picture>
</p>

実ランタイム A/B 実験（Devin `swe-2-flash-medium`、同一 model・
同一タスク・同一 corpus、native surface 外 skillbank）で、推薦から
`SKILL.md` への実ロードが有意に増えた。主指標は native invocation
ではなく route-independent な **observed skill load**（既存
`SKILL.md` への read-like access、または native skill 呼出）で、
Devin export は tool output を保持しないため本文取得の成功までは
検証しない proxy 指標である。副指標は sessions with ≥1 load
32.8%→89.7%、required reach 36.5%→94.2%（McNemar p≈2.3e-10）。
runtime が既に全スキルを surface する環境では差が出ない
（OpenCode plugin on/off n=24/群で非有意）。ctrl は skillbank を
filesystem から探索し得たため baseline は skill-blind より有利側で
あり、この +233% はその条件下での観測値で、default adapter 経路の
改善率ではない。条件・分母・生データ・限界は
[OpenCode 記録](docs/evidence/2026-11-28-v050-usage-effect-ab.md)・
[Devin 小規模記録](docs/evidence/2026-11-29-v050-usage-effect-devin-ab.md)
・[Devin 大規模記録](docs/evidence/2026-11-29-v050-usage-effect-devin-ab-large.md)
・[surface 分析](docs/evidence/2026-11-28-v050-skill-surface-analysis.md)
を参照。

## 課題: スキルは入れたのに使われない

Agent Skills を導入しても、エージェントが「どのスキルが今回の
タスクに効くか」を自力で選べなければ、SKILL.md は読まれず眠る。
corpus が増えるほど選択は難しくなり、関係ないスキルを読んだり、
必要なスキルを見落としたりする。

skill-graph はこの選択を肩代わりする。プロンプトを受け取った時点で
関連スキルを推薦し、hook / plugin 経由でエージェントの文脈へ注入
する。エージェントは注入された候補から SKILL.md を実際に読み、
宣言された依存スキルも辿れる。

## 仕組み

```text
prompt → skill-graph recommend → additionalContext / system context
        → エージェントが SKILL.md を読む → skill_load を記録
        → 宣言依存を追加推薦
```

- **fail-open**: バイナリ不在・内部エラーでもセッションをブロック
  しない。壊れた hook が残っても runtime の通常動作は妨げない。
- **プライバシー**: prompt は SHA-256 hash のみ保存。会話本文・
  コマンド・tool response は永続化しない。
- **常駐しない**: デーモン・DB・インデックス・キャッシュを持たず、
  呼び出しごとのオンメモリ処理。レイテンシ p95 ≈ 17ms
  （500 skills、プロセス起動込み。詳細は
  [evidence](docs/evidence/2026-11-27-v050-readme-perf-eval.md)）。
- **推薦品質**: オフライン評価セットで required recall@3 = 54/54・
  forbidden hit 0・ネガティブケース全棄権（60 cases。
  実利用効果とは別指標として区別する）。

## Quick start

```bash
mise use -g github:rebuildup/skill-graph   # または brew / npm / cargo（詳細は docs/install.md）
skill-graph adapter enable claude-code      # codex / opencode も同様
skill-graph adapter status claude-code      # enabled を確認
```

`adapter enable` はランタイムの設定ファイル（Claude Code
`settings.json`、Codex `hooks.json`、OpenCode `opencode.json`）へ
hook/plugin を**絶対パスで冪等に追記**する。`adapter disable` で
追加分のみ除去できる。対応 OS・最低バージョン:
Linux x86_64/ARM64 (glibc 2.39+)・macOS 15+・WSL2。
Windows native は対象外。インストール手順・CLI リファレンス・
MCP 設定・adapter 詳細・プライバシー境界・既知の制限は
[docs/install.md](docs/install.md) にまとめた。

## Documents

- [docs/install.md](docs/install.md) — 導入・CLI・adapter・privacy・制限
- [docs/evidence/](docs/evidence/) — 性能・推薦品質・実利用効果の実測記録
- [docs/specs/](docs/specs/) — 仕様・評価枠組み・観測 pilot 計画
- [docs/adr/](docs/adr/) — 設計判断

開発者向け: `AGENTS.md`（開発契約）、品質ゲート `mise run check`。
