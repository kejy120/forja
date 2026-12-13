#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"

if (( EUID == 0 )); then
    echo 'No uses sudo: ejecuta ./construir.sh --si como tu usuario. La contraseña se pedirá solo para el Distrobox root.' >&2
    exit 2
fi

preparar() {
    local bin=iso/airootfs/usr/local/bin datos=iso/airootfs/usr/share/forja
    cargo build --release --locked --manifest-path herramientas/Cargo.toml --target-dir herramientas/target
    cargo build --release --locked --manifest-path instalador/Cargo.toml --target-dir instalador/target --features gui
    cargo build --release --locked --manifest-path oficina/Cargo.toml --target-dir oficina/target
    install -Dm755 -t "$bin" herramientas/target/release/forja-{tema,motor,perfil,red,app,migrar,tweaks,android,enlace,compat,widgets,drivers,pantalla} \
        instalador/target/release/forja-install{,-gui} oficina/target/release/forja-{calc,texto}
    install -Dm644 herramientas/forja-motor/motores.toml "$datos/motores.toml"
    cp -R temas perfiles "$datos/"
}

if (( $# == 1 )) && [[ $1 == --solo-preparar ]]; then
    preparar
    exit 0
fi

if (( $# == 0 )); then
    echo 'Se creará o reutilizará forja-build (Distrobox con privilegios de root).'
    echo 'Se actualizará Arch y se instalarán archiso, qemu-full y edk2-ovmf dentro.'
    [[ -t 0 ]] || { echo 'Sin terminal, se requiere --si.' >&2; exit 2; }
    read -r -p '¿Continuar? [s/N] ' respuesta
    [[ $respuesta =~ ^[sS]([iIíÍ])?$ ]] || exit 1
elif (( $# != 1 )) || [[ $1 != --si ]]; then
    echo 'Uso: ./construir.sh [--si|--solo-preparar]' >&2
    exit 2
fi

preparar
box=forja-build
if ! distrobox list --root --no-color | awk -F'|' -v box="$box" '
    {gsub(/^[[:space:]]+|[[:space:]]+$/, "", $2)}
    $2 == box {found=1} END {exit !found}'; then
    distrobox create --root --yes --name "$box" --image docker.io/library/archlinux:latest
fi

distrobox enter --root "$box" -- sudo pacman -Syu --needed --noconfirm archiso qemu-full edk2-ovmf
distrobox enter --root "$box" -- sudo mkarchiso -v -w work -o out iso/
