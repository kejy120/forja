# Pendiente y contexto (actualizado 2026-12-13)

## Contexto
- Forja: distro basada en Arch (archiso, perfil `releng` recortado). No es "desde cero". Plan general en `PLAN.md`.
- Coordinación con swarm: `gpt-6.3-astra` para tareas difíciles (forja-red, forja-migrar, forja-texto) y `gpt-6.2-sol` para el resto. Se reutilizan workers en lugar de abrir nuevos.
- Verificación local: `./pruebas/verificar.sh` (fmt, clippy, tests de herramientas/, instalador/ y oficina/). CI en `.github/workflows/ci.yml`.

## Hecho
- Fases 1 a 5 del plan: ISO, instalador experto (TUI) y guiado (GUI Iced), motores y temas, perfiles.
- Fase 6: `forja-calc` (XLSX/CSV) y `forja-texto` (DOCX, exporta ODT/TXT).
- CI y `pruebas/verificar.sh`.
- 26 perfiles en `perfiles/` (dev, seguridad, gaming, ia, rust-moderno, red-multiple, privacidad, servidor-hogar, etc.).
- Instalador: todos los pasos se pueden omitir, paquetes sueltos sobre cualquier perfil, opción sin perfiles, red múltiple, apps vía Distrobox, tweaks, importación por archivo, Android.
- `forja-red`: varias conexiones a la vez (balanceo ECMP, respaldo, MPTCP, sondeo). Solo IPv4.
- `forja-app`: busca en repo, AUR y Flatpak, y si no encuentra el programa lo instala en Distrobox.
- `forja-tweaks`: 21 ajustes reversibles.
- `forja-migrar`: exportación verificada con datos personales e importación adaptada al hardware.
- `forja-drivers`: detecta GPU y CPU (lspci o /sys) y aplica controladores de Arch, multilib y servicios. Paso opcional en el instalador.
- `forja-pantalla`: overclock de monitor con modos CVT-RB, prueba con retorno automático, EDID en firmware con `drm.edid_firmware` (copia `.forja-respaldo` del cargador y `edid --quitar` para revertir), VRR y fotogramas extra (gamescope, lsfg-vk, MangoHud).
- `forja-widgets`: tienda de widgets eww con catálogo propio y fuente remota git verificada por SHA-256.
- `forja-enlace`: ecosistema entre dispositivos (Syncthing, Tailscale/Headscale, KDE Connect) con guía de clientes y emparejado por QR.
- `forja-compat`: ejecuta binarios de otras arquitecturas, Windows (VM WinApps), APK y .deb/.rpm sin Wine, y busca equivalentes nativos.
- Calidad de esas cinco herramientas: 100/100 en seguridad, funcionalidad y estilo (`pruebas/calidad.md`, 2026-12-13).

- ISO rootless (`./construir.sh --sin-root`, Podman privilegiado con userns) y E2E QEMU completo UEFI y BIOS: instalación, rescate, Ubuntu, NTFS, archivo, envío, red, tweaks, apps y motor OK. Sway instalado ≈325 MB. Seis sesiones ligeras arrancan. Detalle en `pruebas/informe-ram.md`.

## Pendiente
- RAM del live ≈300 MiB: cumple el objetivo de 500 MB del usuario (umbral de `arranque` alineado).

## En curso (workers)
- **forja-android** (cricket, sol): Waydroid, contrato `forja-android preparar [--google-play|--gapps]`, no interactivo e idempotente (lo llama `forja-android-inicial.service` en el primer arranque). Traducción ARM: libhoudini en Intel, libndk en AMD. `instalar <apk|xapk|apks>` crea un .desktop con icono, asociación MIME para doble clic, cage como respaldo en X11.
- **forja-migrar rescate en el mismo PC** (dove, astra), contrato:
  - `forja-migrar detectar --json` -> `[{dispositivo, uuid, tipo: linux|windows, nombre, fs, home_separado, tam_datos_bytes, usuarios}]`
  - `forja-migrar rescatar --origen <dev> --destino <ruta> [--json] [--simular]`: monta solo lectura, escribe `MANIFIESTO.sha256` y `rescate.json`, sale con 0 solo si los hashes cuadran.
  - `forja-migrar verificar <ruta>` y `forja-migrar importar <ruta|archivo> [--simular]`.
  - Windows: carpetas de usuario, perfiles de navegador, fondos, lista de programas traducida a equivalentes Linux o forja-app.
  - Estrategias: reutilizar /home, espacio libre tras encoger la partición, USB, o instalar al lado y migrar en el primer arranque.
  - Envío por red (ssh/rsync), `--cifrar` (age/gpg), `--sin-datos`, `--solo-config`, `--excluir`, ajuste de UID/GID.
  - Regla dura: no formatear nunca sin una copia verificada.
