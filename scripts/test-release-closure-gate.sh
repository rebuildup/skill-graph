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
# The candidate is a real commit: the subject bindings the evidence
# documents declare are checked against it by ancestry, so a fake sha
# could never be a valid subject.
CANDIDATE="$(git rev-parse HEAD)"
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
# The ledger binds itself to a subject of this line of work, states the
# literal its evidence carries, and lists the conditions it waits on.
ledger() { # $1=id $2=status $3=proof $4=expect $5=subject
  cat <<JSON
{"subject": "$5",
 "findings": [{"id": "$1", "status": "$2", "proof": "$3", "expect": "$4"}],
 "conditions": []}
JSON
}
MARKER="The canonical form comes FIRST"
SUBJECT="$(git log -1 --format=%H -- docs/evidence/v1.0.0-proof-index.md)"
cat > "$work/findings-clean.json" <<JSON
{"subject": "$SUBJECT",
 "findings": [{"id": "X1", "status": "resolved",
               "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}],
 "conditions": [{"id": "C1", "status": "satisfied", "tracker": "#557",
                "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON
cat > "$work/findings-empty.json" <<JSON
{"subject": "$SUBJECT", "findings": [], "conditions": []}
JSON
cat > "$work/findings-unresolved.json" <<JSON
{"subject": "$SUBJECT",
 "findings": [{"id": "X1", "status": "unresolved",
               "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}],
 "conditions": [{"id": "C1", "status": "satisfied", "tracker": "#557",
                 "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON
cat > "$work/findings-noproof.json" <<JSON
{"subject": "$SUBJECT",
 "findings": [{"id": "X1", "status": "resolved", "proof": "", "expect": "$MARKER"}],
 "conditions": [{"id": "C1", "status": "satisfied", "tracker": "#557",
                 "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON
cat > "$work/findings-fabricated.json" <<JSON
{"subject": "$SUBJECT",
 "findings": [{"id": "X1", "status": "resolved",
               "proof": "[e](docs/evidence/does-not-exist.md)", "expect": "$MARKER"}],
 "conditions": [{"id": "C1", "status": "satisfied", "tracker": "#557",
                 "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON
cat > "$work/findings-stale.json" <<JSON
{"subject": "2222222222222222222222222222222222222222",
 "findings": [{"id": "X1", "status": "resolved",
               "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}],
 "conditions": [{"id": "C1", "status": "satisfied", "tracker": "#557",
                 "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON
cat > "$work/findings-duplicate.json" <<JSON
{"subject": "$SUBJECT",
 "findings": [{"id": "X1", "status": "resolved",
               "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"},
              {"id": "X1", "status": "resolved",
               "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}],
 "conditions": [{"id": "C1", "status": "satisfied", "tracker": "#557",
                 "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON
# A finding whose evidence resolves but does not carry the claimed result.
cat > "$work/findings-wrong-result.json" <<JSON
{"subject": "$SUBJECT",
 "findings": [{"id": "X1", "status": "resolved",
               "proof": "[cli.rs](src/cli.rs)", "expect": "this literal is not in the file"}],
 "conditions": [{"id": "C1", "status": "satisfied", "tracker": "#557",
                 "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON
# A proof that is only a bare URL or a fragment.
cat > "$work/findings-url-only.json" <<JSON
{"subject": "$SUBJECT",
 "findings": [{"id": "X1", "status": "resolved",
               "proof": "[run](https://github.com/rebuildup/skill-graph/actions/runs/1)",
               "expect": "$MARKER"}],
 "conditions": [{"id": "C1", "status": "satisfied", "tracker": "#557",
                 "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON
# A ledger with no conditions: the outstanding work must be listed.
cat > "$work/findings-no-conditions.json" <<JSON
{"subject": "$SUBJECT",
 "findings": [{"id": "X1", "status": "resolved",
               "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON
# An outstanding condition blocks the gate.
cat > "$work/findings-outstanding-condition.json" <<JSON
{"subject": "$SUBJECT",
 "findings": [{"id": "X1", "status": "resolved",
               "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}],
 "conditions": [{"id": "C1", "status": "outstanding", "tracker": "#557",
                "proof": "[cli.rs](src/cli.rs)", "expect": "$MARKER"}]}
JSON

PROOF_SUBJECT="$(git log -1 --format=%H -- docs/evidence/v1.0.0-proof-index.md)"
proof_index() { # $1=out $2=G01 status $3=evidence cell
  cat > "$1" <<EOF
# proof index

Subject: $PROOF_SUBJECT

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
proof_index "$work/proof-url-only.json" "PASS" "[run](https://github.com/rebuildup/skill-graph/actions/runs/1)"
# A proof index that declares no subject cannot be bound to a candidate.
sed '/^Subject:/d' "$work/proof-pass.json" > "$work/proof-no-subject.json"
# A proof index whose subject comes from another line of work.
sed "s/^Subject: .*/Subject: 2222222222222222222222222222222222222222/" \
  "$work/proof-pass.json" > "$work/proof-foreign-subject.json"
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

# --- 1b. the manifest is found where the caller put it -------------------
# The gate runs the POLICY checkout's scripts, but the frozen artifact it
# verifies lives in the caller's workspace. A relative --manifest path
# must be resolved against the caller's directory, not the policy one.
rel_out="$(cd "$work" && "$GATE" --candidate "$CANDIDATE" --manifest manifest.json \
  --approval 1 --tag-commit "$CANDIDATE" --proof-revision "$PROOF_REV" \
  --findings "$work/findings-clean.json" --proof-index "$work/proof-pass.json" 2>&1)" \
  && ok "a relative manifest path is resolved against the caller's directory" \
  || fail "a relative manifest path was not found: $(printf '%s' "$rel_out" | grep -m1 'GATE DENY' | cut -c1-96)"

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
gate_run deny "a finding whose evidence does not carry the claimed result" --findings "$work/findings-wrong-result.json"
gate_run deny "a finding whose proof is only an external URL" --findings "$work/findings-url-only.json"
gate_run deny "a ledger that lists no conditions" --findings "$work/findings-no-conditions.json"
gate_run deny "an outstanding condition" --findings "$work/findings-outstanding-condition.json"

# --- 5. the G-gate evidence ---------------------------------------------
gate_run deny "a gate that is not yet satisfied" --proof-index "$work/proof-pending.json"
gate_run deny "a NOT_APPLICABLE gate without a rationale" --proof-index "$work/proof-na.json"
gate_run deny "a gate citing evidence that does not exist" --proof-index "$work/proof-badlink.json"
gate_run deny "a gate with an unenumerated status" --proof-index "$work/proof-noreason.json"
gate_run deny "a duplicated gate row" --proof-index "$work/proof-duplicate.json"
gate_run deny "a gate citing only an external URL" --proof-index "$work/proof-url-only.json"
gate_run deny "a proof index that declares no subject" --proof-index "$work/proof-no-subject.json"
gate_run deny "a proof index whose subject is another line of work" --proof-index "$work/proof-foreign-subject.json"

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
  # The gate binds the owner's approval to the revision of the proof
  # index, which is the commit that last touched it. A depth-1 clone
  # cannot answer that — its path-limited log reports the checked-out
  # head — so the approval would never bind. The check reads the POLICY
  # checkout's own block: a fetch-depth on some other checkout would
  # answer it without giving the gate the history it needs.
  policy_block="$(sed -n '/path: policy/,/^      - name:/p' "$wf")"
  if printf '%s' "$policy_block" | grep -q "fetch-depth: 0"; then
    ok "$wf checks the policy out with the history the gate needs"
  else
    fail "$wf checks the policy out too shallowly for the gate"
  fi
  # The gate reads the owner's approval through `gh`, which needs a
  # token in an Actions workflow. The check reads the GATE STEP's own
  # block: a token on another step does not reach it.
  gate_block="$(sed -n '/name: Final-release closure gate/,/^      - name:/p' "$wf")"
  if printf '%s' "$gate_block" | grep -q "GH_TOKEN"; then
    ok "$wf gives the gate a GitHub token"
  else
    fail "$wf gives the gate no GitHub token"
  fi
  # The evidence is read from the candidate's tree, so the candidate is
  # checked out and the gate is pointed at it.
  if printf '%s' "$gate_block" | grep -q -- "--evidence-root"; then
    ok "$wf reads the evidence from the candidate's tree"
  else
    fail "$wf reads the evidence from the policy checkout"
  fi
done

# The crate is packed from a CLEAN worktree of the tag: the policy
# checkout and the frozen artifacts sit inside the working tree, and
# cargo embeds "dirty" in the crate when the tree carries anything
# untracked — which would change the bytes the freeze approved.
if grep -q "worktree add --detach" .github/workflows/crates-publish.yml; then
  ok "crates-publish.yml packs the crate from a clean worktree"
else
  fail "crates-publish.yml packs the crate from a tree that is not clean"
fi

say ""
if [ "$fails" -eq 0 ]; then
  say "release-closure-gate.sh: all checks passed"
  exit 0
fi
say "release-closure-gate.sh: $fails check(s) failed"
exit 1
