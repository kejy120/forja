# Calidad de Forja

Alcance: herramientas y oficina. El instalador se comprueba aparte, sin sumarlo. Cada eje suma diez controles binarios de 10 puntos. Un control fallido o sin evidencia vale 0. El máximo (100) mide esta rúbrica, no garantiza ausencia de vulnerabilidades.

* Seguridad: S1 `cargo audit` sin vulnerabilidades, S2 `cargo deny check` sin errores, S3 argumentos separados sin intérprete con entradas externas, S4 montajes de rescate siempre `ro,nosuid,nodev,noexec`, S5 temporales exclusivos en escrituras privilegiadas, S6 rechazo de `..` en rutas relativas de rescate, S7 protección frente a enlaces en destinos de rescate y red, S8 permisos privados del manifiesto y documentos, S9 secretos fuera de argumentos y registros, S10 regresiones de seguridad y `pruebas/verificar.sh` verdes.
* Funcionalidad: compilación bloqueada, pruebas de herramientas, pruebas de oficina, ayuda CLI, error de argumentos inválidos, simulación sin escrituras, ida y vuelta de documentos, cálculo de fórmulas, rescate con hash válido, rechazo de hash alterado.
* Estilo: formato Rust de herramientas, formato Rust de oficina, Clippy sin avisos en herramientas, Clippy sin avisos en oficina, nombres descriptivos, mensajes de error en español, ayuda coherente con opciones, funciones públicas documentadas, pruebas con nombres de comportamiento, `git diff --check` limpio. Para controles cualitativos revisar todo el diff y descontar el control completo ante cualquier incumplimiento.

## Seguridad por ronda

| Ronda | Puntos | Evidencia |
|---|---:|---|
| 0 | 20/100 | S4: ambas ramas de `Real::montar` incluyen las cuatro restricciones. S6: `seguro` exige componentes normales. `Host::write` sigue un temporal `.nuevo` predecible, el manifiesto usa `fs::write` sin modo explícito. Resto pendiente. |
| 1 | 60/100 | S3–S7 y S9. Las cinco regresiones iniciales de red, Android y rescate fallaron antes del parche y pasaron después. Se acotó también la concatenación en Calc. Pendientes S1, S2, la prueba de permisos de documentos y la verificación global, bloqueada entonces por el lock del instalador. |
| 2 | 100/100 | S1–S10. `cargo audit` limpio en ambos locks, los cuatro controles de `cargo deny --locked check` pasan en ambos. Pruebas de permisos, inventario, cambio de origen y partición ajena verdes. `bash pruebas/verificar.sh`: 101 pruebas aprobadas en los tres workspaces, salida 0. `verify.mjs`: Clippy, pruebas y compilación pasan en cada workspace del carril. |

## Funcionalidad por ronda

| Ronda | Puntos | Evidencia |
|---|---:|---|
| 0 | 90/100 | Pruebas de ambos workspaces verdes. Falla la ayuda CLI: `forja-calc --help` salía con error y una opción desconocida en Texto o Calc abría el editor. |
| 1 | 100/100 | Nueva `tests/ayuda.rs` en los diez binarios: cada subcomando anunciado y con `--help`, opciones desconocidas rechazadas con salida distinta de 0. Simulación sin escrituras, ida y vuelta de documentos, fórmulas, rescate con hash válido y rechazo de hash alterado siguen cubiertos. `cargo llvm-cov --locked`: herramientas 67 pruebas, 85,77 % de líneas y 81,78 % de funciones. Oficina 15 pruebas, 81,75 % de líneas y 95,65 % de funciones. |

## Estilo por ronda

| Ronda | Puntos | Evidencia |
|---|---:|---|
| 0 | 60/100 | `cargo fmt --check` falla en herramientas. Clippy pedantic emite avisos en ambos workspaces. Faltan documentación de crates y de la API pública y hay ráfagas de nombres de una letra. |
| 1 | 100/100 | `cargo fmt --check` limpio en ambos. `cargo clippy --locked --workspace --all-targets -- -D warnings -W clippy::pedantic -W missing_docs` limpio en ambos. Cinco `#[expect]` con motivo, solo para funciones largas, nombres de operandos y una comparación de rutas internas de APK. API pública con secciones `# Errors`. `git diff --check` limpio. |

Seguridad sin regresión tras estas rondas: `cargo audit` y `cargo deny --locked check` siguen sin errores en ambos workspaces, y los locks no cambiaron. `pruebas/verificar.sh` pasa herramientas y oficina, pero falla la compilación del instalador (`Paquete: Clone`, `instalador/src`, carril ajeno en curso). No se tocó.

## Evidencia del 12 de diciembre de 2026

