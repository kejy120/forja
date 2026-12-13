use crate::Config;
use anyhow::{bail, ensure, Context, Result};
use std::collections::BTreeMap;

pub const ACCIONES: &str = "siguiente anterior vista-general mostrar-escritorio volver adelante volumen-subir volumen-bajar brillo-subir brillo-bajar zoom-mas zoom-menos";
fn comando(m: &str, a: &str) -> Result<String> {
    let tecla = match (m, a) {
        (_, "volumen-subir") => return Ok("wpctl set-volume -l 1 @DEFAULT_AUDIO_SINK@ 5%+".into()),
        (_, "volumen-bajar") => return Ok("wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-".into()),
        (_, "brillo-subir") => return Ok("brightnessctl set +5%".into()),
        (_, "brillo-bajar") => return Ok("brightnessctl set 5%-".into()),
        ("hyprland" | "sway", "vista-general") => return Ok("rofi -show window".into()),
        ("hyprland", "mostrar-escritorio") => return Ok("hyprctl dispatch workspace empty".into()),
        ("sway", "mostrar-escritorio") => return Ok("swaymsg workspace Forja-Escritorio".into()),
        ("niri", "mostrar-escritorio") => {
            return Ok("niri msg action focus-workspace Forja-Escritorio".into())
        }
        ("hyprland", "siguiente") => return Ok("hyprctl dispatch workspace +1".into()),
        ("hyprland", "anterior") => return Ok("hyprctl dispatch workspace -1".into()),
        ("sway", "siguiente") => return Ok("swaymsg workspace next".into()),
        ("sway", "anterior") => return Ok("swaymsg workspace prev".into()),
        ("niri", "siguiente") => return Ok("niri msg action focus-workspace-down".into()),
        ("niri", "anterior") => return Ok("niri msg action focus-workspace-up".into()),
        ("niri", "vista-general") => return Ok("niri msg action toggle-overview".into()),
        ("plasma", "vista-general") => ("super+w", 125, 17),
        ("gnome", "vista-general") => ("super+s", 125, 31),
        (_, "siguiente") => ("ctrl+alt+Right", 29, 106),
        (_, "anterior") => ("ctrl+alt+Left", 29, 105),
        (_, "vista-general") => ("super+Tab", 125, 15),
        (_, "mostrar-escritorio") => ("super+d", 125, 32),
        (_, "volver") => ("alt+Left", 56, 105),
        (_, "adelante") => ("alt+Right", 56, 106),
        (_, "zoom-mas") => ("ctrl+equal", 29, 13),
        (_, "zoom-menos") => ("ctrl+minus", 29, 12),
        _ => bail!("Acción desconocida: {a}. Usa: {ACCIONES}"),
    };
    let (x, modif, k) = tecla;
    if m == "x11" {
        return Ok(format!("xdotool key {x}"));
    }
    let (extra, fin) = if x.contains("ctrl+alt") {
        ("56:1 ", "56:0 ")
    } else {
        ("", "")
    };
    Ok(format!(
        "ydotool key {modif}:1 {extra}{k}:1 {k}:0 {fin}{modif}:0"
    ))
}
pub fn gesto(clave: &str, accion: &str, motor: &str) -> Result<String> {
    let (dedos, dir) = clave.split_once('-').context("Falta dirección")?;
    ensure!(matches!(dedos, "3" | "4"), "Usa 3 o 4 dedos");
    let direccion = match dir {
        "izquierda" => "left",
        "derecha" => "right",
        "arriba" => "up",
        "abajo" => "down",
        "juntar" => "in",
        "separar" => "out",
        _ => bail!("Dirección desconocida: {dir}"),
    };
    let pinch = matches!(direccion, "in" | "out");
    let tipo = if pinch { "pinch" } else { "swipe" };
    let cmd = comando(motor, accion)?;
    Ok(match motor {
        "sway" => {
            let sentido = match direccion {
                "in" => "inward",
                "out" => "outward",
                _ => direccion,
            };
            format!("bindgesture {tipo}:{dedos}:{sentido} exec {cmd}\n")
        }
        "hyprland" => {
            let pref = if pinch { "pinch" } else { "" };
            format!("gesture = {dedos}, {pref}{direccion}, dispatcher, exec, {cmd}\n")
        }
        "x11" => format!(
            "<gesture type=\"{}\" fingers=\"{dedos}\" direction=\"{}\">\
             <action type=\"RUN_COMMAND\"><command>{cmd}</command></action></gesture>\n",
            tipo.to_ascii_uppercase(),
            direccion.to_ascii_uppercase()
        ),
        _ => format!("gesture {tipo} {direccion} {dedos} {cmd}\n"),
    })
}

