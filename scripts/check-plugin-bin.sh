#!/usr/bin/env bash
# check-plugin-bin.sh — verify the Agent Plugins bundled-binary payload
# (#398): shim syntax, exec bits, and SHA256SUMS integrity for whichever
# platform binaries are committed.
#
# Bundled binaries are NOT committed on every branch: linux-x64 lands
# with the plugin-distribution PR and the remaining platforms are added
# by the plugin-bin workflow. Absence is therefore a warning by default;
# set PLUGIN_BIN_REQUIRED=1 (e.g. a release/freeze gate) to make it a
# hard failure.
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/.." && pwd)"
bin_dir="$root/plugins/skill-graph/bin"
shim="$bin_dir/skill-graph"

fail=0
note() { echo "check-plugin-bin: $*" >&2; }

sha256_of() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    else
        shasum -a 256 "$1" | awk '{print $1}'
    fi
}

# 1. Shim must parse and be executable.
if [ ! -f "$shim" ]; then
    note "missing $shim"
    fail=1
else
    if ! sh -n "$shim" 2>/dev/null; then
        note "shim fails 'sh -n' syntax check: $shim"
        fail=1
    fi
    if [ ! -x "$shim" ]; then
        note "shim is not executable: $shim"
        fail=1
    fi
fi

# 2. Platform binaries present in the tree.
targets_all=(linux-x64 linux-arm64 darwin-x64 darwin-arm64)
present=()
for name in "${targets_all[@]}"; do
    f="$bin_dir/skill-graph-$name"
    if [ -f "$f" ]; then
        present+=("$name")
        if [ ! -x "$f" ]; then
            note "bundled binary not executable: skill-graph-$name"
            fail=1
        fi
    fi
done

if [ "${#present[@]}" -eq 0 ]; then
    if [ "${PLUGIN_BIN_REQUIRED:-0}" = "1" ]; then
        note "PLUGIN_BIN_REQUIRED=1 but no bundled binaries under $bin_dir"
        exit 1
    fi
    note "no bundled platform binaries committed yet (plugin-bin workflow"
    note "adds linux-arm64/darwin-*); skipping checksum verification"
    exit "$fail"
fi

# 3. Every committed binary must match its SHA256SUMS line.
sums="$bin_dir/SHA256SUMS"
if [ ! -f "$sums" ]; then
    note "bundled binaries present but $sums is missing"
    fail=1
else
    for name in "${present[@]}"; do
        f="skill-graph-$name"
        want="$(awk -v f="$f" '$2 == f {print $1}' "$sums")"
        if [ -z "$want" ]; then
            note "$f has no SHA256SUMS entry"
            fail=1
            continue
        fi
        got="$(sha256_of "$bin_dir/$f")"
        if [ "$got" != "$want" ]; then
            note "$f checksum mismatch (sums=$want actual=$got)"
            fail=1
        fi
    done
    # Warn (not fail) about sums entries whose binary is absent —
    # platforms land incrementally via the plugin-bin workflow.
    for name in "${targets_all[@]}"; do
        f="skill-graph-$name"
        if ! printf '%s\n' "${present[@]}" | grep -qx "$name"; then
            if awk -v f="$f" '$2 == f {found=1} END {exit !found}' "$sums"; then
                note "SHA256SUMS lists $f but the binary is not committed"
            fi
        fi
    done
fi

if [ "$fail" -ne 0 ]; then
    note "FAILED"
    exit 1
fi
note "ok (${#present[@]} bundled binary/binaries verified: ${present[*]})"
exit 0
