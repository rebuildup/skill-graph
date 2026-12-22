#!/usr/bin/env bash
# Run the full pre-registered opencode matrix (condition x arm x all tasks).
# Neutralizes ~/.config/opencode/opencode.json ONCE for the whole matrix so
# parallel workers cannot race on the rename; restores on exit.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
OUT="${OUT:-/tmp/sg-v1-holdout-ab/runs}"
mkdir -p "$OUT"
MODEL="${MODEL:-opencode-go/hy4-flash-free}"
BIN="${BIN:-$(cd "$HERE/../../.." && pwd)/target/release/skill-graph}"

python3 - <<'PY'
import sys
sys.path.insert(0, ".")
import run
if not run.neutralize_global_config():
    print("global opencode config absent; nothing to neutralize")
else:
    print("global opencode config neutralized for matrix run")
PY

restore() {
  python3 - <<'PY'
import sys
sys.path.insert(0, ".")
import run
run.restore_global_config()
print("global opencode config restored")
PY
}
trap restore EXIT

for cell in "miss treat" "miss ctrl" "sufficient treat" "sufficient ctrl"; do
  set -- $cell
  python3 run.py --runtime opencode --condition "$1" --arm "$2" \
    --tasks all --out "$OUT" --bin "$BIN" --model "$MODEL" \
    --keep-global-config > "$OUT/matrix-$1-$2.log" 2>&1 &
done
wait
echo "matrix complete"
