#!/usr/bin/env bash
# test/publish-crate.sh — end-to-end tests for scripts/release/publish-crate.sh
# against a stub `cargo` and a stub `curl` that simulate crates.io on
# the filesystem.
#
# Proves the publish decision path REJECTS what it must: divergent
# already-published bytes, an unreachable registry, a pre-publish digest
# mismatch and a failed publish — and ACCEPTS the identical skip path and
# the fresh publish path.
#
# The crate under test is a scratch package, so the suite never depends
# on the release tree being clean or on the repository's own crate.
set -euo pipefail
cd "$(dirname "$0")/../../.."
PUB="${PUB:-$(pwd)/scripts/release/publish-crate.sh}"

fails=0
say() { printf '%s\n' "$*"; }
fail() { say "FAIL: $*"; fails=$((fails + 1)); }
ok() { say "ok: $*"; }

work="$(mktemp -d "${TMPDIR:-/tmp}/sg-crate-publish-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/bin" "$work/registry/published" "$work/actions" "$work/pkg/src"

# --- the crate under test ------------------------------------------------
cat > "$work/pkg/Cargo.toml" <<'TOML'
[package]
name = "skill-graph"
version = "9.9.9"
edition = "2021"

[lib]
path = "src/lib.rs"
TOML
printf 'pub fn probe() {}\n' > "$work/pkg/src/lib.rs"

export FAKE_CRATES_ROOT="$work/registry"
export FAKE_CRATES_ACTIONS="$work/actions"

# --- stub cargo -----------------------------------------------------------
# `cargo package --locked` writes deterministic bytes to the packaged
# path; `cargo publish --locked` copies those bytes into the fake
# registry and records the action. The stub never touches the network.
cat > "$work/bin/cargo" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
root="${FAKE_CRATES_ROOT:?}"
name="$(grep -m1 '^name' Cargo.toml | sed -E 's/^name = "([^"]+)".*/\1/')"
vers="$(grep -m1 '^version' Cargo.toml | sed -E 's/^version = "([^"]+)".*/\1/')"
case "${1:-}" in
  package)
    mkdir -p target/package
    printf 'fake-crate-bytes:%s:%s\n' "$name" "$vers" > "target/package/${name}-${vers}.crate"
    echo "Packaged ${name} v${vers}"
    ;;
  publish)
    src="target/package/${name}-${vers}.crate"
    [ -f "$src" ] || { echo "stub cargo: nothing packaged" >&2; exit 1; }
    if [ "${FAKE_CARGO_PUBLISH_FAIL:-0}" = "1" ]; then
      echo "stub cargo: simulated publish failure" >&2
      exit 1
    fi
    mkdir -p "$root/published"
    cp "$src" "$root/published/${name}-${vers}.crate"
    echo "publish" >> "${FAKE_CRATES_ACTIONS:?}/log"
    ;;
  *)
    echo "stub cargo: unsupported command ${1:-}" >&2; exit 2 ;;
esac
SH
chmod +x "$work/bin/cargo"

# --- stub curl -----------------------------------------------------------
# A CDN request serves the published bytes (404 when absent); anything
# else is the version lookup, answered from the fake registry state.
cat > "$work/bin/curl" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
root="${FAKE_CRATES_ROOT:?}"
url=""; out=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="${2:-}"; shift 2 ;;
    -d) shift 2 ;;
    -H) shift 2 ;;
    -w) shift 2 ;;
    -sS) shift ;;
    --*) shift ;;
    *) url="$1"; shift ;;
  esac
done
# A version lookup ends in /crates/<name>/<version>; a CDN request
# ends in the artifact file name. Both map to the same file.
if printf '%s' "$url" | grep -qE '\.crate$'; then
  file="$(printf '%s' "$url" | sed -E 's|.*/([^/]+)$|\1|')"
elif printf '%s' "$url" | grep -qE '/crates/[^/]+/[^/]+$'; then
  n="$(printf '%s' "$url" | sed -E 's|.*/crates/([^/]+)/[^/]+$|\1|')"
  v="$(printf '%s' "$url" | sed -E 's|.*/crates/[^/]+/([^/]+)$|\1|')"
  file="$n-$v.crate"
else
  file="$(printf '%s' "$url" | sed -E 's|.*/([^/]+)$|\1|')"
