# Estado del proyecto Forja (actualizado 2026-12-12)

Documento de traspaso: contexto, qué está terminado, qué falta y cómo continuar.
El plan original está en `PLAN.md`. Las instrucciones de construcción están en `README.md`.

## Contexto y objetivo

Distro Linux propia, de nombre provisional **Forja**, basada en Arch (archiso). Metas:

- **Ligera:** menos de 100 MB de RAM en reposo sin entorno gráfico, e ISO de 1 GB o menos.
- **Personalización estilo Arch/Omarchy:** motor gráfico intercambiable en cualquier momento, con temas que se mantienen al cambiar de motor.
- **Dos instaladores:** experto (estilo Gentoo/Arch, en terminal) y guiado (gráfico, para gente sin experiencia), y los dos dejan elegirlo todo.
- **Perfiles de funciones:** seguridad (herramientas tipo Kali), enterprise (trabajo de oficina), gaming y dev.
- **Suite ofimática propia en Rust, compatible con Office.** Es una reimplementación "clean-room": se basa en el estándar público OOXML (ECMA-376) y **no** descompila Word ni Excel, porque su licencia lo prohíbe.

Decisiones tomadas (valores por defecto mientras el usuario no diga otra cosa):

- **Init:** systemd.
- **Compilar desde fuente:** solo los paquetes que el usuario elija, no todo el sistema.
- **Firmware:** la ISO lleva los paquetes separados de Intel, AMD y Realtek. El resto (NVIDIA, firmware poco común) se descarga al instalar.

## Estructura del repositorio

| Ruta | Contenido |
|---|---|
| `iso/` | Perfil archiso (`profiledef.sh`, `packages.x86_64`, `airootfs/`) |
| `construir.sh` | Compila las herramientas, las copia a `airootfs` y ejecuta `mkarchiso` dentro de un distrobox Arch. `--solo-preparar` solo compila y copia |
| `pruebas/` | `probar.sh` (QEMU con BIOS/UEFI, `--headless`) y `medir.sh` (límite de 1 GiB) |
| `herramientas/` | Workspace Rust: `forja-tema`, `forja-motor`, `forja-perfil` |
| `temas/` | 5 temas (tokyo-night, catppuccin-mocha, gruvbox, nord, forja) y plantillas |
| `perfiles/` | `seguridad.toml`, `enterprise.toml`, `gaming.toml`, `dev.toml` |
| `instalador/` | `forja-install` (terminal y modo `--respuestas`) y `forja-install-gui` (Iced, `--features gui`) |
| `oficina/` | `forja-calc`: hoja de cálculo (núcleo de fórmulas, XLSX/CSV, terminal y CLI) |

## Terminado

Todo esto pasa sus pruebas (`cargo test` y `clippy`) y está en git. **Nada se ha probado aún dentro de la ISO real.**

