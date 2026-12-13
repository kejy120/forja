# Pruebas de extremo a extremo en VM

Referencia histórica sin ISO: 2026-12-12, commit `f7eca23`. La ejecución con la primera ISO se documenta al final.

## Uso

```bash
JCODE_SCRATCH_DIR=/ruta/desechable ./pruebas/vm-e2e.sh --modo ambos
./pruebas/vm-e2e.sh --modo uefi --caso arranque --caso red
./pruebas/vm-e2e.sh --modo ambos --caso instalacion --plazo 2700
./pruebas/vm-e2e.sh --solo-datos
python3 -B -m unittest discover -s pruebas/vm -v
```

El arnés exige `qemu-system-x86_64`, `qemu-img`, `/dev/kvm` con lectura y escritura, y exactamente una ISO no vacía en `out/` (o `--iso`). En UEFI copia `OVMF_VARS` para cada VM. Todo se crea dentro de `tempfile.TemporaryDirectory` en `$JCODE_SCRATCH_DIR`: qcow2, OVMF_VARS, sockets, claves SSH efímeras y datos ficticios. Al salir, aunque falle o haya timeout, Python termina el grupo de procesos de QEMU y borra todo el directorio. Los discos del host nunca se pasan a QEMU. Los registros de consola serie también se borran, y solo se imprime su cola. La instalación usa Internet para `pacstrap`. Si el disco virtual contiene un sistema previo, la prueba exige rechazo del borrado sin rescate, copia verificada en un segundo qcow2 conectado como USB y recuperación del archivo testigo en el sistema nuevo.

Códigos: 0 si todos los escenarios pasan, 1 si alguno falla o queda bloqueado dentro de la VM, 2 si faltan requisitos antes de arrancar.

## Datos ficticios

`pruebas/vm/datos.py` genera:

- directorio vacío `vacío`
- `ligero/Vídeo de prueba.bin`: 100 MiB con bytes no nulos
- `grande/Vídeo de prueba.bin`: 2048 MiB con bytes no nulos
- 3000 archivos en `archivos pequeños/`
- nombres con espacios y acentos
- symlink válido y symlink roto
- directorio `3770` con setgid y sticky bit
- `.ssh/id_ed25519` con texto declarado ficticio, modo `600`, y `.pub` inválido

Las sumas de las rutas que forja-migrar debe preservar se calculan en el host y se comparan dentro de la VM.

## Resultados históricos sin la ISO

