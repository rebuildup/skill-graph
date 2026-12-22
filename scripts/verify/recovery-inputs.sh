#!/usr/bin/env bash
# verify/recovery-inputs.sh — preflight a registry recovery WITHOUT
# publishing anything.
#
# The recovery publishes an already approved release: the artifacts come
# from its freeze run, and their digests must still verify against the
# approved manifest. This checks that before any publish is dispatched,
# so an expired artifact set, a moved tag or a re-run freeze is found
# here rather than half-way through a publication.
#
# Every value the check compares against comes from the approved record
# (quality/release-recovery.json), which is under version control. The
# manifest downloaded from the release is never its own authority: a
# manifest replaced together with its artifacts would otherwise verify
# against itself and pass, and the preflight's PASS would be read as
# the owner's approval.
#
# The check is fail-closed. A missing worktree, a failing `cargo package`
# and a missing crate artifact are failures, not reasons to skip the
# comparison.
#
# Usage: verify/recovery-inputs.sh [--record PATH] [--tag TAG] [--repo PATH]
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
record="$root/quality/release-recovery.json"
repo="$root"
tag=""

while [ $# -gt 0 ]; do
  case "$1" in
    --record) record="${2:?--record needs a path}"; shift 2 ;;
    --tag) tag="${2:?--tag needs a value}"; shift 2 ;;
    --repo) repo="${2:?--repo needs a path}"; shift 2 ;;
    -h | --help) sed -n '2,24p' "$0"
      exit 0 ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
  esac
done

work="$(mktemp -d "${TMPDIR:-/tmp}/sg-recovery-preflight.XXXXXX")"
trap 'rm -rf "$work"' EXIT

echo "== the approved record =="
[ -f "$record" ] || { echo "the approved record not found: $record" >&2; exit 1; }
python3 - "$record" "$tag" "$work/entry.json" <<'PY' || exit 1
import json, sys

path, tag, out = sys.argv[1], sys.argv[2], sys.argv[3]
data = json.load(open(path, encoding="utf-8"))
recs = data.get("recoveries")
if not isinstance(recs, list) or not recs:
    sys.exit("the approved record holds no recovery entry")
if tag:
    hits = [r for r in recs if r.get("tag") == tag]
    if not hits:
        sys.exit("the approved record has no entry for tag %s" % tag)
else:
    if len(recs) != 1:
        sys.exit(
            "the approved record holds %d entries — name one with --tag" % len(recs)
        )
    hits = recs
if len(hits) != 1:
    sys.exit("the approved record holds %d entries for the same tag" % len(hits))
entry = hits[0]
for key in (
    "id", "tag", "freeze_manifest_sha256", "run_id",
    "run_attempt", "head_sha", "crate_sha256",
):
    if not entry.get(key) and entry.get(key) != 0:
        sys.exit("the approved entry names no %s" % key)
json.dump(entry, open(out, "w", encoding="utf-8"))
print("  %s (%s)" % (entry["id"], entry["tag"]))
PY

field() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$work/entry.json" "$1"; }
approved_tag="$(field tag)"
approved_manifest="$(field freeze_manifest_sha256)"
approved_run="$(field run_id)"
approved_attempt="$(field run_attempt)"
approved_head="$(field head_sha)"
approved_crate="$(field crate_sha256)"
echo "  manifest $approved_manifest"
echo "  freeze run $approved_run attempt $approved_attempt, head $approved_head"
echo "  crate $approved_crate"

echo "== the tag =="
tag_sha="$(git -C "$repo" rev-parse "refs/tags/$approved_tag^{commit}" 2>/dev/null || printf '')"
[ -n "$tag_sha" ] || { echo "  tag $approved_tag does not resolve" >&2; exit 1; }
echo "  $approved_tag -> $tag_sha"
[ "$tag_sha" = "$approved_head" ] || {
  echo "  the tag no longer points at the approved commit" >&2
  echo "  tag $tag_sha, approved $approved_head" >&2
  exit 1; }