- **F1 Perfil de la ISO.** Archivos escritos y validados con `bash -n` y ShellCheck. Ya incluye los 6 binarios (`forja-tema`, `forja-motor`, `forja-perfil`, `forja-install`, `forja-install-gui`, `forja-calc`) y los datos en `/usr/share/forja`. **La ISO no se ha construido nunca.**
- **F2 Instalador experto.** Modelo `forja.toml` (disco, ext4/btrfs/xfs, LUKS, kernel, bootloader, locale, usuario, motor, tema, perfiles, paquetes a compilar). Un planificador genera los comandos de instalación. Por defecto **solo simula**; ejecutar de verdad exige `--ejecutar` y escribir el nombre del disco.
- **F3 Motores y temas.** `forja-tema listar|aplicar|actual` genera configuraciones para Hyprland, Sway, niri, KDE, kitty, alacritty, foot, waybar y GTK. `forja-motor` tiene un catálogo de 7 motores y gestiona la sesión con greetd. Verificado en una carpeta temporal: Hyprland → Plasma → Hyprland conserva el tema.
- **F4 Perfiles.** `forja-perfil listar|mostrar|añadir|quitar`, en modo simulación. Guarda el estado en `/var/lib/forja/perfiles.toml` y no borra paquetes que comparta con otro perfil. El perfil de seguridad incluye nmap, metasploit, john, hashcat, aircrack-ng, sqlmap, burpsuite (AUR), wireshark, ghidra y radare2. BlackArch es opcional y viene desactivado.
- **F5 Instalador guiado.** `forja-install-gui` en Iced, con 9 pasos y la opción recomendada preseleccionada en cada uno. Usa el mismo planificador que F2. Se abrió 8 segundos sin fallar, pero **no se ha completado ninguna instalación con él**.
- **F6, primera versión.** `forja-calc`, en GPL-3.0-or-later:
  - Fórmulas: SUMA/SUM, PROMEDIO, MIN, MAX, CONTAR, SI, CONCATENAR, con recálculo incremental y detección de ciclos.
  - Formatos: lee y guarda XLSX y CSV.
  - Uso: interfaz de terminal (TUI) y `forja-calc eval archivo.xlsx Hoja1!B3`.

## Pendiente

1. **Construir y probar la ISO.** Es el bloqueo principal. **Hace falta el visto bueno del usuario**, porque supone:
   - crear un distrobox Arch con root (`distrobox create --root`)
   - instalar dentro `archiso`, `qemu-full` y `edk2-ovmf`
   - ejecutar `./construir.sh`, luego `./pruebas/medir.sh` y `./pruebas/probar.sh --headless`

   Hay que medir: arranque en BIOS y UEFI, RAM en reposo (`free -m`, meta de 100 MB o menos), tamaño (1 GiB o menos) y tiempo de arranque (`systemd-analyze`).
2. **Probar una instalación completa en QEMU** en un disco virtual, con los dos instaladores, y arrancar el sistema instalado.
3. **Revisar la compatibilidad de los binarios.** Hoy se compilan en el sistema anfitrión (Bazzite/Fedora). Para evitar problemas de glibc conviene compilarlos dentro del distrobox Arch.
4. **Probar los motores y temas en real.** Instalar Hyprland/KDE en la VM, cambiar entre ellos y comprobar que el tema se mantiene.
5. **Ampliar `forja-calc`.** Más funciones, formatos de celda y gráficos.
6. **Procesador de textos** (.docx, Fase 6 parte 2), y después presentaciones (.pptx).
7. **CI** (GitHub Actions) que construya la ISO en cada commit.
8. **Preguntas abiertas para el usuario:**
   - nombre definitivo
   - ¿probar una variante con runit/s6 para gastar menos RAM?
   - ¿modo "compilar todo desde fuente" estilo Gentoo completo?

## Cómo continuar

```bash
cd "/var/home/bazzite/nuevo os de linux"
./construir.sh --solo-preparar      # compila y copia los binarios (no instala nada)
cd herramientas && cargo test       # 7+ pruebas
cd ../instalador && cargo test --features gui
cd ../oficina && cargo test
./construir.sh                      # REQUIERE APROBACIÓN: crea distrobox root e instala archiso/qemu
./pruebas/medir.sh && ./pruebas/probar.sh --headless
```

## Configuración de agentes (jcode)

- **Configuración:** en `~/.jcode/config.toml`, sección `[agents]`. Copia de seguridad en `config.toml.bak-modelos`.
  - Tareas normales: modelo por defecto `openai-oauth@openai-1:gpt-6.2-sol`.
  - Tareas difíciles: `openai-oauth@openai-1:gpt-6.3-astra`, en la lista de modelos permitidos y con selección de modelo activada.
- **Regla de enrutado:** añadida en `~/.jcode/swarm-prompt.md`.
- **Sin verificar:** puede hacer falta reiniciar jcode para que se aplique, y todavía no se ha comprobado lanzando un agente.
