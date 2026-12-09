#!/usr/bin/env bash
# scripts/check/plugin/source-sync.sh — the OpenCode npm package vendors the
# plugin source byte-identically (#398). src/assets/opencode-plugin.ts
# is the single canonical implementation (embedded in the Rust binary
# via include_str!, type-checked by scripts/check/plugin/types.sh, contract-
# tested by opencode-plugin.test.ts); npm/skill-graph-opencode/index.ts
# must never drift from it.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"

canonical="$root/src/assets/opencode-plugin.ts"
vendored="$root/npm/skill-graph-opencode/index.ts"

[ -f "$canonical" ] || { echo "missing canonical plugin source: $canonical" >&2; exit 1; }
[ -f "$vendored" ] || { echo "missing vendored plugin copy: $vendored" >&2; exit 1; }

if ! cmp -s "$canonical" "$vendored"; then
  echo "DRIFT: $vendored differs from $canonical" >&2
  echo "re-vendor it (cp src/assets/opencode-plugin.ts npm/skill-graph-opencode/index.ts)" >&2
  exit 1
fi
echo "opencode plugin package is in sync with src/assets/opencode-plugin.ts"
