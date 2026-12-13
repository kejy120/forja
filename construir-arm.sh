#!/usr/bin/env bash
set -euo pipefail
cd -- "$(dirname -- "$0")"
if [[ ${1:-} == --sin-root ]]; then
    shift
    (( EUID != 0 )) || exit 2
    exec podman unshare unshare -m --propagation private ./construir-arm.sh --interno "$@"
fi
modo=${1:-uefi}
if [[ $modo != --interno ]]; then
    (( EUID == 0 )) || { echo 'Usa --sin-root' >&2; exit 2; }
    exec unshare -m --propagation private ./construir-arm.sh --interno "$@"
fi
shift
placa=${1:-uefi}
case $placa in
    uefi) kernel=(linux-aarch64) ;;
    rpi) kernel=(linux-rpi raspberrypi-bootloader firmware-raspberrypi) ;;
    *) echo 'Uso: construir-arm.sh [--sin-root] [uefi|rpi]' >&2; exit 2 ;;
esac
out=${FORJA_ARM_OUT:-$PWD/out-arm}
img=$out/forja-$placa.img
[[ ! -e $img ]] || { echo "Ya existe $img" >&2; exit 1; }
[[ -x $out/bin/forja-install ]] || { echo 'Ejecuta ./compilar-arm.sh primero' >&2; exit 1; }
for bin in "$out"/bin/forja-*; do LC_ALL=C readelf -h "$bin" | grep -q 'Machine:.*AArch64'; done
if [[ $(uname -m) != aarch64 ]]; then
    grep -q '^flags:.*F' /proc/sys/fs/binfmt_misc/qemu-aarch64
    grep -q '^enabled' /proc/sys/fs/binfmt_misc/qemu-aarch64
fi
for cmd in pacman pacman-key mkfs.ext4 mkfs.fat sfdisk mcopy; do command -v "$cmd" >/dev/null; done
work=$(mktemp -d "$out/.arm.XXXXXXXX")
r=$work/root
mkdir -p "$r"/{dev,sys,proc,run,etc/pacman.d,var/lib/pacman,var/cache/pacman/pkg}
limpiar() {
    for dir in run proc sys dev; do
        if mountpoint -q "$r/$dir"; then umount -l "$r/$dir" || return 1; fi
    done
    rm -rf -- "$work" "${gpg:-}"
}
trap limpiar EXIT
cat > "$work/pacman.conf" <<'CONF'
[options]
Architecture = aarch64
SigLevel = Required DatabaseOptional
[core]
Server = http://mirror.archlinuxarm.org/$arch/$repo
[extra]
Server = http://mirror.archlinuxarm.org/$arch/$repo
[alarm]
Server = http://mirror.archlinuxarm.org/$arch/$repo
CONF
# El espejo ALARM no sirve HTTPS válido: la confianza viene de las firmas.
alarm_fpr=68B3537F39A313B3E574D06777193F152BDBE6A6
# pacman-key no admite espacios en --gpgdir.
gpg=$(mktemp -d /tmp/forja-gpg.XXXXXXXX)
pacman-key --gpgdir "$gpg" --init >/dev/null
curl -fsS "https://keyserver.ubuntu.com/pks/lookup?op=get&options=mr&search=0x$alarm_fpr" -o "$work/alarm.asc"
gpg --homedir "$gpg" --import "$work/alarm.asc" 2>/dev/null
gpg --homedir "$gpg" --with-colons --fingerprint "$alarm_fpr" | grep -q "^fpr:::::::::$alarm_fpr:"
pacman-key --gpgdir "$gpg" --lsign-key "$alarm_fpr" >/dev/null
cache=${FORJA_ARM_CACHE:-$out/cache}
mkdir -p "$cache"
pkgs=(base archlinuxarm-keyring arch-install-scripts mkinitcpio networkmanager dosfstools gptfdisk btrfs-progs xfsprogs cryptsetup "${kernel[@]}")
if [[ $(awk 'NR==1 {print $2}' /proc/self/uid_map) == 0 ]]; then
    pacstrap -G -M -C "$work/pacman.conf" "$r" --gpgdir "$gpg" --cachedir "$cache" "${pkgs[@]}"
