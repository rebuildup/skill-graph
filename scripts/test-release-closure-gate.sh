#!/usr/bin/env bash
# test-release-closure-gate.sh — prove the pre-promotion gate denies
# every counter-example, and passes a clean candidate.
#
# The gate is the #557 correction: it must fail closed. A stub `gh`
# supplies the repository state (open Issues, review threads, approval
# comments, pagination failures) and fixture files supply the findings
# ledger and the proof index, so every denial is exercised without
# network access.
#
# The second half of the suite proves the ACTUAL wiring: that every
# final-promotion entry point calls the gate, and that it runs from the
# current policy ref rather than from the frozen artifact checkout.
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
PROOF_REV="$(git log -1 --format=%H -- docs/evidence/v1.0.0-proof-index.md)"
MANIFEST="$work/manifest.json"
cat > "$MANIFEST" <<JSON
{"head_sha": "$CANDIDATE", "ref": "refs/heads/release-1-0-0", "run_id": 1, "run_attempt": 1}
JSON
MANIFEST_SHA="$(sha256sum "$MANIFEST" | awk '{print $1}')"

# --- the gh stub ---------------------------------------------------------
cat > "$work/bin/gh" <<'SH'
#!/usr/bin/env python3
import os, sys
sys.path.insert(0, os.environ["SG_GATE_STUB_DIR"])
import importlib.util
spec = importlib.util.spec_from_file_location(
    "ghstub", os.path.join(os.environ["SG_GATE_STUB_DIR"], "gh-stub-for-gate.py"))
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
sys.exit(mod.main())
SH
chmod +x "$work/bin/gh"
export SG_GATE_STUB_DIR="$(pwd)/scripts"
export PATH="$work/bin:$PATH"
export SG_GATE_OWNER=rebuildup

# --- the evidence fixtures ------------------------------------------------
cat > "$work/findings-clean.json" <<JSON
{"candidate": "$CANDIDATE",
 "findings": [{"id": "X1", "status": "resolved",
               "proof": "[evidence](docs/evidence/v1.0.0-proof-index.md)"}]}
JSON
cat > "$work/findings-empty.json" <<JSON
{"candidate": "$CANDIDATE", "findings": []}
JSON
cat > "$work/findings-unresolved.json" <<JSON
{"candidate": "$CANDIDATE",
 "findings": [{"id": "X1", "status": "unresolved", "proof": "[e](docs/evidence/v1.0.0-proof-index.md)"}]}
JSON
cat > "$work/findings-noproof.json" <<JSON
{"candidate": "$CANDIDATE", "findings": [{"id": "X1", "status": "resolved", "proof": ""}]}
JSON
cat > "$work/findings-fabricated.json" <<JSON
{"candidate": "$CANDIDATE",
 "findings": [{"id": "X1", "status": "resolved", "proof": "[e](docs/evidence/does-not-exist.md)"}]}
JSON
cat > "$work/findings-stale.json" <<JSON
{"candidate": "2222222222222222222222222222222222222222",
 "findings": [{"id": "X1", "status": "resolved", "proof": "[e](docs/evidence/v1.0.0-proof-index.md)"}]}
JSON
cat > "$work/findings-duplicate.json" <<JSON
{"candidate": "$CANDIDATE",
 "findings": [{"id": "X1", "status": "resolved", "proof": "[e](docs/evidence/v1.0.0-proof-index.md)"},
              {"id": "X1", "status": "resolved", "proof": "[e](docs/evidence/v1.0.0-proof-index.md)"}]}
JSON

proof_index() { # $1=out $2=G01 status $3=evidence cell
  cat > "$1" <<EOF
# proof index

| ID | Status | Evidence |
|---|---|---|
| G01 / #1 | **$2** | $3 |
| G02 / #2 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G03 / #3 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G04 / #4 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G05 / #5 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G06 / #6 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G07 / #7 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G08 / #8 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
EOF
}
proof_index "$work/proof-pass.json" "PASS" "[e](docs/evidence/v1.0.0-proof-index.md)"
proof_index "$work/proof-pending.json" "PENDING" "[e](docs/evidence/v1.0.0-proof-index.md)"
proof_index "$work/proof-na.json" "NOT_APPLICABLE" ""
proof_index "$work/proof-badlink.json" "PASS" "[e](no-such-file.md)"
proof_index "$work/proof-noreason.json" "PASS SOMETHING" "[e](docs/evidence/v1.0.0-proof-index.md)"
cat > "$work/proof-duplicate.json" <<'EOF'
# proof index

