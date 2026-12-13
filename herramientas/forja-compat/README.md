# forja-compat

Ejecutar «cualquier programa» sin Wine no es posible al 100 %. `forja-compat ejecutar <archivo>` detecta el tipo por la cabecera y elige la mejor ruta:

| Archivo | Ruta | Límites |
|---|---|---|
| ELF/AppImage de la misma arquitectura | nativa | ninguno |
| ELF de otra arquitectura | FEX, box64 o qemu-user con binfmt (`preparar-arquitecturas`) | lento con qemu, faltan bibliotecas, algunas apps fallan |
| .exe/.msi | VM Windows con WinApps (RDP RemoteApp, ventanas sueltas, `preparar-windows`) | requiere licencia, ~4 GB de RAM, sin 3D ni anticheat |
| .apk | forja-android (Waydroid) | Play Integrity estricta puede fallar |
| .deb/.rpm | Distrobox de Ubuntu/Fedora | sin módulos de kernel |

Antes de emular, `forja-compat equivalente <nombre>` busca alternativa nativa o Flatpak, y `forja-compat web <url>` abre una app web como ventana propia (PWA).