| Escenario | UEFI | BIOS | Evidencia |
| --- | --- | --- | --- |
| Construir ISO (`./construir.sh --si`) | Bloqueado | Bloqueado | Compiló herramientas, instalador y oficina en release. Se detuvo en `distrobox list --root`, que lanzó `sudo podman ps` y esperó la contraseña de sudo en ksshaskpass. `sudo -n true` también pide contraseña. No se generó `out/*.iso`. |
| Generador de datos | Pasa | Pasa | `--solo-datos`: 3012 entradas inventariadas, tamaños exactos de 100 MiB y 2048 MiB, 3000 archivos, rechazo de una alteración y directorio temporal ausente al final. |
| Arnés de consola y limpieza | Pasa | Pasa | 4 tests unitarios: respuesta a prompt, marca final, cierre por timeout con `SIGTERM`, error de QEMU simulado sin falso éxito y preflight sin scratch. |
| Arranque, RAM y firmware | No ejecutado | No ejecutado | Falta ISO y QEMU x86_64 en el host. La prueba verifica `/sys/firmware/efi`, tiempo hasta consola live y `MemTotal - MemAvailable < 500 MB`. |
| Instalación limpia con `forja.toml`, perfiles `minimalista` y `privacidad` | No ejecutado | No ejecutado | Responde por consola serie a la confirmación de disco y a contraseñas aleatorias. Verifica `htop`, `tor`, `/etc/forja/forja.toml`, fstab y arranque del qcow2 sin CD hasta `multi-user.target`. |
| Rescate en mismo PC desde Ubuntu (ISO) | No ejecutado | No ejecutado | Siembra ext4 en `/dev/vda1`, ejecuta `detectar`, `rescatar`, `verificar` e `importar`, compara SHA-256 y exige rechazo tras alterar una copia. |
| Rescate desde NTFS (ISO) | No ejecutado | No ejecutado | Igual que Ubuntu con un volumen NTFS con `Windows/System32` y `Users/José Ficticio/Documents`. |
| Sin ISO: rescate desde Ubuntu 24.04 cloud real | Pasa | Pasa | 2026-12-13, binarios con `d07fcd4`. VM Arch cloud con disco Ubuntu noble. `detectar`, `rescatar`, `verificar`, SHA-256 de 3002 archivos tras rescate e importación, y `verificar` rechaza una copia alterada. forja-app simulado (registra órdenes). Antes de `d07fcd4` fallaba: `Enlace en destino .../etc/vconsole.conf`. |
| Sin ISO: rescate desde NTFS | Pasa | Pasa | Volumen NTFS con `mkntfs`, `Users/José Ficticio/Documents` con 2 GiB y 3000 archivos. Rescate, verificación e importación a `Documentos` con SHA-256 idénticos. |
| Sin ISO: forja-red con dos NIC y caída | Pasa | Pasa | Dos NIC con DHCP y ruta por defecto propia. `configurar --modo respaldo` crea la tabla 30100 con ambas, tras `ip link set down` de la primera `sondear` deja solo la segunda, y `quitar` revierte. Antes de `d07fcd4` `sondear` chocaba con el cerrojo de `forja-red.timer`. |
| Exportar e importar entre dos VM | No ejecutado | No ejecutado | Un qcow2 compartido secuencialmente. VM1 exporta, VM2 importa y compara SHA-256. |
| Envío por red entre dos VM | No ejecutado | No ejecutado | Red privada QEMU por socket Unix. Claves de host y cliente efímeras, `StrictHostKeyChecking yes`, sin contraseña ni reenvíos. El receptor compara SHA-256. |
| forja-red con dos NIC y caída | No ejecutado | No ejecutado | Dos NIC user-mode, modo respaldo, desconexión de la primera y `forja-red sondear`. |
| forja-tweaks aplicar y revertir | No ejecutado | No ejecutado | Aplica `zram` en una raíz temporal y compara contenido y modo `640` tras revertir. |
| forja-app y forja-android | No ejecutado | No ejecutado | Simulación declarada. Exige que `forja-app listar` no cambie y que Waydroid no cree configuración. |
| forja-motor Hyprland, KDE y Hyprland | No ejecutado | No ejecutado | Mantiene tema `oscuro` y comprueba la sesión greetd en cada paso. |
| Tamaño ISO | No ejecutado | No ejecutado | El arnés marca fallo si supera 1 GiB. |
| Limpieza total | Pasa | Pasa | `find "$JCODE_SCRATCH_DIR" -maxdepth 1 -name 'forja-e2e-*'` sin resultados y ningún `out/` o proceso de construcción pendiente. |

## Bloqueos y reproducción

1. Construcción de ISO: ejecutar `./construir.sh --si </dev/null` en esta máquina. Tras las compilaciones queda esperando a sudo en `distrobox list --root --no-color`. Requiere sesión de usuario capaz de autorizar sudo, o un constructor rootless.
2. Herramientas live posiblemente ausentes: `iso/packages.x86_64` no lista `arch-install-scripts`, `dosfstools`, `ntfs-3g`, `openssh` ni `zstd`. Con una ISO, ejecutar `command -v pacstrap arch-chroot genfstab mkfs.fat mkfs.ntfs ssh sshd zstd`. Los escenarios marcan bloqueo cuando falta un requisito, no éxito.
3. Host de pruebas: sin QEMU en el host, `vm-e2e.sh` usa la Distrobox rootless `forja-qemu` (`distrobox create -n forja-qemu -i docker.io/library/archlinux:latest`, dentro `sudo pacman -S qemu-full edk2-ovmf libguestfs ntfs-3g openssh`), que comparte `/dev/kvm`. Si se mata el envoltorio, la señal se reenvía al proceso interno para que limpie.
4. Escenarios sin ISO: `./pruebas/vm-e2e.sh --sin-iso --modo ambos [--caso ubuntu|ntfs|red]`. Descarga una vez las imágenes cloud de Arch y Ubuntu a `$JCODE_SCRATCH_DIR/forja-imagenes` (solo lectura, overlays qcow2 temporales) y exige `herramientas/target/release/forja-migrar` y `forja-red`. Ejecución completa: unos 14 minutos.
5. Arch dividió `ntfs-3g`: desde 2026.11 `mkntfs` y `ntfsfix` están en `ntfsprogs`. Si la ISO o el instalador necesitan herramientas NTFS de usuario, deben añadir `ntfsprogs`.

