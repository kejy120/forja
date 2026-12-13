# Probar una frecuencia sin hacerla permanente

Ejecuta las pruebas **como usuario de la sesión**, con un segundo monitor o una TTY de rescate disponible. Salir del rango anunciado puede producir artefactos, saltos de cuadros, una pantalla negra o daños. En eDP consume más batería y algunos paneles internos solo aceptan un modo fijo. Conecta la alimentación. Ningún programa puede garantizar que el panel, GPU, adaptador y cable soporten más Hz.

```sh
forja-pantalla listar
forja-pantalla --simular buscar-maximo DP-1 --paso 2 --hasta 74
forja-pantalla buscar-maximo DP-1 --paso 2 --hasta 74 --frames
forja-pantalla probar DP-1 1920 1080 70
```

`overclock` es alias de `probar`. El barrido parte de la resolución activa y sube 5 Hz por defecto, hasta 30 Hz adicionales. Tras cada cambio se consulta la salida. Solo contesta `s` si la imagen no salta ni parpadea. Si contestas que no, cierras la entrada o esperas 15 segundos sin responder, intenta restaurar y verificar el modo anterior. No mates el proceso: ni una caída del compositor ni una interrupción forzada garantizan retorno. El último paso confirmado se escribe en `~/.local/state/forja/pantalla/CONECTOR.json`. No se aplica en el arranque. Es una confirmación visual, no una medición de estabilidad. La simulación lee el estado pero no cambia nada.

`--frames` muestra gamescope, FSR, lsfg-vk y recomendaciones de VRR. Generar cuadros puede añadir latencia. No eleva los Hz físicos. También existen `frames --hz 60` y `vrr --simular`.

## Sesiones y límites

Se detecta Wayland antes que XWayland. Para corregir la detección usa `--backend`:

* `wlr`: wlr-randr con gestión de salidas en sway, labwc, river o Wayfire.
* `hyprland`: hyprctl con modeline. `niri`: niri msg output custom-mode.
* `kde`: kscreen-doctor con addCustomMode en versiones compatibles. `xrandr`: X11, newmode y addmode. Pueden quedar modos registrados aunque se restaure el activo.
* `gnome`: Python 3 con PyGObject, D-Bus de Mutter, GetCurrentState y ApplyMonitorsConfig temporal. `cosmic`: cosmic-randr. Si solo admiten modos anunciados, no se puede forzar un modo arbitrario en vivo.
* `kernel`: sin prueba temporal. Usa la ruta EDID explícita descrita abajo.

Se presupone RGB de 8 bits por canal sin DSC. En HDMI el máximo TMDS se lee del bloque CTA o se presupone 165 MHz si falta. Indica el límite real del puerto o adaptador con `--tmds-mhz 340`. En DP se estima el reloj con `carriles × tasa × eficiencia / 24`, con 8/10 o 128/132. Por defecto se suponen 5400 Mbit/s por carril y cuatro carriles en DP o dos en eDP. Sustituye esos supuestos con `--dp-mbps 2700 --carriles 2` según el enlace. No se mide la negociación, HDR, MST ni la calidad del cable. Los límites son filtros, no una garantía.

## Firmware y recuperación

Usa el conector **DRM** de `listar` (puede ser `HDMI-A-1`, no `HDMI-1`). Antes de tocar el arranque prueba con `--simular` y guarda una entrada de rescate independiente.

```sh
forja-pantalla --simular edid eDP-1 1920 1080 65
sudo forja-pantalla edid eDP-1 1920 1080 65
sudo mkinitcpio -P
```

Esta operación persistente **no tiene temporizador**. Instala un EDID con checksum recalculado, añade `video=eDP-1:1920x1080@65` y `drm.edid_firmware=eDP-1:edid/forja-eDP-1.bin`. Conserva una primera copia `.forja-respaldo` al lado de cada archivo de cargador modificado. Revisa las entradas antes de reiniciar. Con GRUB regenera además `grub-mkconfig -o /boot/grub/grub.cfg` como administrador. En otros sistemas adapta el initramfs y los parámetros a mano si es necesario.

Si no hay imagen, edita temporalmente la entrada de arranque y retira `video=` y el mapa correspondiente de `drm.edid_firmware=`. Luego ejecuta `sudo forja-pantalla edid eDP-1 --quitar`, regenera initramfs y, si corresponde, GRUB. Si el cargador no arranca, restaura la copia desde un sistema de rescate.
