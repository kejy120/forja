# forja-enlace

Ecosistema entre dispositivos al estilo Apple compuesto con piezas libres. Forja no opera ninguna nube ni recoge telemetría: los datos van punto a punto o por tu propia red privada.

| Función | Pieza | Clientes |
|---|---|---|
| Archivos (tipo iCloud Drive) | Syncthing | Windows, Linux, macOS, iOS (Möbius Sync), Android |
| Portapapeles, notificaciones, teléfono | KDE Connect | Windows, Linux, macOS, iOS, Android |
| Envío tipo AirDrop | LocalSend | todos |
| Red privada | Tailscale, Headscale propio o WireGuard | todos |
| Teclado y ratón compartidos | Deskflow (o Input Leap) | Windows, Linux, macOS |
| Pantalla remota | Sunshine + Moonlight | todos |

```
forja-enlace activar [pieza...] [--simular]
forja-enlace emparejar [pieza]
forja-enlace estado
forja-enlace guia --formato html --salida guia.html
```

Límites: el servidor de coordinación de Tailscale es de terceros salvo que uses Headscale o WireGuard puro. iOS no permite portapapeles en segundo plano ni Deskflow. Ninguna pieza iguala del todo la integración de Apple (Handoff de apps no existe).
