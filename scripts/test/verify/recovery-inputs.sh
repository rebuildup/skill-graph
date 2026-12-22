#!/usr/bin/env bash
# test/recovery-inputs.sh — prove the recovery preflight fails
# closed on every counter-example, and passes a clean recovery.
#
# The preflight compares the release's manifest and artifacts against the
# approved record. If it compared them against the downloaded manifest's
# own claims, a manifest replaced together with its artifacts would verify
# against itself and pass, and its PASS would be read as the owner's
# approval. The suite drives that counter-example, plus a re-run freeze, a
# moved tag, a failing package build and a crate whose bytes differ.
#
# Stubs stand in for `gh`, `cargo` and `git worktree add`, so every case
# runs without network access and without a real build.
set -euo pipefail
cd "$(dirname "$0")/../../.."
PREFLIGHT="${PREFLIGHT:-$(pwd)/scripts/verify/recovery-inputs.sh}"

fails=0
say() { printf '%s\n' "$*"; }
fail() { say "FAIL: $*"; fails=$((fails + 1)); }
ok() { say "ok: $*"; }

work="$(mktemp -d "${TMPDIR:-/tmp}/sg-recovery-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/bin" "$work/fixtures"

# --- the fake repository --------------------------------------------------
repo="$work/repo"
mkdir -p "$repo" "$repo/.test-hooks"
git -C "$repo" -c init.defaultBranch=main init -q
# The fixture repo is not an audit target: a repo-local empty hooksPath keeps
# a globally installed pre-commit hook (e.g. guard) from firing inside it
# (issue #626).
git -C "$repo" config core.hooksPath .test-hooks
git -C "$repo" -c user.email=t@example.com -c user.name=t commit -q --allow-empty -m "the frozen commit"
HEAD_SHA="$(git -C "$repo" rev-parse HEAD)"
git -C "$repo" tag v9.9.9 "$HEAD_SHA"

# --- the fixture manifest and its artifacts -------------------------------
# Eleven artifacts with the fixed channel set the verifier requires, so the
# preflight's artifact step runs for real.
python3 - "$work" "$HEAD_SHA" <<'PY'
import hashlib, json, os, sys

work, head = sys.argv[1], sys.argv[2]
arts_dir = os.path.join(work, "fixtures")
os.makedirs(arts_dir, exist_ok=True)

spec = []
for target in ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu",
               "aarch64-apple-darwin", "x86_64-apple-darwin"):
    spec.append(("skill-graph-%s.tar.gz" % target, "release", target))
for plat in ("linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64"):
    spec.append(("rebuildup-skill-graph-%s-9.9.9.tgz" % plat, "npm", plat))
spec.append(("rebuildup-skill-graph-9.9.9.tgz", "npm-meta", None))
spec.append(("rebuildup-skill-graph-opencode-9.9.9.tgz", "npm-opencode", None))
spec.append(("skill-graph-9.9.9.crate", "crates", None))

artifacts = {}
for name, channel, target in spec:
    body = ("fixture:" + name).encode()
    with open(os.path.join(arts_dir, name), "wb") as fh:
        fh.write(body)
    entry = {"sha256": hashlib.sha256(body).hexdigest(), "channel": channel}
    if target is not None:
        entry["target"] = target
    artifacts[name] = entry

manifest = {
    "schema": "skill-graph/freeze-manifest/1",
    "workflow": "artifact-verify.yml",
    "run_id": 4242,
    "run_attempt": 1,
    "head_sha": head,
    "event": "push",
    "ref": "refs/heads/release-0-6-0",
    "artifacts": artifacts,
}
with open(os.path.join(arts_dir, "freeze-manifest.json"), "w") as fh:
    json.dump(manifest, fh, indent=2, sort_keys=True)
print(hashlib.sha256(open(os.path.join(arts_dir, "freeze-manifest.json"), "rb").read()).hexdigest())
PY
MANIFEST_SHA="$(python3 - "$work" <<'PY'
import hashlib, os, sys
p = os.path.join(sys.argv[1], "fixtures", "freeze-manifest.json")
print(hashlib.sha256(open(p, "rb").read()).hexdigest())
PY
)"
# The crate the stubbed package step produces.
printf 'crate-bytes' > "$work/fixtures/crate.crate"
CRATE_SHA="$(sha256sum "$work/fixtures/crate.crate" | awk '{print $1}')"

