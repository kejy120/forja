# Impresoras, escáneres y teléfono

## Impresoras sin controladores (por defecto)

La ISO y todo sistema instalado incluyen `cups`, `cups-browsed`, `avahi`,
`nss-mdns`, `ipp-usb`, `sane-airscan`, `gutenprint`, `foomatic-db`, `hplip`,
`splix` y `system-config-printer`. El instalador activa `cups.socket`,
`cups-browsed.service` y `avahi-daemon.service`, y añade `mdns_minimal` a la
línea `hosts:` de `/etc/nsswitch.conf`.

Casi todas las impresoras vendidas desde 2015 hablan **IPP Everywhere** o
AirPrint: anuncian por mDNS su nombre, formatos y opciones, y CUPS genera la
cola sin PPD ni controlador. Por red aparecen solas; por USB, `ipp-usb` expone
la impresora como IPP sobre `localhost`. Los escáneres modernos funcionan igual
con eSCL/WSD mediante `sane-airscan`.

Comprobaciones útiles:

```sh
avahi-browse -rt _ipp._tcp      # impresoras anunciadas en la red
lpinfo --include-schemes dnssd -v
driverless                      # URIs IPP Everywhere detectadas
scanimage -L                    # escáneres eSCL/WSD
```

Para modelos antiguos quedan `gutenprint`, `foomatic-db`, `hplip` (HP) y
`splix` (Samsung/Xerox SPL) y la interfaz `system-config-printer`.

## Teléfono (opcional)

`telefono = true` en el TOML, o la casilla del instalador TUI/GUI, añade
GSConnect en GNOME o KDE Connect en el resto de motores, abre 1714-1764 TCP/UDP
y 53317 (LocalSend) en firewalld o ufw si están presentes, e instala LocalSend
desde Flathub al primer arranque. KDE Connect funciona con Android (app KDE
Connect) e iOS (app KDE Connect en App Store, con funciones limitadas).
LocalSend envía archivos entre Android, iOS y escritorio sin cuenta ni nube.

## Widgets

`forja-widgets listar|buscar|instalar|quitar|actualizar` gestiona widgets eww
(necesita el paquete `eww`). El clima es el único que consulta la red y exige
`--permitir-red`. La fuente remota se configura en
`~/.config/forja/widgets.toml`:

```toml
git = "https://ejemplo.org/widgets.git"
sha256 = "<sha256 de catalogo.toml>"
rama = "main"
```
