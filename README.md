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

En cada arranque, espera a que la TTY esté en reposo. Ejecuta `free -m`
(objetivo: menos de 100 en la columna de memoria usada) y `systemd-analyze`.
Apaga con `poweroff` antes de probar el otro modo. Omite `--headless` para
usar una ventana en vez de la consola serie.
