# RAM en reposo

Presupuesto estimado, no medición: 250 MB para kernel y servicios, 150 MB para Sway, barra y fondo, 100 MB de margen para gráficos y variación entre equipos. Objetivo total: 500 MB decimales. Zram ayuda bajo presión, no garantiza un ahorro en reposo.

La ISO live no es el escritorio instalado. Solo habilita explícitamente NetworkManager en el árbol de systemd. No arranca un servidor SSH ni contenedores por decisión de Forja. El perfil rust-moderno instala utilidades de línea de comandos. Ni este perfil ni la selección Sway solicitan Baloo, Tracker o PackageKit. No se añade telemetría.

La plantilla activa `memoria-baja`: zram con zstd hasta la mitad de RAM (máximo 4 GiB), swappiness 100, vfs_cache_pressure 125 y journal volátil de 16 MiB. Los registros no sobreviven al reinicio. systemd-oomd puede terminar grupos de procesos de usuario ante presión sostenida superior al 80 %. Para omitirlo usa `tweaks = []`. Para deshacer la configuración instalada ejecuta `sudo forja-tweaks revertir memoria-baja` y reinicia. El paquete zram-generator queda instalado.

## Motores disponibles

RAM aproximada del motor y su sesión en reposo, además del sistema base. Son cifras orientativas, no mediciones verificadas para cada motor. El aviso de `memoria-baja` marca motores que por sí solos superan 500 MB. El objetivo de 500 MB del sistema completo debe comprobarse aparte. Instalar extras ocupa espacio en disco, pero no los inicia junto al principal.

No combines `plasma` y `deepin`: sus paquetes `kwin` y `deepin-kwin` entran en conflicto. El instalador rechaza la selección antes de particionar.

| Motor | RAM estimada | Descripción |
| --- | ---: | --- |
| `awesome` | 260 MB | Gestor X11 configurable con Lua |
| `bspwm` | 230 MB | Gestor X11 por partición binaria |
| `budgie` | 650 MB | Escritorio Wayland con panel tradicional |
| `cinnamon` | 750 MB | Escritorio tradicional de Linux Mint |
| `cosmic` | 850 MB | Escritorio Wayland de System76 |
| `deepin` | 1100 MB | Escritorio Deepin basado en Qt |
| `enlightenment` | 420 MB | Escritorio ligero basado en EFL |
| `gnome` | 950 MB | Escritorio GNOME |
| `hyprland` | 350 MB | Compositor Wayland dinámico |
| `i3` | 230 MB | Gestor X11 en mosaico |
| `labwc` | 250 MB | Compositor Wayland de ventanas flotantes |
| `lxqt` | 390 MB | Escritorio Qt ligero |
| `mate` | 450 MB | Escritorio clásico derivado de GNOME 2 |
| `niri` | 350 MB | Compositor Wayland con desplazamiento |
| `openbox` | 210 MB | Gestor X11 de ventanas flotantes |
| `plasma` | 750 MB | Escritorio KDE con Wayland |
| `qtile` | 290 MB | Gestor en mosaico configurable con Python |
| `river` | 260 MB | Compositor Wayland en mosaico dinámico |
| `sway` | 300 MB | Compositor Wayland en mosaico |
| `wayfire` | 360 MB | Compositor Wayland con efectos 3D |
| `xfce` | 430 MB | Escritorio X11 ligero |

## Comprobación

Tras reconstruir e instalar con la plantilla, iniciar Sway, cerrar aplicaciones y esperar 60 s. Desde una consola de control ya abierta, registrar tres muestras separadas por 30 s. Usar el máximo y anotar RAM de la VM, GPU y resolución. No sumar RSS porque incluye memoria compartida.

```sh
for i in 1 2 3; do
  awk '/^MemTotal:/ {t=$2} /^MemAvailable:/ {a=$2} END {if (!a || t<a) exit 1; printf "%.2f MB\n", (t-a)*1024/1000000}' /proc/meminfo
  [ "$i" = 3 ] || sleep 30
done
ps -eo comm,rss --sort=-rss | head -16
zramctl
systemctl is-active systemd-oomd
sysctl vm.swappiness vm.vfs_cache_pressure
journalctl --disk-usage
```
