#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
img=$PWD/out/arm/forja-uefi.img
[[ -s $img ]] || { echo "Falta $img" >&2; exit 1; }
log=$PWD/out/arm/qemu.log
rc=0
podman exec forja-qemu timeout 180 qemu-system-aarch64 -M virt -cpu cortex-a72 -m 2048 -smp 2     -bios /usr/share/edk2/aarch64/QEMU_EFI.fd -nographic -nic none     -drive "file=$img,format=raw,if=virtio,snapshot=on" > "$log" 2>&1 || rc=$?
[[ $rc == 0 || $rc == 124 ]]
grep -F 'forja-arm login:' "$log"