* S1 y S2: RustSec `9af89d8dc`, 1641 avisos cargados. En herramientas se reemplazaron tres paquetes retirados de Serde 1.0.229 por 1.0.230. En oficina se eliminaron diez vulnerabilidades de `calamine`, `quick-xml` y `zip`, además de los avisos de `paste` y `lru`. Repetir desde cada workspace con `cargo audit` y `cargo deny --locked check`. No se excluyeron avisos RustSec. La política de licencias de herramientas excluye únicamente paquetes privados no publicables. En oficina queda un aviso no bloqueante de duplicación de `syn` 2 y 3: `derive_more-impl` y `darling_core` requieren versiones mayores distintas. No se ocultó.
* S3 y S9: inspección de `Command`, `Orden`, `sudo`, GPG y SSH. Android pasa el programa como parámetro posicional al script fijo, valida identificadores y no ejecuta AUR ni clona e instala código Python como root. Sin un proveedor de confianza de `waydroid-extras` se detiene la preparación de traducción ARM. GPG solicita la contraseña fuera de la línea de órdenes. El archivo exportado puede contener secretos y debe protegerse.
* S4–S8: inspección de `Real::montar` y pruebas con `Entorno` falso, sin montar discos físicos. Ext3 y ext4 no reintentan sin `noload`. El directorio de rescate queda en 0700 y su manifiesto en 0600. Se rechazan enlaces, nombres ambiguos y programas fuera del manifiesto. La restauración comprueba los bytes antes de reemplazar el original. Los hashes detectan cambios, no autentican al autor. No importar copias de terceros. Los controles por ruta no demuestran ausencia de carreras frente a quien pueda sustituir directorios concurrentemente.
* S10: `pruebas_rescate.rs`, `pruebas.rs` de migración y Android, `forja-red/tests/cli.rs`, `forja-calc-nucleo/tests/{archivos,motor}.rs` y `forja-texto-nucleo/src/lib.rs` cubren las regresiones. El resultado no certifica una instalación física ni puntúa funcionalidad o estilo.

## Herramientas nuevas: drivers, pantalla, widgets, enlace y compat

Mismos criterios S1–S10 y ejes de funcionalidad y estilo, aplicados a `forja-drivers`, `forja-pantalla`, `forja-widgets`, `forja-enlace` y `forja-compat`.

| Ronda | Seguridad | Funcionalidad | Estilo | Evidencia |
|---|---:|---:|---:|---|
| 0 | 70/100 | 70/100 | 80/100 | S5 y S7: `forja-drivers` y `forja-pantalla` escribían con `fs::write` sobre `pacman.conf`, modprobe, firmware EDID y archivos del cargador, siguiendo enlaces y sin copia previa. `forja-widgets` usaba un temporal `.tmp` predecible para la caché. S3: `forja-compat` pasaba la ruta tal cual, así que un nombre suelto se buscaba en PATH y `-x` se leía como opción. Sin `tests/ayuda.rs` en widgets, enlace y compat. Clippy `missing_docs` con 17 errores. |
| 1 | 100/100 | 100/100 | 100/100 | Escritura atómica con `NamedTempFile` en el mismo directorio, permisos conservados y rechazo de destinos enlazados. Copia `.forja-respaldo` exclusiva (`create_new`) de `pacman.conf` y de cada archivo del cargador antes de editarlo. `forja-pantalla edid --quitar` revierte el parámetro. Las entradas del cargador enlazadas se ignoran. `forja-compat` usa ruta absoluta y valida el nombre de `equivalente`. La fuente remota de widgets exige https o file y hash SHA-256. Las cuatro regresiones fallan con el código anterior y pasan ahora. `tests/ayuda.rs` en los cinco: cada subcomando anunciado con `--help`, opción desconocida rechazada. 41 pruebas. `cargo llvm-cov`: 85,37 % de líneas y 82,80 % de funciones en los cinco crates. `cargo fmt --check`, Clippy pedantic `-D warnings -W missing_docs` en todo el workspace, `cargo audit`, `cargo deny --locked check` y `git diff --check` limpios. `bash pruebas/verificar.sh`: salida 0, 166 pruebas. |

## Instalador: seguimiento separado

* `detectar` propaga errores y ejecuta `/usr/local/bin/forja-migrar` con entorno limpio. `path_de_confianza` rechaza PATH manipulado, con pruebas.
* Dependencias actualizadas (iced 0.14, ratatui 0.30, crossterm 0.29): `cargo audit` pasa de nueve avisos a uno. `cargo deny check` con todas las features pasa avisos, prohibiciones, licencias y fuentes.
* RUSTSEC-2026-0192 (`ttf-parser` 0.25.1, vía iced y cosmic-text/fontdb/ab_glyph), resuelto por aceptación justificada: no hay versión parcheada. No es explotable aquí porque el instalador solo analiza Fira Sans embebida y las fuentes del sistema de la ISO. Ninguna ruta acepta archivos de fuente del usuario. Ignorado en `instalador/deny.toml` con revisión el 2027-03-12.
* Pruebas: once pasos de la GUI, borrado condicionado a rescate y flujo simulado de extremo a extremo con el binario real, sin discos.

### Instalador por ronda

| Ronda | Seguridad | Funcionalidad | Estilo | Evidencia |
|---|---:|---:|---:|---|
| 0 | 60/100 | 80/100 | 60/100 | Nueve avisos de `cargo audit`, licencias sin política, `forja-migrar` por PATH. Sin pruebas de pasos GUI ni del binario. Clippy pedantic con unos 60 avisos. |
| 1 | 100/100 | 100/100 | 100/100 | `cargo audit` y `cargo deny check` (todas las features) limpios con la excepción justificada. Ruta absoluta y entorno limpio para `forja-migrar`, PATH no fiable rechazado, `reutilizar_home` con nosuid,nodev, borrado solo tras rescate verificado. 35 pruebas: once pasos GUI, rescate obligatorio, simulación del binario sin escrituras, `--help`, argumentos inválidos y confirmación omitida. `cargo fmt --check`, Clippy pedantic `-D warnings`, `git diff --check`, errores en español, `# Errors` en la API pública. `pruebas/verificar.sh` salida 0. |
