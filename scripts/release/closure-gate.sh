#!/usr/bin/env bash
# release/closure-gate.sh — the pre-promotion gate for a FINAL release.
#
# The 2026-12-06 owner decision (#557) made "no outstanding work" a
# precondition of a final release: an open repository Issue, an
# unresolved substantive review, an unresolved known finding or an unmet
# G-gate condition blocks the promotion. The gate therefore DENIES on
# each of those, and it also denies when it cannot enumerate the state:
# "cannot prove clean" is not "clean".
#
# Every check is made against evidence that cannot be forged by a
# dispatch input:
#
#   * the approval is an OWNER-authored comment that binds the exact
#     candidate, the exact manifest digest and the exact proof revision
#     (scripts/release/gate-approval.py);
#   * the Issue and review-thread inventory is COMPLETE — every page, and
#     every pull request state (scripts/release/gate-inventory.py);
#   * the findings ledger and the proof index are validated on content,
#     not on a self-reported label (scripts/release/gate-evidence.py).
#
# Usage:
#   release/closure-gate.sh --candidate <sha> --manifest <freeze-manifest.json>
#                           --approval <issue-or-pr number>
#                           [--tag-commit <sha>] [--repo owner/name]
#                           [--findings <findings.json>] [--proof-index <path>]
#                           [--owner <login>] [--evidence-root <path>]
#
# Exit 0 — every condition holds.
# Exit 1 — at least one condition denies; the reason is on stderr.
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
# The gate runs the POLICY checkout's scripts, but the frozen artifact it
# verifies lives in the caller's workspace. A relative --manifest path
# therefore belongs to the caller's directory, not to the policy checkout.
invocation_dir="$(pwd)"
cd "$root"

candidate=""
manifest=""
approval_issue=""
tag_commit=""
repo="${SG_GATE_REPO:-rebuildup/skill-graph}"
owner="${SG_GATE_OWNER:-}"
scope="${SG_GATE_SCOPE:-final-release}"
proof_revision="${SG_GATE_PROOF_REVISION:-}"
# The evidence files belong to the candidate's tree: a relative path is
# resolved against the evidence root, an absolute one is used as given.
findings_rel="${SG_GATE_FINDINGS:-quality/release-findings.json}"
proof_index_rel="${SG_GATE_PROOF_INDEX:-docs/evidence/v1.0.0-proof-index.md}"
# The evidence describes the CANDIDATE, so it is read from the
# candidate's tree — not from whatever the policy checkout happens to
# hold. A policy checkout that is newer than the candidate could carry a
# literal the candidate does not have, and the candidate would be accepted
# without evidence; an older one could deny a candidate that has it. The
# promotion workflows check the candidate out and point this at it; the
# default keeps the policy checkout for callers that promote the
# candidate's own branch.
evidence_root="${SG_GATE_EVIDENCE_ROOT:-$root}"

