#!/usr/bin/env bash
# release/pluginBinBuild.sh — build plugins/skill-graph/bin/skill-graph-<os>-<arch>
# for the Agent Plugins bundled-binary payload (#398).
#
# Usage:
#   release/pluginBinBuild.sh <target> [<target> ...]   build + install binaries
#   release/pluginBinBuild.sh --sums                    regenerate bin/SHA256SUMS
#
# <target> is one of: linux-x64 linux-arm64 darwin-x64 darwin-arm64.
#
# Linux targets build with `cargo build --release --target`; on x64
# hosts aarch64-linux-gnu cross-compiles and additionally needs an
# aarch64 cross gcc for the bundled sqlite C build
# (gcc-aarch64-linux-gnu on Debian/Ubuntu). On native aarch64 hosts it
# builds natively so the bytes match the artifact-verify freeze.
# Darwin targets build natively on macOS runners; cross-compiling to
# Apple targets from Linux requires osxcross — set OSXCROSS_HOME to the
# osxcross checkout and the script wires linker/CC/AR/SDKROOT. Missing
# toolchains fail with a clear message instead of a linker error.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../../.." && pwd)"
bin_dir="$root/plugins/skill-graph/bin"

# Fixed order keeps SHA256SUMS deterministic regardless of build order.
targets_all=(linux-x64 linux-arm64 darwin-x64 darwin-arm64)

triple_for() {
    case "$1" in
        linux-x64)     echo "x86_64-unknown-linux-gnu" ;;
        linux-arm64)   echo "aarch64-unknown-linux-gnu" ;;
        darwin-x64)    echo "x86_64-apple-darwin" ;;
        darwin-arm64)  echo "aarch64-apple-darwin" ;;
        *) return 1 ;;
    esac
}

write_sums() {
    mkdir -p "$bin_dir"
    local out="$bin_dir/SHA256SUMS"
    : > "$out"
    local name f
    for name in "${targets_all[@]}"; do
        f="$bin_dir/skill-graph-$name"
        [ -f "$f" ] || continue
        # sha256sum -c compatible: "<hash>  <basename>"; checks run with
        # cwd = bin dir (see scripts/check/plugin-bin.sh).
        if command -v sha256sum >/dev/null 2>&1; then
            (cd "$bin_dir" && sha256sum "skill-graph-$name") >> "$out"
        else
            (cd "$bin_dir" && shasum -a 256 "skill-graph-$name") >> "$out"
        fi
    done
    echo "wrote $out"
}

strip_bin() {
    local f=$1
    # GNU strip handles ELF; llvm-strip handles ELF and Mach-O. Target-
    # prefixed strippers from cross toolchains are tried last.
    if strip "$f" 2>/dev/null; then return 0; fi
    if command -v llvm-strip >/dev/null 2>&1 && llvm-strip "$f" 2>/dev/null; then
        return 0
    fi
    local s
    for s in $(compgen -c | grep -- '-strip$' | sort -u); do
        if "$s" "$f" 2>/dev/null; then return 0; fi
    done
    echo "note: strip unavailable for $(basename "$f"); keeping unstripped binary" >&2
    return 0
}

ensure_rust_target() {
    local triple=$1 tc
    # rust-toolchain.toml pins the toolchain; resolve it explicitly so
    # `target list/add` act on the same rustc cargo will use.
    tc="$(cd "$root" && rustup show active-toolchain 2>/dev/null | awk '{print $1}')"
    if [ -n "$tc" ] && rustup target list --installed --toolchain "$tc" 2>/dev/null | grep -qx "$triple"; then
        return 0
    fi
    echo "installing rust target $triple ..." >&2
    if [ -n "$tc" ]; then
        rustup target add --toolchain "$tc" "$triple" || {
            echo "error: cannot add rust target $triple" >&2
            return 1
        }
    else
        rustup target add "$triple" || {
            echo "error: cannot add rust target $triple (rustup target add $triple)" >&2
            return 1
        }
    fi
}

