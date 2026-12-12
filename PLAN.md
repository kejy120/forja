# Plan: distro Linux personalizable (nombre provisional: "Forja")

## Objetivos y metas medibles

| Objetivo | Meta | Cómo se mide |
|---|---|---|
| Ligera en reposo | < 100 MB RAM en TTY, sin entorno gráfico | `free -m` tras arrancar en QEMU |
| Tamaño | ISO base de ~1 GB | `du -h` de la ISO |
| Arranque rápido | < 10 s hasta el login en SSD | `systemd-analyze` |
| Drivers | GPU (Intel/AMD/NVIDIA), wifi, impresoras, audio | detección automática al instalar |
| Personalización | motor gráfico y tema cambiables en caliente | comandos `forja-motor`, `forja-tema` |

**Decisión de tamaño:** `linux-firmware` completo ocupa más de 500 MB. La ISO lleva el firmware común y el instalador
descarga el resto (NVIDIA, firmware poco común) según el hardware detectado (`lspci`/`lsusb`).

## Base técnica

- **Arch Linux** con `archiso` para generar la ISO. Usa pacman y AUR, es rolling y tiene los mejores drivers disponibles.
- Repo propio de paquetes (`forja-repo`) para las herramientas de la distro.
- Kernel a elegir: `linux`, `linux-lts`, `linux-zen` o uno compilado a medida (modo experto).
- Init: systemd por defecto. Más adelante se puede evaluar una variante con runit/s6 para bajar más la RAM.

## Estructura del repositorio

```
iso/            perfil archiso (paquetes, configs, scripts de arranque)
instalador/     forja-install: TUI en Rust (modo experto y modo guiado)
herramientas/   forja-motor, forja-tema, forja-perfil (Rust)
temas/          temas universales (paleta -> plantillas por app)
perfiles/       listas de paquetes: seguridad, enterprise, gaming, dev
oficina/        suite ofimática Rust (proyecto aparte, fase 6)
pruebas/        scripts QEMU y verificación automática
```

## Fases

### Fase 1: ISO mínima que arranca
- Perfil archiso basado en `releng` sin lo que sobra.
- Script `construir.sh` para crear la ISO y `probar.sh` para arrancarla en QEMU (UEFI y BIOS).
- **Hecho cuando:** arranca en QEMU y usa menos de 100 MB de RAM en TTY. La ISO pesa 1 GB o menos.

### Fase 2: instalador experto (estilo Gentoo/Arch)
- TUI en Rust (`ratatui`). Permite elegir particiones (ext4/btrfs/xfs, LUKS), kernel, bootloader (systemd-boot/GRUB/Limine),
  init y la lista de paquetes uno a uno.
- Opción "compilar desde fuente": `makepkg` con CFLAGS propios (`-march=native`) para los paquetes que el usuario marque.
- Archivo de respuestas (`forja.toml`) para repetir la misma instalación sin preguntas.
- **Hecho cuando:** instala en un disco de QEMU y el sistema arranca.

### Fase 3: motor gráfico intercambiable y temas
- `forja-motor listar|instalar|cambiar <motor>`: Hyprland, Sway, niri, KDE Plasma, GNOME, XFCE, i3.
  Varios pueden convivir y se elige cuál usar en el gestor de login (greetd/SDDM).
- `forja-tema aplicar <tema>`: un tema es un `tema.toml` con paleta, fuente, cursor, iconos y fondo.
  Se traduce con plantillas a la config del motor, la terminal (kitty/alacritty/foot/wezterm), la barra (waybar), GTK/Qt y el lanzador.
  Al cambiar de motor, el tema se mantiene.
- Temas iniciales: 5 (por ejemplo Tokyo Night, Catppuccin, Gruvbox, Nord, uno propio).
- **Hecho cuando:** cambiar de Hyprland a KDE y volver conserva el tema sin tocar nada a mano.

### Fase 4: perfiles de funcionalidades
- `forja-perfil añadir <perfil>`:
  - **seguridad** (lo de Kali): repositorio BlackArch y una selección curada (nmap, wireshark, burp, metasploit, ghidra, radare2...).
  - **enterprise**: OnlyOffice/LibreOffice, Thunderbird, Remmina/RDP, VPNs (OpenVPN, WireGuard, GlobalProtect, AnyConnect),
    unión a Active Directory (sssd/realmd), impresoras y escáneres (CUPS, drivers HP/Epson/Brother), Teams/Slack/Zoom, Flatpak.
  - **gaming**: Steam, Proton, Lutris, MangoHud, gamemode.
  - **dev**: toolchains, contenedores, editores.
- **Hecho cuando:** cada perfil se instala y se quita sin romper el sistema.

### Fase 5: instalador guiado (para gente sin experiencia)
- GUI sencilla (Rust + `iced` o `slint`) sobre el mismo motor que el instalador experto.
- Pasos: idioma, disco (automático), usuario, motor gráfico con vista previa, tema, terminal, navegador, perfiles.
- Todo se puede elegir, pero cada paso viene con una opción recomendada ya marcada.
- **Hecho cuando:** una instalación completa se hace solo con clics en QEMU.

### Fase 6: suite ofimática propia en Rust (largo plazo)
- **Enfoque legal:** no se desensambla Word ni Excel, porque su licencia lo prohíbe y hay riesgo legal.
  Se hace una reimplementación "clean-room" de los formatos abiertos OOXML (.docx/.xlsx/.pptx, estándar ECMA-376) y ODF.
- Empezar por la hoja de cálculo (motor de fórmulas y lectura/escritura de .xlsx), que es la parte más acotada.
  Después vendría el procesador de texto.
- Licencia libre (GPL o MIT). Mientras tanto, el perfil enterprise trae OnlyOffice y LibreOffice.

## Verificación
- Cada fase tiene un script en `pruebas/` que arranca QEMU sin intervención y comprueba las metas (RAM, tamaño, arranque, instalación).
- CI (GitHub Actions) construye la ISO en cada commit.

## Riesgos
- **Mantenimiento rolling:** Arch cambia a menudo, así que hace falta CI que avise cuando algo se rompe.
- **NVIDIA:** el driver propietario sigue dando problemas en Wayland. Se usarán `nvidia-open` y fallbacks.
- **Alcance:** la fase 6 sola equivale a años de trabajo. Se trata como un proyecto aparte.

## Preguntas abiertas
1. Nombre de la distro (provisional: Forja).
2. Init: ¿systemd (más compatible) o runit/s6 (más ligero)?
3. ¿El modo "compilar todo desde fuente" (Gentoo real) o solo para los paquetes que el usuario elija?
