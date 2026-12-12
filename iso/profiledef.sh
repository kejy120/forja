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
pacman_conf='pacman.conf'
airootfs_image_type='squashfs'
airootfs_image_tool_options=('-comp' 'zstd' '-Xcompression-level' '15' '-b' '1M')