## Alcance

La ejecución en VM no se considera aprobada hasta obtener `RESULTADO uefi/<caso>: OK` y `RESULTADO bios/<caso>: OK`. Las pruebas de apps y Android son simulaciones explícitas y no prueban instalación real.

## Primera ISO, 2026-12-13 UTC

La ISO original en `out/` pesaba 771 043 328 bytes (735,32 MiB), por debajo del límite de 1 GiB. En este artefacto `systemd-firstboot` pidió la zona horaria antes del login. `--omitir-firstboot` permite reproducir las demás pruebas en la imagen antigua, pero el diagnóstico no certifica arranque desatendido. La [línea base de RAM](informe-ram.md) mide las sesiones live UEFI y BIOS después de esa intervención. Ambas quedan bajo el objetivo de 500 MB.

| Fallo constatado en VM o en el contenido de esta ISO | Cambio de fuente, requiere reconstrucción |
| --- | --- |
| `systemd-firstboot` exige entrada interactiva | `8919bc2` omite ese asistente solo en las entradas live. |
| `forja-install` rechaza la ISO porque no encuentra `sgdisk` | `4ecc00d` incluye `gptfdisk` y `parted` (`sgdisk` y `partprobe`). |
| El `mirrorlist` de la raíz live no contiene servidores activos | `7ee1f6d` configura un espejo para `pacstrap`. |
| `forja-migrar`, `forja-red`, `forja-tweaks` y `forja-app` respondieron `Permission denied` | `0af65e7` marca como ejecutables esos binarios, `forja-android` y `forja-texto`. |
| El automontaje de la ESP falló pese a haberse escrito una firma FAT32 válida | `665e21e` usa `mount -t vfat` y tipos explícitos para los demás montajes nuevos. Con el binario nuevo montado en el overlay, UEFI llegó a `pacstrap`. |

En un diagnóstico con los ejecutables corregidos solo en el overlay, el rescate Ubuntu UEFI pasó: verificación SHA-256 tras copia e importación y detección de una alteración. Estos cambios temporales no modifican ni reemplazan la ISO original.

## Caché, sesiones y copia sin Internet

```bash
./pruebas/vm-e2e.sh --iso out-rootless/forja-*.iso --modo uefi --caso instalacion --cache /ruta/cache-pacman --sesiones
```

`--cache` comparte por 9p un directorio de paquetes `.pkg.tar.zst` y sus firmas `.sig` de solo lectura. Puede prepararse con `pacman -Sw --cachedir /ruta/cache-pacman` y los paquetes del plan en Arch. Pacman en la VM sigue verificando las firmas y consulta un mirror para los índices y las descargas que falten. No compartas un directorio con otros datos.

`--sesiones` instala Sway, Niri, i3, labwc, Openbox y Xfce con `memoria-baja`. Solo el disco desechable recibe un inicio automático de `greetd` y reserva ttyS0 para la telemetría local. Cada motor arranca por separado. La prueba comprueba proceso y socket gráfico antes y después del reposo. Sway usa tres muestras a los 60, 90 y 120 segundos. Una sesión fallida no da por buena la instalación.

Los casos `archivo` y `envio` comprueban el contenido del hogar por SHA-256 sin reinstalar software. Como el live sin red no tiene índices sincronizados, usan `forja-migrar exportar --solo-archivos --salida copia.tar.zst` y `forja-migrar enviar --solo-archivos destino`. Esta opción conserva documentos y archivos privados del hogar, no solo ajustes. No consulta gestores de paquetes ni activa servicios. Protege la copia como datos privados.
