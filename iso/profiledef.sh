#!/usr/bin/env bash
# shellcheck disable=SC2034
# Variables leídas por mkarchiso al cargar el perfil.
iso_name='forja'
iso_label="FORJA_$(date -u +%Y%m)"
iso_publisher='Proyecto Forja'
iso_application='Forja Live'
iso_version="$(date -u +%Y.%m.%d)"
install_dir='arch'
buildmodes=('iso')
bootmodes=('bios.syslinux.mbr' 'bios.syslinux.eltorito'
           'uefi-x64.systemd-boot.esp' 'uefi-x64.systemd-boot.eltorito')
arch='x86_64'
file_permissions=(
    ['/usr/local/bin/forja-android']='0:0:0755'
    ['/usr/local/bin/forja-app']='0:0:0755'
    ['/usr/local/bin/forja-migrar']='0:0:0755'
    ['/usr/local/bin/forja-red']='0:0:0755'
    ['/usr/local/bin/forja-texto']='0:0:0755'
    ['/usr/local/bin/forja-tweaks']='0:0:0755'
    ['/usr/local/bin/forja-gestos']='0:0:0755'
    ['/usr/local/bin/forja-drivers']='0:0:0755'
    ['/usr/local/bin/forja-pantalla']='0:0:0755'
    ['/usr/local/bin/forja-enlace']='0:0:0755'
    ['/usr/local/bin/forja-compat']='0:0:0755'
    ['/usr/local/bin/forja-widgets']='0:0:0755'
    ['/usr/local/bin/forja-tema']='0:0:0755'
    ['/usr/local/bin/forja-motor']='0:0:0755'
    ['/usr/local/bin/forja-perfil']='0:0:0755'
    ['/usr/local/bin/forja-install']='0:0:0755'
    ['/usr/local/bin/forja-install-gui']='0:0:0755'
    ['/usr/local/bin/forja-calc']='0:0:0755'
    ['/usr/local/bin/forja-live-inicio']='0:0:0755'
    ["/usr/local/bin/forja-live-usuario"]="0:0:0755"
    ["/usr/local/bin/forja-live-instalar"]="0:0:0755"
    ["/usr/local/bin/forja-live-particiones"]="0:0:0755"
    ["/usr/local/bin/forja-live-bienvenida"]="0:0:0755"
    ["/etc/sudoers.d/forja-live"]="0:0:0440"
    ['/root']='0:0:0750'
)
pacman_conf='pacman.conf'
airootfs_image_type='squashfs'
airootfs_image_tool_options=('-comp' 'zstd' '-Xcompression-level' '19' '-b' '1M' '-processors' "${FORJA_CPUS:-$(nproc)}")
