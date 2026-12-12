# forja-app

```sh
forja-app buscar mpv
forja-app instalar mpv --distro fedora --simular
forja-app instalar mpv --distro fedora
forja-app listar
forja-app quitar mpv
```

La instalación prioriza una coincidencia de nombre en Pacman, luego AUR con
`paru` o `yay`, y por último Flatpak si está instalado y tiene remotos. Para
resolver coincidencias ambiguas de Flatpak, usa el ID de la aplicación.

Si no hay coincidencia, usa `forja-ubuntu` por defecto. Elige `ubuntu`, `fedora`,
`debian` o `arch` con `--distro`. Se reutiliza el contenedor si existe y se
exportan los lanzadores `.desktop` instalados por el paquete. Si la exportación
falla, `instalar` permite reintentar y `quitar` permite desinstalar el paquete.
`quitar` no elimina el contenedor.

`--simular` consulta las fuentes y muestra el plan sin instalar, exportar ni
cambiar el registro de Forja. `listar` y `quitar` solo gestionan aplicaciones
registradas por `forja-app` para el usuario actual. El registro está en
`$XDG_STATE_HOME/forja-app` o `~/.local/state/forja-app`.