fn entrada(c: &Config) -> String {
    let (tap, natural, dwt, v, p) = (c.tap, c.natural, c.dwt, c.velocidad, &c.aceleracion);
    match c.motor.as_str() {
        "hyprland" => format!("input {{
 sensitivity = {v}
 accel_profile = {p}
 touchpad {{
  tap-to-click = {tap}
  natural_scroll = {natural}
  disable_while_typing = {dwt}
 }}
}}
"),
        "sway" => {
            let flag = |b| if b { "enabled" } else { "disabled" };
            format!("input type:touchpad {{
 tap {}
 natural_scroll {}
 dwt {}
 pointer_accel {v}
 accel_profile {p}
}}
", flag(tap),flag(natural),flag(dwt))
        }
        "plasma" => format!("[Libinput][Defaults][Touchpad]
TapToClick={tap}
NaturalScroll={natural}
DisableWhileTyping={dwt}
PointerAcceleration={v}
PointerAccelerationProfile={}
", if p == "flat" {1} else {2}),
        "cosmic" => format!("(
 state: Enabled,
 disable_while_typing: Some({dwt}),
 acceleration: Some((profile: Some({}), speed: {v:?})),
 scroll_config: Some((method: None, natural_scroll: Some({natural}), scroll_button: None, scroll_factor: None)),
 tap_config: Some((enabled: {tap}, button_map: None, drag: true, drag_lock: false))
)
", if p == "flat" { "Flat" } else { "Adaptive" }),
        "niri" => {
            let mut s = String::from("input {\n touchpad {\n");
            for (b,k) in [(tap,"tap"),(natural,"natural-scroll"),(dwt,"dwt")] {
                if b {s.push_str(k);s.push('\n');}
            }
            format!("{s}accel-speed {v:?}\naccel-profile \"{p}\"\n }}\n}}\n")
        }
        _ => String::new(),
    }
}
pub type Plan = BTreeMap<&'static str, String>;
pub fn generar(c: &Config) -> Result<Plan> {
    let mut plan = Plan::new();
    let m = c.motor.as_str();
    let mut g = String::new();
    for (k, a) in &c.gestos {
        g.push_str(&gesto(k, a, m)?);
    }
    let auto = "autostart/forja-gestos.desktop";
    let inicio = |orden: &str| {
        format!("[Desktop Entry]\nType=Application\nName=Forja Gestos\nExec=forja-gestos {orden}\n")
    };
    let input = entrada(c);
    match m {
        "auto" => {
            plan.insert(auto, inicio("activar"));
        }
        "sway" => {
            plan.insert("sway/config", input + &g);
        }
        "hyprland" => {
            plan.insert("hypr/hyprland.conf", input + &g);
        }
        "x11" => {
            plan.insert(auto, inicio("sesion"));
            plan.insert(
                "touchegg/touchegg.conf",
                format!("<touchégg><application name=\"All\">\n{g}</application></touchégg>\n"),
            );
            eprintln!("X11 requiere touchegg.service (tweak touchpad-gestos).");
        }
        "plasma" | "cosmic" | "niri" | "gnome" | "wayland" => {
            match m {
                "plasma" => {
                    plan.insert("kcminputrc", input);
                }
                "cosmic" => {
                    plan.insert("cosmic/com.system76.CosmicComp/v1/input_touchpad", input);
                }
                "niri" => {
                    let mut datos = input;
                    if c.gestos.values().any(|a| a == "mostrar-escritorio") {
                        datos.push_str("workspace \"Forja-Escritorio\"\n");
                    }
                    plan.insert("niri/forja-gestos.kdl", datos);
                    plan.insert("niri/config.kdl", "include \"forja-gestos.kdl\"\n".into());
                }
                "gnome" => {
                    plan.insert(auto, inicio("sesion"));
                }
                _ => eprintln!("El compositor controla los ajustes de libinput."),
            }
            if !g.is_empty() {
                plan.insert("libinput-gestures.conf", g);
                plan.insert("autostart/forja-libinput-gestures.desktop","[Desktop Entry]\nType=Application\nName=Forja libinput\nTryExec=libinput-gestures\nExec=libinput-gestures\n".into());
                eprintln!("Se conservan los gestos nativos. Para reasignaciones: libinput-gestures opcional con acceso al touchpad. Evita duplicar gestos reservados.");
            }
        }
        _ => bail!("Motor inválido"),
    }
    if plan.values().any(|s| s.contains("ydotool key")) {
        eprintln!("Atajos Wayland: comprueba ydotoold y las combinaciones de tu escritorio.");
    }
    Ok(plan)
}
