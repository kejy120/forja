# Arranque y tamaño

Qué se ha ajustado para que la ISO pese menos y Forja arranque antes, y cuánto se espera ganar.
Las cifras son estimaciones hasta medirlas con `systemd-analyze` en la VM (`pruebas/vm-e2e.sh`).

## ISO live

| Ajuste | Dónde | Efecto estimado |
| --- | --- | --- |
| squashfs zstd nivel 19 (antes 15), bloques de 1 MiB | `iso/profiledef.sh` | 3-6 % menos ISO. La descompresión zstd apenas depende del nivel, el arranque no se frena. Construir tarda más. |
| initramfs zstd `-19 -T0` | `iso/airootfs/etc/mkinitcpio.conf.d/archiso.conf` | initramfs algo más pequeño, se lee antes del USB. |
| Hooks mínimos: `base udev modconf archiso block filesystems keyboard` | igual | Sin `kms`, `microcode` ni `plymouth`. `autodetect` no se usa: la live debe arrancar en cualquier equipo. |
| `NetworkManager-wait-online` y `systemd-networkd-wait-online` enmascarados | `iso/airootfs/etc/systemd/system/` | Hasta 0-30 s menos si algo pide `network-online.target` sin cable. |
| Paquetes | `iso/packages.x86_64` | Solo firmware AMD, Intel y Realtek (no `linux-firmware` completo, unos 300 MiB menos). Impresión, `podman`/`distrobox` y `nano` se mantienen porque el instalador y forja-app los usan. |

## Sistema instalado (plantilla del instalador)

| Ajuste | Efecto estimado |
| --- | --- |
| `systemctl disable NetworkManager-wait-online.service` | 2-6 s menos con red lenta, hasta 30 s sin red. |
| `DefaultTimeoutStartSec=10s` y `DefaultTimeoutStopSec=10s` (`/etc/systemd/system.conf.d/forja-arranque.conf`) | Un servicio colgado ya no bloquea 90 s el arranque o el apagado. |
| initramfs `COMPRESSION='zstd'` (`/etc/mkinitcpio.conf.d/forja-compresion.conf`) y hook `autodetect` por defecto | initramfs de 10-20 MiB, descompresión rápida. |
| systemd-boot sin menú (timeout 0 por defecto), GRUB con `GRUB_TIMEOUT=1` | 4 s menos con GRUB. |

Objetivo orientativo en SSD: `systemd-analyze` por debajo de 8 s hasta `graphical.target`
(firmware aparte). Compruébalo con `systemd-analyze blame` y `systemd-analyze critical-chain`.

## Binarios

Perfil `release` en los tres workspaces: `lto = "thin"`, `codegen-units = 1`, `strip = true`,
`panic = "abort"`. Tamaños medidos antes y después en la sección siguiente.
