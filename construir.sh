#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"

if (( $# == 0 )); then
    echo 'Se creará o reutilizará forja-build (Distrobox con privilegios de root).'
    echo 'Se actualizará Arch y se instalarán archiso, qemu-full y edk2-ovmf dentro.'
    [[ -t 0 ]] || { echo 'Sin terminal, se requiere --si.' >&2; exit 2; }
    read -r -p '¿Continuar? [s/N] ' respuesta
    [[ $respuesta =~ ^[sS]([iIíÍ])?$ ]] || exit 1
elif (( $# != 1 )) || [[ $1 != --si ]]; then
    echo 'Uso: ./construir.sh [--si]' >&2
    exit 2
fi

box=forja-build
if ! distrobox list --root --no-color | awk -F'|' -v box="$box" '
    {gsub(/^[[:space:]]+|[[:space:]]+$/, "", $2)}
    $2 == box {found=1} END {exit !found}'; then
    distrobox create --root --yes --name "$box" --image docker.io/library/archlinux:latest
fi

distrobox enter --root "$box" -- sudo pacman -Syu --needed --noconfirm archiso qemu-full edk2-ovmf
distrobox enter --root "$box" -- sudo mkarchiso -v -w work -o out iso/
