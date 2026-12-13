# RAM en reposo

Presupuesto estimado, no medición: 250 MB para kernel y servicios, 150 MB para Sway, barra y fondo, 100 MB de margen para gráficos y variación entre equipos. Objetivo total: 500 MB decimales. Zram ayuda bajo presión, no garantiza un ahorro en reposo.

La ISO live no es el escritorio instalado. Solo habilita explícitamente NetworkManager en el árbol de systemd. No arranca un servidor SSH ni contenedores por decisión de Forja. El perfil rust-moderno instala utilidades de línea de comandos. Ni este perfil ni la selección Sway solicitan Baloo, Tracker o PackageKit. No se añade telemetría.

La plantilla activa `memoria-baja`: zram con zstd hasta la mitad de RAM (máximo 4 GiB), swappiness 100, vfs_cache_pressure 125 y journal volátil de 16 MiB. Los registros no sobreviven al reinicio. systemd-oomd puede terminar grupos de procesos de usuario ante presión sostenida superior al 80 %. Para omitirlo usa `tweaks = []`. Para deshacer la configuración instalada ejecuta `sudo forja-tweaks revertir memoria-baja` y reinicia. El paquete zram-generator queda instalado.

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
