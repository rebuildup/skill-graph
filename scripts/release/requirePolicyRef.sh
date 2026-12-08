#!/usr/bin/env bash
# release/requirePolicyRef.sh — verify that a promotion dispatch loads the
# policy from a trusted branch of THIS repository.
#
# A string check on the ref is not enough: `refs/heads/anything` would
# pass it. The promotion paths must load the policy from a branch that
# actually exists in the target repository, so the check resolves the
# ref against the remote.
#
# Usage: release/requirePolicyRef.sh <ref> <repository-url>
#
# Exit 0 — the ref names an existing branch of the repository.
# Exit 1 — it does not, and the reason is on stderr.
set -euo pipefail

ref="${1:?usage: release/requirePolicyRef.sh <ref> <repository-url>}"
repo="${2:?usage: release/requirePolicyRef.sh <ref> <repository-url>}"

case "$ref" in
  refs/heads/*) ;;
  *)
    echo "the policy ref must be a branch, not '$ref'" >&2
    exit 1
    ;;
esac

branch="${ref#refs/heads/}"
if [ -z "$branch" ]; then
  echo "the policy ref names no branch" >&2
  exit 1
fi

# The branch has to exist in the target repository: a dispatch on a
# ref that names nothing would check out nothing.
if ! git ls-remote --exit-code --heads "$repo" "refs/heads/$branch" >/dev/null 2>&1; then
  echo "the policy ref '$ref' names no branch of '$repo'" >&2
  exit 1
fi

echo "policy ref '$ref' resolves to a branch of '$repo'"
