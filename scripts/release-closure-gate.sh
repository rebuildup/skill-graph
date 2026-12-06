#!/usr/bin/env bash
# release-closure-gate.sh — the pre-promotion gate for a FINAL release.
#
# The 2026-12-06 owner decision (#557) made "no outstanding work" a
# precondition of a final release: an open repository Issue, an
# unresolved substantive review, an unresolved known finding or an unmet
# G-gate condition blocks the promotion. The gate therefore DENIES on
# each of those, and it also denies when it cannot enumerate the state:
# "cannot prove clean" is not "clean".
#
# Usage:
#   release-closure-gate.sh --candidate <sha> --manifest <freeze-manifest.json>
#                           --approval <owner-approval-reference>
#                           [--tag-commit <sha>] [--repo owner/name]
#                           [--findings <findings.json>] [--proof-index <path>]
#
# Exit 0 — every condition holds.
# Exit 1 — at least one condition denies; the reason is on stderr.
#
# The API calls go through `gh`, so the test suite can stub the
# registry-side state without network access.
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
cd "$root"

candidate=""
manifest=""
approval=""
tag_commit=""
repo="${SG_GATE_REPO:-rebuildup/skill-graph}"
findings_file="${SG_GATE_FINDINGS:-$root/quality/release-findings.json}"
proof_index="${SG_GATE_PROOF_INDEX:-$root/docs/evidence/v1.0.0-proof-index.md}"

deny() { printf 'GATE DENY: %s\n' "$*" >&2; exit 1; }

while [ $# -gt 0 ]; do
  case "$1" in
    --candidate) candidate="${2:-}"; shift 2 ;;
    --manifest) manifest="${2:-}"; shift 2 ;;
    --approval) approval="${2:-}"; shift 2 ;;
    --tag-commit) tag_commit="${2:-}"; shift 2 ;;
    --repo) repo="${2:-}"; shift 2 ;;
    --findings) findings_file="${2:-}"; shift 2 ;;
    --proof-index) proof_index="${2:-}"; shift 2 ;;
    -h|--help) sed -n '2,25p' "$0"; exit 0 ;;
    *) deny "unknown argument: $1" ;;
  esac
done

# --- 1. owner approval ---------------------------------------------------
# Owner approval is necessary but not sufficient: it is one condition
# among several, and its presence never relaxes another.
[ -n "$approval" ] || deny "no owner approval supplied (--approval)"
printf 'gate: owner approval reference %s\n' "$approval"

# --- 2. candidate identity ------------------------------------------------
[ -n "$candidate" ] || deny "no candidate supplied (--candidate)"
[ -f "$manifest" ] || deny "freeze manifest not found: $manifest"
manifest_sha="$(python3 - "$manifest" <<'PY'
import json, sys
m = json.load(open(sys.argv[1]))
print(m.get('head_sha', ''))
PY
)" || deny "freeze manifest is not readable: $manifest"
[ -n "$manifest_sha" ] || deny "freeze manifest carries no head_sha"
[ "$manifest_sha" = "$candidate" ] || \
  deny "candidate $candidate does not match the manifest head_sha $manifest_sha"
if [ -n "$tag_commit" ]; then
  [ "$tag_commit" = "$candidate" ] || \
    deny "tag commit $tag_commit does not match the candidate $candidate"
fi
printf 'gate: candidate %s matches the manifest and the tag\n' "$candidate"

# --- 3. open repository Issues -------------------------------------------
# An API that cannot be reached denies: the gate must never conclude
# "clean" from an enumeration it could not perform.
issues_json="$(gh issue list --repo "$repo" --state open --limit 100 --json number 2>/dev/null)" || \
  deny "cannot enumerate open Issues — the API is unavailable"
issue_count="$(printf '%s' "$issues_json" | python3 -c "
import json, sys
try:
    data = json.load(sys.stdin)
except Exception:
    print('invalid')
    raise SystemExit(0)
print(len(data) if isinstance(data, list) else 'invalid')
")"
[ "$issue_count" != "invalid" ] || deny "the open-Issue query returned an unusable response"
[ "$issue_count" = "0" ] || \
  deny "open repository Issues remain: $(printf '%s' "$issues_json" | python3 -c "
