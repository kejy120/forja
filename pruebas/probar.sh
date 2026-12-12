#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
modo=uefi
headless=no
for opcion in "$@"; do
    case $opcion in
        --bios|--uefi) modo=${opcion#--} ;;
        --headless) headless=si ;;
        *) echo 'Uso: ./pruebas/probar.sh [--bios|--uefi] [--headless]' >&2; exit 2 ;;
    esac
done
shopt -s nullglob
imagenes=(out/*.iso)
if (( ${#imagenes[@]} != 1 )) || [[ ! -s ${imagenes[0]} ]]; then
    echo 'Se necesita exactamente una ISO no vacía en out/.' >&2
    exit 1
fi
args=(-m 1024 -machine 'q35,accel=kvm:tcg' -boot d -cdrom "${imagenes[0]}" -nic none)
if [[ $modo == uefi ]]; then
    dir=/usr/share/edk2/x64
    codigo=$dir/OVMF_CODE.4m.fd
    vars=$dir/OVMF_VARS.4m.fd
    [[ -r $codigo && -r $vars ]] || { echo 'Falta edk2-ovmf en Arch.' >&2; exit 1; }
    args+=(-drive "if=pflash,format=raw,readonly=on,file=$codigo"
           -drive "if=pflash,format=raw,snapshot=on,file=$vars")
fi
if [[ $headless == si ]]; then
    args+=(-display none -serial mon:stdio)
fi
exec qemu-system-x86_64 "${args[@]}"
