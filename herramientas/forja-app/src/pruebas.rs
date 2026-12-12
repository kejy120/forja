use super::*;
use crate::comandos::Orden;
use std::collections::VecDeque;

#[derive(Default)]
struct Falso {
    respuestas: VecDeque<(&'static str, Option<&'static str>)>,
    ejecutadas: Vec<String>,
    fallo: Option<&'static str>,
}

impl Falso {
    fn con(respuestas: impl IntoIterator<Item = (&'static str, Option<&'static str>)>) -> Self {
        Self {
            respuestas: respuestas.into_iter().collect(),
            ..Self::default()
        }
    }
}

impl Ejecutor for Falso {
    fn consultar(&mut self, orden: Orden, _: bool) -> Result<Option<String>> {
        let (esperada, respuesta) = self.respuestas.pop_front().expect("consulta inesperada");
        assert_eq!(orden.to_string(), esperada);
        Ok(respuesta.map(str::to_owned))
    }

    fn ejecutar(&mut self, orden: Orden) -> Result<()> {
        self.ejecutadas.push(orden.to_string());
        if self
            .fallo
            .is_some_and(|patron| orden.to_string().contains(patron))
        {
            bail!("fallo simulado");
        }
        Ok(())
    }
}

const PACMAN: &str = "pacman -Ss --color never -- mpv";
const PARU: &str = "paru -Ss --aur --color never -- mpv";
const YAY: &str = "yay -Ss --aur --color never -- mpv";
const FLATPAK: &str = "flatpak search --columns=application:f,name:f,remotes:f -- mpv";
const CAJAS: &str = "distrobox list --no-color";
const CREAR: &str =
    "distrobox create --name forja-fedora --image registry.fedoraproject.org/fedora:latest --yes";
const INSTALAR: &str = "distrobox enter --name forja-fedora -- sudo dnf install -y -- mpv";
const ARCHIVOS: &str = "distrobox enter --no-tty --name forja-fedora -- rpm -ql -- mpv";
const LANZADORES: &str = "/usr/bin/mpv\n/etc/no-exportar.desktop\n/usr/share/applications/mpv.desktop\n/usr/share/applications/mpv.desktop\n";
const EXPORTAR: &str = "distrobox enter --name forja-fedora -- distrobox-export --app /usr/share/applications/mpv.desktop";
const DESEXPORTAR: &str =
    "distrobox enter --name forja-fedora -- distrobox-export --app /usr/share/applications/mpv.desktop --delete";
const QUITAR: &str = "distrobox enter --name forja-fedora -- sudo dnf remove -y -- mpv";

fn sin_coincidencias(cajas: &'static str) -> Falso {
    Falso::con([
        (PACMAN, Some("extra/mpv-shim 1\n")),
        (PARU, None),
        (YAY, None),
        (FLATPAK, Some("")),
        (CAJAS, Some(cajas)),
    ])
}

#[test]
fn busca_en_las_tres_fuentes_con_yay_si_falta_paru() -> Result<()> {
    let mut falso = Falso::con([
        (PACMAN, Some("extra/mpv 1\n    Descripción con barra /\n")),
        (PARU, None),
        (YAY, Some("aur/mpv-git 1 (+1)\n")),
        (
            FLATPAK,
            Some("Application ID\tName\tRemotes\nio.mpv.Mpv\tmpv\tflathub, otro\n"),
        ),
    ]);
    let encontrados = fuentes::buscar(&mut falso, "mpv")?;
    assert_eq!(
        encontrados
            .iter()
            .map(|app| app.id.as_str())
            .collect::<Vec<_>>(),
        ["mpv", "mpv-git", "io.mpv.Mpv"]
    );
    assert_eq!(encontrados[1].fuente.etiqueta(), "AUR (yay)");
    assert_eq!(encontrados[2].fuente.etiqueta(), "Flatpak (flathub)");
    assert!(falso.respuestas.is_empty() && falso.ejecutadas.is_empty());
    Ok(())
}

