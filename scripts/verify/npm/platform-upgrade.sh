#!/usr/bin/env bash
# Install the exact native npm artifact over the last public platform package,
# run it on its native runner, and roll back through npm's registry resolver.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
target="${1:?usage: scripts/verify/npm/platform-upgrade.sh <npm-target> <candidate.tgz> [previous-version]}"
candidate="${2:?usage: scripts/verify/npm/platform-upgrade.sh <npm-target> <candidate.tgz> [previous-version]}"
previous="${3:-0.5.0}"
[ -f "$candidate" ] || { echo "candidate npm artifact not found: $candidate" >&2; exit 1; }

package="@rebuildup/skill-graph-$target"
candidate="$(cd "$(dirname "$candidate")" && pwd)/$(basename "$candidate")"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/sg-npm-upgrade.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
prefix="$tmp/prefix"

npm install --prefix "$prefix" --no-audit --no-fund --ignore-scripts "$package@$previous"
old_bin="$prefix/node_modules/$package/bin/skill-graph"
[ -x "$old_bin" ] || { echo "registry package has no executable: $old_bin" >&2; exit 1; }
[ "$("$old_bin" --version)" = "skill-graph $previous" ] || {
  echo "registry package version does not run as $previous" >&2; exit 1; }
echo "PASS registry install $package@$previous"

npm install --prefix "$prefix" --no-audit --no-fund --ignore-scripts "$candidate"
candidate_bin="$prefix/node_modules/$package/bin/skill-graph"
candidate_version="$(node -e 'process.stdout.write(require(process.argv[1]).version)' \
  "$prefix/node_modules/$package/package.json")"
[ -x "$candidate_bin" ] && [ "$("$candidate_bin" --version)" = "skill-graph $candidate_version" ] || {
  echo "exact candidate npm payload failed to execute" >&2; exit 1; }
"$here/arch.sh" "$target" "$candidate_bin"
echo "PASS exact artifact upgrade $package@$previous -> $candidate_version"

npm install --prefix "$prefix" --no-audit --no-fund --ignore-scripts "$package@$previous"
[ "$(node -e 'process.stdout.write(require(process.argv[1]).version)' \
  "$prefix/node_modules/$package/package.json")" = "$previous" ] \
  && [ "$("$old_bin" --version)" = "skill-graph $previous" ] || {
  echo "npm registry rollback to $package@$previous failed" >&2; exit 1; }
echo "PASS registry rollback $package@$candidate_version -> $previous"
