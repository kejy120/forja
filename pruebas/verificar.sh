#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."

estado=0
cargo test --manifest-path herramientas/Cargo.toml --locked --workspace || estado=1
cargo test --manifest-path instalador/Cargo.toml --locked --workspace --features gui || estado=1
cargo test --manifest-path oficina/Cargo.toml --locked --workspace || estado=1
if command -v podman >/dev/null && [[ -d ${GNUPGHOME:-$HOME/.local/share/forja-firma} ]]; then pruebas/actualizaciones-e2e.sh || estado=1; fi
for iso in out-rootless/*.iso; do
    [[ -f $iso ]] || continue
    (( $(stat -c %s "$iso") <= 1073741824 )) || { echo "ISO > 1 GiB: $iso" >&2; estado=1; }
    bash -n iso/airootfs/usr/local/bin/forja-live-inicio iso/airootfs/root/.bash_profile || estado=1
    if [[ ${FORJA_GUI_QEMU:-} == 1 ]]; then
        for m in --uefi --bios; do pruebas/gui-qemu.sh "$m" || estado=1; pruebas/gui-qemu.sh "$m" --seguro || estado=1; done
    fi
done
exit "$estado"
