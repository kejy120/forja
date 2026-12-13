#!/usr/bin/env bash
# Publica v1 y v2 en un directorio y actualiza un contenedor Arch sin red.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
raiz=$PWD
trabajo=$(mktemp -d)
trap 'rm -rf -- "$trabajo"' EXIT
cargo build --release --locked --manifest-path herramientas/Cargo.toml
mkdir "$trabajo/bin" "$trabajo/repo"
for nombre in paquetes/*/; do
    nombre=${nombre%/}; nombre=${nombre##*/}
    [[ $nombre == forja-base || $nombre == forja-keyring ]] || printf '#!/bin/sh\necho %s\n' "$nombre" > "$trabajo/bin/$nombre"
done
printf '#!/bin/sh\n' > "$trabajo/bin/forja-install-gui"
install -m755 herramientas/target/release/forja-actualizar "$trabajo/bin/"
chmod +x "$trabajo/bin"/*
BIN=$trabajo/bin VERSION=0.1.0 SALIDA=$trabajo/repo ./publicar.sh >/dev/null
nombre=forja-e2e-$$
podman run -d --rm --pull=never --network=none --init --name "$nombre" -v "$trabajo/repo:/repo:ro,Z" \
    -v "$raiz/paquetes/forja-keyring:/claves:ro,Z" archlinux sleep infinity >/dev/null
trap 'podman rm -f "$nombre" >/dev/null; rm -rf -- "$trabajo"' EXIT
contenedor() { podman exec "$nombre" bash -ec "$1"; }
contenedor "install -m644 -t /usr/share/pacman/keyrings /claves/forja*
    pacman-key --init >/dev/null 2>&1; pacman-key --populate forja >/dev/null 2>&1
    printf '[options]\\nArchitecture = auto\\nSigLevel = Required\\n[forja]\\nSigLevel = Required TrustedOnly\\nServer = file:///repo/estable/\$arch\\n' > /etc/pacman.conf"
contenedor 'pacman -Sydd --noconfirm forja-actualizar forja-base >/dev/null && pacman -Q forja-base'
printf '# Forja 0.2.0\n\nNueva función de prueba: aviso de capturas.\n' > "$trabajo/NOVEDADES.md"
cp NOVEDADES.md "$trabajo/NOVEDADES.orig"
cp "$trabajo/NOVEDADES.md" NOVEDADES.md
trap 'cp "$trabajo/NOVEDADES.orig" "$raiz/NOVEDADES.md"; podman rm -f "$nombre" >/dev/null; rm -rf -- "$trabajo"' EXIT
BIN=$trabajo/bin VERSION=0.2.0 SALIDA=$trabajo/repo ./publicar.sh >/dev/null
cp "$trabajo/NOVEDADES.orig" NOVEDADES.md
salida=$(contenedor 'forja-actualizar comprobar')
grep -q 'forja-base 0.1.0-1 -> 0.2.0-1' <<< "$salida"
grep -q 'Nueva función de prueba' <<< "$salida"
contenedor 'pacman -Syudd --noconfirm >/dev/null && forja-actualizar migrar && forja-actualizar migrar && pacman -Q forja-base' | grep -q 'forja-base 0.2.0-1'
# Un índice alterado debe rechazarse.
printf x >> "$trabajo/repo/estable/x86_64/forja.db"
if contenedor 'pacman -Syy' >/dev/null 2>&1; then echo 'Firma alterada aceptada' >&2; exit 1; fi
echo 'Actualización e2e correcta'
