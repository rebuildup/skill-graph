#!/usr/bin/env bash
# scripts/check/plugin/bin.sh — verify the Agent Plugins bundled-binary payload
# (#398): shim syntax, exec bits, and SHA256SUMS integrity for whichever
# platform binaries are committed.
#
# Bundled binaries are NOT committed on every branch: linux-x64 lands
# with the plugin-distribution PR and the remaining platforms are added
# by the plugin-bin workflow. Absence is therefore a warning by default;
# set PLUGIN_BIN_REQUIRED=1 (e.g. a release/freeze gate) to make it a
# hard failure; PLUGIN_BIN_REQUIRED=strict additionally requires the
# exact four-platform set. PLUGIN_BIN_DIR overrides the payload dir so
# scripts/test/check/plugin-bin.sh can exercise subsets without
# touching the committed tree.
set -uo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
bin_dir="${PLUGIN_BIN_DIR:-$root/plugins/skill-graph/bin}"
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

sha256_stream() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum | awk '{print $1}'
    else
        shasum -a 256 | awk '{print $1}'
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
    if [ "${PLUGIN_BIN_REQUIRED:-0}" = "1" ] || [ "${PLUGIN_BIN_REQUIRED:-0}" = "strict" ]; then
        note "PLUGIN_BIN_REQUIRED=${PLUGIN_BIN_REQUIRED} but no bundled binaries under $bin_dir"
        exit 1
    fi
    note "no bundled platform binaries committed yet (plugin-bin workflow"
    note "adds linux-arm64/darwin-*); skipping checksum verification"
    exit "$fail"
fi

# Strict mode (#447 / #411 review): PLUGIN_BIN_REQUIRED=strict (the
# freeze/release gate) must see the EXACT four-platform set — a
# partial set (1-3 binaries) silently ships a plugin that fails on
# the missing platforms. PLUGIN_BIN_REQUIRED=1 keeps the weaker
# non-empty contract used by the incremental plugin-bin workflow
# jobs, which legitimately handle one platform pair at a time.
if [ "${PLUGIN_BIN_REQUIRED:-0}" = "strict" ]; then
    want_all="$(printf '%s\n' "${targets_all[@]}" | LC_ALL=C sort)"
    got_all="$(printf '%s\n' "${present[@]}" | LC_ALL=C sort)"
    if [ "$want_all" != "$got_all" ]; then
        note "PLUGIN_BIN_REQUIRED=strict requires exactly the 4-platform set"
        note "  want: ${targets_all[*]}"
        note "  got:  ${present[*]}"
        fail=1
    fi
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

# 4. Provenance (#447 / #411 review): when
#    PLUGIN_BIN_PROVENANCE_TGZ points at the APPROVED frozen
#    metapackage .tgz, every committed bundled binary must be
#    byte-identical to package/plugin/bin/<name> inside it, and the
#    committed SHA256SUMS must equal the frozen one. Self-consistency
#    of SHA256SUMS alone cannot prove the binaries are the artifacts
#    the freeze approved.
prov="${PLUGIN_BIN_PROVENANCE_TGZ:-}"
if [ -n "$prov" ]; then
    if [ ! -f "$prov" ]; then
        note "PLUGIN_BIN_PROVENANCE_TGZ not found: $prov"
        fail=1
    else
        for name in "${present[@]}"; do
            f="skill-graph-$name"
            inner="$(tar -xzOf "$prov" "package/plugin/bin/$f" 2>/dev/null | sha256_stream)"
            if [ -z "$inner" ]; then
                note "provenance: $f absent from $prov"
                fail=1
                continue
            fi
            got="$(sha256_of "$bin_dir/$f")"
            if [ "$inner" != "$got" ]; then
                note "provenance: $f differs from frozen artifact (frozen=$inner committed=$got)"
                fail=1
            fi
        done
        if [ -f "$sums" ]; then
            if ! tar -xzOf "$prov" package/plugin/bin/SHA256SUMS 2>/dev/null | cmp -s - "$sums"; then
                note "provenance: committed SHA256SUMS differs from frozen plugin/bin/SHA256SUMS"
                fail=1
            fi
        fi
    fi
fi

if [ "$fail" -ne 0 ]; then
    note "FAILED"
    exit 1
fi
note "ok (${#present[@]} bundled binary/binaries verified: ${present[*]})"
exit 0
