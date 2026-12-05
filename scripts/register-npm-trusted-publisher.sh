#!/usr/bin/env bash
# register-npm-trusted-publisher.sh — configure npm Trusted Publisher
# entries for a set of packages, and prove each one afterwards.
#
# WHY: the npm account's publish-time 2FA rejects token publishes with
# EOTP, so the npm channel can only publish through Trusted Publishing
# (OIDC). The registry's trust endpoints are the only non-UI way to
# configure that, and they require a one-time password.
#
# SCOPE: this script registers exactly one configuration per package
# name it is given, naming exactly one repository and one workflow
# file. It never grants anything else, and it verifies the resulting
# configuration by reading it back.
#
# Usage: register-npm-trusted-publisher.sh <packages-file>
#   packages-file: JSON object {"packages": [{"name": "...", "version": "..."}, ...]}
#
# Env:
#   NPM_TOKEN          npm access token with write access to the packages
#   NPM_OTP            current npm one-time password (the trust endpoints
#                      always require one)
#   NPM_REGISTRY       registry base (default https://registry.npmjs.org)
#   NPM_TRUST_REPOSITORY  GitHub repository claim (default rebuildup/skill-graph)
#   NPM_TRUST_WORKFLOW     workflow file claim (default npm-publish.yml)
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"

packages_file="${1:?usage: register-npm-trusted-publisher.sh <packages-file>}"
[ -f "$packages_file" ] || { echo "packages file not found: $packages_file" >&2; exit 1; }

registry="${NPM_REGISTRY:-https://registry.npmjs.org}"
repository="${NPM_TRUST_REPOSITORY:-rebuildup/skill-graph}"
workflow="${NPM_TRUST_WORKFLOW:-npm-publish.yml}"

[ -n "${NPM_TOKEN:-}" ] || { echo "NPM_TOKEN is required" >&2; exit 1; }
[ -n "${NPM_OTP:-}" ] || { echo "NPM_OTP is required" >&2; exit 1; }

work="$(mktemp -d "${TMPDIR:-/tmp}/sg-npm-trust.XXXXXX")" || exit 1
trap 'rm -rf "$work"' EXIT

# The claim body. `environment` is omitted: the workflow runs without a
# GitHub deployment environment, and npm matches the claim only when it
# is present.
body="$(python3 - <<PY
import json
print(json.dumps([{
    "type": "github",
    "claims": {"repository": "$repository", "workflow_ref": {"file": "$workflow"}},
    "permissions": ["createPackage"],
}]))
PY
)"

# trust_call METHOD URL [DATA] -> prints the HTTP status code.
trust_call() {
  local method="$1" url="$2" data="${3:-}"
  local args=(-sS -o "$work/body.json" -w '%{http_code}' -X "$method" "$url"
              -H "Authorization: Bearer $NPM_TOKEN" -H "npm-otp: $NPM_OTP")
  [ -n "$data" ] && args+=(-H 'Content-Type: application/json' -d "$data")
  curl "${args[@]}" 2>"$work/curl.err" || { echo "000"; return 0; }
}

failed=0
while IFS= read -r name; do
  [ -n "$name" ] || continue
  url="$registry/-/package/$(printf '%s' "$name" | sed 's|/|%2f|')/trust"
  code="$(trust_call POST "$url" "$body")"
  case "$code" in
    200)
      echo "registered trusted publisher: $name"
      ;;
    409)
      # npm allows ONE trusted publisher per package, so a conflict is
      # resolved by removing the existing entry and re-registering.
      echo "trusted publisher already present for $name — reconciling"
      list_code="$(trust_call GET "$url")"
      if [ "$list_code" != "200" ]; then
        echo "  cannot list the existing configuration (HTTP $list_code)" >&2
        failed=1
        continue
      fi
      python3 - "$work/body.json" > "$work/ids.txt" <<'PY'
import json, sys
try:
    entries = json.load(open(sys.argv[1]))
except Exception:
    entries = []
for e in entries if isinstance(entries, list) else []:
    uid = e.get('id') or e.get('uuid')
    if uid:
        print(uid)
PY
      while IFS= read -r uid; do
        [ -n "$uid" ] || continue
        del_code="$(trust_call DELETE "$url/$uid")"
        case "$del_code" in
          200|204) echo "  removed the existing configuration" ;;
          *) echo "  cannot remove the existing configuration (HTTP $del_code)" >&2
             failed=1 ;;
        esac
      done < "$work/ids.txt"
      code="$(trust_call POST "$url" "$body")"
      if [ "$code" = "200" ]; then
        echo "re-registered trusted publisher: $name"
      else
        echo "  cannot re-register (HTTP $code)" >&2
        failed=1
      fi
      ;;
    *)
      echo "cannot register $name (HTTP $code)" >&2
      [ -s "$work/body.json" ] && head -c 300 "$work/body.json" >&2 && echo >&2
      failed=1
      ;;
  esac
done < <(python3 -c "
import json, sys
d = json.load(open(sys.argv[1]))
for p in d['packages']:
    print(p['name'])
" "$packages_file")

# Verify: read every configuration back and require the expected one.
while IFS= read -r name; do
  [ -n "$name" ] || continue
  url="$registry/-/package/$(printf '%s' "$name" | sed 's|/|%2f|')/trust"
  code="$(trust_call GET "$url")"
  if [ "$code" != "200" ]; then
    echo "cannot read the trusted publisher for $name (HTTP $code)" >&2
    failed=1
    continue
  fi
  if python3 - "$work/body.json" "$repository" "$workflow" <<'PY'
import json, sys
entries = json.load(open(sys.argv[1]))
repo, wf = sys.argv[2], sys.argv[3]
for e in entries if isinstance(entries, list) else []:
    claims = e.get('claims') or {}
    ref = claims.get('workflow_ref') or {}
    if e.get('type') == 'github' and claims.get('repository') == repo and ref.get('file') == wf:
        sys.exit(0)
sys.exit(1)
PY
  then
    echo "verified: $name"
  else
    echo "no expected trusted publisher for $name" >&2
    failed=1
  fi
done < <(python3 -c "
import json, sys
d = json.load(open(sys.argv[1]))
for p in d['packages']:
    print(p['name'])
" "$packages_file")

if [ "$failed" -ne 0 ]; then
  echo "trusted publisher registration failed" >&2
  exit 1
fi
echo "PASS: trusted publishers registered and verified"
