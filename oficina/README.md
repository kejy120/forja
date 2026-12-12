# Forja Calc y Forja Texto

Fase 6. Workspace Rust independiente, GPL-3.0-or-later.
Implementación limpia basada en OOXML (ECMA-376) y crates abiertas, sin análisis de binarios propietarios.

## Forja Texto desde `oficina/`

```sh
cargo run --locked -p forja-texto -- editar notas.docx
cargo run --locked -p forja-texto -- ver notas.docx
cargo run --locked -p forja-texto -- convertir notas.docx notas.txt
cargo run --locked -p forja-texto -- convertir notas.docx notas.odt
```

El editor abre o crea DOCX y TXT UTF-8. Cada línea añade un párrafo. Prueba `:titulo Diario`, `:lista Viajar`, `:ver`, `:editar 2 Leer`, `:guardar` y `:salir`. `:borrar N` elimina un bloque completo, incluida una tabla. `:descartar` sale sin guardar. La numeración empieza en 1. Reemplazar un párrafo conserva su tipo, pero elimina el formato de sus tramos.

`forja-texto-nucleo` lee y escribe WordprocessingML transicional (`word/document.xml` UTF-8, hasta 16 MiB y 500 000 nodos al leer). Admite negrita, cursiva y subrayado directos, títulos Heading1 a Heading9, listas de un nivel normalizadas a viñetas y tablas simples con un párrafo por celda. El editor no modifica celdas individuales.

**Trabaja sobre copias.** Guardar reconstruye el paquete y convertir reemplaza el destino. No se conservan imágenes, macros, cabeceras, estilos personalizados, revisiones ni maquetación avanzada. TXT y ODT básico (ODF 1.3, solo exportación) aplanan el formato, con viñetas literales y tabuladores entre celdas.

## Forja Calc desde `oficina/`

```sh
cargo run --locked -p forja-calc -- ejemplo.xlsx
cargo run --locked -p forja-calc -- eval ejemplo.xlsx 'Hoja1!B3'
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Si no existe el archivo, la TUI inicia un libro con Hoja1. Flechas para moverse, Tab para cambiar de hoja, Enter o F2 para editar la entrada, escritura directa para reemplazarla, Retroceso para borrar el último carácter, Enter para aceptar y Esc para cancelar. Supr vacía la celda. Ctrl+S guarda y `q` sale (dos veces para descartar cambios). `eval` imprime el valor o termina con error si la referencia o el cálculo fallan.

Prueba: escribe `10` en A1, `20` en A2 y `=SI(CONTAR(A1:A2)=2;SUMA(A1:A2);0)` en B3. Guarda y ejecuta el segundo comando: debe mostrar `30`.

## Alcance

- `forja-calc-nucleo`: hojas dispersas, referencias A1 locales, rangos rectangulares, operadores aritméticos, comparaciones, `&`, SUMA/SUM, PROMEDIO/AVERAGE, MIN, MAX, CONTAR/COUNT, SI/IF y CONCATENAR/CONCATENATE. Punto decimal y separadores `;` o `,`. El apóstrofo inicial fuerza texto.
- El grafo inverso recalcula sólo descendientes. Las referencias son estáticas, incluso dentro de SI. Los ciclos y sus dependientes muestran `#CICLO!`. Límites por fórmula: 256 expresiones y 1 048 576 posiciones acumuladas de rangos.
- XLSX con calamine y rust_xlsxwriter: nombres de hojas, números, textos, booleanos y fórmulas del subconjunto implementado. Al guardar, las funciones se normalizan al inglés. **Trabaja sobre una copia**: se reconstruye el libro sin estilos, gráficos, macros ni otros elementos avanzados. Las fechas se tratan como números de serie. No se evalúan referencias entre hojas.
- CSV UTF-8 con comas, sin cabecera especial. Se guardan entradas, incluidas fórmulas, en una sola hoja. Evita abrir CSV no confiables en aplicaciones que ejecuten fórmulas externas.

## Hoja de ruta

1. Ampliar compatibilidad con fórmulas entre hojas, fechas y estilos.
2. Ampliar la edición de tablas y el soporte de estilos DOCX.
3. Presentaciones `.pptx` y lectura ODF.