else
    # pacstrap intenta montar devtmpfs y sysfs, prohibido dentro de userns.
    for dir in dev sys proc; do mount --rbind "/$dir" "$r/$dir"; done
    mount -t tmpfs tmpfs "$r/run"
    pacman --config "$work/pacman.conf" --root "$r" --gpgdir "$gpg" --cachedir "$cache" --disable-sandbox -Sy --noconfirm "${pkgs[@]}"
fi
for dir in dev sys proc; do mountpoint -q "$r/$dir" || mount --rbind "/$dir" "$r/$dir"; done
mountpoint -q "$r/run" || mount -t tmpfs tmpfs "$r/run"
if [[ $placa == uefi ]]; then chroot "$r" mkinitcpio -p linux-aarch64 -S autodetect; fi
install -m644 "$work/pacman.conf" "$r/etc/pacman.conf"
install -Dm755 -t "$r/usr/local/bin" "$out"/bin/forja-*
chroot "$r" pacman-key --init
chroot "$r" pacman-key --populate archlinuxarm
for dir in run proc sys dev; do umount -l "$r/$dir"; done
systemctl --root="$r" enable NetworkManager.service
printf 'forja-arm
' > "$r/etc/hostname"
# El hash no se expone en argv. Nunca distribuir una contraseña por defecto.
: "${FORJA_ROOT_HASH:?Define un hash de contraseña para la consola}"
[[ $FORJA_ROOT_HASH == '$'* && $FORJA_ROOT_HASH != *$'\n'* ]] || exit 2
printf 'root:%s\n' "$FORJA_ROOT_HASH" | chroot "$r" chpasswd -e
printf 'LABEL=FORJAROOT / ext4 defaults 0 1\nLABEL=FORJABOOT /boot vfat umask=0077 0 2\n' > "$r/etc/fstab"
b=$r/boot
if [[ $placa == uefi ]]; then
    test -s "$b/Image"
    install -Dm644 "$r/usr/lib/systemd/boot/efi/systemd-bootaa64.efi" "$b/EFI/BOOT/BOOTAA64.EFI"
    mkdir -p "$b/loader/entries"
    initrd=initramfs-linux.img
    test -s "$b/$initrd"
    cat > "$b/loader/entries/forja.conf" <<ENTRY
title Forja ARM
linux /Image
initrd /$initrd
options root=LABEL=FORJAROOT rw rootwait console=tty0 console=ttyAMA0,115200
ENTRY
    tabla=gpt; esp=U
else
    test -s "$b/kernel8.img"
    printf '\n[all]\narm_64bit=1\nkernel=kernel8.img\n' >> "$b/config.txt"
    echo 'root=/dev/mmcblk0p2 rootfstype=ext4 rw rootwait console=tty1' > "$b/cmdline.txt"
    tabla=dos; esp=c
fi
truncate -s 1G "$work/esp"
mkfs.fat -F32 -n FORJABOOT "$work/esp"
mcopy -si "$work/esp" "$b"/* ::/
mv "$b" "$work/boot"; mkdir "$b"
truncate -s 6G "$work/root.ext4"
mkfs.ext4 -q -L FORJAROOT -d "$r" "$work/root.ext4"
truncate -s 7170M "$work/disk"
sfdisk "$work/disk" <<TABLE
label: $tabla
start=2048,size=2097152,type=$esp
start=2099200,size=12582912,type=L
TABLE
dd if="$work/esp" of="$work/disk" bs=1M seek=1 conv=notrunc,sparse status=none
dd if="$work/root.ext4" of="$work/disk" bs=1M seek=1025 conv=notrunc,sparse status=none
sfdisk --verify "$work/disk"
ln "$work/disk" "$img"
