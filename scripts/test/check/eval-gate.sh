#!/usr/bin/env bash
# Regression tests for the evaluator threshold gate. A negative-case
# recommendation must fail even when forbidden_hits stays zero.
set -euo pipefail
cd "$(dirname "$0")/../../.."

tmp="$(mktemp -d "${TMPDIR:-/tmp}/skill-graph-eval-gate-test.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
fake_bin="$tmp/fake-skill-graph"

cat > "$fake_bin" <<'PY'
#!/usr/bin/env python3
import json, os, sys

with open(sys.argv[2], encoding="utf-8") as f:
    source = [json.loads(line) for line in f if line.strip()]
negative_seen = False
results = []
for case in source:
    is_negative = case.get("case_kind") == "negative"
    count = 0 if is_negative else 1
    if is_negative and os.environ.get("EVAL_GATE_TEST_NEGATIVE_HIT") and not negative_seen:
        count = 1
        negative_seen = True
    results.append({
        "id": case.get("id"),
        "case_kind": case.get("case_kind"),
        "recommended_count": count,
    })
summary = {
    "cases": len(results),
    "required_recall": 1.0,
    "required_recall_at3": 1.0,
    "forbidden_hits": 0,
}
print(json.dumps({"summary": summary, "cases": results}))
PY
chmod +x "$fake_bin"

bash scripts/check/eval-gate.sh "$fake_bin" evals/dataset/cases.jsonl
if EVAL_GATE_TEST_NEGATIVE_HIT=1 \
    bash scripts/check/eval-gate.sh "$fake_bin" evals/dataset/cases.jsonl \
    >"$tmp/negative-hit.log" 2>&1; then
  echo "test-eval-gate: a negative recommendation passed the gate" >&2
  exit 1
fi
if ! grep -q '^FAIL negative_abstention=5/6 abstained; matched_rows=6/6$' "$tmp/negative-hit.log"; then
  cat "$tmp/negative-hit.log" >&2
  echo "test-eval-gate: negative-case failure was not identified" >&2
  exit 1
fi

echo "test-eval-gate: OK"
