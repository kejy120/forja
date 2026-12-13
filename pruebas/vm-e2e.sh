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
    # El PID de la prueba evita cancelar otras ejecuciones de Distrobox.
    pidfile=$(mktemp "${JCODE_SCRATCH_DIR:-$HOME}/forja-vm-pid.XXXXXX")
    trap 'rm -f -- "$pidfile"' EXIT
    cancelar() {
        local codigo=$1 pid
        if read -r pid < "$pidfile" && [[ $pid =~ ^[0-9]+$ ]]; then
            kill -TERM "$pid" 2>/dev/null || true
            wait "$hijo" || true
        else
            kill -TERM "$hijo" 2>/dev/null || true
        fi
        exit "$codigo"
    }
    trap 'cancelar 130' INT
    trap 'cancelar 143' TERM
    distrobox enter forja-qemu -- env "JCODE_SCRATCH_DIR=${JCODE_SCRATCH_DIR:-}" \
        bash -c 'printf "%s\n" "$$" > "$1"; shift; exec python3 -B "$@"' _ "$pidfile" "$script" "$@" &
    hijo=$!
    wait "$hijo" || exit $?
    exit 0
fi
exec python3 -B "$script" "$@"
