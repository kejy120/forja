# forja-install

Crate del instalador. Desde `instalador/`:

```bash
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run -- --simular --respuestas forja.ejemplo.toml
cargo run -- --experto
cargo run -- --listar-perfiles
```

Sin argumentos, el asistente solicita los campos y guarda `forja.toml` sin
sobrescribirlo. Con `--respuestas RUTA` se omite el asistente. La simulación
solo muestra el plan, no comprueba hardware ni ejecuta los pasos impresos.
No redirijas su salida a una shell.

**Experimental, sin probar en máquina virtual.** `--ejecutar` exige una TTY y
teclear la ruta exacta del disco tras revisar el impacto de la estrategia.
Requiere Archiso como root, `/mnt` vacío, red, las herramientas de particionado,
formato y `arch-install-scripts`. La ISO mínima de fase 1 no incluye todo esto.
Las claves LUKS y contraseñas se solicitan en vivo, nunca se guardan en TOML.

Esquema GPT: ESP de 1 GiB en UEFI, o partición BIOS y `/boot` ext4 en BIOS.
Solo la raíz admite LUKS. `motor` y `terminal` son nombres de paquetes Arch.
El tema y los perfiles elegidos quedan guardados en `/etc/forja/forja.toml`.
`compilar` acepta nombres de repositorios de empaquetado oficiales.
Incluye dependencias de compilación adicionales en `paquetes_extra` y prepara
las claves de verificación necesarias. `makepkg` se ejecutará como el usuario.

## Perfiles, red y aplicaciones

`--listar-perfiles` enumera los nombres que admite `perfiles` en `forja.toml`.
Omitir la clave selecciona `rust-moderno`. Usa `perfiles = []` para no agregar
ninguno. En la TUI, marca los perfiles con Espacio. Ambos asistentes y el modo
por respuestas incorporan a `pacstrap` únicamente sus paquetes oficiales.
Si seleccionas Steam, el instalador habilita Multilib solo en el destino.
`mptcpd` en `red-multiple` es de AUR y queda pendiente de instalación manual.
Para IA acelerada, marca `ia-cuda` o `ia-rocm` según tu GPU, además de `ia`.

```toml
perfiles = ["rust-moderno", "red-multiple"]
red_multiple = true
apps_extra = ["htop", "org.gimp.GIMP"]
```

`red_multiple` configura las conexiones disponibles al primer arranque con
red operativa, no durante la sesión live. Si falla, revisa el registro de
`forja-red-inicial.service`. `apps_extra` instala cada nombre mediante
`forja-app` como el usuario de destino, con Distrobox como alternativa. Puede
pedir la contraseña de dicho usuario para instalar paquetes nativos.

`android = true` (o elegir el perfil `movil-android`) instala Waydroid y
ejecuta `forja-android preparar` al primer arranque, mediante
`forja-android-inicial.service`, para usar APK como apps nativas.
`android_google_play = true` añade `--google-play`.

Para cambiar a Forja en el mismo PC, `rescatar_origen` (partición listada por
`forja-migrar detectar --json`) y `rescatar_destino` (carpeta existente en un
medio externo) copian tus datos con `forja-migrar rescatar` y los comprueban
con `forja-migrar verificar` antes de borrar el disco. Si el destino está en
el disco elegido o la verificación falla, la instalación se detiene sin
tocar nada. Tras instalar, el rescate se importa en tu nueva cuenta.

Puedes continuar con los valores recomendados y volver a editar antes de confirmar. El disco de destino y la
confirmación del impacto siempre son obligatorios. En una instalación sin
escritorio puedes elegir `ninguno` en motor, tema y terminal, y dejar vacía
la selección de perfiles. La GUI también permite omitir el navegador.
`paquetes_extra` agrega nombres a la instalación y `paquetes_excluir` los
retira de las selecciones de perfiles o extras. No se retiran los componentes
obligatorios del sistema, ni las dependencias que resuelva Pacman.

El instalador no incluye telemetría ni exige una cuenta de Forja. La TUI permite
configurar una contraseña de root. La GUI bloquea root y configura sudo para tu cuenta.

`migrar_desde` acepta un archivo exportado por `forja-migrar`. Usa solo copias
de confianza y conserva el original en otro medio. El instalador comprueba
que puede leer el archivo antes de particionar, y ejecuta la importación como
el usuario de destino antes de desmontar el sistema. `tweaks` acepta IDs de
`forja-tweaks listar`, como `fstrim` o `journald`, y aplica los cambios en el
destino. Ambos campos son opcionales y están disponibles en la GUI y TUI.

## Migrar en el mismo PC

La TUI y la GUI listan los sistemas que encuentra `forja-migrar detectar --json`.
Selecciona el sistema anterior y una opción:

