# Calidad de Forja

Alcance: herramientas y oficina. El instalador se comprueba aparte, sin sumarlo. Cada eje suma diez controles binarios de 10 puntos. Un control fallido o sin evidencia vale 0. El máximo (100) mide esta rúbrica, no garantiza ausencia de vulnerabilidades.

* Seguridad: S1 `cargo audit` sin vulnerabilidades, S2 `cargo deny check` sin errores, S3 argumentos separados sin intérprete con entradas externas, S4 montajes de rescate siempre `ro,nosuid,nodev,noexec`, S5 temporales exclusivos en escrituras privilegiadas, S6 rechazo de `..` en rutas relativas de rescate, S7 protección frente a enlaces en destinos de rescate y red, S8 permisos privados del manifiesto y documentos, S9 secretos fuera de argumentos y registros, S10 regresiones de seguridad y `pruebas/verificar.sh` verdes.
* Funcionalidad: compilación bloqueada, pruebas de herramientas, pruebas de oficina, ayuda CLI, error de argumentos inválidos, simulación sin escrituras, ida y vuelta de documentos, cálculo de fórmulas, rescate con hash válido, rechazo de hash alterado.
* Estilo: formato Rust de herramientas, formato Rust de oficina, Clippy sin avisos en herramientas, Clippy sin avisos en oficina, nombres descriptivos, mensajes de error en español, ayuda coherente con opciones, funciones públicas documentadas, pruebas con nombres de comportamiento, `git diff --check` limpio. Para controles cualitativos revisar todo el diff y descontar el control completo ante cualquier incumplimiento.

## Seguridad por ronda

| Ronda | Puntos | Evidencia |
|---|---:|---|
| 0 | 20/100 | S4: ambas ramas de `EntornoReal::montar` incluyen las cuatro restricciones. S6: `seguro` exige componentes normales. `Host::write` sigue un temporal `.nuevo` predecible, el manifiesto usa `fs::write` sin modo explícito. Resto pendiente. |

## Instalador: seguimiento separado

`instalador/src/mismo_pc.rs`, `detectar`: resuelve `forja-migrar` por PATH y convierte fallo de ejecución, estado no satisfactorio o JSON inválido en una lista vacía. Antes de operaciones destructivas distinguir detección fallida de disco vacío y fijar una ruta de confianza en ejecución privilegiada. Probar binario ausente, salida inválida y error del proceso. No se ha demostrado un borrado efectivo.
