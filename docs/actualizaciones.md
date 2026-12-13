# Actualizaciones de Forja

Forja publica sus herramientas como paquetes pacman en el repositorio `[forja]`, alojado en GitHub Releases:
`https://github.com/kejy120/forja/releases/download/forja-<canal>-<arquitectura>/`.

## Seguridad

- `SigLevel = Required TrustedOnly`: pacman rechaza índices y paquetes sin firma válida de la clave `D1F13FECA3CFA46A42373DCD58A82D6A6662AF8C`.
- La clave pública viaja en `forja-keyring`. La privada vive solo en `~/.local/share/forja-firma` de la máquina de publicación.
- El índice firmado contiene el SHA-256 de cada paquete y pacman lo verifica antes de instalar.
- No se descargan ni ejecutan scripts. Los paquetes no llevan `.INSTALL`.
- Sin telemetría: la comprobación solo descarga los índices de pacman en un directorio temporal.

## Uso

```sh
forja-actualizar comprobar      # paquetes pendientes y novedades de NOVEDADES.md
sudo forja-actualizar aplicar   # snapshot Snapper, pacman -Syu y migraciones versionadas
sudo forja-actualizar revertir  # snapper rollback al snapshot previo, luego reiniciar
sudo forja-actualizar canal pruebas
forja-actualizar widget         # texto breve para barras o bandeja
```

El temporizador de usuario `forja-actualizar-comprobar.timer` avisa a diario con `notify-send` y la acción «Actualizar».
Se desactiva en el instalador con `avisos_actualizaciones = false` o en `/etc/forja/actualizaciones.conf` con `Avisos=no`.
La reversión requiere raíz Btrfs con la configuración `root` de Snapper.

## Publicar

```sh
VERSION=0.2.0 SALIDA=target/repo GITHUB=1 ./publicar.sh
ARCH=aarch64 VERSION=0.2.0 SALIDA=target/repo GITHUB=1 ./publicar.sh
```

Actualiza `NOVEDADES.md` antes de publicar. Para aarch64 hace falta el target `aarch64-unknown-linux-gnu` con su enlazador, o `BIN=<binarios>`.
La prueba local `pruebas/actualizaciones-e2e.sh` publica v1 y v2, actualiza un contenedor Arch sin red y comprueba que se rechaza un índice alterado.
