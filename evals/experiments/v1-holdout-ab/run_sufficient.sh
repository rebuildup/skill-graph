#!/usr/bin/env bash
# SUFFICIENT-condition opencode cells. Run only after the MISS matrix
# (run_matrix.sh) has fully exited so the global-config neutralization
# does not race.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
OUT="${OUT:-/tmp/sg-v1-holdout-ab/runs}"
mkdir -p "$OUT"
MODEL="${MODEL:-opencode-go/hy4-flash-free}"
BIN="${BIN:-$(cd "$HERE/../../.." && pwd)/target/release/skill-graph}"

# Wait for any in-flight opencode matrix workers to finish.
while pgrep -f "run.py --runtime opencode" >/dev/null; do sleep 60; done

python3 - <<'PY'
import sys
sys.path.insert(0, ".")
import run
if not run.neutralize_global_config():
    print("global opencode config absent; nothing to neutralize")
else:
    print("global opencode config neutralized for sufficient run")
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

for arm in treat ctrl; do
  python3 run.py --runtime opencode --condition sufficient --arm "$arm" \
    --tasks all --out "$OUT" --bin "$BIN" --model "$MODEL" \
    --keep-global-config > "$OUT/matrix-sufficient-$arm.log" 2>&1 &
done
wait
echo "sufficient matrix complete"
