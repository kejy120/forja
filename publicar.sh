#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
RAIZ=$PWD
CLAVES=${CLAVES:-$RAIZ/paquetes/forja-keyring}
export GNUPGHOME=${GNUPGHOME:-$HOME/.local/share/forja-firma}
FIRMA=$(cut -d: -f1 "$CLAVES/forja-trusted")
: "${VERSION:?Versión de la entrega}" "${SALIDA:?Directorio estático}"
canal=${CANAL:-estable}
arch_destino=${ARCH:-$(uname -m)}
[[ $VERSION =~ ^[0-9]+(\.[0-9]+)*$ && $FIRMA =~ ^[A-F0-9]{40}$ ]]
[[ $canal == estable || $canal == pruebas ]]
[[ $arch_destino == x86_64 || $arch_destino == aarch64 ]]
if [[ -z ${BIN:-} ]]; then
    target=$arch_destino-unknown-linux-gnu
    BIN=$RAIZ/target/publicar/$target/release
    for proyecto in herramientas oficina instalador; do
        opciones=()
        if [[ $proyecto == instalador ]]; then opciones+=(--features gui); fi
        cargo build --locked --release --target "$target" --target-dir target/publicar --manifest-path "$proyecto/Cargo.toml" "${opciones[@]}"
    done
fi
mkdir -p "$SALIDA/$canal/$arch_destino"
destino=$(realpath "$SALIDA/$canal/$arch_destino")
trabajo=$(mktemp -d)
trap 'rm -rf -- "$trabajo"' EXIT
mkdir "$trabajo/repo"
for receta in paquetes/*/PKGBUILD; do (
    source "$receta"
    pkgdir=$trabajo/$pkgname
    package
    cd "$pkgdir"
    arquitectura=$arch_destino
    if [[ ${arch[0]} == any ]]; then arquitectura=any; fi
    archivo=$trabajo/repo/$pkgname-$pkgver-$pkgrel-$arquitectura.pkg.tar.zst
    [[ ! -e $destino/${archivo##*/} ]] || { echo 'Versión ya publicada' >&2; exit 1; }
    {
        printf 'pkgname = %s\npkgver = %s-%s\npkgdesc = %s\narch = %s\n' "$pkgname" "$pkgver" "$pkgrel" "$pkgdesc" "$arquitectura"
        printf 'size = %s\nbuilddate = %s\n' "$(du -sb usr | cut -f1)" "$(date +%s)"
        for dep in "${depends[@]}"; do echo "depend = $dep"; done
    } > .PKGINFO
    tar --owner=0 --group=0 --zstd -cf "$archivo" .PKGINFO usr
    gpg --batch --local-user "$FIRMA" --detach-sign "$archivo"
); done
cd "$trabajo/repo"
if command -v repo-add >/dev/null; then
    repo-add --include-sigs forja.db.tar.gz ./*.pkg.tar.zst
else
    podman run --rm --pull=never --network=none -v "$PWD:/repo:Z" -w /repo archlinux bash -ec 'repo-add --include-sigs forja.db.tar.gz ./*.pkg.tar.zst'
fi
gpg --batch --local-user "$FIRMA" --detach-sign forja.db.tar.gz
cp -- *.pkg.tar.zst{,.sig} "$destino/"
cp forja.db.tar.gz.sig "$destino/forja.db.sig"
cp forja.db.tar.gz "$destino/forja.db"
if [[ ${GITHUB:-0} == 1 ]]; then
    cd "$RAIZ"
    tag=forja-$canal-$arch_destino
    gh release view "$tag" >/dev/null 2>&1 || gh release create "$tag" --title "$tag" --notes-file NOVEDADES.md --latest=false
    gh release upload "$tag" "$trabajo"/repo/*.pkg.tar.zst{,.sig}
    gh release upload "$tag" "$destino/forja.db.sig" "$destino/forja.db" --clobber
fi
