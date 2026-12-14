#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
shopt -s nullglob
imagenes=(out/*.iso)
(( ${#imagenes[@]} )) || { echo 'No hay ISO en out/.' >&2; exit 1; }
estado=0
for iso in "${imagenes[@]}"; do
    bytes=$(stat -Lc %s -- "$iso")
    printf '%s: %s bytes\n' "$iso" "$bytes"
    if [[ ! -f $iso ]] || (( bytes == 0 || bytes > 1610612736 )); then
        echo 'ISO inválida o superior a 1,5 GiB.' >&2
        estado=1
    fi
done
exit "$estado"
