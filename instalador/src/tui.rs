use super::{Config, Resultado};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use forja_install::{mismo_pc, motores, perfiles};
use ratatui::{
    widgets::{Block, Paragraph, Wrap},
    DefaultTerminal,
};
use std::{
    fs::File,
    io::{self, IsTerminal, Write},
};

pub fn experto() -> Resultado<Config> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err("Usa --respuestas archivo.toml sin terminal".into());
    }
    let mut terminal = ratatui::try_init()?;
    let resultado = formulario(&mut terminal);
    ratatui::restore();
    let c = resultado?;
    let texto = toml::to_string_pretty(&c)?;
    File::create_new("forja.toml")
        .map_err(|e| format!("No se puede crear forja.toml: {e}. No se sobrescriben respuestas."))?
        .write_all(texto.as_bytes())?;
    Ok(c)
}
#[allow(clippy::too_many_lines)] // Un campo por bloque, en orden de pantalla.
fn formulario(t: &mut DefaultTerminal) -> Resultado<Config> {
    let mut campos: Vec<_> = include_str!("../forja.ejemplo.toml")
        .lines()
        .map(|s| {
            let (k, v) = s.split_once(" = ").unwrap();
            (k, v.trim_matches('"').to_string())
        })
        .collect();
    campos[0].1.clear();
    campos.retain(|(k, _)| *k != "gestos");
    let mut gestos = false;
    let mut apps = Vec::new();
    let (sistemas, mut aviso) = match mismo_pc::detectar() {
        Ok(v) => (v, String::new()),
        Err(e) => (Vec::new(), e),
    };
    if let Some((s, estrategia)) = elegir_mismo_pc(t, &sistemas)? {
        rellenar(&mut campos, s, estrategia)?;
    }
    let catalogo = perfiles::leer(&perfiles::raiz())?;
    let nombres: Vec<_> = catalogo.keys().collect();
    let mut cursor: usize = 0;
    let mut seleccion = vec![perfiles::RECOMENDADO.to_string()];
    seleccion.retain(|nombre| catalogo.contains_key(nombre));
    let mut i = 0;
    let mut pagina_motores = 0_usize;
    loop {
        let (nombre, valor) = &campos[i];
        if *nombre == "apps_libres" {
            let avanzar = elegir_apps(t, &mut apps, &mut gestos)?;
            campos[i].1 = toml::Value::try_from(&apps)?.to_string();
            i = if avanzar { i + 1 } else { i.saturating_sub(1) };
            continue;
        }
        let pista = match *nombre {
            "disco" => {
                "Ruta del disco de destino, p. ej. /dev/vda. Revisa el impacto antes de confirmar."
            }
            "firmware" => "uefi / bios",
            "usuario" => {
                "Para reutilizar /home, usa el mismo nombre de usuario del sistema detectado."
            }
            "esquema" => "ext4 / btrfs / xfs",
            "luks" => "true / false",
            "red_multiple" => "true / false. Activa varias conexiones al primer arranque.",
            "drivers" => "true / false. Detecta la gráfica y la CPU e instala los controladores óptimos (NVIDIA, AMD, Intel, microcódigo).",
            "enlace" => "Lista TOML de servicios: archivos, continuidad, envio, red, control, pantalla. [] para omitir.",
            "widgets" => "Lista TOML de widgets de forja-widgets, p. ej. [\"reloj\"]. [] para omitir.",
            "compat_arquitecturas" => "true / false. Ejecuta binarios ARM y otras arquitecturas (qemu-user + binfmt).",
            "avisos_actualizaciones" => "true / false. Busca a diario actualizaciones firmadas y avisa.",
            "android" => "true / false. Apps Android (APK) como apps nativas con Waydroid.",
            "android_google_play" => "true / false. Añade Google Play a Android.",
            "telefono" => "true / false. Conecta Android e iOS: KDE Connect/GSConnect y LocalSend.",
            "kernel" => "linux / lts / zen",
            "bootloader" => "systemd-boot (UEFI) / grub / limine",
            "apps_extra" => "Lista TOML de apps para forja-app, p. ej. [\"htop\", \"libreoffice\"]",
            "migrar_desde" => "Archivo de migración de confianza. Deja vacío para omitir.",
            "rescatar_origen" => "Origen del rescate elegido en la lista de sistemas.",
            "rescatar_destino" => {
                "Carpeta existente en un USB externo. Se verifica antes de borrar."
            }
            "estrategia" => "borrar / reutilizar_home / espacio_libre / al_lado",
            "sistema_previo" => "Sistema elegido en la lista de forja-migrar detectar.",
            "sistema_uuid" => "Identificador del sistema elegido.",
            "home_existente" => "Partición /home que se conserva sin formatear.",
            "tweaks" => "Lista TOML de IDs de forja-tweaks, p. ej. [\"zram\", \"fstrim\"].",
            "paquetes_extra" | "paquetes_excluir" | "compilar" => {
                "Lista TOML, p. ej. [\"nano\", \"git\"]"
            }
            "motores_extra" => {
                "Lista TOML, p. ej. [\"labwc\", \"lxqt\"]. Con solo consola, deja []."
            }
            "motor" | "tema" | "terminal" => "Escribe la selección o ninguno para omitir.",
            "shell" => "bash / zsh / fish",
            _ => "Escribe el valor sin comillas.",
        };
        let titulo = format!(" Forja · Experto · {}/{} ", i + 1, campos.len());
        let fijo = matches!(
            *nombre,
            "rescatar_origen"
                | "estrategia"
                | "sistema_previo"
                | "sistema_uuid"
                | "home_existente"
                | "encoger"
                | "encoger_gib"
        );
        let ayuda = if fijo {
            "Solo lectura · Enter: siguiente · ↑: atrás · Esc: salir"
        } else {
            "Enter: siguiente o guardar · ↑: atrás · Ctrl+U: limpiar · Esc: salir"
        };
        let mut texto = format!("\n {nombre}\n {pista}\n\n > {valor}\n\n {ayuda}\n {aviso}");
        let es_motor = matches!(*nombre, "motor" | "motores_extra");
        let alto_motores = usize::from(t.size()?.height.saturating_sub(12)).max(1);
        if es_motor {
            let memoria_baja = campos
                .iter()
                .find(|(k, _)| *k == "tweaks")
                .is_some_and(|(_, v)| v.contains("\"memoria-baja\""));
            texto.push_str("\n Consola: motor = ninguno. RePág/AvPág: catálogo.\n");
            for (id, motor) in motores::CATALOGO
                .iter()
                .skip(pagina_motores)
                .take(alto_motores)
            {
                texto.push_str(&motores::etiqueta(id, motor, memoria_baja));
                texto.push('\n');
            }
        }
        let es_perfil = *nombre == "perfiles";
        if es_perfil {
            let alto = usize::from(t.size()?.height.saturating_sub(7)).max(1);
            let inicio = cursor.saturating_sub(alto.saturating_sub(1));
            let filas = nombres
                .iter()
                .enumerate()
                .skip(inicio)
                .take(alto)
                .map(|(n, nombre)| {
                    let foco = if n == cursor { ">" } else { " " };
                    let marca = if seleccion.contains(nombre) { "x" } else { " " };
                    format!(" {foco} [{marca}] {nombre}")
                })
                .collect::<Vec<_>>()
                .join("\n");
            texto = format!(" ↑/↓: mover · Espacio: marcar · 0: sin perfiles · ←: atrás · Enter: continuar\n Recomendado: {} · {} perfiles\n{filas}", perfiles::RECOMENDADO, nombres.len());
        }
        t.draw(|f| {
            f.render_widget(
                Paragraph::new(texto)
                    .wrap(Wrap { trim: false })
                    .block(Block::bordered().title(titulo)),
                f.area(),
            );
        })?;
        let Event::Key(k) = event::read()? else {
            continue;
        };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        if es_perfil {
            match k.code {
                KeyCode::Up => cursor = cursor.saturating_sub(1),
                KeyCode::Down => cursor = (cursor + 1).min(nombres.len().saturating_sub(1)),
                KeyCode::Char(' ') if !ctrl => {
                    if let Some(nombre) = nombres.get(cursor) {
                        if seleccion.contains(nombre) {
                            seleccion.retain(|v| v != *nombre);
                        } else {
                            seleccion.push((*nombre).clone());
                        }
                    }
                }
                KeyCode::Left => i = i.saturating_sub(1),
                KeyCode::Char('0') if !ctrl => seleccion.clear(),
                KeyCode::Enter => {
                    campos[i].1 = toml::Value::try_from(&seleccion)?.to_string();
                    i += 1;
                }
                KeyCode::Esc => return Err("Cancelado".into()),
                KeyCode::Char('c') if ctrl => return Err("Cancelado".into()),
                _ => {}
            }
            continue;
        }
        match k.code {
            KeyCode::Esc => return Err("Cancelado".into()),
            KeyCode::Char('c') if ctrl => return Err("Cancelado".into()),
            KeyCode::PageUp if es_motor => {
                pagina_motores = pagina_motores.saturating_sub(alto_motores);
            }
            KeyCode::PageDown if es_motor => {
                pagina_motores =
                    (pagina_motores + alto_motores).min(motores::CATALOGO.len().saturating_sub(1));
            }
            KeyCode::Char('u') if ctrl && !fijo => campos[i].1.clear(),
            KeyCode::Char(x) if !ctrl && !fijo => campos[i].1.push(x),
            KeyCode::Backspace if !fijo => {
                campos[i].1.pop();
            }
            KeyCode::Up => i = i.saturating_sub(1),
            KeyCode::Enter if i + 1 < campos.len() => i += 1,
            KeyCode::Enter => match respuestas(&campos) {
                Ok(mut c) => {
                    c.gestos = gestos;
                    return Ok(c);
                }
                Err(e) => aviso = e.to_string(),
            },
            _ => {}
        }
    }
}
/// Lista los sistemas de `forja-migrar detectar --json` y deja elegir estrategia.
fn elegir_mismo_pc<'a>(
    t: &mut DefaultTerminal,
    sistemas: &'a [mismo_pc::Detectado],
) -> Resultado<Option<(&'a mismo_pc::Detectado, &'static str)>> {
    if sistemas.is_empty() {
        return Ok(None);
    }
    let mut cursor: usize = 0;
    let mut aviso = "";
    loop {
        let alto = usize::from(t.size()?.height.saturating_sub(13)).max(1);
        let inicio = cursor.saturating_sub(alto - 1);
        let filas: Vec<String> = sistemas
            .iter()
            .enumerate()
            .skip(inicio)
            .take(alto)
            .map(|(n, s)| format!(" {} {}", if n == cursor { ">" } else { " " }, s.etiqueta()))
            .collect();
        let opciones: Vec<String> = mismo_pc::ESTRATEGIAS
            .iter()
            .enumerate()
            .map(|(n, (_, d))| format!(" {}: {d}", n + 1))
            .collect();
        let texto = format!(
            "\n Sistemas encontrados en este PC ({}/{}):\n{}\n\n ↑/↓: elegir sistema · número: estrategia · n: instalación limpia · Esc: salir\n{}\n {aviso}",
            cursor + 1, sistemas.len(),
            filas.join("\n"),
            opciones.join("\n")
        );
        t.draw(|f| {
            f.render_widget(
                Paragraph::new(texto.clone())
                    .wrap(Wrap { trim: false })
                    .block(Block::bordered().title(" Forja · Mismo PC ")),
                f.area(),
            );
        })?;
        let Event::Key(k) = event::read()? else {
            continue;
        };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        match k.code {
            KeyCode::Up => cursor = cursor.saturating_sub(1),
            KeyCode::Down => cursor = (cursor + 1).min(sistemas.len() - 1),
            KeyCode::Char('n') => return Ok(None),
            KeyCode::Esc => return Err("Cancelado".into()),
            KeyCode::Char(c) => {
                if let Some((e, _)) = c
                    .to_digit(10)
                    .and_then(|d| mismo_pc::ESTRATEGIAS.get((d as usize).wrapping_sub(1)))
                {
                    if *e == "reutilizar_home" && sistemas[cursor].home_separado.is_none() {
                        aviso = "Este sistema no tiene /home separado";
                    } else {
                        return Ok(Some((&sistemas[cursor], e)));
                    }
                }
            }
            _ => {}
        }
    }
}
fn rellenar(
    campos: &mut [(&str, String)],
    s: &mismo_pc::Detectado,
    estrategia: &str,
) -> Resultado<()> {
    let mut c: Config = toml::from_str(include_str!("../forja.ejemplo.toml"))?;
    mismo_pc::aplicar(&mut c, s, estrategia)?;
    for (k, v) in campos.iter_mut() {
        match *k {
            "estrategia" => v.clone_from(&c.estrategia),
            "sistema_previo" => v.clone_from(&c.sistema_previo),
            "sistema_uuid" => v.clone_from(&c.sistema_uuid),
            "home_existente" => v.clone_from(&c.home_existente),
            "encoger" => v.clone_from(&c.encoger),
            "rescatar_origen" => v.clone_from(&c.rescatar_origen),
            _ => {}
        }
    }
    Ok(())
}
fn respuestas(campos: &[(&str, String)]) -> Resultado<Config> {
    let mut tabla = toml::Table::new();
    for (k, v) in campos {
        let valor = match *k {
            "luks"
            | "gestos"
            | "red_multiple"
            | "android"
            | "android_google_play"
            | "telefono"
            | "drivers"
            | "compat_arquitecturas"
            | "avisos_actualizaciones" => toml::Value::Boolean(v.parse()?),
            "encoger_gib" => toml::Value::Integer(v.parse()?),
            "perfiles" | "apps_libres" | "paquetes_extra" | "paquetes_excluir" | "compilar"
            | "apps_extra" | "tweaks" | "motores_extra" | "enlace" | "widgets" => {
                toml::Value::try_from(
                    toml::from_str::<toml::Table>(&format!("lista = {v}"))?
                        .remove("lista")
                        .ok_or("lista inválida")?,
                )?
            }
            _ => toml::Value::String(v.clone()),
        };
        tabla.insert(k.to_string(), valor);
    }
    let c: Config = toml::Value::Table(tabla).try_into()?;
    c.validar()?;
    Ok(c)
}
#[test]
fn formulario_de_ejemplo() {
    let mut campos: Vec<_> = include_str!("../forja.ejemplo.toml")
        .lines()
        .map(|s| {
            let (k, v) = s.split_once(" = ").unwrap();
            (k, v.trim_matches('"').to_string())
        })
        .collect();
    campos
        .iter_mut()
        .find(|(k, _)| *k == "motores_extra")
        .unwrap()
        .1 = "[\"labwc\", \"lxqt\"]".into();
    campos
        .iter_mut()
        .find(|(k, _)| *k == "apps_libres")
        .unwrap()
        .1 = "[\"krita\", \"gimp\"]".into();
    campos.iter_mut().find(|(k, _)| *k == "gestos").unwrap().1 = "true".into();
    let c = respuestas(&campos).unwrap();
    assert!(c.gestos);
    assert_eq!(c.apps_libres, ["krita", "gimp"]);
    assert_eq!(c.motores_extra, ["labwc", "lxqt"]);
    assert_eq!(c.paquetes_extra, ["nano"]);
    assert_eq!(c.perfiles, [perfiles::RECOMENDADO]);
    assert_eq!(c.apps_extra, [] as [std::string::String; 0]);
    assert!(!c.red_multiple);
    assert!(!c.luks);
}
#[test]
fn mismo_pc_rellena_campos() {
    let mut campos: Vec<_> = include_str!("../forja.ejemplo.toml")
        .lines()
        .map(|s| {
            let (k, v) = s.split_once(" = ").unwrap();
            (k, v.trim_matches('"').to_string())
        })
        .collect();
    let s = &mismo_pc::parsear(
        r#"[{"dispositivo":"/dev/vda2","uuid":"1234","home_separado":"/dev/vda3"}]"#,
    )
    .unwrap()[0];
    rellenar(&mut campos, s, "reutilizar_home").unwrap();
    let c = respuestas(&campos).unwrap();
    assert_eq!(
        (c.estrategia.as_str(), c.home_existente.as_str()),
        ("reutilizar_home", "/dev/vda3")
    );
}

