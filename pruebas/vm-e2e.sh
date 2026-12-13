#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
script=pruebas/vm/ejecutar.py
if [[ ${1:-} == --sin-iso ]]; then
    shift
    script=pruebas/vm/sin_iso.py
fi
# Sin QEMU en el host se usa la Distrobox rootless forja-qemu, que comparte /dev/kvm.
if ! command -v qemu-system-x86_64 >/dev/null && [[ ${1:-} != --solo-datos ]] \
    && command -v distrobox >/dev/null && [[ -z ${CONTAINER_ID:-} ]]; then
    # Matar distrobox no llega al proceso interno: la señal se reenvía para que limpie.
    trap 'distrobox enter forja-qemu -- pkill -TERM -f "python3 -B $script" || true; wait' INT TERM
    distrobox enter forja-qemu -- env "JCODE_SCRATCH_DIR=${JCODE_SCRATCH_DIR:-}" \
        python3 -B "$script" "$@" &
    wait $! || exit $?
    exit 0
fi
exec python3 -B "$script" "$@"
