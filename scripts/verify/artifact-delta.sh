#!/usr/bin/env bash
# scripts/verify/artifact-delta.sh — compare two freeze manifests and report the
# exact artifact delta.
#
# The published v1.0.0 tag and its bytes are immutable. The corrected
# product carries fixes that landed after that tag, so its frozen
# artifacts differ. This script proves that difference instead of
# asserting it: the published manifest must NOT be usable to publish the
# corrected product, and the corrected manifest must carry the new
# bytes.
#
# Usage: scripts/verify/artifact-delta.sh <published-manifest.json> <candidate-manifest.json>
#
# Exit 0 — the delta is as declared (the corrected artifacts differ, and
#         the metapackage that carries no code is the only one that may
#         stay identical).
# Exit 1 — the delta does not hold.
set -euo pipefail

published="${1:?usage: scripts/verify/artifact-delta.sh <published-manifest.json> <candidate-manifest.json>}"
candidate="${2:?usage: scripts/verify/artifact-delta.sh <published-manifest.json> <candidate-manifest.json>}"

for f in "$published" "$candidate"; do
  [ -f "$f" ] || { echo "manifest not found: $f" >&2; exit 1; }
done

python3 - "$published" "$candidate" <<'PY'
import json, sys

pub = json.load(open(sys.argv[1]))
cur = json.load(open(sys.argv[2]))
pa, ca = pub["artifacts"], cur["artifacts"]

print("published : %s  run %s attempt %s" % (pub["head_sha"], pub["run_id"], pub["run_attempt"]))
print("candidate : %s  run %s attempt %s" % (cur["head_sha"], cur["run_id"], cur["run_attempt"]))
print()

same, diff = [], []
for name in sorted(set(pa) | set(ca)):
    a = pa.get(name, {}).get("sha256", "")
    b = ca.get(name, {}).get("sha256", "")
    (same if a == b else diff).append(name)
    print("%-52s %-4s %s / %s" % (name, "same" if a == b else "DIFF", a[:12] or "-", b[:12] or "-"))
print()

if pub["head_sha"] == cur["head_sha"]:
    print("FAIL: the published manifest and the candidate are the same subject")
    sys.exit(1)
if not diff:
    print("FAIL: the candidate carries the published bytes — the published manifest")
    print("      could still publish it, so the corrected product is not distinguished")
    sys.exit(1)

# An artifact the published manifest has and the candidate does not is
# not a difference: it is a gap, and a candidate with a gap has not been
# shown to carry the corrected bytes of the published set.
missing = sorted(n for n in pa if n not in ca)
if missing:
    print("FAIL: the candidate is missing %d artifact(s) the published manifest has:" % len(missing))
    for name in missing:
        print("      %s" % name)
    print("      a gap is not a difference — refusing")
    sys.exit(1)

# The metapackage carries no code of its own; every artifact that does
# carry code — the platform packages, the plugin package, the crate and
# the native release tarballs — must differ.
code_bearing = [n for n in diff if not n.endswith("-1.0.0.tgz") or "opencode" in n]
unchanged_code = [
    n for n, v in cur["artifacts"].items()
    if n in same and ("linux" in n or "darwin" in n or "crate" in n or "opencode" in n)
]
if unchanged_code:
    print("FAIL: these artifacts still carry the published bytes: %s" % ", ".join(unchanged_code))
    sys.exit(1)

print("%d of %d artifacts differ — the published manifest cannot publish the" % (len(diff), len(cur["artifacts"])))
print("corrected product, and the candidate's bytes are the ones to promote.")
PY
