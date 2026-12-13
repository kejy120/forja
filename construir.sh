#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"

if (( EUID == 0 )); then
    echo 'No uses sudo: ejecuta ./construir.sh --si como tu usuario. La contraseña se pedirá solo para el Distrobox root.' >&2
    exit 2
fi

preparar() {
    local bin=iso/airootfs/usr/local/bin datos=iso/airootfs/usr/share/forja
    install -Dm644 -t iso/airootfs/usr/share/pacman/keyrings paquetes/forja-keyring/forja{.gpg,-trusted,-revoked}
    cargo build --release --locked --manifest-path herramientas/Cargo.toml --target-dir herramientas/target
    cargo build --release --locked --manifest-path instalador/Cargo.toml --target-dir instalador/target --features gui
    cargo build --release --locked --manifest-path oficina/Cargo.toml --target-dir oficina/target
    install -Dm755 -t "$bin" herramientas/target/release/forja-{tema,motor,perfil,red,app,migrar,tweaks,android,enlace,compat,widgets,drivers,pantalla,gestos} \
        instalador/target/release/forja-install{,-gui} oficina/target/release/forja-{calc,texto}
    install -Dm644 herramientas/forja-motor/motores.toml "$datos/motores.toml"
    cp -R temas perfiles "$datos/"
}

if (( $# == 1 )) && [[ $1 == --solo-preparar ]]; then
    preparar
    exit 0
fi

if (( $# == 1 )) && [[ $1 == --sin-root ]]; then
    [[ $(podman info --format '{{.Host.Security.Rootless}}') == true ]] || {
        echo 'Se requiere Podman rootless local.' >&2
        exit 2
    }
    preparar
    mkdir -p out-rootless
    podman run --rm -i --privileged -v "$PWD/iso:/perfil:ro" -v "$PWD/out-rootless:/salida" \
        docker.io/library/archlinux:latest bash -euo pipefail <<'ARCH'
pacman-key --init
pacman-key --populate archlinux
pacman -Syu --needed --noconfirm archiso
# Podman ya creó el espacio de usuarios. No se puede montar devtmpfs ni
# mapear otro rango de UID con -N, pero sí usar los bind mounts de Arch.
for script in /usr/bin/pacstrap /usr/bin/arch-chroot; do
    grep -q '^unshare_setup()' "$script"
    grep -q '^  setup=chroot_setup$' "$script"
    sed -i 's/^  setup=chroot_setup$/  setup=unshare_setup/' "$script"
done
mkarchiso -v -w /trabajo -o /salida /perfil
ARCH
    exit 0
fi

if (( $# == 0 )); then
    echo 'Se creará o reutilizará forja-build (Distrobox con privilegios de root).'
    echo 'Se actualizará Arch y se instalarán archiso, qemu-full y edk2-ovmf dentro.'
    [[ -t 0 ]] || { echo 'Sin terminal, se requiere --si.' >&2; exit 2; }
    read -r -p '¿Continuar? [s/N] ' respuesta
    [[ $respuesta =~ ^[sS]([iIíÍ])?$ ]] || exit 1
elif (( $# != 1 )) || [[ $1 != --si ]]; then
    echo 'Uso: ./construir.sh [--si|--solo-preparar|--sin-root]' >&2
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
