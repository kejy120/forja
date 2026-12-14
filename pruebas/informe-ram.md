# Línea base de RAM en VM

## ISO rootless final (2026-12-13)

ISO `out-rootless/final/forja-2026.12.13-x86_64.iso`, 1 006 972 928 bytes, SHA-256 `83016f3d025e097e6474764e38850864babddcbbfcc0c390611f202b98698075`, construida con `./construir.sh --sin-root`. Matriz `vm-e2e.sh --modo ambos --cache --sesiones`: todo OK. El objetivo de RAM live se alineó con el del usuario (500 MB): ~300 MiB cumple.

| Estado (`MemTotal - MemAvailable`) | UEFI | BIOS |
| --- | ---: | ---: |
| Live | 308 312 KiB | 310 636 KiB |
| Instalado, Sway (máximo de 3 muestras a 60/90/120 s) | 316 776 KiB (324,38 MB) | 301 416 KiB (308,65 MB) |

Objetivo instalado con Sway ≤500 MB: **cumple**. Sesiones sway, niri, i3, labwc, openbox y xfce arrancan (proceso y socket) en ambos firmwares. Live: **no cumple** 100 MiB, el consumo base de systemd, NetworkManager y caché de squashfs lo impide sin rediseñar el live.

## Línea base anterior

Fecha: 2026-12-13 UTC. ISO `out/forja-2026.12.13-x86_64.iso` original, 771 043 328 bytes (735,32 MiB). QEMU/KVM en Distrobox rootless `forja-qemu`, máquina `q35`, dos vCPU, 2048 MiB configurados. La muestra se tomó 30 segundos después de iniciar el escenario live, sin sesión gráfica ni NIC. `free -m` expresa MiB y `ps` expresa RSS en KiB. RSS de procesos distintos puede compartir páginas, por lo que no debe sumarse para estimar la RAM usada.

SHA-256 de la ISO: `a00ddd1bccba1170b09980249ab08d415a18b221adf5822275e8acd5bddedc56`.

| Estado | UEFI | BIOS |
| --- | ---: | ---: |
| Live, `MemTotal - MemAvailable` | 284 536 KiB (277,87 MiB) | 279 024 KiB (272,48 MiB) |
| Instalado, `MemTotal - MemAvailable` | Bloqueado: pacstrap no terminó (podman agotó tiempo en geo.mirror.pkgbuild.com, <1 B/s) | Bloqueado: misma descarga de ~975 MiB a 0,5-1 MB/s |

El live **no cumple** el objetivo estricto de menos de 100 MiB en ninguno de los firmwares. Se omitió el diálogo de `systemd-firstboot` por consola para poder medir la ISO original; el resultado no certifica arranque desatendido. Los tiempos hasta consola con esa intervención fueron 15,78 s (UEFI) y 13,31 s (BIOS).

## Live UEFI

```text
               total        used        free      shared  buff/cache   available
Mem:            1952         279        1408           8         408        1672
Swap:              0           0           0
    PID COMMAND           RSS
    500 NetworkManager  25608
      1 systemd         16444
    410 systemd-udevd   12352
    529 systemd         12336
    419 systemd-network 11032
    520 login            8808
    501 systemd-homed    8612
    406 systemd-resolve  8048
    519 login            8016
    361 systemd-journal  7732
    394 systemd-nsresou  7360
    503 systemd-logind   7140
    411 systemd-timesyn  6668
    472 systemd-userwor  6152
    476 systemd-coredum  5972
RAM disponible: 1714596 KiB; total - disponible: 284536 KiB
```

## Live BIOS

```text
               total        used        free      shared  buff/cache   available
Mem:            1958         274        1419           8         407        1683
Swap:              0           0           0
    PID COMMAND           RSS
    487 NetworkManager  25608
      1 systemd         16888
    515 systemd         12456
    405 systemd-udevd   12320
    419 systemd-network 11012
    507 login            9100
    488 systemd-homed    8608
    506 login            8088
    401 systemd-resolve  7932
    356 systemd-journal  7728
    389 systemd-nsresou  7412
    489 systemd-logind   7168
    406 systemd-timesyn  6396
    460 systemd-userwor  6132
    463 systemd-coredum  5936
RAM disponible: 1726060 KiB; total - disponible: 279024 KiB
```

## Live con escritorio (v0.2.0)

2026-12-14, QEMU UEFI, 2 GiB, VGA estándar con pixman. Sway, waybar, swaybg y la ventana
de bienvenida abiertas en reposo: `free -m` marca 416 MiB usados. La prueba automática (`MemTotal - MemAvailable`, ISO final) mide 360,2 MiB en UEFI y 358,8 MiB en BIOS.
Objetivo: 700 MB o menos. Cumple.
