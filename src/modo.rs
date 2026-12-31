//! Qué barra se usa (la nuestra o la de Windows) y cómo se integra en el sistema:
//! arranque al iniciar sesión, guardián que la repone si falla, y entradas en el Panel de
//! control, el menú Inicio y el clic derecho del escritorio. Todo es del usuario actual,
//! sin permisos de administrador, y `quitar_registro` lo deshace.

use crate::{a_la_vista, barra_de_windows, datos, iconos_escritorio};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, LPARAM};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const TAREA: &str = "Barra Personalizador";
const CLSID: &str = "{B7C1D0E4-5A3F-4C86-9E1B-6F2D84A7C935}";
const NOMBRE: &str = "Barra de tareas Personalizador";
const RELEVO: PCWSTR = w!("Local\\PersonalizadorBarraRelevo");
const EVENTO: PCWSTR = w!("Local\\PersonalizadorBarraSalir");
const MUTEX_GUARDIAN: PCWSTR = w!("Local\\PersonalizadorGuardian");
/// Con este nombre sale en la lista de inicio.
const INICIO: &str = "BarraPersonalizador";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const PANEL: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\ControlPanel\NameSpace";
const SIN_VENTANA: u32 = 0x0800_0000;
const FUERA_DEL_TRABAJO: u32 = 0x0100_0000;

/// Código con el que sale la barra si ya había otra en marcha.
pub const YA_ESTABA: i32 = 3;

/// Se ha pedido cerrar la barra de forma ordenada.
pub static SALIR: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Modo {
    Propia,
    Windows,
}

fn archivo() -> PathBuf {
    datos().join("barra-modo.txt")
}

pub fn actual() -> Modo {
    match std::fs::read_to_string(archivo()) {
        Ok(t) if t.trim() == "windows" => Modo::Windows,
        _ => Modo::Propia,
    }
}

fn guardar(m: Modo) {
    let _ = std::fs::write(archivo(), if m == Modo::Windows { "windows" } else { "propia" });
}

fn yo() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

fn lanzar(arg: &str) -> bool {
    let probar = |banderas: u32| Command::new(yo()).args(arg.split(' ')).creation_flags(banderas).spawn().is_ok();
    // Fuera del «trabajo» de quien nos abre: si aquel se cierra, la barra sigue.
    probar(FUERA_DEL_TRABAJO) || probar(0)
}

pub fn abrir_configuracion() {
    lanzar("--configuracion");
}

pub fn abrir_widgets() {
    lanzar("--configuracion widgets");
}

pub fn abrir_aspecto() {
    lanzar("--configuracion aspecto");
}

pub fn abrir_atajos() {
    lanzar("--configuracion atajos");
}

/// Para corregir la figura del fondo de esa pantalla, por su orden.
pub fn abrir_pincel(pantalla: usize) {
    if !cfg!(test) {
        lanzar(&format!("--pincel {pantalla}"));
    }
}

pub fn lanzar_guardian() {
    lanzar("--guardian");
}

fn mutex_vivo(nombre: PCWSTR) -> bool {
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, nombre) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

/// Se está cambiando esta versión por otra: la nuestra vuelve enseguida, así que la de Windows no sale entremedias.
pub fn relevo() -> bool {
    mutex_vivo(RELEVO)
}

/// Mientras se guarde lo que devuelve, hay relevo.
pub fn relevar() -> impl Drop {
    struct Turno(Option<windows::Win32::Foundation::HANDLE>);
    impl Drop for Turno {
        fn drop(&mut self) {
            if let Some(h) = self.0.take() {
                let _ = unsafe { CloseHandle(h) };
            }
        }
    }
    Turno(unsafe { CreateMutexW(None, false, RELEVO) }.ok())
}

pub fn en_marcha() -> bool {
    mutex_vivo(MUTEX_GUARDIAN)
}

/// Se ha caído por un error suyo. Si la cierran a propósito (el Administrador de tareas, el antivirus…), no: quien la
/// cierra no quiere que vuelva.
fn fue_un_error(codigo: Option<i32>) -> bool {
    codigo.is_some_and(|c| c == 101 || c < 0)
}

