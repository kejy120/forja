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

## Evidencia del 12 de diciembre de 2026

* S1 y S2: RustSec `9af89d8dc`, 1641 avisos cargados. En herramientas se reemplazaron tres paquetes retirados de Serde 1.0.229 por 1.0.230. En oficina se eliminaron diez vulnerabilidades de `calamine`, `quick-xml` y `zip`, además de los avisos de `paste` y `lru`. Repetir desde cada workspace con `cargo audit` y `cargo deny --locked check`. No se excluyeron avisos RustSec. La política de licencias de herramientas excluye únicamente paquetes privados no publicables. En oficina queda un aviso no bloqueante de duplicación de `syn` 2 y 3: `derive_more-impl` y `darling_core` requieren versiones mayores distintas. No se ocultó.
* S3 y S9: inspección de `Command`, `Orden`, `sudo`, GPG y SSH. Android pasa el programa como parámetro posicional al script fijo, valida identificadores y no ejecuta AUR ni clona e instala código Python como root. Sin un proveedor de confianza de `waydroid-extras` se detiene la preparación de traducción ARM. GPG solicita la contraseña fuera de la línea de órdenes. El archivo exportado puede contener secretos y debe protegerse.
* S4–S8: inspección de `Real::montar` y pruebas con `Entorno` falso, sin montar discos físicos. Ext3 y ext4 no reintentan sin `noload`. El directorio de rescate queda en 0700 y su manifiesto en 0600. Se rechazan enlaces, nombres ambiguos y programas fuera del manifiesto. La restauración comprueba los bytes antes de reemplazar el original. Los hashes detectan cambios, no autentican al autor. No importar copias de terceros. Los controles por ruta no demuestran ausencia de carreras frente a quien pueda sustituir directorios concurrentemente.
* S10: `pruebas_rescate.rs`, `pruebas.rs` de migración y Android, `forja-red/tests/cli.rs`, `forja-calc-nucleo/tests/{archivos,motor}.rs` y `forja-texto-nucleo/src/lib.rs` cubren las regresiones. El resultado no certifica una instalación física ni puntúa funcionalidad o estilo.

## Instalador: seguimiento separado, sin cambios en este carril

* `instalador/src/mismo_pc.rs`, `detectar`: en la línea base, un error se confundía con una lista vacía. La revisión concurrente ya propaga el error. Aún resuelve `forja-migrar` por PATH. Fijar una ruta de confianza si se ejecuta con privilegios y probar un PATH manipulado.
* `cargo audit` sobre 364 paquetes: nueve avisos permitidos. Sin mantenimiento: `instant` (RUSTSEC-2024-0384), `paste` (2024-0436), `pin-utils` (2026-0441), `rustybuzz` (2026-0206) y tres versiones de `ttf-parser` (2026-0192). `lru` 0.12.5: RUSTSEC-2026-0002 y RUSTSEC-2026-0253. Actualizar la cadena de la TUI a `lru` 0.18.2 o superior y revisar dependencias GUI.
* `cargo deny --locked check`: pasan avisos, prohibiciones y fuentes. Fallan licencias por ausencia de política y metadatos de paquetes locales. Revisar con el responsable de distribución y repetir con la GUI habilitada. No se otorgaron licencias en nombre del proyecto.