fn elegir_apps(
    t: &mut DefaultTerminal,
    seleccion: &mut Vec<String>,
    gestos: &mut bool,
) -> Resultado<bool> {
    use forja_install::aplicaciones::{marcar, Busqueda};
    use std::fmt::Write as _;
    use std::{sync::mpsc, time::Duration};
    let mut b = Busqueda::default();
    let (tx, rx) = mpsc::channel::<(String, Vec<String>)>();
    let mut cursor = 0_usize;
    loop {
        for (filtro, ids) in rx.try_iter() {
            b.recibir(&filtro, ids);
        }
        let filas = b.filas(seleccion);
        cursor = cursor.min(filas.len());
        let alto = usize::from(t.size()?.height.saturating_sub(7)).max(1);
        let mut texto=format!(" ↑/↓ mover · Espacio marcar · ← atrás · Enter continuar\n Buscar (Arch desde 3 letras): {} · {} seleccionadas\n {} [{}] Gestos del touchpad\n",b.filtro,seleccion.len(),if cursor==0{">"}else{" "},if *gestos{"x"}else{" "});
        for (n, (categoria, id, nombre)) in filas
            .iter()
            .enumerate()
            .skip(cursor.saturating_sub(alto))
            .take(alto)
        {
            let foco = if cursor == n + 1 { ">" } else { " " };
            let marca = if seleccion.iter().any(|v| v == id) {
                "x"
            } else {
                " "
            };
            writeln!(texto, " {foco} [{marca}] {categoria} · {nombre}")?;
        }
        t.draw(|f| {
            f.render_widget(
                Paragraph::new(texto)
                    .block(Block::bordered().title(" Aplicaciones libres · opcional ")),
                f.area(),
            );
        })?;
        if !event::poll(Duration::from_millis(120))? {
            continue;
        }
        let Event::Key(k) = event::read()? else {
            continue;
        };
        if k.kind == KeyEventKind::Release {
            continue;
        }
        let mut filtro = b.filtro.clone();
        match k.code {
            KeyCode::Esc => return Err("Cancelado".into()),
            KeyCode::Char('c') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                return Err("Cancelado".into())
            }
            KeyCode::Up => cursor = cursor.saturating_sub(1),
            KeyCode::Down => cursor += 1,
            KeyCode::PageUp => cursor = cursor.saturating_sub(alto),
            KeyCode::PageDown => cursor += alto,
            KeyCode::Left => return Ok(false),
            KeyCode::Enter => return Ok(true),
            KeyCode::Char(' ') if cursor == 0 => *gestos = !*gestos,
            KeyCode::Char(' ') => {
                let id = filas[cursor - 1].1.to_owned();
                let activo = !seleccion.contains(&id);
                marcar(seleccion, &id, activo);
            }
            KeyCode::Char(c) if filtro.len() < 64 => filtro.push(c),
            KeyCode::Backspace => {
                filtro.pop();
            }
            _ => {}
        }
        if filtro != b.filtro {
            cursor = 1;
            if let Some(buscar) = b.cambiar(filtro) {
                let canal = tx.clone();
                std::thread::spawn(move || {
                    let _ = canal.send(buscar());
                });
            }
        }
    }
}
