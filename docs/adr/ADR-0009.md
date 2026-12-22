# ADR-0009: skills tree 不変条件の検査ツールに Python を使う例外

Date: 2026-12-02
Status: accepted (issue #494)

## Context

`docs/development.md` は「新規 Python script は作らない。必要なら ADR で
例外理由を記録する」と規定する。PR #493 で追加した
`scripts/gen/skills-tree.py` はこの規定の例外に該当するため、理由を記録する。

skills tree の不変条件は次の 2 点である。

1. `.agents/skills/<name>/` が canonical copy で、agent 向け link dir
   （`skills/`、`.claude/skills/`、`.devin/skills/`）はそこへの symlink
   のみを含む。
2. ADR-0006 の `keywords:` frontmatter augmentation を committed copy が
   保持する。

`bunx skills` の update/ reinstall は copy 型 install で link 構造を
破壊しうるため（#492 で実際に発生）、check/apply で機械的に復元・検査
する必要がある。

## Decision

`scripts/gen/skills-tree.py` を Python で実装することを例外として認める。

- **shipped runtime ではない**: 本 script は開発者・CI が手動/`mise run
  check` から呼ぶ repo tooling であり、配布物・plugin・CLI の実行経路に
  入らない。Python 依存が製品の対応 OS / runtime 契約へ影響しない。
- **frontmatter の構造的編集**: `keywords:` block の検出・挿入・比較は
  YAML parser なしの行ベース処理で十分だが、symlink 種別判定
  （`is_symlink`/`readlink`/dangling）・quarantine への移動・timestamp
  付き退避を shell で正確に書くと fragile になる。
- **Rust 化は過剰**: check 1 回あたりの実行頻度は `mise run check` と
  skills 操作後のみで、cargo build 済みバイナリを介する必然性がない。
  開発機の python3 は既に他の repo script（eval harness 等）でも前提。

## Consequences

- `mise run check` が本 script を呼ぶ限り、Python 3 が dev 環境の前提に
  なる。CI では既に Python 前提の step があるため追加の環境依存はない。
- 将来 skills 管理を `bunx skills` 側の機能（symlink install mode 等）で
  代替できるようになった場合、本 script と ADR をまとめて撤去する。
- link dir の stray entry（期待されない file/symlink/dir）も `check` が
  検出し、`apply` が quarantine へ退避する（#494 で不変条件を完全化）。
