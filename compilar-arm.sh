#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
target=aarch64-unknown-linux-gnu
if [[ $(uname -m) != aarch64 ]]; then
    export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=${CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER:-aarch64-linux-gnu-gcc}
    command -v "$CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER" >/dev/null || { echo 'Falta linker AArch64' >&2; exit 1; }
    export CC_aarch64_unknown_linux_gnu=${CC_aarch64_unknown_linux_gnu:-$CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER}
fi
out=${FORJA_ARM_OUT:-$PWD/out-arm}
mkdir -p "$out/bin"
for ws in herramientas instalador oficina; do
    extra=()
    [[ $ws != instalador ]] || extra=(--features gui)
    cargo build "${extra[@]}" --manifest-path "$ws/Cargo.toml" --locked --workspace --bins --target "$target" --target-dir "$out/$ws" --release
    for bin in "$out/$ws/$target/release/"forja-*; do
        [[ -f $bin && -x $bin ]] || continue
        LC_ALL=C readelf -h "$bin" | grep -q 'Machine:.*AArch64'
        install -m755 "$bin" "$out/bin/"
    done
done
test -x "$out/bin/forja-install"
test -x "$out/bin/forja-install-gui"