- **Instalador, flujo "cambiar a Forja en este mismo PC"** (crocodile, sol): consume el contrato anterior. Ejecuta el rescate antes de particionar y muestra una pantalla clara de lo que se borra.

## Pausa (2026-12-12 13:05)
Todo pausado por límite de Codex. Tarea programada `sched_926973bf923f2060a8cf6b4e9a2bcd78` (hoy 17:40, se reprograma cada 30 min si sigue limitado): termina el rescate en el mismo PC y luego bucle de calidad con meta 100 en seguridad, funcionalidad y estilo (`pruebas/calidad.md`). forja-migrar y forja-android ya están en commits, con Cargo.lock al día.
Tarea 2 `sched_42abf56e8b7d2c1002b2c5d394d0c647` (17:45): pruebas de extremo a extremo en VM QEMU (`pruebas/vm-e2e.sh`) con datos ficticios de varios tamaños, migración desde Ubuntu y NTFS, red con dos NIC, tweaks, cambio de motor. Borra datos, discos y VM al terminar. Informe en `pruebas/vm-e2e.md`.

## Falta después
- Instalador (rescate mismo PC): hecho solo USB externo (37a59da). Falta conectar `forja-migrar detectar` (hoy se escribe la partición a mano) y las estrategias reutilizar /home, espacio libre tras encoger, instalar al lado y migrar en primer arranque. Reanudar crocodile cuando dove termine detectar.
- Correr `./pruebas/verificar.sh` completo tras integrar a todos los workers.
- Construir la ISO real: `./construir.sh --si` (usa una Distrobox root y actualiza Arch dentro, pide permiso).
- Probar en QEMU con ISO: arranque UEFI/BIOS, RAM < 100 MB en TTY, ISO <= 1 GiB, instalación completa con clics, cambio de motor que conserve el tema, perfiles que se añaden y se quitan, envío entre dos VM y tweaks. Arnés listo: `./pruebas/vm-e2e.sh --modo ambos` (bloqueado solo por la contraseña sudo de `construir.sh`).
- VM sin ISO hecho (e2933b9, 2026-12-13): `./pruebas/vm-e2e.sh --sin-iso --modo ambos` pasa en UEFI y BIOS el rescate desde Ubuntu 24.04 real, el rescate desde NTFS y forja-red con dos NIC y caída de una. Usa la Distrobox rootless `forja-qemu` con KVM. Detalle en `pruebas/vm-e2e.md`.
- ISO: añadidos `ntfs-3g` y `ntfsprogs` (en Arch 2026.11 `mkntfs` y `ntfsfix` pasaron a `ntfsprogs`). También `arch-install-scripts`, `dosfstools`, `openssh` y `zstd`, que usan el instalador y forja-migrar.
- Pendiente con ISO (requiere al usuario, `construir.sh` pide sudo):
  - Reconstruir la ISO con las herramientas nuevas: `./construir.sh --si` lo lanza el usuario, el agente no tiene sudo.
  - Repetir `./pruebas/vm-e2e.sh --modo ambos` con esa ISO.
  - Medir la RAM del sistema instalado (meta < 100 MB en TTY).
  - Probar el arranque de los 21 motores (entornos y gestores de ventanas) en el sistema instalado.
  - Probar `forja-drivers aplicar` y `forja-pantalla edid` en hardware real.
- Ejecutar el job de ISO en GitHub Actions (el repo todavía no tiene remoto).
- Probar forja-red con interfaces físicas reales (en VM ya pasa) y forja-android con APK reales.
- Fuera de alcance por ahora: IPv6 en forja-red, procesador de presentaciones (.pptx).
- Preguntas abiertas de `PLAN.md`: nombre final, init (systemd o runit/s6), compilar todo desde fuente o solo lo elegido.

## ARM y Apple Silicon

- Producir binarios con `./compilar-arm.sh`: falta en el host un linker `aarch64-linux-gnu-gcc` y el target Rust `aarch64-unknown-linux-gnu`.
- Ejecutar `./construir-arm.sh --sin-root uefi` en un entorno con pacman/pacstrap, red y `FORJA_ROOT_HASH`, y después `pruebas/arm-qemu.sh`. Hoy solo se comprobó que EDK2 AArch64 arranca en forja-qemu.
- La variante `rpi` y el paquete Apple Silicon no tienen prueba en hardware. M3+ limitado. Ver `docs/apple-silicon.md`.