| ID | Status | Evidence |
|---|---|---|
| G01 / #1 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G01 / #1b | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G02 / #2 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G03 / #3 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G04 / #4 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G05 / #5 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G06 / #6 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G07 / #7 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
| G08 / #8 | **PASS** | [e](docs/evidence/v1.0.0-proof-index.md) |
EOF

approval() { # $1=login $2=candidate $3=manifest $4=proof $5=scope
  cat <<JSON
[{"author": {"login": "$1"},
  "body": "APPROVE\nscope: $5\ncandidate: $2\nmanifest: $3\nproof: $4\n"}]
JSON
}
export SG_GATE_APPROVALS="$(approval rebuildup "$CANDIDATE" "$MANIFEST_SHA" "$PROOF_REV" final-release)"

# --- the gate runner -----------------------------------------------------
gate_run() {
  local expect="$1" label="$2"; shift 2
  local out rc=0
  out="$("$GATE" --candidate "$CANDIDATE" --manifest "$MANIFEST" \
        --approval 1 --tag-commit "$CANDIDATE" \
        --proof-revision "$PROOF_REV" \
        --findings "$work/findings-clean.json" \
        --proof-index "$work/proof-pass.json" "$@" 2>&1)" || rc=$?
  if [ "$expect" = "pass" ]; then
    if [ "$rc" -eq 0 ]; then ok "$label — allowed"; else fail "$label — denied: $out"; fi
  else
    if [ "$rc" -ne 0 ]; then
      ok "$label — denied: $(printf '%s' "$out" | grep -m1 'GATE DENY' | cut -c1-96)"
    else
      fail "$label — allowed but should have been denied"
    fi
  fi
}

# --- 1. the clean candidate ----------------------------------------------
export SG_GATE_ISSUE_PAGES=1 SG_GATE_OPEN_ISSUES= SG_GATE_PR_PAGES=1 \
       SG_GATE_PRS=1 SG_GATE_THREAD_PAGES=1 SG_GATE_UNRESOLVED= SG_GATE_OUTDATED= \
       SG_GATE_FAIL= SG_GATE_COMMENT_PAGES=1
gate_run pass "a clean candidate"

# --- 2. the approval ------------------------------------------------------
export SG_GATE_APPROVALS="$(approval someone-else "$CANDIDATE" "$MANIFEST_SHA" "$PROOF_REV" final-release)"
gate_run deny "an approval by someone other than the owner"
export SG_GATE_APPROVALS="$(approval rebuildup 2222222222222222222222222222222222222222 "$MANIFEST_SHA" "$PROOF_REV" final-release)"
gate_run deny "an approval for a different candidate"
export SG_GATE_APPROVALS="$(approval rebuildup "$CANDIDATE" 0000000000000000000000000000000000000000000000000000000000000000 "$PROOF_REV" final-release)"
gate_run deny "an approval for a different manifest"
export SG_GATE_APPROVALS="$(approval rebuildup "$CANDIDATE" "$MANIFEST_SHA" 3333333333333333333333333333333333333333 final-release)"
gate_run deny "an approval for a different proof revision"
export SG_GATE_APPROVALS='[{"author":{"login":"rebuildup"},"body":"looks good to me"}]'
gate_run deny "a comment that states no decision"
export SG_GATE_APPROVALS='[]'
gate_run deny "no approval at all"
export SG_GATE_APPROVALS="$(approval rebuildup "$CANDIDATE" "$MANIFEST_SHA" "$PROOF_REV" final-release)"

# --- 2b. the scope -------------------------------------------------------
export SG_GATE_APPROVALS="$(approval rebuildup "$CANDIDATE" "$MANIFEST_SHA" "$PROOF_REV" authorized-recovery)"
gate_run deny "a recovery approval used for a final release" --scope final-release
gate_run pass "a recovery approval used for the recovery" --scope authorized-recovery
export SG_GATE_APPROVALS="$(approval rebuildup "$CANDIDATE" "$MANIFEST_SHA" "$PROOF_REV" final-release)"
gate_run deny "an unknown scope" --scope something-else

