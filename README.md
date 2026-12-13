# Forja · Fase 1

ISO live x86_64 basada en el perfil `releng` de Arch Linux. Arranque BIOS
(Syslinux) o UEFI (systemd-boot). La consola local y el puerto serie abren
una sesión de root sin contraseña. Úsala solo en un entorno de confianza.

## Tras aprobar la instalación

Desde la raíz del repositorio, con Distrobox y un motor de contenedores
con acceso root disponibles en el anfitrión:

```bash
./construir.sh
./pruebas/medir.sh
distrobox enter --root forja-build -- ./pruebas/probar.sh --uefi --headless
distrobox enter --root forja-build -- ./pruebas/probar.sh --bios --headless
```

El constructor pide confirmación (`--si` la omite), crea o reutiliza
`forja-build`, actualiza Arch e instala `archiso`, `qemu-full` y `edk2-ovmf`
dentro. Distrobox comparte el directorio personal con el anfitrión.
Empieza con `work/` vacío para evitar resultados de compilaciones anteriores.
El medidor falla si falta la ISO o supera 1 GiB. Deja una sola ISO en `out/`
para arrancar QEMU con 1 GiB de RAM y sin red.

Alternativa sin sudo: `./construir.sh --sin-root` requiere Podman rootless
local con UID/GID subordinados y los compiladores del proyecto. Descarga
Arch e instala `archiso` en un contenedor desechable con `--privileged`
dentro del espacio de usuarios. Solo comparte el perfil de lectura y
`out-rootless/` de escritura. No reutiliza `work/` ni sobrescribe `out/`.
Prueba con `./pruebas/vm-e2e.sh --iso out-rootless/forja-*.iso --modo ambos`
con `JCODE_SCRATCH_DIR` definido y una sola imagen en esa carpeta.

En cada arranque, espera a que la TTY esté en reposo. Ejecuta `free -m`
(objetivo: menos de 100 en la columna de memoria usada) y `systemd-analyze`.
Apaga con `poweroff` antes de probar el otro modo. Omite `--headless` para
usar una ventana en vez de la consola serie.

## Verificación local y CI

Ejecuta `./pruebas/verificar.sh` con Rust y Cargo instalados. Corre `cargo test`
en `herramientas/`, `instalador/` (con `gui`) y `oficina/`, usando sus lockfiles.
Ejecuta los tres grupos aunque falle uno y devuelve un código distinto de cero
si alguno falla. En Ubuntu, instala `libfontconfig1-dev` y `libxkbcommon-dev`
para compilar las dependencias de la GUI.

GitHub Actions ejecuta `cargo fmt --check`, Clippy con `-D warnings` y el mismo
script de pruebas al hacer push o abrir o actualizar un pull request. Otro
job construye la ISO con archiso en un contenedor privilegiado `archlinux:latest`.
Si `pruebas/medir.sh` confirma que no supera 1 GiB, la ISO queda disponible
como artefacto `forja-iso` en la ejecución del workflow.
