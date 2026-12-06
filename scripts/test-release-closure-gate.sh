#!/usr/bin/env bash
# test-release-closure-gate.sh — prove the pre-promotion gate denies
# every counter-example, and passes a clean candidate.
#
# The gate is the #557 correction: it must fail closed. A stub `gh`
# supplies the repository state (open Issues, review threads, API
# failure) and a stub findings ledger and proof index supply the rest, so
# every denial is exercised without network access.
set -euo pipefail
cd "$(dirname "$0")/.."
GATE="${GATE:-$(pwd)/scripts/release-closure-gate.sh}"

fails=0
say() { printf '%s\n' "$*"; }
fail() { say "FAIL: $*"; fails=$((fails + 1)); }
ok() { say "ok: $*"; }

work="$(mktemp -d "${TMPDIR:-/tmp}/sg-gate-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/bin"
CANDIDATE="1111111111111111111111111111111111111111"
TAG_SHA="$CANDIDATE"

# --- fixtures ------------------------------------------------------------
cat > "$work/manifest.json" <<JSON
{"head_sha": "$CANDIDATE", "ref": "refs/heads/release-1-0-0", "run_id": 1, "run_attempt": 1}
JSON

cat > "$work/findings-clean.json" <<'JSON'
{"findings": [{"id": "X1", "status": "resolved", "proof": "docs/evidence/x.md"}]}
JSON

cat > "$work/findings-unresolved.json" <<'JSON'
{"findings": [{"id": "X1", "status": "unresolved", "proof": ""}]}
JSON

cat > "$work/findings-noproof.json" <<'JSON'
{"findings": [{"id": "X1", "status": "resolved", "proof": ""}]}
JSON

# A proof index whose G01..G08 are all PASS, and one with a gap.
g_index() { # $1=out $2=G01 status
  cat > "$1" <<EOF
# proof index

| ID | Status | Evidence |
|---|---|---|
| G01 / #1 | **$2** | x |
| G02 / #2 | **PASS** | x |
| G03 / #3 | **PASS (transport fallback)** | x |
| G04 / #4 | **PASS** | x |
| G05 / #5 | **PASS** | x |
| G06 / #6 | **PASS** | x |
| G07 / #7 | **PASS** | x |
| G08 / #8 | **PASS** | x |
EOF
}
g_index "$work/proof-pass.json" "PASS"
g_index "$work/proof-gap.json" "PARTIAL"

# --- stub gh -------------------------------------------------------------
# The stub answers the two queries the gate makes. The state comes from
# the environment so each case can set it.
cat > "$work/bin/gh" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
case "${1:-}" in
  issue)
    # gh issue list --repo R --state open --limit N --json number
    if [ "${GH_MODE:-ok}" = "api-down" ]; then
      echo "gh: API unavailable" >&2
      exit 1
    fi
    case "${GH_ISSUES:-none}" in
      none) echo '[]' ;;
      some) echo '[{"number":207},{"number":557}]' ;;
      *) echo 'not json' ;;
    esac
    ;;
  api)
    if [ "${GH_MODE:-ok}" = "api-down" ]; then
      echo "gh: API unavailable" >&2
      exit 1
    fi
    case "${GH_REVIEWS:-none}" in
      none) echo '{"data":{"repository":{"pullRequests":{"nodes":[]}}}}' ;;
      some) echo '{"data":{"repository":{"pullRequests":{"nodes":[{"number":491,"reviewThreads":{"nodes":[{"isResolved":false,"isOutdated":false,"path":"a.md","comments":[{"body":"x"}]}]}}]}}}}' ;;
      *) echo 'not json' ;;
    esac
    ;;
  *) echo "stub gh: unsupported $*" >&2; exit 2 ;;
esac
SH
chmod +x "$work/bin/gh"
export PATH="$work/bin:$PATH"

# --- the cases ------------------------------------------------------------
# gate_run <expect: pass|deny> <label> [extra args...]
gate_run() {
  local expect="$1" label="$2"; shift 2
  local out rc=0
  out="$("$GATE" --candidate "$CANDIDATE" --manifest "$work/manifest.json" \
        --approval "owner approval #557" --tag-commit "$TAG_SHA" \
        --findings "$work/findings-clean.json" \
        --proof-index "$work/proof-pass.json" "$@" 2>&1)" || rc=$?
  if [ "$expect" = "pass" ]; then
    if [ "$rc" -eq 0 ]; then ok "$label — allowed"; else fail "$label — denied: $out"; fi
  else
    if [ "$rc" -ne 0 ]; then
      ok "$label — denied: $(printf '%s' "$out" | grep -m1 'GATE DENY' | cut -c1-110)"
    else
      fail "$label — allowed but should have been denied"
    fi
  fi
}

export GH_ISSUES=none GH_REVIEWS=none GH_MODE=ok
gate_run pass "a clean candidate"

export GH_ISSUES=some
gate_run deny "an open repository Issue"
export GH_ISSUES=none

export GH_REVIEWS=some
gate_run deny "an unresolved review thread"
export GH_REVIEWS=none

export GH_MODE=api-down
gate_run deny "an unavailable API"
export GH_MODE=ok

gate_run deny "missing G-gate evidence" --proof-index "$work/proof-gap.json"
gate_run deny "an unresolved known finding" --findings "$work/findings-unresolved.json"
gate_run deny "a finding resolved without a proof" --findings "$work/findings-noproof.json"
gate_run deny "a missing approval" --approval ""
gate_run deny "a candidate that does not match the manifest" --candidate "2222222222222222222222222222222222222222"
gate_run deny "a tag commit that does not match the candidate" --tag-commit "3333333333333333333333333333333333333333"
gate_run deny "a missing findings ledger" --findings "$work/does-not-exist.json"
gate_run deny "a missing proof index" --proof-index "$work/does-not-exist.json"

# An unparsable API response is not "clean" either.
export GH_ISSUES=garbage
gate_run deny "an unusable issue query response"
export GH_ISSUES=none
export GH_REVIEWS=garbage
gate_run deny "an unusable review query response"
export GH_REVIEWS=none

say ""
if [ "$fails" -eq 0 ]; then
  say "release-closure-gate.sh: all checks passed"
  exit 0
fi
say "release-closure-gate.sh: $fails check(s) failed"
exit 1