# --- 3. the inventory ----------------------------------------------------
export SG_GATE_OPEN_ISSUES=207
gate_run deny "an open repository Issue"
export SG_GATE_OPEN_ISSUES=
export SG_GATE_PRS=3 SG_GATE_UNRESOLVED="3:src/lib.rs"
gate_run deny "an unresolved thread on a later pull request"
export SG_GATE_PRS=3 SG_GATE_UNRESOLVED= SG_GATE_THREAD_PAGES=3 SG_GATE_UNRESOLVED="2:src/other.rs"
gate_run deny "an unresolved thread on a later thread page"
export SG_GATE_THREAD_PAGES=1 SG_GATE_UNRESOLVED= SG_GATE_OUTDATED="2:src/stale.rs"
gate_run deny "an outdated unresolved thread"
export SG_GATE_OUTDATED=
export SG_GATE_FAIL=api
gate_run deny "an unavailable API"
export SG_GATE_FAIL=malformed
gate_run deny "a malformed API response"
export SG_GATE_FAIL=nocursor
gate_run deny "an enumeration that cannot be completed"
export SG_GATE_FAIL=

# --- 4. the findings ledger ----------------------------------------------
gate_run deny "an empty findings inventory" --findings "$work/findings-empty.json"
gate_run deny "an unresolved known finding" --findings "$work/findings-unresolved.json"
gate_run deny "a finding without a proof" --findings "$work/findings-noproof.json"
gate_run deny "a finding citing evidence that does not exist" --findings "$work/findings-fabricated.json"
gate_run deny "a ledger taken against another candidate" --findings "$work/findings-stale.json"
gate_run deny "a ledger with duplicate identifiers" --findings "$work/findings-duplicate.json"

# --- 5. the G-gate evidence ---------------------------------------------
gate_run deny "a gate that is not yet satisfied" --proof-index "$work/proof-pending.json"
gate_run deny "a NOT_APPLICABLE gate without a rationale" --proof-index "$work/proof-na.json"
gate_run deny "a gate citing evidence that does not exist" --proof-index "$work/proof-badlink.json"
gate_run deny "a gate with an unenumerated status" --proof-index "$work/proof-noreason.json"
gate_run deny "a duplicated gate row" --proof-index "$work/proof-duplicate.json"

# --- 6. the candidate identity -------------------------------------------
gate_run deny "a candidate that does not match the manifest" \
  --candidate 2222222222222222222222222222222222222222

# --- 7. the actual workflow wiring ---------------------------------------
# The fixture cases above prove the gate's decisions. These prove that
# the real promotion paths call it, and that they call it from the
# current policy ref rather than from the frozen artifact checkout.
check_wiring() {
  local file="$1" label="$2" needle="$3"
  if grep -q "$needle" "$file"; then
    ok "$label"
  else
    fail "$label — $file does not reference $needle"
  fi
}
for wf in .github/workflows/release.yml .github/workflows/npm-publish.yml \
          .github/workflows/crates-publish.yml; do
  check_wiring "$wf" "$wf calls the closure gate" "release-closure-gate.sh"
  # The gate must be loaded from the current policy ref, not from the
  # immutable tag checkout: a tag created before the gate existed must
  # not be able to bypass it.
  if grep -q "ref: \${{ github.ref }}" "$wf" && grep -q "path: policy" "$wf"; then
    ok "$wf loads the policy from the current ref"
  else
    fail "$wf does not load the policy from the current ref"
  fi
  if grep -q "refs/heads/\*)" "$wf"; then
    ok "$wf refuses a policy ref that is not a branch"
  else
    fail "$wf does not refuse a non-branch policy ref"
  fi
  # The scope must be an input the owner's approval can contradict.
  if grep -q "GATE_SCOPE" "$wf"; then
    ok "$wf passes the scope to the gate"
  else
    fail "$wf does not pass a scope to the gate"
  fi
done

say ""
if [ "$fails" -eq 0 ]; then
  say "release-closure-gate.sh: all checks passed"
  exit 0
fi
say "release-closure-gate.sh: $fails check(s) failed"
exit 1
