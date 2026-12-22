#!/usr/bin/env bash
# Remaining opencode cells: miss/ctrl (resumed) + both sufficient cells.
# Waits for the in-flight miss/treat cell, then neutralizes the global
# opencode config ONCE for all three cells and restores on exit.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
cd "$HERE"
OUT="${OUT:-/tmp/sg-v1-holdout-ab/runs}"
mkdir -p "$OUT"
MODEL="${MODEL:-opencode-go/hy4-flash-free}"
BIN="${BIN:-$(cd "$HERE/../../.." && pwd)/target/release/skill-graph}"

while pgrep -f "run.py --runtime opencode" >/dev/null; do sleep 60; done

python3 - <<'PY'
import sys
sys.path.insert(0, ".")
import run
if not run.neutralize_global_config():
    print("global opencode config absent; nothing to neutralize")
else:
    print("global opencode config neutralized for remaining cells")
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

for cell in "miss ctrl" "sufficient treat" "sufficient ctrl"; do
  set -- $cell
  python3 run.py --runtime opencode --condition "$1" --arm "$2" \
    --tasks all --out "$OUT" --bin "$BIN" --model "$MODEL" \
    --keep-global-config > "$OUT/matrix-$1-$2.log" 2>&1 &
done
wait
echo "remaining opencode cells complete"