# --- the stubs ------------------------------------------------------------
cat > "$work/bin/gh" <<'SH'
#!/usr/bin/env bash
# The gh stub: the release download serves SG_FIXTURE_MANIFEST, the run
# view reports SG_RUN_*, and the run download serves the artifact set.
set -euo pipefail
case "${1:-}" in
  release)
    dir=""
    while [ $# -gt 0 ]; do
      case "$1" in --dir) dir="$2"; shift 2 ;; *) shift ;; esac
    done
    cp "$SG_FIXTURE_MANIFEST" "$dir/freeze-manifest.json"
    ;;
  run)
    sub="${2:-}"
    case "$sub" in
      view)
        printf '{"status": "%s", "conclusion": "%s", "event": "%s", "headSha": "%s", "attempt": %s}' \
          "${SG_RUN_STATUS:-completed}" "${SG_RUN_CONCLUSION:-success}" \
          "${SG_RUN_EVENT:-push}" "${SG_RUN_HEAD:-$SG_HEAD_SHA}" "${SG_RUN_ATTEMPT:-1}"
        ;;
      download)
        dir=""
        while [ $# -gt 0 ]; do
          case "$1" in --dir) dir="$2"; shift 2 ;; *) shift ;; esac
        done
        mkdir -p "$dir"
        for f in "$SG_FIXTURE_DIR"/*; do
          case "$(basename "$f")" in freeze-manifest.json) continue ;; esac
          cp "$f" "$dir/$(basename "$f")"
        done
        ;;
    esac
    ;;
esac
SH

cat > "$work/bin/cargo" <<'SH'
#!/usr/bin/env bash
# The cargo stub: it produces the crate the approved digest names, unless
# the case under test makes the package step fail.
set -euo pipefail
if [ "${SG_CARGO_FAIL:-0}" = "1" ]; then
  echo "cargo: packaging failed" >&2
  exit 101
fi
mkdir -p target/package
cp "$SG_FIXTURE_CRATE" "target/package/skill-graph-9.9.9.crate"
SH

cat > "$work/bin/git" <<'SH'
#!/usr/bin/env bash
# The git stub: everything is the real git except `worktree add`, which
# the worktree-failure case makes fail. The subcommand is looked for
# anywhere in the arguments, because the caller passes `-C <repo>` first.
set -euo pipefail
prev=""
for arg in "$@"; do
  if [ "${SG_WORKTREE_FAIL:-0}" = "1" ] && [ "$prev" = "worktree" ] && [ "$arg" = "add" ]; then
    echo "fatal: could not create worktree" >&2
    exit 1
  fi
  prev="$arg"
done
exec "${SG_REAL_GIT}" "$@"
SH

chmod +x "$work/bin/gh" "$work/bin/cargo" "$work/bin/git"
# The real git is captured BEFORE the stub shadows it, or the stub would
# exec itself.
export SG_REAL_GIT="$(command -v git)"
export PATH="$work/bin:$PATH"
export SG_FIXTURE_DIR="$work/fixtures"
export SG_FIXTURE_CRATE="$work/fixtures/crate.crate"
export SG_HEAD_SHA="$HEAD_SHA"

# --- the record -----------------------------------------------------------
record() { # $1=manifest sha256 $2=crate sha256 $3=run_id $4=attempt $5=head
  cat > "$work/record.json" <<JSON
{"schema_version": 1,
 "recoveries": [{"id": "t", "tag": "v9.9.9",
   "freeze_manifest_sha256": "$1", "run_id": "$3", "run_attempt": "$4",
   "head_sha": "$5", "crate_sha256": "$2"}]}
JSON
}

run_preflight() { # the case's environment is already exported
  "$PREFLIGHT" --record "$work/record.json" --tag v9.9.9 --repo "$repo" 2>&1
}

# === the cases ============================================================
record "$MANIFEST_SHA" "$CRATE_SHA" 4242 1 "$HEAD_SHA"
export SG_FIXTURE_MANIFEST="$work/fixtures/freeze-manifest.json"

out="$(run_preflight)" || { fail "the clean recovery did not pass"; say "$out"; }
case "$out" in
  *PASS*) ok "the clean recovery passes" ;;
  *) fail "the clean recovery printed no PASS"; say "$out" ;;
esac

# 1. The published manifest is not the approved one.
python3 - "$work" <<'PY'
import json, os, sys
p = os.path.join(sys.argv[1], "fixtures", "freeze-manifest.json")
m = json.load(open(p))
m["run_attempt"] = 2
json.dump(m, open(os.path.join(sys.argv[1], "fixtures", "swapped.json"), "w"), indent=2, sort_keys=True)
PY
export SG_FIXTURE_MANIFEST="$work/fixtures/swapped.json"
out="$(run_preflight)" && { fail "a manifest that is not the approved one passed"; say "$out"; }
case "$out" in
  *"is not the approved one"*) ok "a replaced manifest is refused" ;;
  *) fail "the replaced manifest was refused for the wrong reason"; say "$out" ;;
esac
export SG_FIXTURE_MANIFEST="$work/fixtures/freeze-manifest.json"

# 2. A self-consistent replacement: the record approves the swapped
#    manifest, so only the manifest's own claims can catch it.
SWAPPED_SHA="$(sha256sum "$work/fixtures/swapped.json" | awk '{print $1}')"
record "$SWAPPED_SHA" "$CRATE_SHA" 4242 1 "$HEAD_SHA"
export SG_FIXTURE_MANIFEST="$work/fixtures/swapped.json"
out="$(run_preflight)" && { fail "a self-consistent replacement passed"; say "$out"; }
case "$out" in
  *"run_attempt is 2"*) ok "a self-consistent replacement is refused" ;;
  *) fail "the self-consistent replacement was refused for the wrong reason"; say "$out" ;;
esac
export SG_FIXTURE_MANIFEST="$work/fixtures/freeze-manifest.json"
record "$MANIFEST_SHA" "$CRATE_SHA" 4242 1 "$HEAD_SHA"

# 3. The freeze run has been re-run: its current attempt is not the
#    approved one.
export SG_RUN_ATTEMPT=2
out="$(run_preflight)" && { fail "a re-run freeze passed"; say "$out"; }
case "$out" in
  *"has been re-run"*) ok "a re-run freeze is refused" ;;
  *) fail "the re-run freeze was refused for the wrong reason"; say "$out" ;;
esac
unset SG_RUN_ATTEMPT

# 4. The tag no longer points at the approved commit.
git -C "$repo" tag -f v9.9.9 HEAD~0 >/dev/null 2>&1 || { echo "fixture: initial tag failed" >&2; exit 1; }
OTHER_SHA="$(git -C "$repo" -c user.email=t@example.com -c user.name=t commit -q --allow-empty -m "the later commit" && git -C "$repo" rev-parse HEAD)"
git -C "$repo" tag -f v9.9.9 "$OTHER_SHA" >/dev/null
out="$(run_preflight)" && { fail "a moved tag passed"; say "$out"; }
case "$out" in
  *"no longer points at the approved commit"*) ok "a moved tag is refused" ;;
  *) fail "the moved tag was refused for the wrong reason"; say "$out" ;;
esac
git -C "$repo" tag -f v9.9.9 "$HEAD_SHA" >/dev/null

# 5. The worktree cannot be created.
export SG_WORKTREE_FAIL=1
out="$(run_preflight)" && { fail "a missing worktree passed"; say "$out"; }
case "$out" in
  *"worktree"*) ok "a missing worktree is refused" ;;
  *) fail "the missing worktree was refused for the wrong reason"; say "$out" ;;
esac
unset SG_WORKTREE_FAIL

# 6. The package step fails: the comparison must not be skipped.
export SG_CARGO_FAIL=1
out="$(run_preflight)" && { fail "a failing package build passed"; say "$out"; }
case "$out" in
  *"cargo package failed"*) ok "a failing package build is refused" ;;
  *) fail "the failing package build was refused for the wrong reason"; say "$out" ;;
esac
unset SG_CARGO_FAIL

# 7. The crate's bytes differ from the approved digest.
record "$MANIFEST_SHA" "0000000000000000000000000000000000000000000000000000000000000000" 4242 1 "$HEAD_SHA"
out="$(run_preflight)" && { fail "a differing crate passed"; say "$out"; }
case "$out" in
  *"differs from the approved digest"*) ok "a differing crate is refused" ;;
  *) fail "the differing crate was refused for the wrong reason"; say "$out" ;;
esac

# 8. The approved record names no entry for the tag.
record "$MANIFEST_SHA" "$CRATE_SHA" 4242 1 "$HEAD_SHA"
out="$("$PREFLIGHT" --record "$work/record.json" --tag v0.0.1 --repo "$repo" 2>&1)" && {
  fail "an unknown tag passed"; say "$out"; }
case "$out" in
  *"no entry for tag"*) ok "an unknown tag is refused" ;;
  *) fail "the unknown tag was refused for the wrong reason"; say "$out" ;;
esac

echo
if [ "$fails" -eq 0 ]; then
  echo "PASS: the recovery preflight denies every counter-example."
else
  echo "FAIL: $fails case(s) failed."
  exit 1
fi
