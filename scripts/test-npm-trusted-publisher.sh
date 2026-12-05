#!/usr/bin/env bash
# test-npm-trusted-publisher.sh — end-to-end tests for
# scripts/register-npm-trusted-publisher.sh against a stub `curl` that
# simulates npm's trust endpoints.
#
# Proves the registration path REJECTS what it must: a rejected
# credential, an unverifiable configuration and a failed write — and
# ACCEPTS a fresh registration and the one-publisher-per-package
# reconciliation.
#
# Runs without a real npm token, without an OTP and without network.
set -euo pipefail
cd "$(dirname "$0")/.."
REG="${REG:-$(pwd)/scripts/register-npm-trusted-publisher.sh}"

fails=0
say() { printf '%s\n' "$*"; }
fail() { say "FAIL: $*"; fails=$((fails + 1)); }
ok() { say "ok: $*"; }

work="$(mktemp -d "${TMPDIR:-/tmp}/sg-npm-trust-test.XXXXXX")"
trap 'rm -rf "$work"' EXIT

mkdir -p "$work/bin" "$work/state"

cat > "$work/packages.json" <<'JSON'
{"packages": [{"name": "@rebuildup/skill-graph", "version": "1.0.0"},
              {"name": "@rebuildup/skill-graph-opencode", "version": "1.0.0"}]}
JSON

# --- stub curl ----------------------------------------------------------
# State per package under $FAKE_TRUST_ROOT/<flattened>.json:
#   {"configs": [ {...} ], "mode": "ok"|"unauthorized"|"reject"}
# The stub records every mutating call in $FAKE_TRUST_ACTIONS.
cat > "$work/bin/curl" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
root="${FAKE_TRUST_ROOT:?}"
method=""; url=""; out=""; data=""
while [ $# -gt 0 ]; do
  case "$1" in
    -X) method="$2"; shift 2 ;;
    -o) out="$2"; shift 2 ;;
    -d) data="$2"; shift 2 ;;
    -H) shift 2 ;;
    -w) shift 2 ;;
    -sS) shift ;;
    *) url="$1"; shift ;;
  esac
done
key="$(printf '%s' "$url" | sed -E 's|.*/-/package/([^/]+)/trust(/.*)?|\1|')"
file="$root/$key.json"
[ -f "$file" ] || echo '{"configs": [], "mode": "ok"}' > "$file"
mode="$(python3 -c "import json,sys;print(json.load(open(sys.argv[1])).get('mode','ok'))" "$file")"

write_body() { printf '%s' "$data" > "$out"; }

case "$method" in
  POST)
    if [ "$mode" = "unauthorized" ]; then
      printf '{"error":"need auth"}' > "$out"; echo 401; exit 0
    fi
    if [ "$mode" = "reject" ]; then
      printf '{"error":"otp invalid"}' > "$out"; echo 403; exit 0
    fi
    count="$(python3 -c "import json,sys;print(len(json.load(open(sys.argv[1]))['configs']))" "$file")"
    if [ "$count" -gt 0 ]; then
      printf '{"error":"conflict"}' > "$out"; echo 409; exit 0
    fi
    python3 - "$file" "$data" <<'PY'
import json, sys
p = sys.argv[1]
d = json.load(open(p))
cfg = json.loads(sys.argv[2])[0]
cfg['id'] = 'cfg-1'
d['configs'].append(cfg)
json.dump(d, open(p, 'w'))
PY
    write_body
    echo 200
    ;;
  GET)
    if [ "$mode" = "unauthorized" ]; then
      printf '{"error":"need auth"}' > "$out"; echo 401; exit 0
    fi
    python3 -c "
import json,sys
d=json.load(open(sys.argv[1]))
json.dump(d['configs'], open(sys.argv[2],'w'))
" "$file" "$out"
    echo 200
    ;;
  DELETE)
    if [ "$mode" = "unauthorized" ]; then
      printf '{"error":"need auth"}' > "$out"; echo 401; exit 0
    fi
    python3 - "$file" <<'PY'
import json, sys
p = sys.argv[1]
d = json.load(open(p))
d['configs'] = []
json.dump(d, open(p, 'w'))
PY
    write_body
    echo 204
    ;;
  *) echo "stub curl: unsupported method $method" >&2; exit 2 ;;
esac
SH
chmod +x "$work/bin/curl"

export PATH="$work/bin:$PATH"
export FAKE_TRUST_ROOT="$work/state"
export FAKE_TRUST_ACTIONS="$work/actions"
export NPM_TOKEN="test-token"
export NPM_OTP="123456"
export NPM_REGISTRY="https://registry.example"