/// Abre la barra y espera. Si falla, la vuelve a abrir unas pocas veces. En cuanto se cierra de otra manera, o si
/// sigue fallando, devuelve la barra de Windows: nadie se queda sin barra.
pub fn guardian() {
    unsafe {
        let m = CreateMutexW(None, true, MUTEX_GUARDIAN);
        if m.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }
    // Al iniciar sesión, Explorer puede volver a sacar su barra en los primeros segundos.
    let fin = Arc::new(AtomicBool::new(false));
    let hilo = {
        let fin = fin.clone();
        std::thread::spawn(move || {
            let inicio = Instant::now();
            // Después ya vigila la propia barra.
            while !fin.load(Ordering::Relaxed) && inicio.elapsed().as_secs() < 20 {
                // La de Windows se queda hasta que la nuestra se vea: así no hay un rato sin ninguna.
                if a_la_vista() {
                    barra_de_windows(false);
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        })
    };
    let mut caidas: Vec<Instant> = vec![];
    loop {
        let codigo = Command::new(yo())
            .arg("--barra")
            .spawn()
            .and_then(|mut h| h.wait())
            .ok()
            .and_then(|s| s.code());
        match codigo {
            Some(YA_ESTABA) => {
                fin.store(true, Ordering::Relaxed);
                return;
            }
            c if fue_un_error(c) => {}
            _ => break,
        }
        caidas.retain(|t| t.elapsed().as_secs() < 60);
        caidas.push(Instant::now());
        if caidas.len() > 3 {
            break;
        }
        iconos_escritorio(true);
        std::thread::sleep(Duration::from_millis(250));
    }
    fin.store(true, Ordering::Relaxed);
    let _ = hilo.join();
    iconos_escritorio(true);
    if relevo() {
        return;
    }
    devolver();
}

/// La barra de Windows, como estaba antes de poner la nuestra.
pub fn devolver() {
    barra_de_windows(true);
    // Sin la nuestra, la de Windows tiene que quedarse a la vista. La barra lo vuelve a poner al abrirse.
    autoocultar(false);
}

/// La barra espera aquí el aviso de cierre ordenado.
pub fn escuchar_salida(ctx: eframe::egui::Context) {
    std::thread::spawn(move || unsafe {
        let Ok(e) = CreateEventW(None, false, false, EVENTO) else { return };
        WaitForSingleObject(e, INFINITE);
        SALIR.store(true, Ordering::Relaxed);
        ctx.request_repaint();
        std::thread::sleep(Duration::from_secs(3));
        // Si la interfaz no respondió, se sale igualmente sin dejar nada oculto.
        crate::soltar();
        iconos_escritorio(true);
        std::process::exit(0);
    });
}

/// Cierra la barra y espera a que termine.
pub fn cerrar_barra() {
    unsafe {
        if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, EVENTO) {
            let _ = SetEvent(e);
            let _ = CloseHandle(e);
        }
    }
    crate::vivo::cerrar();
    let t = Instant::now();
    // Las de las otras pantallas se cierran detrás de la principal.
    while (en_marcha() || mutex_vivo(crate::otras::VIVAS) || mutex_vivo(crate::vivo::MUTEX)) && t.elapsed().as_secs() < 6 {
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// Las opciones de la barra de Windows (1: se oculta sola). `None` si Explorer no está.
pub fn estado_de_windows() -> Option<(APPBARDATA, isize)> {
    unsafe {
        let h = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).ok()?;
        let mut d = APPBARDATA { cbSize: std::mem::size_of::<APPBARDATA>() as u32, hWnd: h, ..Default::default() };
        let estado = SHAppBarMessage(ABM_GETSTATE, &mut d) as isize;
        Some((d, estado))
    }
}

/// «Ocultar automáticamente la barra de tareas» de Windows. Con la nuestra puesta conviene
/// activado, para que la de Windows no reserve sitio ni asome; al volver a la normal, se quita.
pub fn autoocultar(si: bool) {
    unsafe {
        let Some((mut d, estado)) = estado_de_windows() else { return };
        let nuevo = if si { estado | 1 } else { estado & !1 };
        if nuevo != estado {
            d.lParam = LPARAM(nuevo);
            SHAppBarMessage(ABM_SETSTATE, &mut d);
        }
    }
}

/// Windows apaga a veces esa opción por su cuenta, por ejemplo al conectar otra pantalla: su barra sigue oculta, pero
/// vuelve a reservar su sitio y queda un hueco. Si ha pasado, se vuelve a poner. Dice si ya estaba bien.
pub fn mantener_autoocultada() -> bool {
    if crate::otras::soy() || crate::suelta() || !a_la_vista() || estado_de_windows().is_none_or(|(_, e)| e & 1 == 1) {
        return true;
    }
    // Mientras se arregla, Explorer enseña su barra varias veces.
    crate::vigilar_barra_de_windows(4000);
    // Al recuperar el sitio, Explorer recoloca los iconos del escritorio: se conserva su orden.
    crate::escritorio::antes();
    if !crate::suelta() {
        autoocultar(true);
    }
    crate::escritorio::despues(false);
    false
}

pub fn usar_barra() {
    guardar(Modo::Propia);
    if !en_marcha() {
        lanzar_guardian();
    }
}

pub fn usar_windows() {
    guardar(Modo::Windows);
    cerrar_barra();
    barra_de_windows(true);
    iconos_escritorio(true);
    autoocultar(false);
}

// ---------------------------------------------------------------- integración en el sistema

/// Hasta la 0.5.0 arrancaba con una tarea del Programador. Si queda, se quita.
fn quitar_tarea() {
    let _ = Command::new("schtasks")
        .args(["/Delete", "/F", "/TN", TAREA])
        .creation_flags(SIN_VENTANA)
        .output();
}

fn valor(ruta: &str, nombre: &str, v: &str) -> Result<(), String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(ruta)
        .and_then(|(k, _)| k.set_value(nombre, &v))
        .map_err(|e| format!("{ruta}: {e}"))
}

/// El de este idioma, y los que se hayan podido dejar en otro.
fn accesos_inicio() -> Vec<PathBuf> {
    let c = PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs");
    crate::idioma::en_todas(crate::configuracion::TITULO).into_iter().map(|n| c.join(format!("{n}.lnk"))).collect()
}

fn crear_acceso() -> Result<(), String> {
    let que = crate::di("Elige entre la barra del Personalizador y la de Windows");
    let v = accesos_inicio();
    v[1..].iter().for_each(|a| drop(std::fs::remove_file(a)));
    acceso(&v[0], &yo(), "--configuracion", que)
}

/// Un acceso directo a `exe`, con su mismo icono.
pub fn acceso(lnk: &Path, exe: &Path, args: &str, que: &str) -> Result<(), String> {
    use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    crate::win::iniciar_com();
    unsafe {
        let f = || -> windows::core::Result<()> {
            let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let exe = HSTRING::from(exe.as_os_str());
            sl.SetPath(&exe)?;
            sl.SetArguments(&HSTRING::from(args))?;
            sl.SetDescription(&HSTRING::from(que))?;
            sl.SetIconLocation(&exe, 0)?;
            let pf: IPersistFile = sl.cast()?;
            pf.Save(&HSTRING::from(lnk.as_os_str()), true)
        };
        f().map_err(|e| e.message())
    }
}

/// Lo que ofrece el clic derecho del escritorio.
const EN_EL_ESCRITORIO: [(&str, &str); 8] = [
    ("Añadir una caja de iconos", "--widget caja"),
    ("Añadir un reloj", "--widget reloj"),
    ("Añadir una nota", "--widget nota"),
    ("Más widgets…", "--configuracion widgets"),
    ("Fondos de pantalla…", "--configuracion fondos"),
    ("Cambiar el aspecto…", "--configuracion aspecto"),
    ("Configurar la barra…", "--configuracion"),
    ("Usar la barra de Windows", "--usar-windows"),
];

const EN_EL_CLIC: &str = r"Software\Classes\DesktopBackground\Shell\PersonalizadorBarra";

/// Al cambiar de idioma, lo que se lee fuera de la barra. Si no se había puesto nada, no pone nada.
pub fn traducir_registro() {
    if RegKey::predef(HKEY_CURRENT_USER).open_subkey(EN_EL_CLIC).is_ok() {
        crate::win::iniciar_com();
        let _ = en_windows();
    }
}

/// Integra la barra en el sistema. Devuelve una línea por paso, para poder comprobarlo.
pub fn registrar() -> Vec<String> {
    // Como cualquier otro programa: sale en Configuración → Aplicaciones → Inicio, y ahí se puede apagar.
    quitar_tarea();
    let mut o = en_windows();
    let r = valor(RUN, INICIO, &format!("\"{}\" --inicio", yo().to_string_lossy()));
    o.insert(0, r.map_or_else(|e| format!("inicio: ERROR {e}"), |_| "inicio: ok".into()));
    o
}

/// El panel de control, el clic derecho del escritorio y el menú Inicio.
fn en_windows() -> Vec<String> {
    let exe = yo().to_string_lossy().into_owned();
    let orden = format!("\"{exe}\" --configuracion");
    let icono = format!("{exe},0");
    let mut o = vec![];
    let mut paso = |n: &str, r: Result<(), String>| {
        o.push(match r {
            Ok(()) => format!("{n}: ok"),
            Err(e) => format!("{n}: ERROR {e}"),
        })
    };

    let c = format!(r"Software\Classes\CLSID\{CLSID}");
    let panel = valor(&c, "", NOMBRE)
        .and_then(|_| valor(&c, "InfoTip", crate::di("Elige entre la barra del Personalizador y la de Windows, y cambia su posición y tamaño.")))
        .and_then(|_| valor(&c, "System.ApplicationName", "Personalizador.BarraDeTareas"))
        .and_then(|_| valor(&c, "System.ControlPanel.Category", "1")) // Apariencia y personalización
        .and_then(|_| valor(&format!(r"{c}\DefaultIcon"), "", &icono))
        .and_then(|_| valor(&format!(r"{c}\Shell\Open\Command"), "", &orden))
        .and_then(|_| valor(&format!(r"{PANEL}\{CLSID}"), "", NOMBRE));
    paso("panel de control", panel);

    // Un menú propio dentro del de Windows: sin vigilar el ratón y sin quitarle nada a nadie.
    let d = EN_EL_CLIC;
    let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(d);
    let mut escritorio = valor(d, "MUIVerb", crate::di("Escritorio y barra")).and_then(|_| valor(d, "Icon", &icono)).and_then(|_| valor(d, "Position", "Bottom")).and_then(|_| valor(d, "SubCommands", ""));
    for (i, (nombre, args)) in EN_EL_ESCRITORIO.iter().enumerate() {
        let k = format!(r"{d}\shell\{i}");
        escritorio = escritorio.and_then(|_| valor(&k, "MUIVerb", crate::di(nombre))).and_then(|_| valor(&format!(r"{k}\command"), "", &format!("\"{exe}\" {args}")));
    }
    paso("clic derecho del escritorio", escritorio);
    paso("menú Inicio", crear_acceso());
    o
}

pub fn quitar_registro() {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    quitar_tarea();
    if let Ok(k) = hkcu.open_subkey_with_flags(RUN, winreg::enums::KEY_SET_VALUE) {
        let _ = k.delete_value(INICIO);
    }
    for r in [
        format!(r"Software\Classes\CLSID\{CLSID}"),
        format!(r"{PANEL}\{CLSID}"),
        EN_EL_CLIC.to_string(),
    ] {
        let _ = hkcu.delete_subkey_all(r);
    }
    accesos_inicio().iter().for_each(|a| drop(std::fs::remove_file(a)));
}

#[cfg(test)]
mod pruebas {
    use super::fue_un_error;

    #[test]
    fn solo_insiste_si_fue_un_error() {
        // Un fallo de Rust y uno de memoria.
        assert!(fue_un_error(Some(101)) && fue_un_error(Some(0xC000_0005u32 as i32)));
        // Cierre normal, Administrador de tareas y sin código.
        assert!(!fue_un_error(Some(0)) && !fue_un_error(Some(1)) && !fue_un_error(None));
    }
}