#[test]
fn prefiere_pacman_y_guarda_la_instalacion() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let registro = Registro(temporal.path().join("estado"));
    let mut falso = Falso::con([(PACMAN, Some("extra/mpv 1\n"))]);
    instalar(
        &mut falso,
        &registro,
        "mpv".into(),
        Distro::Fedora,
        false,
        &mut Vec::new(),
    )?;
    assert_eq!(falso.ejecutadas, ["sudo pacman -S --needed -- mpv"]);
    assert_eq!(registro.listar()?[0].fuente, Fuente::Pacman);
    quitar(&mut falso, &registro, "mpv", &mut Vec::new())?;
    assert_eq!(falso.ejecutadas[1], "sudo pacman -R -- mpv");
    assert_eq!(registro.listar()?, [] as [Aplicacion; 0]);
    Ok(())
}

#[test]
fn prefiere_aur_antes_de_flatpak() -> Result<()> {
    let mut falso = Falso::con([
        (PACMAN, Some("extra/mpv-shim 1\n")),
        (PARU, Some("aur/mpv 1\n")),
    ]);
    let (fuente, id) = fuentes::resolver(&mut falso, "mpv", Distro::Ubuntu)?;
    assert_eq!(fuente.etiqueta(), "AUR (paru)");
    assert_eq!(
        fuente.instalar(&mut falso, &id)?[0].to_string(),
        "paru -S --aur --needed -- mpv"
    );
    Ok(())
}

#[test]
fn flatpak_instala_con_id_exactamente_identificado() -> Result<()> {
    let mut falso = Falso::con([
        (PACMAN, Some("")),
        (PARU, Some("aur/mpv-git 1\n")),
        (FLATPAK, Some("io.mpv.Mpv\tMPV\tflathub\n")),
    ]);
    let (fuente, id) = fuentes::resolver(&mut falso, "mpv", Distro::Ubuntu)?;
    assert_eq!(
        fuente.instalar(&mut falso, &id)?[0].to_string(),
        "flatpak install -- flathub app/io.mpv.Mpv"
    );
    assert_eq!(
        fuente.quitar(&id).to_string(),
        "flatpak uninstall -- app/io.mpv.Mpv"
    );
    Ok(())
}

#[test]
fn rechaza_un_alias_flatpak_ambiguo() {
    let mut falso = Falso::con([
        (PACMAN, None),
        (PARU, None),
        (YAY, None),
        (
            FLATPAK,
            Some("io.mpv.Mpv\tMPV\tflathub\norg.otro.Mpv\tMPV\tflathub\n"),
        ),
    ]);
    assert!(fuentes::resolver(&mut falso, "mpv", Distro::Ubuntu).is_err());
    assert_eq!(falso.ejecutadas, [] as [std::string::String; 0]);
}

#[test]
fn simular_imprime_ordenes_sin_ejecutarlas_ni_escribir_estado() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let registro = Registro(temporal.path().join("estado"));
    let mut falso =
        sin_coincidencias("ID | NAME | STATUS | IMAGE\n01 | forja-fedora2 | Exited | fedora\n");
    let mut salida = Vec::new();
    instalar(
        &mut falso,
        &registro,
        "mpv".into(),
        Distro::Fedora,
        true,
        &mut salida,
    )?;
    assert_eq!(
        String::from_utf8(salida)?,
        format!("Plan: mpv [forja-fedora]\n  {CREAR}\n  {INSTALAR}\n  {ARCHIVOS}\n  distrobox enter --name forja-fedora -- distrobox-export --app '<lanzador.desktop>' (por cada lanzador del paquete)\n")
    );
    assert!(falso.ejecutadas.is_empty() && falso.respuestas.is_empty());
    assert!(!registro.0.exists());
    Ok(())
}