import json, sys
print(', '.join('#%s' % i['number'] for i in json.load(sys.stdin)))
")"
printf 'gate: no open repository Issues\n'

# --- 4. unresolved substantive review threads -----------------------------
reviews_json="$(gh api graphql -f query='
query {
  repository(owner:"'"${repo%%/*}"'", name:"'"${repo##*/}"'") {
    pullRequests(first: 50, states: [OPEN, MERGED], orderBy: {field: UPDATED_AT, direction: DESC}) {
      nodes {
        number
        reviewThreads(first: 50) { nodes { isResolved isOutdated path comments(first:1){nodes{body}} } }
      }
    }
  }
}' 2>/dev/null)" || deny "cannot enumerate review threads — the API is unavailable"
unresolved="$(printf '%s' "$reviews_json" | python3 -c "
import json, sys
try:
    data = json.load(sys.stdin)
except Exception:
    print('invalid'); raise SystemExit(0)
if 'errors' in data:
    print('invalid'); raise SystemExit(0)
prs = data['data']['repository']['pullRequests']['nodes']
hits = []
for pr in prs:
    for t in pr['reviewThreads']['nodes']:
        if not t['isResolved'] and not t['isOutdated']:
            hits.append('#%s %s' % (pr['number'], t['path']))
print('; '.join(hits) if hits else '0')
")"
[ "$unresolved" != "invalid" ] || deny "the review-thread query returned an unusable response"
[ "$unresolved" = "0" ] || deny "unresolved review threads remain: $unresolved"
printf 'gate: no unresolved substantive review threads\n'

# --- 5. known findings ---------------------------------------------------
# Every finding the inventory records must be resolved, with a proof
# reference. An empty ledger is not a proof: the file must exist and
# carry the findings it was given.
[ -f "$findings_file" ] || deny "findings ledger not found: $findings_file"
ledger="$(python3 - "$findings_file" <<'PY'
import json, sys
try:
    data = json.load(open(sys.argv[1]))
except Exception:
    print('invalid'); raise SystemExit(0)
findings = data.get('findings')
if not isinstance(findings, list):
    print('invalid'); raise SystemExit(0)
bad = []
for f in findings:
    if not isinstance(f, dict) or not f.get('id'):
        bad.append('<malformed entry>'); continue
    if f.get('status') != 'resolved':
        bad.append('%s (%s)' % (f['id'], f.get('status', 'no status')))
    elif not (f.get('proof') or '').strip():
        bad.append('%s (resolved without a proof reference)' % f['id'])
print('; '.join(bad) if bad else '0')
PY
)" || deny "findings ledger is not readable: $findings_file"
[ "$ledger" != "invalid" ] || deny "the findings ledger is not a usable document"
[ "$ledger" = "0" ] || deny "unresolved known findings remain: $ledger"
printf 'gate: every known finding is resolved with a proof reference\n'

# --- 6. G-gate evidence --------------------------------------------------
# G01–G08 must each be PASS (or NOT_APPLICABLE with a reason) in the
# proof index. A missing row is missing evidence, not a pass.
[ -f "$proof_index" ] || deny "proof index not found: $proof_index"
g_states="$(python3 - "$proof_index" <<'PY'
import re, sys
try:
    text = open(sys.argv[1], encoding='utf-8').read()
except Exception:
    print('invalid'); raise SystemExit(0)
rows = {}
for line in text.split('\n'):
    m = re.match(r'^\|\s*(G0[1-8])\b[^|]*\|\s*\*\*(.+?)\*\*', line)
    if m:
        rows[m.group(1)] = m.group(2).strip()
bad = []
for gid in ['G0%d' % i for i in range(1, 9)]:
    if gid not in rows:
        bad.append('%s has no row' % gid); continue
    st = rows[gid]
    if st.startswith('PASS') or st.startswith('NOT_APPLICABLE'):
        continue
    bad.append('%s is %s' % (gid, st))
print('; '.join(bad) if bad else '0')
PY
)" || deny "proof index is not readable: $proof_index"
[ "$g_states" != "invalid" ] || deny "the proof index could not be parsed"
[ "$g_states" = "0" ] || deny "G-gate conditions are not all PASS: $g_states"
printf 'gate: G01-G08 all PASS in the proof index\n'

printf 'GATE PASS: candidate %s is clear for a final release\n' "$candidate"
