#!/usr/bin/env bash
# scripts/test/check/plugin-bin.sh — regression tests for the strict/required
# modes of scripts/check/plugin/bin.sh (#447 / #411 review 7255686060):
# PLUGIN_BIN_REQUIRED=strict must reject 0/1/2/3 bundled binaries, not
# just partial non-empty sets, and PLUGIN_BIN_REQUIRED=1 must still
# reject an empty payload while accepting partial sets.
set -euo pipefail
cd "$(dirname "$0")/../../.."
CHECK="$(pwd)/scripts/check/plugin/bin.sh"

fails=0
say() { printf '%s\n' "$*"; }
fail() { say "FAIL: $*"; fails=$((fails + 1)); }
ok() { say "ok: $*"; }

work="$(mktemp -d "${TMPDIR:-/tmp}/sg-bin-check.XXXXXX")"
trap 'rm -rf "$work"' EXIT

sha() { # $1=file
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

# A payload dir needs an executable shim (any valid shell script) plus
# optional skill-graph-<target> binaries and a matching SHA256SUMS.
mkpayload() { # $1=dir $2=name...
  mkdir -p "$1"
  printf '#!/bin/sh\nexit 0\n' > "$1/skill-graph"
  chmod +x "$1/skill-graph"
  : > "$1/SHA256SUMS"
  for name in "${@:2}"; do
    printf 'binary-%s\n' "$name" > "$1/skill-graph-$name"
    chmod +x "$1/skill-graph-$name"
    printf '%s  skill-graph-%s\n' "$(sha "$1/skill-graph-$name")" "$name" >> "$1/SHA256SUMS"
  done
}

run() { # $1=expected-exit(0|1|- for unset) $2=REQUIRED $3=payload-dir $4=label
  set +e
  if [ "$2" = "-" ]; then
    out=$(PLUGIN_BIN_DIR="$3" bash "$CHECK" 2>&1)
  else
    out=$(PLUGIN_BIN_DIR="$3" PLUGIN_BIN_REQUIRED="$2" bash "$CHECK" 2>&1)
  fi
  rc=$?
  set -e
  if [ "$rc" -eq "$1" ]; then ok "$4"; else fail "$4 (rc=$rc want=$1): $out"; fi
}

ALL="linux-x64 linux-arm64 darwin-x64 darwin-arm64"

mkpayload "$work/empty"
run 1 strict "$work/empty" "strict rejects empty payload"
run 1 1 "$work/empty" "REQUIRED=1 rejects empty payload"
run 0 - "$work/empty" "unset REQUIRED tolerates empty payload"

i=0
for n in 1 2 3; do
  names=()
  i=0
  for name in $ALL; do
    i=$((i + 1))
    [ "$i" -le "$n" ] && names+=("$name")
  done
  mkpayload "$work/sub$n" "${names[@]}"
  run 1 strict "$work/sub$n" "strict rejects $n-binary subset"
  run 0 1 "$work/sub$n" "REQUIRED=1 accepts $n-binary subset"
done

mkpayload "$work/full" $ALL
run 0 strict "$work/full" "strict accepts the exact 4-platform set"

say "done ($fails failure(s))"
[ "$fails" -eq 0 ]