echo "== the published manifest =="
gh release download "$approved_tag" --pattern 'freeze-manifest.json' --dir "$work" >/dev/null
manifest="$work/freeze-manifest.json"
[ -f "$manifest" ] || { echo "  the release has no freeze-manifest.json" >&2; exit 1; }
got_manifest="$(sha256sum "$manifest" | awk '{print $1}')"
echo "  sha256 $got_manifest"
[ "$got_manifest" = "$approved_manifest" ] || {
  echo "  the published manifest is not the approved one" >&2
  echo "  downloaded $got_manifest, approved $approved_manifest" >&2
  exit 1; }

echo "== the manifest's own claims =="
for pair in "run_id:$approved_run" "run_attempt:$approved_attempt" "head_sha:$approved_head"; do
  key="${pair%%:*}"; want="${pair#*:}"
  got="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]])' "$manifest" "$key")"
  [ "$got" = "$want" ] || {
    echo "  the manifest's $key is $got, not the approved $want" >&2
    exit 1; }
done
echo "  the manifest names the approved run, attempt and head"

echo "== the freeze run =="
run_json="$(gh run view "$approved_run" --json status,conclusion,event,headSha,attempt 2>/dev/null || printf '')"
[ -n "$run_json" ] || { echo "  the freeze run is not readable" >&2; exit 1; }
status="$(printf '%s' "$run_json" | python3 -c 'import json,sys; r=json.load(sys.stdin); print("%s %s %s" % (r["status"], r["conclusion"], r["event"]))')"
head_sha="$(printf '%s' "$run_json" | python3 -c 'import json,sys; print(json.load(sys.stdin)["headSha"])')"
attempt="$(printf '%s' "$run_json" | python3 -c 'import json,sys; print(json.load(sys.stdin)["attempt"])')"
echo "  run $approved_run: $status, head $head_sha, attempt $attempt"
[ "$status" = "completed success push" ] || {
  echo "  the freeze run is not a completed, successful push run" >&2
  exit 1; }
[ "$head_sha" = "$approved_head" ] || {
  echo "  the run's head is $head_sha, not the approved $approved_head" >&2
  exit 1; }
[ "$attempt" = "$approved_attempt" ] || {
  echo "  the run has been re-run: its current attempt is $attempt, not the approved $approved_attempt" >&2
  exit 1; }

echo "== the frozen artifacts =="
gh run download "$approved_run" --dir "$work/frozen" >/dev/null
python3 "$here/freeze-manifest.py" "$manifest" \
  --run-id "$approved_run" --run-attempt "$approved_attempt" \
  --head-sha "$approved_head" --event push \
  --artifact-dir "$work/frozen" \
  --require-channel release --require-channel npm --require-channel npm-meta \
  --require-channel npm-opencode --require-channel crates

echo "== the crate the publish would produce =="
# The publish path proves the bytes cargo would upload equal the
# approved crate digest before it publishes anything.
# A real checkout, not an export: cargo embeds the VCS revision in the
# crate, so the bytes only match the approved digest when the tree
# carries its git metadata — which is what the publish job checks out.
# Every step here is required: a skipped comparison is a failure.
if ! git -C "$repo" worktree add --detach "$work/tree" "$approved_head" >/dev/null 2>&1; then
  echo "  the worktree for $approved_head could not be created" >&2
  exit 1
fi
if ! (cd "$work/tree" && cargo package --locked >/dev/null 2>&1); then
  echo "  cargo package failed in the worktree" >&2
  exit 1
fi
crate="$(ls "$work/tree/target/package/"*.crate 2>/dev/null | head -1 || printf '')"
[ -n "$crate" ] || { echo "  cargo package produced no crate" >&2; exit 1; }
got_crate="$(sha256sum "$crate" | awk '{print $1}')"
echo "  $got_crate"
[ "$got_crate" = "$approved_crate" ] || {
  echo "  the crate this tag would publish differs from the approved digest" >&2
  echo "  built $got_crate, approved $approved_crate" >&2
  exit 1; }
git -C "$repo" worktree remove --force "$work/tree" >/dev/null 2>&1 || printf 'warn: worktree cleanup failed\n' >&2

echo
echo "PASS: the recovery inputs are intact and verified against the approved record."
echo "Publishing still needs the owner's registry credentials and approval."