#[test]
fn reutiliza_caja_y_desexporta_antes_de_desinstalar() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let registro = Registro(temporal.path().join("estado"));
    let mut falso =
        sin_coincidencias("ID | NAME | STATUS | IMAGE\n01 | forja-fedora | Exited | fedora\n");
    falso.respuestas.push_back((ARCHIVOS, Some(LANZADORES)));
    instalar(
        &mut falso,
        &registro,
        "mpv".into(),
        Distro::Fedora,
        false,
        &mut Vec::new(),
    )?;
    assert!(registro.listar()?[0].exportada);
    quitar(&mut falso, &registro, "mpv", &mut Vec::new())?;
    assert_eq!(falso.ejecutadas, [INSTALAR, EXPORTAR, DESEXPORTAR, QUITAR]);
    assert_eq!(registro.listar()?, [] as [Aplicacion; 0]);
    Ok(())
}

#[test]
fn permite_quitar_un_paquete_si_fallo_la_exportacion() -> Result<()> {
    let temporal = tempfile::tempdir()?;
    let registro = Registro(temporal.path().join("estado"));
    let mut falso = sin_coincidencias("ID | NAME | STATUS | IMAGE\n");
    falso.respuestas.push_back((ARCHIVOS, Some(LANZADORES)));
    falso.fallo = Some("distrobox-export");
    assert!(instalar(
        &mut falso,
        &registro,
        "mpv".into(),
        Distro::Fedora,
        false,
        &mut Vec::new()
    )
    .is_err());
    assert!(!registro.listar()?[0].exportada);
    quitar(&mut falso, &registro, "mpv", &mut Vec::new())?;
    assert_eq!(falso.ejecutadas, [CREAR, INSTALAR, EXPORTAR, QUITAR]);
    Ok(())
}

#[test]
fn nombres_no_se_pueden_convertir_en_opciones_rutas_o_acciones_apt() {
    for nombre in ["--help", "../mpv", "a b", "mpv;whoami", "mpv+", "mpv-"] {
        assert!(Cli::try_parse_from(["forja-app", "instalar", "--", nombre]).is_err());
    }
    assert!(Cli::try_parse_from([
        "forja-app",
        "instalar",
        "io.mpv.Mpv",
        "--distro",
        "fedora",
        "--simular"
    ])
    .is_ok());
}

#[test]
fn elige_gestor_y_consulta_de_archivos_por_distribucion() -> Result<()> {
    for (distro, gestor, instalar, archivos, quitar) in [
        (
            Distro::Ubuntu,
            "apt-get",
            "install -y -- '?exact-name(foo.bar)'",
            "dpkg-query -L",
            "remove -y -- '?exact-name(foo.bar)'",
        ),
        (
            Distro::Debian,
            "apt-get",
            "install -y -- '?exact-name(foo.bar)'",
            "dpkg-query -L",
            "remove -y -- '?exact-name(foo.bar)'",
        ),
        (
            Distro::Arch,
            "pacman",
            "-Syu --needed --noconfirm -- foo.bar",
            "pacman -Qlq",
            "-R --noconfirm -- foo.bar",
        ),
    ] {
        let fuente = Fuente::Contenedor { distro };
        let mut falso = Falso::con([(CAJAS, Some("ID | NAME | STATUS | IMAGE\n"))]);
        let ordenes = fuente.instalar(&mut falso, "foo.bar")?;
        let caja = format!("forja-{}", distro.nombre());
        assert_eq!(
            ordenes.last().unwrap().to_string(),
            format!("distrobox enter --name {caja} -- sudo {gestor} {instalar}")
        );
        assert_eq!(
            fuente.consultar_lanzadores("foo.bar").unwrap().to_string(),
            format!("distrobox enter --no-tty --name {caja} -- {archivos} -- foo.bar")
        );
        assert_eq!(
            fuente.quitar("foo.bar").to_string(),
            format!("distrobox enter --name {caja} -- sudo {gestor} {quitar}")
        );
    }
    Ok(())
}