fi
published="$root/published/$file"
case "$url" in
  *.crate)
    if [ ! -f "$published" ]; then
      echo "stub curl: 404 not found" >&2
      exit 22
    fi
    if [ -n "$out" ] && [ "$out" != "/dev/null" ]; then cp "$published" "$out"; fi
    ;;
  *)
    if [ "${FAKE_CRATES_MODE:-ok}" = "error" ]; then
      code=500
    elif [ -f "$published" ]; then
      code=200
    else
      code=404
    fi
    printf '%s' "$code"
    ;;
esac
SH
chmod +x "$work/bin/curl"

export PATH="$work/bin:$PATH"
export SKILL_GRAPH_CRATES_API="https://crates.example/api/v1"
export SKILL_GRAPH_CRATES_CDN="https://crates.example/crates"

VER="9.9.9"
ART="skill-graph-$VER.crate"

# The stub cargo's package output IS the approved artifact in this
# harness — its digest is what the script must prove and publish.
(cd "$work/pkg" && cargo package --locked >/dev/null)
approved="$(sha256sum "$work/pkg/target/package/$ART" | awk '{print $1}')"
say "approved digest under test: $approved"

run_pub() { "$PUB" "$1" "$VER" "$work/pkg"; }

# --- case 1: fresh publish ----------------------------------------------
rm -f "$FAKE_CRATES_ROOT/published/$ART"
: > "$FAKE_CRATES_ACTIONS/log"
if out="$(run_pub "$approved" 2>&1)"; then
  if grep -qx publish "$FAKE_CRATES_ACTIONS/log"; then
    ok "fresh publish path publishes the approved bytes"
  else
    fail "fresh publish path did not publish"
  fi
  if [ "$(sha256sum "$FAKE_CRATES_ROOT/published/$ART" | awk '{print $1}')" = "$approved" ]; then
    ok "registry holds the approved bytes after publish"
  else
    fail "registry bytes differ from the approved digest after publish"
  fi
else
  fail "fresh publish path failed: $out"
fi

# --- case 2: already published, identical bytes -> skip ------------------
: > "$FAKE_CRATES_ACTIONS/log"
if out="$(run_pub "$approved" 2>&1)"; then
  if [ ! -s "$FAKE_CRATES_ACTIONS/log" ]; then
    ok "identical already-published bytes take the skip path without publishing"
  else
    fail "identical already-published bytes still published"
  fi
else
  fail "identical already-published bytes failed: $out"
fi

# --- case 3: already published, divergent bytes -> refuse ---------------
printf 'divergent\n' > "$FAKE_CRATES_ROOT/published/$ART"
: > "$FAKE_CRATES_ACTIONS/log"
if out="$(run_pub "$approved" 2>&1)"; then
  fail "divergent published bytes were accepted: $out"
else
  if [ ! -s "$FAKE_CRATES_ACTIONS/log" ]; then
    ok "divergent published bytes are refused without publishing"
  else
    fail "divergent published bytes still published"
  fi
fi

# --- case 4: unreachable registry -> refuse ------------------------------
rm -f "$FAKE_CRATES_ROOT/published/$ART"
: > "$FAKE_CRATES_ACTIONS/log"
if out="$(FAKE_CRATES_MODE=error run_pub "$approved" 2>&1)"; then
  fail "unreachable registry was treated as publishable: $out"
else
  if [ ! -s "$FAKE_CRATES_ACTIONS/log" ]; then
    ok "unreachable registry refuses to publish"
  else
    fail "unreachable registry still published"
  fi
fi

# --- case 5: approved digest != local pack -> refuse before publish ------
rm -f "$FAKE_CRATES_ROOT/published/$ART"
: > "$FAKE_CRATES_ACTIONS/log"
bogus="$(printf '%064d' 0)"
if out="$(run_pub "$bogus" 2>&1)"; then
  fail "a digest mismatch was accepted: $out"
else
  if [ ! -s "$FAKE_CRATES_ACTIONS/log" ]; then
    ok "pre-publish digest mismatch refuses before any publish"
  else
    fail "pre-publish digest mismatch still published"
  fi
fi

# --- case 6: failed publish -> non-zero exit -----------------------------
: > "$FAKE_CRATES_ACTIONS/log"
if out="$(FAKE_CARGO_PUBLISH_FAIL=1 run_pub "$approved" 2>&1)"; then
  fail "a failed publish was reported as success: $out"
else
  ok "a failed publish exits non-zero"
fi

rm -f "$FAKE_CRATES_ROOT/published/$ART"
say ""
if [ "$fails" -eq 0 ]; then
  say "release/publish-crate.sh: all checks passed"
  exit 0
fi
say "release/publish-crate.sh: $fails check(s) failed"
exit 1
