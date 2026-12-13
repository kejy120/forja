#!/usr/bin/env bash
set -euo pipefail
export LC_ALL=C.UTF-8
share=/run/forja-e2e
caso=$1
modo=$2
trabajo=$(mktemp -d /run/forja-vm.XXXXXX)
bloqueado() { printf 'BLOQUEADO: %s\n' "$*" >&2; exit 77; }
requiere() {
    local cmd ruta
    for cmd; do
        ruta=$(command -v "$cmd") && [[ -x $ruta ]] || bloqueado "Falta $cmd ejecutable en la ISO"
    done
}
revisar_kernel() {
    local malos
    malos=$(journalctl -k -b --no-pager -o cat 2>/dev/null \
        | grep -E 'Invalid ELF header|module verification failed|Unknown symbol|disagrees about version of symbol|failed to load module' || true)
    if [[ -n $malos ]]; then
        printf 'Errores de módulos del kernel:\n%s\n' "$malos" >&2
        exit 1
    fi
    echo 'Kernel sin errores de carga de módulos'
}
revisar_kernel
medir() {
    if [[ $modo == uefi ]]; then test -d /sys/firmware/efi; else test ! -d /sys/firmware/efi; fi
    bash "$share/ram.sh" "live/$modo"
    cat /proc/uptime
    awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2}
         END { printf "RAM live: %d KiB (total - disponible)\n", t-a;
               exit !(t > 0 && a > 0 && t-a < 488282) }' /proc/meminfo
}
instalar() {
    if [[ -f $share/cache ]]; then
        mkdir /run/forja-cache
        mount -t 9p -o trans=virtio,ro,version=9p2000.L forja_cache /run/forja-cache
        sed -i '/^\[core\]$/a CacheServer = file:///run/forja-cache
                /^\[extra\]$/a CacheServer = file:///run/forja-cache' /etc/pacman.conf
        # shellcheck disable=SC2016 # pacman expande $repo y $arch.
        sed -i '1i Server = https://fastly.mirror.pkgbuild.com/$repo/os/$arch' /etc/pacman.d/mirrorlist
    fi
    local cargador=grub raiz=/dev/vda3 origen=/dev/vda1 usb=/dev/sda uuid
    if [[ $modo == uefi ]]; then
        cargador=systemd-boot
        raiz=/dev/vda2
        requiere mkfs.fat bootctl
    fi
    requiere pacstrap arch-chroot genfstab mkfs.ext4 lsblk sfdisk sgdisk partprobe nm-online forja-migrar
    [[ $(lsblk -dnro TYPE /dev/vda) == disk ]]
    nm-online -q -t 45 || bloqueado 'NetworkManager no conectó la NIC de la VM'
    printf 'label: gpt\n,256M\n' | sfdisk /dev/vda >/dev/null
    udevadm settle
    [[ $(lsblk -dnro TYPE,TRAN "$usb") == 'disk usb' ]]
    mkfs.ext4 -Fq "$origen"
    mkfs.ext4 -Fq "$usb"
    uuid=$(blkid -o value -s UUID "$origen")
    mkdir "$trabajo/anterior" "$trabajo/usb"
    mount "$origen" "$trabajo/anterior"
    mkdir -p "$trabajo/anterior/"{etc,var/lib/dpkg,home/forja}
    printf 'ID=ubuntu\nNAME=Ubuntu\n' > "$trabajo/anterior/etc/os-release"
    touch "$trabajo/anterior/var/lib/dpkg/status"
    printf 'archivo ficticio del sistema anterior\n' > "$trabajo/testigo"
    install -o 1000 -g 1000 -m 600 "$trabajo/testigo" "$trabajo/anterior/home/forja/testigo.txt"
    chown 1000:1000 "$trabajo/anterior/home/forja"
    umount "$trabajo/anterior"
    mount "$usb" "$trabajo/usb"
    mkdir "$trabajo/usb/copia"
    sed -e "s/^firmware = .*/firmware = \"$modo\"/" \
        -e "s/^bootloader = .*/bootloader = \"$cargador\"/" \
        -e 's/^tweaks = .*/tweaks = []/' \
        -e 's/^perfiles = .*/perfiles = ["minimalista", "privacidad"]/' \
        "$share/forja.toml" > "$trabajo/forja.toml"
    if [[ -f $share/sesiones.sh ]]; then
        sed -i 's/^motores_extra = .*/motores_extra = ["niri", "i3", "labwc", "openbox", "xfce"]/;s/^tweaks = .*/tweaks = ["memoria-baja"]/;s/^paquetes_extra = .*/paquetes_extra = ["nano", "mesa", "xorg-xauth"]/' "$trabajo/forja.toml"
    fi
    if LC_ALL=C forja-install --respuestas "$trabajo/forja.toml" --ejecutar; then
        echo 'El instalador aceptó borrar un disco ocupado sin rescate' >&2
        exit 1
    fi
    mount -o ro "$origen" "$trabajo/anterior"
    cmp "$trabajo/testigo" "$trabajo/anterior/home/forja/testigo.txt"
    umount "$trabajo/anterior"
    sed -i -e "s|^rescatar_origen = .*|rescatar_origen = \"$origen\"|" \
        -e "s|^rescatar_destino = .*|rescatar_destino = \"$trabajo/usb/copia\"|" \
        -e "s|^sistema_previo = .*|sistema_previo = \"$origen\"|" \
        -e "s|^sistema_uuid = .*|sistema_uuid = \"$uuid\"|" "$trabajo/forja.toml"
    LC_ALL=C forja-install --respuestas "$trabajo/forja.toml" --ejecutar
    forja-migrar verificar "$trabajo/usb/copia"
    cmp "$trabajo/testigo" "$trabajo/usb/copia/home/forja/testigo.txt"
    umount "$trabajo/usb"
    mount -t ext4 -o ro "$raiz" /mnt
    test -s /mnt/etc/forja/forja.toml
    test -s /mnt/etc/fstab
    cmp "$trabajo/testigo" /mnt/home/forja/testigo.txt
    pacman --root /mnt -Q htop tor
    mount -o remount,rw /mnt
    local boot=/dev/vda2 boot_fs=ext4
    if [[ $modo == uefi ]]; then boot=/dev/vda1; boot_fs=vfat; fi
    mount -t "$boot_fs" "$boot" /mnt/boot
    if [[ $modo == uefi ]]; then
        sed -i '/^options /s/$/ console=ttyS0,115200n8/' /mnt/boot/loader/entries/forja.conf
    else
        sed -i -E '/^[[:space:]]*linux[[:space:]]/s/$/ console=ttyS0,115200n8/' /mnt/boot/grub/grub.cfg
    fi
    mkdir -p /mnt/etc/systemd/system/multi-user.target.wants
    install -Dm755 "$share/ram.sh" /mnt/usr/local/lib/forja-e2e-ram
    cat > /mnt/etc/systemd/system/forja-e2e-test.service <<UNIT
[Unit]
Description=Marca de primer arranque para la prueba en VM
After=systemd-user-sessions.service

[Service]
Type=oneshot
TimeoutStartSec=240
ExecStart=/usr/local/lib/forja-e2e-ram instalado/$modo
ExecStart=/usr/bin/echo FORJA-INSTALADA-MULTIUSER base:0
StandardOutput=file:/dev/ttyS0
StandardError=inherit

[Install]
WantedBy=multi-user.target
UNIT
    if [[ -f $share/sesiones.sh ]]; then
        install -Dm755 "$share/sesiones.sh" /mnt/usr/local/lib/forja-e2e-sesiones
        sed -i '/^ExecStart=/d; /^Type=oneshot/a ExecStart=/usr/local/lib/forja-e2e-sesiones' /mnt/etc/systemd/system/forja-e2e-test.service
        printf '\n[initial_session]\ncommand = "env WLR_RENDERER=pixman sway"\nuser = "forja"\n' >> /mnt/etc/greetd/config.toml
    fi
    # El getty reinicializa la TTY y descarta la salida del servicio de medición.
    ln -s /dev/null /mnt/etc/systemd/system/serial-getty@ttyS0.service
    ln -s ../forja-e2e-test.service /mnt/etc/systemd/system/multi-user.target.wants/
    sync
    umount -R /mnt
}
rescatar() {
    local fuente=/dev/vda1 destino=/dev/vdb ruta log hogar=/run/forja-respaldo/restaurado raiz_restaurada
    requiere sfdisk mkfs.ext4 forja-migrar
    [[ $caso != ntfs ]] || requiere mkfs.ntfs
    mkdir -p /run/forja-origen /run/forja-respaldo
    printf 'label: gpt\n,\n' | sfdisk /dev/vda >/dev/null
    udevadm settle
    if [[ $caso == ubuntu ]]; then
        mkfs.ext4 -q "$fuente"
        mount "$fuente" /run/forja-origen
        mkdir -p /run/forja-origen/{etc,var/lib/dpkg,home/forjaprueba}
        printf 'ID=ubuntu\nNAME=Ubuntu\n' > /run/forja-origen/etc/os-release
        touch /run/forja-origen/var/lib/dpkg/status
        cp -a "$share/ficticios/." /run/forja-origen/home/forjaprueba/
        chown -R 1000:1000 /run/forja-origen/home/forjaprueba
        ruta=home/forjaprueba
    else
        mkfs.ntfs -Q "$fuente" >/dev/null
        mount -t ntfs3 "$fuente" /run/forja-origen || bloqueado 'El kernel live no montó NTFS3'
        mkdir -p /run/forja-origen/{Windows/System32,'Users/José Ficticio/Documents'}
        cp -R -- "$share/ficticios/"{vacío,ligero,grande,'archivos pequeños'} \
            '/run/forja-origen/Users/José Ficticio/Documents/'
        ruta='windows/José Ficticio/Documentos'
    fi
    umount /run/forja-origen
    mkfs.ext4 -q "$destino"
    mount "$destino" /run/forja-respaldo
    log=$(forja-migrar detectar --json)
    printf '%s\n' "$log"
    grep -Fq -- "$fuente" <<< "$log"
    forja-migrar rescatar --origen "$fuente" --destino /run/forja-respaldo/copia --json > "$trabajo/rescate.json"
    forja-migrar verificar /run/forja-respaldo/copia
    cd "/run/forja-respaldo/copia/$ruta"
    sha256sum --check --quiet "$share/sumas"
    [[ -d vacío && $(find 'archivos pequeños' -type f | wc -l) -eq 3000 ]]
    if [[ $caso == ubuntu ]]; then
        # El rescate omite enlaces no regulares y no conserva bits especiales.
        [[ ! -L 'acceso a vídeo' && ! -L 'enlace roto' ]]
    fi
    mkdir "$hogar"
    if [[ $caso == ubuntu ]]; then
        mkdir -p /home/forjaprueba
        mount --bind "$hogar" /home/forjaprueba
        raiz_restaurada=/home/forjaprueba
    else
        raiz_restaurada="$hogar/Documentos"
    fi
    HOME="$hogar" forja-migrar importar /run/forja-respaldo/copia > "$trabajo/importacion.log"
    (cd "$raiz_restaurada" && sha256sum --check --quiet "$share/sumas")
    if [[ $caso == ubuntu ]]; then umount /home/forjaprueba; fi
    printf 'alterado\n' >> 'archivos pequeños/nota 0000.txt'
    if forja-migrar verificar /run/forja-respaldo/copia; then
        echo 'El rescate aceptó datos alterados' >&2
        exit 1
    fi
    cd /
    umount /run/forja-respaldo
}
transferir_archivo() {
    requiere zstd forja-migrar
    mkdir -p /run/forja-intercambio "$trabajo/hogar"
    export HOME="$trabajo/hogar" FORJA_HOME="$trabajo/hogar"
    # La restauración descomprime a TMPDIR. Mantener datos grandes fuera del tmpfs.
    if [[ $caso == exportar ]]; then
        mkfs.ext4 -q /dev/vda
    fi
    mount /dev/vda /run/forja-intercambio
    mkdir -p /run/forja-intercambio/preparacion
    export TMPDIR=/run/forja-intercambio/preparacion
    if [[ $caso == exportar ]]; then
        export HOME=/run/forja-intercambio/hogar-origen FORJA_HOME=/run/forja-intercambio/hogar-origen
        mkdir "$HOME"
        cp -a "$share/ficticios/." "$HOME/"
        forja-migrar exportar --solo-archivos --salida /run/forja-intercambio/copia.tar.zst
        test -s /run/forja-intercambio/copia.tar.zst
    else
        export HOME=/run/forja-intercambio/hogar-destino FORJA_HOME=/run/forja-intercambio/hogar-destino
        mkdir "$HOME"
        forja-migrar importar /run/forja-intercambio/copia.tar.zst
        (cd "$HOME" && sha256sum --check --quiet "$share/sumas")
    fi
    umount /run/forja-intercambio
}
transferir_red() {
    requiere ip zstd forja-migrar
    local interfaz base=/run/forja-red-e2e
    interfaz=$(ip -o link | awk -F': ' '$2 != "lo" {print $2}')
    mkdir "$base"
    mkfs.ext4 -q /dev/vda
    mount /dev/vda "$base"
    mkdir "$base/hogar" "$base/temporal"
    systemctl stop NetworkManager.service
    ip link set "$interfaz" up
    if [[ $caso == receptor ]]; then
        requiere sshd ssh-keygen
        ip addr add 192.0.2.2/24 dev "$interfaz"
        mkdir -p /run/sshd
        passwd -d root >/dev/null
        install -m600 "$share/servidor" "$base/servidor"
        install -m600 "$share/cliente.pub" "$base/autorizadas"
        cat > "$base/recibir" <<'RECIBIR'
#!/usr/bin/env bash
set -euo pipefail
export HOME=/run/forja-red-e2e/hogar FORJA_HOME=/run/forja-red-e2e/hogar
export TMPDIR=/run/forja-red-e2e/temporal
[[ ${SSH_ORIGINAL_COMMAND:-} == 'forja-migrar recibir' ]]
/usr/local/bin/forja-migrar recibir
cd "$HOME"
sha256sum --check --quiet /run/forja-e2e/sumas
RECIBIR
        chmod 700 "$base/recibir"
        /usr/bin/sshd -f /dev/null -o ListenAddress=192.0.2.2 -o "HostKey=$base/servidor" \
            -o "AuthorizedKeysFile=$base/autorizadas" -o PermitRootLogin=prohibit-password \
            -o PasswordAuthentication=no -o KbdInteractiveAuthentication=no -o AllowUsers=root \
            -o DisableForwarding=yes -o "ForceCommand=$base/recibir"
    else
        requiere ssh
        ip addr add 192.0.2.1/24 dev "$interfaz"
        install -d -m700 /root/.ssh
        install -m600 "$share/cliente" /root/.ssh/forja-e2e
        printf '192.0.2.2 %s\n' "$(cat "$share/servidor.pub")" > /root/.ssh/forja-e2e-hosts
        cat > /root/.ssh/config <<'SSH'
Host forja-vm-receptora
    HostName 192.0.2.2
    User root
    IdentityFile /root/.ssh/forja-e2e
    UserKnownHostsFile /root/.ssh/forja-e2e-hosts
    StrictHostKeyChecking yes
    BatchMode yes
    ConnectTimeout 15
SSH
        cp -a "$share/ficticios/." "$base/hogar/"
        ip -4 route get 192.0.2.2
        HOME="$base/hogar" FORJA_HOME="$base/hogar" forja-migrar enviar --solo-archivos forja-vm-receptora
    fi
}
red() {
    local -a interfaces
    requiere ping nmcli ip forja-red
    nm-online -q -t 45 || bloqueado 'NetworkManager no conectó la VM'
    mapfile -t interfaces < <(ip -o link | awk -F': ' '$2 != "lo" {print $2}')
    [[ ${#interfaces[@]} -eq 2 ]]
    for nic in "${interfaces[@]}"; do
        nmcli -w 25 device connect "$nic"
        ip -4 route show default dev "$nic" | grep -q '^default '
    done
    forja-red configurar "${interfaces[@]}" --modo respaldo
    ip -4 route show table 30100 | grep -F "dev ${interfaces[0]}"
    ip -4 route show table 30100 | grep -F "dev ${interfaces[1]}"
    nmcli device disconnect "${interfaces[0]}"
    forja-red sondear
    ip -4 route show table 30100 | grep -F "dev ${interfaces[1]}"
    if ip -4 route show table 30100 | grep -F "dev ${interfaces[0]}"; then
        echo 'La interfaz caída sigue en la tabla de respaldo' >&2
        exit 1
    fi
    forja-red quitar
}
tweaks() {
    local ruta="$trabajo/etc/systemd/zram-generator.conf.d/90-forja.conf"
    mkdir -p "${ruta%/*}"
    printf 'original\n' > "$ruta"
    chmod 640 "$ruta"
    cp -p "$ruta" "$trabajo/original"
    forja-tweaks --raiz "$trabajo" aplicar zram
    grep -Fxq 'swap-priority = 100' "$ruta"
    forja-tweaks --raiz "$trabajo" revertir zram
    cmp "$ruta" "$trabajo/original"
    [[ $(stat -c %a "$ruta") == 640 ]]
}
apps() {
    requiere forja-app forja-android nm-online pacman
    nm-online -q -t 45 || bloqueado 'NetworkManager no conectó la NIC de la VM'
    pacman -Sy --noconfirm || bloqueado 'No se pudo sincronizar el índice de Arch'
    export HOME="$trabajo" XDG_STATE_HOME="$trabajo/estado"
    local antes plan
    antes=$(forja-app listar)
    if pacman -Q tree >/dev/null 2>&1; then
        echo 'tree ya está instalado en la ISO' >&2
        return 1
    fi
    plan=$(forja-app instalar tree --simular)
    printf '%s\n' "$plan"
    grep -Fq 'Plan: tree [pacman]' <<< "$plan"
    if pacman -Q tree >/dev/null 2>&1; then
        echo 'La simulación instaló tree' >&2
        return 1
    fi
    [[ $(forja-app listar) == "$antes" ]]
    # El live no distribuye waydroid-extras. El doble solo satisface command -v.
    mkdir "$trabajo/bin"
    cat > "$trabajo/bin/waydroid-extras" <<'DOBLE'
#!/bin/sh
: > "$FORJA_E2E_EXTRAS_EJECUTADO"
exit 99
DOBLE
    chmod 755 "$trabajo/bin/waydroid-extras"
    plan=$(PATH="$trabajo/bin:$PATH" FORJA_E2E_EXTRAS_EJECUTADO="$trabajo/extras-ejecutado" \
        forja-android --simular preparar)
    printf '%s\n' "$plan"
    grep -Fq '[simular] waydroid init -s VANILLA' <<< "$plan"
    test ! -e "$trabajo/extras-ejecutado"
    test ! -e /var/lib/waydroid/waydroid.cfg
}
motores() {
    local motor sesion tema=nord
    forja-tema --raiz "$trabajo" aplicar "$tema"
    for motor in hyprland plasma hyprland; do
        forja-motor --raiz "$trabajo" cambiar "$motor"
        [[ $(forja-tema --raiz "$trabajo" actual) == "$tema" ]]
        case $motor in hyprland) sesion=Hyprland ;; plasma) sesion=startplasma-wayland ;; esac
        grep -Fq -- "--cmd '$sesion'" "$trabajo/etc/greetd/config.toml"
    done
}
case $caso in
    arranque) medir ;;
    instalacion) instalar ;;
    ubuntu|ntfs) rescatar ;;
    exportar|importar) transferir_archivo ;;
    receptor|emisor) transferir_red ;;
    red) red ;;
    tweaks) tweaks ;;
    apps) apps ;;
    motor) motores ;;
    *) exit 2 ;;
esac