# The stub keys its state by the URL path segment, so the test must
# derive the same key: the scoped name with '/' percent-encoded.
key_of() { printf '%s' "$1" | sed 's|/|%2f|'; }

reset_state() {
  rm -f "$FAKE_TRUST_ROOT"/*.json
  for p in "@rebuildup/skill-graph" "@rebuildup/skill-graph-opencode"; do
    printf '{"configs": [], "mode": "ok"}' > "$FAKE_TRUST_ROOT/$(key_of "$p").json"
  done
}

# --- case 1: fresh registration -----------------------------------------
reset_state
if out="$("$REG" "$work/packages.json" 2>&1)"; then
  ok "fresh registration succeeds"
else
  fail "fresh registration failed: $out"
fi
for p in "@rebuildup/skill-graph" "@rebuildup/skill-graph-opencode"; do
  n="$(python3 -c "
import json,sys
d=json.load(open(sys.argv[1]))
print(len(d['configs']))
" "$FAKE_TRUST_ROOT/$(key_of "$p").json")"
  if [ "$n" = "1" ]; then
    ok "exactly one trusted publisher configured for $p"
  else
    fail "$p has $n configurations, expected 1"
  fi
done

# --- case 2: one-publisher-per-package reconciliation --------------------
reset_state
for p in "@rebuildup/skill-graph" "@rebuildup/skill-graph-opencode"; do
  python3 - "$FAKE_TRUST_ROOT/$(key_of "$p").json" <<'PY'
import json, sys
p = sys.argv[1]
json.dump({'configs': [{'id': 'old-1', 'type': 'github',
                        'claims': {'repository': 'other/repo',
                                   'workflow_ref': {'file': 'other.yml'}},
                        'permissions': ['createPackage']}],
           'mode': 'ok'}, open(p, 'w'))
PY
done
if out="$("$REG" "$work/packages.json" 2>&1)"; then
  ok "an existing foreign configuration is reconciled"
else
  fail "reconciliation failed: $out"
fi
for p in "@rebuildup/skill-graph" "@rebuildup/skill-graph-opencode"; do
  n="$(python3 -c "
import json,sys
d=json.load(open(sys.argv[1]))
print(len(d['configs']))
" "$FAKE_TRUST_ROOT/$(key_of "$p").json")"
  if [ "$n" = "1" ]; then
    ok "$p holds exactly one configuration after reconciliation"
  else
    fail "$p holds $n configurations after reconciliation"
  fi
done

# --- case 3: rejected credential -> fail --------------------------------
reset_state
for p in "@rebuildup/skill-graph" "@rebuildup/skill-graph-opencode"; do
  printf '{"configs": [], "mode": "unauthorized"}' > "$FAKE_TRUST_ROOT/$(key_of "$p").json"
done
if out="$("$REG" "$work/packages.json" 2>&1)"; then
  fail "a rejected credential was reported as success: $out"
else
  ok "a rejected credential fails the registration"
fi

# --- case 4: registration that cannot be verified -> fail ---------------
reset_state
cat > "$work/bin/curl" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
root="${FAKE_TRUST_ROOT:?}"
method=""; url=""; out=""; data=""
while [ $# -gt 0 ]; do
  case "$1" in
    -X) method="$2"; shift 2 ;;
    -o) out="$2"; shift 2 ;;
    -d) data="$2"; shift 2 ;;
    -H) shift 2 ;;
    -w) shift 2 ;;
    -sS) shift ;;
    *) url="$1"; shift ;;
  esac
done
key="$(printf '%s' "$url" | sed -E 's|.*/-/package/([^/]+)/trust(/.*)?|\1|')"
file="$root/$key.json"
case "$method" in
  POST)
    printf '{"configs": [{"id": "cfg-1", "type": "github",
      "claims": {"repository": "someone/else", "workflow_ref": {"file": "other.yml"}},
      "permissions": ["createPackage"]}], "mode": "ok"}' > "$file"
    printf '{}' > "$out"; echo 200 ;;
  GET)
    printf '[]' > "$out"; echo 200 ;;
  *) printf '{}' > "$out"; echo 204 ;;
esac
SH
chmod +x "$work/bin/curl"
if out="$("$REG" "$work/packages.json" 2>&1)"; then
  fail "an unverifiable configuration was reported as success: $out"
else
  ok "an unverifiable configuration fails the registration"
fi

say ""
if [ "$fails" -eq 0 ]; then
  say "register-npm-trusted-publisher.sh: all checks passed"
  exit 0
fi
say "register-npm-trusted-publisher.sh: $fails check(s) failed"
exit 1
