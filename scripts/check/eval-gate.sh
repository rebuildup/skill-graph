#!/usr/bin/env bash
# Eval gate (#225 G04): run the release eval dataset through the
# packaged binary and enforce the thresholds declared in
# docs/specs/evaluation.md. A regression FAILS — the freeze path
# (artifact-verify.yml freeze-manifest job) and CI both call this, so
# an eval regression blocks promotion rather than being reported
# after the fact.
#
# Required release invariants:
#   - every dataset case ran exactly once and in order
#   - required_recall == 1.0
#   - required_recall_at3 == 1.0
#   - forbidden_hits == 0
#   - every negative case returned zero recommendations
# Precision/recall@5/elapsed are informational and intentionally NOT
# gated: they may legitimately move with ranking changes.
set -euo pipefail

bin="${1:-./target/release/skill-graph}"
dataset="${2:-evals/dataset/cases.jsonl}"
cd "$(dirname "$0")/../.."

[ -x "$bin" ] || { echo "eval-gate: binary not executable: $bin" >&2; exit 1; }
[ -f "$dataset" ] || { echo "eval-gate: dataset missing: $dataset" >&2; exit 1; }

read -r expected_cases expected_negative_cases < <(python3 - "$dataset" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as f:
    cases = [json.loads(line) for line in f if line.strip()]
print(len(cases), sum(case.get("case_kind") == "negative" for case in cases))
PY
)

benchmark_output="$(mktemp "${TMPDIR:-/tmp}/skill-graph-eval-gate.XXXXXX")"
trap 'rm -f "$benchmark_output"' EXIT
"$bin" bench "$dataset" > "$benchmark_output"

python3 - "$dataset" "$benchmark_output" "$expected_cases" "$expected_negative_cases" <<'PY'
import json, sys

dataset_path, output_path = sys.argv[1:3]
expected_cases = int(sys.argv[3])
expected_negative_cases = int(sys.argv[4])
with open(dataset_path, encoding="utf-8") as f:
    expected = [json.loads(line) for line in f if line.strip()]
with open(output_path, encoding="utf-8") as f:
    output = json.load(f)

summary = output.get("summary", {})
results = output.get("cases")
if not isinstance(results, list):
    results = []
expected_ids = [case.get("id") for case in expected]
result_ids = [case.get("id") for case in results if isinstance(case, dict)]
expected_negative_ids = [
    case.get("id") for case in expected if case.get("case_kind") == "negative"
]
negative_rows = [
    case for case in results
    if isinstance(case, dict) and case.get("case_kind") == "negative"
]
negative_ids = [case.get("id") for case in negative_rows]
abstained = sum(
    type(case.get("recommended_count")) is int and case["recommended_count"] == 0
    for case in negative_rows
)

checks = [
    (
        "cases",
        summary.get("cases") == expected_cases
        and len(results) == expected_cases
        and result_ids == expected_ids,
        f"summary={summary.get('cases')}; rows={len(results)}; expected={expected_cases}",
    ),
    ("required_recall", summary.get("required_recall") == 1.0, summary.get("required_recall")),
    (
        "required_recall_at3",
        summary.get("required_recall_at3") == 1.0,
        summary.get("required_recall_at3"),
    ),
    ("forbidden_hits", summary.get("forbidden_hits") == 0, summary.get("forbidden_hits")),
    (
        "negative_abstention",
        expected_negative_cases > 0
        and expected_negative_cases == len(expected_negative_ids)
        and negative_ids == expected_negative_ids
        and abstained == expected_negative_cases,
        f"{abstained}/{expected_negative_cases} abstained; matched_rows={len(negative_rows)}/{expected_negative_cases}",
    ),
]
failed = False
for name, ok, value in checks:
    print(("PASS" if ok else "FAIL"), f"{name}={value}")
    failed |= not ok
sys.exit(1 if failed else 0)
PY