- **Borrar y rescatar.** Selecciona una carpeta existente y vacía en otro disco
  USB montado. Se comprueba que la copia corresponde al origen y se vuelven a
  verificar sus hashes antes de borrar. Si hay otra partición de datos no
  cubierta, el instalador se detiene. El rescate no es una imagen del disco.
  Sin rescate, el borrado solo se permite sobre un disco sin particiones ni firmas.
- **Reutilizar `/home`.** Usa una partición `/home` separada del sistema detectado
  y el mismo nombre de usuario. Se monta sin formatear y se conservan UID y GID.
- **Espacio libre.** Usa espacio contiguo sin asignar. Si falta espacio, respalda
  primero los datos y reduce la partición con las herramientas del sistema de
  origen antes de iniciar Forja. El instalador no reduce particiones.
- **Instalar al lado.** Instala en el espacio libre y, al primer arranque, rescata
  e importa el sistema encontrado por UUID mediante `forja-migrar-inicial.service`.
  Reserva espacio para la copia verificada, la copia temporal de importación y
  los datos restaurados. Revisa el servicio con `journalctl -u forja-migrar-inicial`.

Las tres opciones que conservan particiones requieren UEFI, GPT y al menos
9 GiB contiguos sin asignar. No comparten la partición de arranque anterior.

## Asistente gráfico (Iced)

```bash
cargo build --locked --features gui
cargo test --locked --all-features
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo run --locked --features gui --bin forja-install-gui -- --simular
```

El catálogo de motores se integra al compilar desde
`herramientas/forja-motor/motores.toml`. Para usar otra raíz de temas y perfiles,
define `FORJA_RAIZ`.
El inventario usa `lsblk --json` y excluye dispositivos montados y de solo
lectura. La primera opción disponible **no garantiza que el disco esté vacío**.
Comprueba siempre el modelo, tamaño y ruta antes de confirmar.

La GUI convierte las selecciones al mismo `Config` que la TUI. Guarda el
navegador en `paquetes_extra` y los escritorios secundarios en `motores_extra`. El resumen
muestra el plan sin ejecutarlo. La acción de instalar solo se habilita cuando
escribes la ruta exacta del disco. La contraseña entra por una tubería privada, no se guarda en
el TOML ni se muestra en el plan. Si activas LUKS, también desbloquea la raíz.

`--simular` usa tres discos ficticios (vacío, Windows y Ubuntu). No sondea discos,
no inicia el instalador real y desactiva el reinicio. Sin ese argumento, el modo
real permite instalar en un disco vacío, borrar tras verificar un rescate externo
o usar espacio libre contiguo en GPT/UEFI. También ejecuta, solo en GPT/UEFI,
reducir NTFS/ext4/Btrfs (Junto), reemplazar una partición y la tabla manual
(`[[manual]]` en el TOML). Estos modos exigen un rescate verificado de cada
partición con datos que se toque. El guion (`src/particiones.rs`) hace primero una
fase de solo lectura: UUID, BitLocker, hibernación, `ntfsresize --no-action`,
`e2fsck -fn`, mínimo de Btrfs y ensayo de la tabla con `sgdisk -P`. Si algo falla,
sale sin tocar el disco. El banco `pruebas/vm/particiones.py` lo prueba en QEMU
con discos desechables. El diseño automático usa
Btrfs con una instantánea inicial de solo lectura, que no sustituye un respaldo.

Los seis pasos son Bienvenida, Ubicación y teclado, Disco, Tu cuenta, Personalizar
y Resumen. Usa Tab o Mayús+Tab para los campos, F2 y las flechas para las acciones,
Intro para elegir o avanzar, Esc para volver y RePág/AvPág para desplazarte.
En el resumen, confirma con la ruta exacta y elige la acción de instalación.
F3 muestra el registro. Tras finalizar, Esc regresa al escritorio live.


## Cambiar de escritorio

El motor principal se abre desde greetd. Puedes elegir motores adicionales en la GUI, escribir sus nombres en la TUI o guardar las opciones en el TOML:

```toml
motor = "sway"
motores_extra = ["labwc", "lxqt"]
```

Para iniciar en consola usa `motor = "ninguno"` y `motores_extra = []`.
Consulta las [estimaciones de RAM](../docs/memoria.md#motores-disponibles) para elegir.

```sh
forja-motor listar
forja-motor instalar labwc lxqt --dry-run
sudo forja-motor instalar labwc lxqt
sudo forja-motor usar labwc
sudo forja-motor quitar lxqt
```

`instalar` no cambia el motor predeterminado. `usar` configura greetd sin cerrar
la sesión actual. Reinicia para cargar la nueva configuración. `quitar` no elimina
el motor activo, paquetes compartidos ni dependencias; pacman comprueba que los
paquetes no sean requeridos por otras aplicaciones. River y bspwm requieren una
configuración de atajos propia. Cambiar la sesión no cambia el tema.
