#!/usr/bin/env bash
# scripts/verify/crate-artifact.sh — PRE-PUBLISH crate identity check (#225
# A07/A08).
#
# crates.io accepts exactly one upload per version and never allows
# re-publishing the same version, so byte identity must be proven
# BEFORE `cargo publish` runs — a post-publish mismatch cannot be
# fixed by republishing. `cargo package` is byte-deterministic
# (normalized tar ordering/mtimes; verified empirically), so the
# .crate produced here is the same file `cargo publish` will upload
# from this clean checkout.
#
# Usage: scripts/verify/crate-artifact.sh <expected-sha256> [package-dir]
#   expected-sha256 is the crates-channel digest recorded in the
#   approved freeze-manifest.json for this release.
#   package-dir is the crate to pack (default: this repository). It lets
#   the publish path be exercised against a scratch crate without
#   touching the release tree.
#
# Run from a CLEAN checkout of the tagged commit, immediately before
# `cargo publish`.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
pkg="${2:-$root}"
[ -d "$pkg" ] || { echo "package directory not found: $pkg" >&2; exit 1; }
cd "$pkg"

want="${1:?usage: scripts/verify/crate-artifact.sh <expected-sha256> [package-dir]}"
[[ "$want" =~ ^[0-9a-f]{64}$ ]] || { echo "bad sha256: $want" >&2; exit 1; }

name="$(grep -m1 '^name' Cargo.toml | sed -E 's/^name = "([^"]+)".*/\1/')"
vers="$(grep -m1 '^version' Cargo.toml | sed -E 's/^version = "([^"]+)".*/\1/')"
[ -n "$name" ] && [ -n "$vers" ] || { echo "cannot resolve crate name/version" >&2; exit 1; }

# The packaged bytes must correspond to the committed tree: cargo
# package ships WORKING TREE content under the Cargo.toml `include`
# whitelist, so reject tracked modifications and untracked files
# under packaged paths — other untracked files cannot enter the
# .crate.
#
# The check applies to a package directory inside a git work tree. A
# scratch crate outside one has no committed tree to diverge from, and
# the digest comparison below is what proves its bytes.
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  tracked_dirty="$(git status --porcelain | grep -v '^??' || true)"
  # NOTE: no --exclude-standard — a GITIGNORED untracked file under a
  # packaged path (e.g. src/**/*.log) can still enter the .crate via the
  # `include` whitelist, so it must be rejected too (#363).
  untracked_pkg="$(git ls-files --others -- src contracts Cargo.toml LICENSE README.md || true)"
  if [ -n "$tracked_dirty" ] || [ -n "$untracked_pkg" ]; then
    echo "working tree differs from HEAD under packaged paths —" >&2
    echo "the .crate would not match the release commit." >&2
    printf '%s\n' "$tracked_dirty" "$untracked_pkg" >&2
    exit 1
  fi
fi

cargo package --locked >/dev/null
crate="target/package/${name}-${vers}.crate"
[ -f "$crate" ] || { echo "missing $crate" >&2; exit 1; }

got="$(sha256sum "$crate" 2>/dev/null | awk '{print $1}' \
  || shasum -a 256 "$crate" | awk '{print $1}')"
if [ "$got" != "$want" ]; then
  echo "CRATE DIGEST MISMATCH before publish" >&2
  echo "  local cargo package : $got" >&2
  echo "  approved manifest   : $want" >&2
  echo "the bytes cargo publish would upload differ from the" >&2
  echo "freeze-verified artifact — DO NOT PUBLISH." >&2
  exit 1
fi
echo "PASS: local crate == approved freeze digest ($got)"
echo "safe to run: cargo publish --locked"
