# Forja en Apple Silicon

`apple/construir-asahi.sh ROOTFS URL_BASE` empaqueta un rootfs AArch64 ya preparado con repos `asahi-alarm` como `out/apple/forja-asahi.zip` y `out/apple/installer_data.json`. El script exige `linux-asahi`, `asahi-scripts`, `asahi-fwextract`, `mesa-asahi`, `m1n1`, `uboot-asahi`, GRUB ARM64 y los binarios Forja AArch64.

Publica ambos archivos por HTTPS. Desde macOS, ejecuta el asahi-installer oficial apuntando su `INSTALLER_DATA` a la URL del JSON. El instalador redimensiona APFS, crea las particiones EFI y raíz, copia firmware y configura el arranque mediante m1n1.

## Límites

- Objetivo: M1 y M2 compatibles con Asahi. M3 o posteriores tienen soporte limitado o nulo según el estado actual de Asahi.
- Forja no ha probado esta imagen en hardware Apple. El paquete solo se valida estructuralmente.
- No tiene Secure Boot de Apple ni las funciones que Asahi aún no admite.
- Haz copia de seguridad de macOS antes de redimensionar el disco.
