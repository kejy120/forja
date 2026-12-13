# Aplicaciones libres

`apps.toml` contiene la selección en español integrada al compilar `forja-app` y el instalador. No requiere red para navegar. Cada ficha identifica el paquete de Arch, el origen preferido y las licencias declaradas en la base `extra.db`. Para actualizarla, contrasta los identificadores y licencias con `LC_ALL=C pacman -Si -- nombre` en Arch actualizado y ejecuta `cargo test --manifest-path herramientas/Cargo.toml -p forja-app`. La prueba rechaza duplicados y fichas sin licencias reconocidas.

- `forja-app catalogo` muestra todas las fichas. `forja-app catalogo Diseño` limita la selección a una categoría.
- `forja-app tienda --simular` permite filtrar con `/diseño`, marcar números separados por espacios y escribir `instalar` para ver el plan. Sin `--simular`, comprueba las licencias locales y pide confirmación mediante pacman. `salir` cancela.
- `forja-app buscar --libre dibujo` consulta las fuentes disponibles. AUR y Flathub necesitan `curl` y red. La búsqueda no instala nada ni revisa el código de los paquetes AUR.

Se admite una licencia reconocida por OSI o FSF, respetando `AND` y `OR` de SPDX. Si hay varias declaraciones independientes deben cumplirse todas. Se omiten los resultados sin datos suficientes. Flathub exige verificación del publicador, `is_free_license` y una licencia de proyecto aceptada. El filtro se refiere al software distribuido sin compra obligatoria, no al precio de servicios externos ni a todas sus dependencias.

## Instalador

En **Aplicaciones libres**, escribe para filtrar y marca varias casillas. A partir de tres caracteres válidos del nombre de paquete se consulta también `archlinux.org`. Sin conexión permanece disponible la selección integrada. En terminal usa ↑/↓, espacio, Enter. Las respuestas equivalentes son:

```toml
apps_libres = ["krita", "gimp"]
gestos = true
```

Solo se instalan paquetes de los repositorios del sistema, no AUR ni Flatpak. Antes de particionar, `forja-app comprobar --sincronizar` descarga índices temporales y verifica las licencias. Si no puede verificarlas, se interrumpe la instalación antes de modificar el disco. `gestos` solicita la activación para el usuario de destino si está disponible `forja-gestos`.
