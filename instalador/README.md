# forja-install

Crate independiente. Desde `instalador/`:

```bash
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run -- --simular --respuestas forja.ejemplo.toml
cargo run -- --experto
```

Sin argumentos, el asistente solicita los campos y guarda `forja.toml` sin
sobrescribirlo. Con `--respuestas RUTA` se omite el asistente. La simulación
solo muestra el plan, no comprueba hardware ni ejecuta los pasos impresos.
No redirijas su salida a una shell.

**Experimental, sin probar en máquina virtual.** `--ejecutar` exige una TTY y
teclear la ruta exacta del disco. Destruye todas sus particiones, sin rollback.
Requiere Archiso como root, `/mnt` vacío, red, las herramientas de particionado,
formato y `arch-install-scripts`. La ISO mínima de fase 1 no incluye todo esto.
Las claves LUKS y contraseñas se solicitan en vivo, nunca se guardan en TOML.

Esquema GPT: ESP de 1 GiB en UEFI, o partición BIOS y `/boot` ext4 en BIOS.
Solo la raíz admite LUKS. `motor` y `terminal` son nombres de paquetes Arch.
El tema y los perfiles quedan guardados en `/etc/forja/forja.toml` para fases
posteriores. `compilar` acepta nombres de repositorios de empaquetado oficiales.
Incluye dependencias de compilación adicionales en `paquetes_extra` y prepara
las claves de verificación necesarias. `makepkg` se ejecutará como el usuario.

## Asistente gráfico (Iced)

```bash
cargo build --locked --features gui
cargo test --locked --all-features
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo run --locked --features gui --bin forja-install-gui
```

El binario lee `herramientas/forja-motor/motores.toml`, `temas/*/tema.toml` y
`perfiles/*.toml`. Para usar otra raíz de catálogos, define `FORJA_RAIZ`.
El inventario usa `lsblk --json` y excluye dispositivos montados y de solo
lectura. La primera opción disponible **no garantiza que el disco esté vacío**.
Comprueba siempre el modelo, tamaño y ruta antes de confirmar.

La GUI convierte las selecciones al mismo `Config` que la TUI. Guarda el
navegador y los paquetes de repositorio de los perfiles en `paquetes_extra`.
No instala AUR ni Flatpak. El resumen muestra el plan sin ejecutarlo. Solo
la acción «Borrar disco e instalar» con la ruta exacta escrita habilita la
instalación. Inicia desde una terminal para responder a las contraseñas.