# The proof REVISION the owner's approval names is the revision of the
# proof index on the policy ref — the branch the approval was written
# against — so it is read from the policy checkout, while the proof
# index's CONTENT is read from the candidate's tree.
abs_or_evidence() {
  case "$1" in
    /*) printf '%s\n' "$1" ;;
    *) printf '%s\n' "$evidence_root/$1" ;;
  esac
}
findings_file=""
proof_index=""

deny() { printf 'GATE DENY: %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
  case "$1" in
    --candidate) candidate="${2:-}"; shift 2 ;;
    --manifest) manifest="${2:-}"; shift 2 ;;
    --approval) approval_issue="${2:-}"; shift 2 ;;
    --tag-commit) tag_commit="${2:-}"; shift 2 ;;
    --repo) repo="${2:-}"; shift 2 ;;
    --findings) findings_file="${2:-}"; shift 2 ;;
    --proof-index) proof_index="${2:-}"; shift 2 ;;
    --owner) owner="${2:-}"; shift 2 ;;
    --scope) scope="${2:-}"; shift 2 ;;
    --proof-revision) proof_revision="${2:-}"; shift 2 ;;
    --evidence-root) evidence_root="${2:-}"; shift 2 ;;
    -h|--help) sed -n '2,32p' "$0"
      exit 0 ;;
    *) deny "unknown argument: $1" ;;
  esac
done

# Evidence paths bind AFTER argument parsing so --evidence-root actually
# redirects them into the candidate's tree; explicit --findings /
# --proof-index arguments still win.
findings_file="${findings_file:-$(abs_or_evidence "$findings_rel")}"
proof_index="${proof_index:-$(abs_or_evidence "$proof_index_rel")}"

# --- 1. candidate identity ------------------------------------------------
[ -n "$candidate" ] || deny "no candidate supplied (--candidate)"
case "$manifest" in
  /*) ;;
  *)
    if [ -f "$invocation_dir/$manifest" ]; then
      manifest="$invocation_dir/$manifest"
    fi
    ;;
esac
[ -f "$manifest" ] || deny "freeze manifest not found: $manifest"
manifest_sha="$(sha256sum "$manifest" | awk '{print $1}')" || \
  deny "freeze manifest is not readable: $manifest"
manifest_head="$(python3 - "$manifest" <<'PY'
import json, sys
m = json.load(open(sys.argv[1]))
print(m.get('head_sha', ''))
PY
)" || deny "freeze manifest is not valid JSON: $manifest"
[ -n "$manifest_head" ] || deny "freeze manifest carries no head_sha"
[ "$manifest_head" = "$candidate" ] || \
  deny "candidate $candidate does not match the manifest head_sha $manifest_head"
if [ -n "$tag_commit" ]; then
  [ "$tag_commit" = "$candidate" ] || \
    deny "tag commit $tag_commit does not match the candidate $candidate"
fi
printf 'gate: candidate %s matches the manifest and the tag\n' "$candidate"

# --- 2. the owner's approval ----------------------------------------------
# The approval is not a dispatch input: it must be an owner-authored
# comment that binds this exact candidate, manifest digest and proof
# revision. Missing, forged, stale or wrong-subject approvals all deny.
[ -n "$approval_issue" ] || deny "no approval reference supplied (--approval)"
approval_issue="${approval_issue#\#}"
if [ -z "$proof_revision" ]; then
  proof_rev="$(git log -1 --format=%H -- "$proof_index_rel" 2>/dev/null || printf '')"
else
  proof_rev="$proof_revision"
fi
[ -n "$proof_rev" ] || deny "cannot resolve the proof revision of $proof_index"
# The approval checker's own diagnostics are kept: "the approval could
# not be verified" without a reason hides a broken query behind a
# missing-approval message.
approval_err="$(mktemp)"
trap 'rm -f "$approval_err"' EXIT
if ! approval_json="$(python3 "$here/gate-approval.py" \
  --repo "$repo" --issue "$approval_issue" \
  --candidate "$candidate" --manifest-sha256 "$manifest_sha" \
  --proof "$proof_rev" --scope "$scope" ${owner:+--owner "$owner"} \
  2>"$approval_err")"; then
  detail="$(tr '\n' ' ' < "$approval_err" | sed 's/  */ /g')"
  reason="$(printf '%s' "$approval_json" | python3 -c "
import json, sys
try:
    print(json.load(sys.stdin).get('reason', ''))
except Exception:
    print('')
" 2>/dev/null || printf '')"
  deny "the approval could not be verified${reason:+: $reason}${detail:+ [$detail]}"
fi
if ! printf '%s' "$approval_json" | python3 -c "
import json, sys
data = json.load(sys.stdin)
sys.exit(0 if data.get('ok') else 1)
"; then
  reason="$(printf '%s' "$approval_json" | python3 -c "
import json, sys
print(json.load(sys.stdin).get('reason', 'the approval was not accepted'))
")"
  deny "$reason"
fi
printf 'gate: owner approval binds this candidate, manifest and proof revision\n'

if [ "$scope" != "final-release" ] && [ "$scope" != "authorized-recovery" ]; then
  deny "unknown scope: $scope"
fi
if [ "$scope" = "authorized-recovery" ]; then
  printf 'gate: scope authorized-recovery — the closure conditions do not gate a restoration of an already approved release\n'
  printf 'GATE PASS: candidate %s is cleared for the authorized recovery\n' "$candidate"
  exit 0
fi

# --- 3. the complete Issue and review-thread inventory --------------------
inventory="$(python3 "$here/gate-inventory.py" --repo "$repo" 2>/dev/null)" || \
  deny "the repository inventory could not be completed"
open_issues="$(printf '%s' "$inventory" | python3 -c "
import json, sys
print(len(json.load(sys.stdin).get('open_issues', [])))
")"
unresolved="$(printf '%s' "$inventory" | python3 -c "
import json, sys
data = json.load(sys.stdin)
print(len(data.get('unresolved_threads', [])) + len(data.get('outdated_threads', [])))
")"
[ "$open_issues" = "0" ] || {
  list="$(printf '%s' "$inventory" | python3 -c "
import json, sys
print(', '.join('#%s' % i['number'] for i in json.load(sys.stdin)['open_issues']))
")"
  deny "open repository Issues remain: $list"
}
[ "$unresolved" = "0" ] || {
  list="$(printf '%s' "$inventory" | python3 -c "
import json, sys
data = json.load(sys.stdin)
hits = data.get('unresolved_threads', []) + data.get('outdated_threads', [])
print('; '.join('#%s %s' % (h['pr'], h.get('path') or '?') for h in hits))
")"
  deny "unresolved review threads remain: $list"
}
printf 'gate: no open repository Issues and no unresolved review threads\n'

# --- 4. the findings ledger ----------------------------------------------
ledger_json="$(python3 "$here/gate-evidence.py" ledger \
  --findings "$findings_file" --candidate "$candidate" --repo-root "$evidence_root" 2>/dev/null)" || \
  deny "the findings ledger is not acceptable"
if ! printf '%s' "$ledger_json" | python3 -c "
import json, sys
data = json.load(sys.stdin)
sys.exit(0 if data.get('ok') else 1)
"; then
  reason="$(printf '%s' "$ledger_json" | python3 -c "
import json, sys
print(json.load(sys.stdin).get('reason', 'the findings ledger was not accepted'))
")"
  deny "$reason"
fi
printf 'gate: every known finding is resolved with a resolvable proof\n'

# --- 5. the G-gate evidence ------------------------------------------------
g_json="$(python3 "$here/gate-evidence.py" proof-index \
  --proof-index "$proof_index" --candidate "$candidate" --repo-root "$evidence_root" 2>/dev/null)" || \
  deny "the proof index is not acceptable"
if ! printf '%s' "$g_json" | python3 -c "
import json, sys
data = json.load(sys.stdin)
sys.exit(0 if data.get('ok') else 1)
"; then
  reason="$(printf '%s' "$g_json" | python3 -c "
import json, sys
print(json.load(sys.stdin).get('reason', 'the proof index was not accepted'))
")"
  deny "$reason"
fi
printf 'gate: G01-G08 carry enumerated statuses with resolvable evidence\n'

printf 'GATE PASS: candidate %s is clear for a final release\n' "$candidate"
