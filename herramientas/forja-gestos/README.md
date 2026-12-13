# forja-gestos

Ejecutar **como usuario de la sesión**, después de aplicar el tema. Los cambios se cargan al entrar de nuevo. Si se prepara el perfil antes de iniciar sesión, pasar `--motor` explícitamente (el modo automático sin sesión depende del autoinicio XDG).

```sh
forja-gestos detectar
forja-gestos activar --motor sway --perfil macos
forja-gestos configurar tap si
forja-gestos configurar scroll-natural no
forja-gestos configurar deshabilitar-al-escribir si
forja-gestos configurar velocidad -0.2
forja-gestos configurar aceleracion adaptive
forja-gestos gesto 4 arriba brillo-subir
forja-gestos gesto 3 separar zoom-mas
forja-gestos listar
forja-gestos desactivar
```

`windows` usa cuatro dedos para escritorios, `macos` tres y desplazamiento natural. `minimo` no añade gestos. Seleccionar `--perfil` reinicia los ajustes personalizados. Admite `flat` y `adaptive`, velocidades de -1 a 1, tres o cuatro dedos y direcciones `izquierda`, `derecha`, `arriba`, `abajo`, `juntar` y `separar`. `listar` muestra el mapa solicitado y las acciones válidas, no el estado físico del dispositivo.

* Sway y Hyprland (configuración `.conf`): enlaces del compositor. En mosaico se muestra el escritorio mediante un espacio vacío o reservado y se usa Rofi para elegir ventanas. La sensibilidad de Hyprland en `input` afecta también al ratón.
* Niri (con `include`), Plasma/KWin, GNOME y COSMIC: configuración nativa de entrada. KWin prioriza ajustes específicos del dispositivo sobre los predeterminados. GNOME aplica y respalda GSettings al iniciar sesión. Los gestos propios del compositor mantienen su prioridad.
* En estos cuatro motores y otros Wayland, el mapa adicional requiere `libinput-gestures` opcional, no incluido en los repositorios oficiales de la ISO. Necesita acceso al dispositivo y autoinicio XDG. No se conceden permisos sobre eventos ni se deshabilitan gestos reservados. En Wayland genérico los parámetros del touchpad dependen del compositor.
* X11: `xinput` al entrar, cliente Touchégg en autoinicio y servicio de sistema mediante el ajuste `touchpad-gestos` de `forja-tweaks`. Los cambios de `xinput` se pierden al terminar la sesión.
* Teclas simuladas: `xdotool` en X11 o `ydotool` con `ydotoold` accesible en Wayland. Deben existir los atajos del escritorio o aplicación. Volumen y brillo requieren `wpctl` y `brightnessctl` respectivamente.

Los originales se almacenan en `$XDG_CONFIG_HOME/forja/gestos/respaldo.toml` (por defecto `~/.config/forja/gestos`). Si se editaron archivos gestionados, se interrumpe la restauración para no perder cambios. Conservar esas ediciones aparte y reconciliar con el respaldo antes de repetir `desactivar`. Desactivar desde la sesión de GNOME si hay ajustes GSettings pendientes de restaurar.
