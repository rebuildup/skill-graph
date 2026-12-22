#!/usr/bin/env bash
# test/plugin-shim.sh — resolution-contract tests for the Agent
# Plugins shim plugins/skill-graph/bin/skill-graph (#398 review):
# explicit override first, bundled platform binary preferred over
# PATH, PATH only as fallback, plugin roots with spaces, self-skip,
# and fail-open exit 127.
set -euo pipefail
cd "$(dirname "$0")/../.."
SHIM="$(pwd)/plugins/skill-graph/bin/skill-graph"

fails=0
say() { printf '%s\n' "$*"; }
fail() { say "FAIL: $*"; fails=$((fails + 1)); }
ok() { say "ok: $*"; }

work="$(mktemp -d "${TMPDIR:-/tmp}/sg-shim-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT

# Fake "binaries" are shell scripts printing a marker — the shim execs
# whatever resolves, so markers identify the winner.
mkbin() { # $1=path $2=marker
  mkdir -p "$(dirname "$1")"
  printf '#!/bin/sh\necho "%s"\n' "$2" > "$1"
  chmod +x "$1"
}

os_arch() {
  _os=$(uname -s); _arch=$(uname -m)
  case $_os in Linux) _os=linux ;; Darwin) _os=darwin ;; *) _os=other ;; esac
  case $_arch in x86_64|amd64) _arch=x64 ;; arm64|aarch64) _arch=arm64 ;; *) _arch=other ;; esac
  printf '%s-%s' "$_os" "$_arch"
}
TARGET="$(os_arch)"

# Fake plugin tree: <root>/bin/skill-graph (shim copy) +
# <root>/bin/skill-graph-<target> (bundled payload).
plugin_root="$work/plugin root"   # deliberately contains a space
mkdir -p "$plugin_root/bin"
cp "$SHIM" "$plugin_root/bin/skill-graph"
chmod +x "$plugin_root/bin/skill-graph"

# A PATH dir holding an OLD skill-graph (simulating a stale
# package-manager install) and a dir holding only the shim name.
path_dir="$work/pathbin"
mkdir -p "$path_dir"
mkbin "$path_dir/skill-graph" "path-0.5.0"

run_shim() { # env overrides via env(1)-style prefix args already exported
  env -u SKILL_GRAPH_BIN -u CLAUDE_PLUGIN_ROOT -u PLUGIN_ROOT \
      PATH="$path_dir:/usr/bin:/bin" \
      "$plugin_root/bin/skill-graph" --version 2>/dev/null || printf ''
}

echo "== bundled binary wins over stale PATH install =="
if [ "$TARGET" != "other-other" ]; then
  mkbin "$plugin_root/bin/skill-graph-$TARGET" "bundled-0.6.0"
  out="$(run_shim)"
  [ "$out" = "bundled-0.6.0" ] \
    && ok "bundled preferred over PATH" \
    || fail "expected bundled-0.6.0, got: $out"
else
  say "skip: unsupported os/arch for bundled test"
fi

echo "== SKILL_GRAPH_BIN override beats bundled =="
mkbin "$work/override-bin" "override-9.9.9"
out="$(env -u CLAUDE_PLUGIN_ROOT -u PLUGIN_ROOT \
    SKILL_GRAPH_BIN="$work/override-bin" \
    PATH="$path_dir:/usr/bin:/bin" \
    "$plugin_root/bin/skill-graph" --version 2>/dev/null || printf '')"
[ "$out" = "override-9.9.9" ] \
  && ok "explicit override first" \
  || fail "expected override-9.9.9, got: $out"

echo "== PATH fallback when no bundled binary matches =="
fake_plugin="$work/fake-plugin"
mkdir -p "$fake_plugin/bin"
cp "$SHIM" "$fake_plugin/bin/skill-graph"
chmod +x "$fake_plugin/bin/skill-graph"
out="$(env -u SKILL_GRAPH_BIN -u CLAUDE_PLUGIN_ROOT -u PLUGIN_ROOT \
    PATH="$path_dir:/usr/bin:/bin" \
    "$fake_plugin/bin/skill-graph" --version 2>/dev/null || printf '')"
[ "$out" = "path-0.5.0" ] \
  && ok "PATH fallback without bundled build" \
  || fail "expected path-0.5.0, got: $out"

echo "== CLAUDE_PLUGIN_ROOT with spaces resolves bundled =="
if [ "$TARGET" != "other-other" ]; then
  spaced="$work/ spaced root"
  mkdir -p "$spaced/bin"
  mkbin "$spaced/bin/skill-graph-$TARGET" "spaced-bundled"
  out="$(env -u SKILL_GRAPH_BIN -u PLUGIN_ROOT \
      CLAUDE_PLUGIN_ROOT="$spaced" \
      PATH="$path_dir:/usr/bin:/bin" \
      "$fake_plugin/bin/skill-graph" --version 2>/dev/null || printf '')"
  [ "$out" = "spaced-bundled" ] \
    && ok "space-containing plugin root resolves" \
    || fail "expected spaced-bundled, got: $out"
else
  say "skip: unsupported os/arch for spaced-root test"
fi

echo "== shim on PATH does not recurse; fails open 127 =="
shim_path_dir="$work/shimdir"
mkdir -p "$shim_path_dir"
cp "$SHIM" "$shim_path_dir/skill-graph"
chmod +x "$shim_path_dir/skill-graph"
set +e
out="$(env -u SKILL_GRAPH_BIN -u CLAUDE_PLUGIN_ROOT -u PLUGIN_ROOT \
    PATH="$shim_path_dir:/usr/bin:/bin" \
    skill-graph --version 2>&1)"
rc=$?
set -e
[ "$rc" -eq 127 ] \
  && ok "self-skip + fail-open exit 127" \
  || fail "expected exit 127, got rc=$rc out=$out"
printf '%s' "$out" | grep -q "no usable binary" \
  && ok "fail-open note on stderr" \
  || fail "missing fail-open note: $out"

if [ "$fails" -ne 0 ]; then
  say "plugin-shim tests: $fails failure(s)"
  exit 1
fi
say "plugin-shim tests: all cases pass"
