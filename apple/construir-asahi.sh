#!/usr/bin/env bash
# Genera un paquete para asahi-installer. Requiere un root AArch64 ya preparado.
set -euo pipefail
cd -- "$(dirname -- "$0")/.."
root=${1:?Uso: apple/construir-asahi.sh ROOTFS URL_BASE}
base=${2:?Uso: apple/construir-asahi.sh ROOTFS URL_BASE}
[[ $base =~ ^https://[A-Za-z0-9./_~:-]+$ ]] || { echo 'URL_BASE debe ser https simple' >&2; exit 2; }
for p in linux-asahi asahi-scripts asahi-fwextract mesa-asahi m1n1 uboot-asahi grub; do
    pacman --root "$root" -Q "$p" >/dev/null
done
test -s "$root/boot/grub/arm64-efi/core.efi"
test -d "$root/boot/efi/m1n1"
for bin in forja-install forja-drivers forja-compat; do
    LC_ALL=C readelf -h "$root/usr/local/bin/$bin" | grep -q 'Machine:.*AArch64'
done
uuid=725346d2-f127-47bc-b464-9dd46155e8d6
grep -Fq "$uuid" "$root/etc/fstab"
out=$PWD/out/apple
zip=$out/forja-asahi.zip
json=$out/installer_data.json
[[ ! -e $zip && ! -e $json ]] || { echo 'Ya existe salida' >&2; exit 1; }
mkdir -p "$out"
work=$(mktemp -d "$out/.asahi.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work/esp/EFI/BOOT"
cp "$root/boot/grub/arm64-efi/core.efi" "$work/esp/EFI/BOOT/BOOTAA64.EFI"
cp -r "$root/boot/efi/m1n1" "$work/esp/"
size=$(du -sbx "$root" | cut -f1)
size=$(((size + size / 8 + 268435456 + 4095) / 4096 * 4096))
truncate -s "$size" "$work/root.img"
mkfs.ext4 -q -U "$uuid" -L asahi-root -O '^metadata_csum' -d "$root" "$work/root.img"
(cd "$work" && zip -q -r "$zip.part" esp root.img)
cat > "$json.part" <<JSON
{"os_list":[{"name":"Forja Linux","default_os_name":"Forja Linux","boot_object":"m1n1.bin","next_object":"m1n1/boot.bin","package":"$base/forja-asahi.zip","supported_fw":["12.3","12.3.1","13.5","14.8.3"],"extras":{},"partitions":[{"name":"EFI","type":"EFI","size":"524288000B","format":"fat","volume_id":"0x2abf9f91","copy_firmware":true,"copy_installer_data":true,"source":"esp"},{"name":"Root","type":"Linux","size":"${size}B","expand":true,"image":"root.img"}]}]}
JSON
python3 -m json.tool "$json.part" >/dev/null
mv "$zip.part" "$zip"
mv "$json.part" "$json"