setup_cross() {
    local triple=$1 name=$2
    case "$triple" in
        aarch64-unknown-linux-gnu)
            if [ "$(uname -m)" = "aarch64" ]; then
                # Native arm64 host: the default cc driver already links
                # byte-identically to artifact-verify's freeze (#225 r10);
                # no cross toolchain or linker override needed.
                return 0
            fi
            # Bundled sqlite3.c is compiled by the cc crate, which knows
            # the aarch64-linux-gnu-gcc prefix; the final link needs the
            # same driver via the target linker setting.
            if ! command -v aarch64-linux-gnu-gcc >/dev/null 2>&1; then
                echo "error: $name cross build needs aarch64-linux-gnu-gcc" >&2
                echo "       (Debian/Ubuntu: sudo apt-get install gcc-aarch64-linux-gnu)" >&2
                return 1
            fi
            export "CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc"
            ;;
        *apple-darwin)
            if [ "$(uname -s)" = "Darwin" ]; then
                # Native macOS cross (e.g. arm64 host -> x86_64 target)
                # is handled by the Apple clang driver; nothing to set.
                return 0
            fi
            local osxcross="${OSXCROSS_HOME:-}"
            if [ -z "$osxcross" ] || [ ! -d "$osxcross/bin" ]; then
                echo "error: $name cross build from Linux needs osxcross" >&2
                echo "       set OSXCROSS_HOME to an osxcross checkout providing" >&2
                echo "       $triple clang + SDK (or build on a macOS runner)." >&2
                return 1
            fi
            local ccbin="$osxcross/bin/$triple-clang"
            if [ ! -x "$ccbin" ]; then
                echo "error: osxcross toolchain missing $ccbin" >&2
                return 1
            fi
            local upper
            upper="$(echo "$triple" | tr 'a-z-' 'A-Z_')"
            export "CARGO_TARGET_${upper}_LINKER=$ccbin"
            export "CC_$upper=$ccbin"
            export "CXX_$upper=$ccbin"
            export "AR_$upper=$osxcross/bin/$triple-ar"
            # libsqlite3-sys bundled build needs an SDKROOT for the C compile.
            local sdk=""
            for cand in "$osxcross"/target/SDK/MacOSX*.sdk "$osxcross"/target/SDK/*.sdk; do
                [ -d "$cand" ] && sdk="$cand" && break
            done
            if [ -n "$sdk" ]; then
                export SDKROOT="$sdk"
                export "CFLAGS_$upper=-isysroot $sdk"
                export "CXXFLAGS_$upper=-isysroot $sdk"
            fi
            ;;
    esac
    return 0
}

build_one() {
    local name=$1 triple bin src dst
    triple="$(triple_for "$name")" || { echo "unknown target: $name" >&2; return 1; }
    echo "== $name ($triple) ==" >&2
    ensure_rust_target "$triple" || return 1
    setup_cross "$triple" "$name" || return 1
    (cd "$root" && cargo build --release --locked --target "$triple") || {
        echo "error: cargo build failed for $name" >&2
        return 1
    }
    bin="$root/target/$triple/release/skill-graph"
    [ -x "$bin" ] || { echo "error: built binary missing: $bin" >&2; return 1; }
    strip_bin "$bin"
    dst="$bin_dir/skill-graph-$name"
    mkdir -p "$bin_dir"
    cp "$bin" "$dst"
    chmod 755 "$dst"
    echo "installed $dst" >&2
}

main() {
    if [ "${1:-}" = "--sums" ]; then
        write_sums
        return 0
    fi
    if [ "$#" -eq 0 ]; then
        echo "usage: $0 <target>... | --sums" >&2
        echo "targets: ${targets_all[*]}" >&2
        return 2
    fi
    local t
    for t in "$@"; do
        build_one "$t" || return 1
    done
    # Keep SHA256SUMS in sync with whatever binaries are present.
    write_sums
}

main "$@"
