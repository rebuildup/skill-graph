#!/usr/bin/env bash
# README asset freshness gate (#357): the committed SVGs under
# assets/readme/ must equal a fresh gen-readme-assets.py run, and
# bench-eval.json's case count must match the eval dataset so the
# figure cannot silently drift from evals/dataset/cases.jsonl.
#
# bench-eval.json itself is NOT regenerated here: it is produced by
# `skill-graph bench` and embeds a nondeterministic elapsed_ms, so the
# dataset↔figure contract enforced here is the case count (the rest of
# the summary is covered by scripts/check-eval-gate.sh thresholds).
set -euo pipefail
cd "$(dirname "$0")/.."

python3 scripts/gen-readme-assets.py >/dev/null

if ! git diff --quiet -- assets/readme/; then
  echo "check-readme-assets: assets/readme/ is stale — run python3 scripts/gen-readme-assets.py and commit the result" >&2
  git diff --stat -- assets/readme/ >&2
  exit 1
fi

expected="$(grep -c . evals/dataset/cases.jsonl)"
actual="$(python3 -c 'import json; print(json.load(open("assets/readme/data/bench-eval.json"))["summary"]["cases"])')"
if [ "$expected" != "$actual" ]; then
  echo "check-readme-assets: bench-eval.json summary.cases=$actual but evals/dataset/cases.jsonl has $expected cases" >&2
  echo "regenerate with: cargo run --quiet -- bench evals/dataset/cases.jsonl > assets/readme/data/bench-eval.json" >&2
  exit 1
fi

echo "check-readme-assets: OK"
