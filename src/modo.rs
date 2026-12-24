//! Qué barra se usa (la nuestra o la de Windows) y cómo se integra en el sistema:
//! arranque al iniciar sesión, guardián que la repone si cae, y entradas en el Panel de
//! control, el menú Inicio y el clic derecho del escritorio. Todo es del usuario actual,
//! sin permisos de administrador, y `quitar_registro` lo deshace.

use crate::{barra_de_windows, datos, iconos_escritorio};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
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
const EVENTO: PCWSTR = w!("Local\\PersonalizadorBarraSalir");
const MUTEX_GUARDIAN: PCWSTR = w!("Local\\PersonalizadorGuardian");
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
    let probar = |banderas: u32| Command::new(yo()).arg(arg).creation_flags(banderas).spawn().is_ok();
    // Fuera del «trabajo» de quien nos abre: si aquel se cierra, la barra sigue.
    probar(FUERA_DEL_TRABAJO) || probar(0)
}

pub fn abrir_configuracion() {
    lanzar("--configuracion");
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

pub fn en_marcha() -> bool {
    mutex_vivo(MUTEX_GUARDIAN)
}

/// Mantiene la barra viva: si se cierra sola o la matan, la vuelve a abrir. Si falla varias
/// veces seguidas, se rinde y devuelve la barra de Windows para no dejar a nadie sin barra.
pub fn guardian() {
    unsafe {
        let m = CreateMutexW(None, true, MUTEX_GUARDIAN);
        if m.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }
    // Al encender, Explorer dibuja su barra en cuanto puede: se oculta desde el primer momento.
    let fin = Arc::new(AtomicBool::new(false));
    let hilo = {
        let fin = fin.clone();
        std::thread::spawn(move || {
            let inicio = Instant::now();
            while !fin.load(Ordering::Relaxed) && inicio.elapsed().as_secs() < 60 {
                barra_de_windows(false);
                // Explorer aparece en los primeros segundos; después ya vigila la propia barra.
                std::thread::sleep(Duration::from_millis(if inicio.elapsed().as_secs() < 15 { 3 } else { 30 }));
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
            Some(0) => break,
            Some(YA_ESTABA) => {
                fin.store(true, Ordering::Relaxed);
                return;
            }
            _ => {}
        }
        caidas.retain(|t| t.elapsed().as_secs() < 60);
        caidas.push(Instant::now());
        if caidas.len() > 4 {
            break;
        }
        iconos_escritorio(true);
        std::thread::sleep(Duration::from_millis(250));
    }
    fin.store(true, Ordering::Relaxed);
    let _ = hilo.join();
    barra_de_windows(true);
    iconos_escritorio(true);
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
    let t = Instant::now();
    while en_marcha() && t.elapsed().as_secs() < 6 {
        std::thread::sleep(Duration::from_millis(40));
    }
}

/// «Ocultar automáticamente la barra de tareas» de Windows. Con la nuestra puesta conviene
/// activado, para que la de Windows no reserve sitio ni asome; al volver a la normal, se quita.
pub fn autoocultar(si: bool) {
    unsafe {
        let Ok(h) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) else { return };
        let mut d = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: h,
            ..Default::default()
        };
        let estado = SHAppBarMessage(ABM_GETSTATE, &mut d) as isize;
        let nuevo = if si { estado | 1 } else { estado & !1 };
        if nuevo != estado {
            d.lParam = LPARAM(nuevo);
            SHAppBarMessage(ABM_SETSTATE, &mut d);
        }
    }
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

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Tarea del Programador que arranca al iniciar sesión. Las apps de «Inicio» de Windows
/// esperan en cola (más de minuto y medio con muchas apps); una tarea, no.
fn crear_tarea() -> Result<(), String> {
    let usuario = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    let t = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Description>Abre la barra de tareas del Personalizador al iniciar sesión.</Description></RegistrationInfo>
  <Triggers><LogonTrigger><Enabled>true</Enabled><UserId>{u}</UserId></LogonTrigger></Triggers>
  <Principals><Principal id="Author"><UserId>{u}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>LeastPrivilege</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>false</AllowHardTerminate>
    <StartWhenAvailable>true</StartWhenAvailable>
    <IdleSettings><StopOnIdleEnd>false</StopOnIdleEnd><RestartOnIdle>false</RestartOnIdle></IdleSettings>
    <Enabled>true</Enabled>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{e}</Command><Arguments>--inicio</Arguments></Exec></Actions>
</Task>"#,
        u = xml(&usuario),
        e = xml(&yo().to_string_lossy())
    );
    let ruta = datos().join("tarea.xml");
    let mut bytes = vec![0xFF, 0xFE];
    bytes.extend(t.encode_utf16().flat_map(|c| c.to_le_bytes()));
    std::fs::write(&ruta, bytes).map_err(|e| e.to_string())?;
    let r = Command::new("schtasks")
        .args(["/Create", "/F", "/TN", TAREA, "/XML"])
        .arg(&ruta)
        .creation_flags(SIN_VENTANA)
        .output();
    let _ = std::fs::remove_file(&ruta);
    match r {
        Ok(s) if s.status.success() => Ok(()),
        Ok(s) => Err(String::from_utf8_lossy(&s.stderr).trim().to_string()),
        Err(e) => Err(e.to_string()),
    }
}

fn valor(ruta: &str, nombre: &str, v: &str) -> Result<(), String> {
    RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(ruta)
        .and_then(|(k, _)| k.set_value(nombre, &v))
        .map_err(|e| format!("{ruta}: {e}"))
}

fn acceso_inicio() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default())
        .join(r"Microsoft\Windows\Start Menu\Programs")
        .join("Configuración de la barra de tareas.lnk")
}

fn crear_acceso() -> Result<(), String> {
    use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    crate::win::iniciar_com();
    unsafe {
        let f = || -> windows::core::Result<()> {
            let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let exe = HSTRING::from(yo().as_os_str());
            sl.SetPath(&exe)?;
            sl.SetArguments(w!("--configuracion"))?;
            sl.SetDescription(w!("Elige entre la barra del Personalizador y la de Windows"))?;
            sl.SetIconLocation(&exe, 0)?;
            let pf: IPersistFile = sl.cast()?;
            pf.Save(&HSTRING::from(acceso_inicio().as_os_str()), true)
        };
        f().map_err(|e| e.message())
    }
}

/// Integra la barra en el sistema. Devuelve una línea por paso, para poder comprobarlo.
pub fn registrar() -> Vec<String> {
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

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let tarea = crear_tarea();
    if tarea.is_ok() {
        // Ya no hace falta la cola de inicio.
        if let Ok(k) = hkcu.open_subkey_with_flags(RUN, winreg::enums::KEY_SET_VALUE) {
            let _ = k.delete_value("PersonalizadorBarra");
        }
    } else {
        paso("inicio (alternativa)", valor(RUN, "PersonalizadorBarra", &format!("\"{exe}\" --inicio")));
    }
    paso("tarea", tarea);

    let c = format!(r"Software\Classes\CLSID\{CLSID}");
    let panel = valor(&c, "", NOMBRE)
        .and_then(|_| valor(&c, "InfoTip", "Elige entre la barra del Personalizador y la de Windows, y cambia su posición y tamaño."))
        .and_then(|_| valor(&c, "System.ApplicationName", "Personalizador.BarraDeTareas"))
        .and_then(|_| valor(&c, "System.ControlPanel.Category", "1")) // Apariencia y personalización
        .and_then(|_| valor(&format!(r"{c}\DefaultIcon"), "", &icono))
        .and_then(|_| valor(&format!(r"{c}\Shell\Open\Command"), "", &orden))
        .and_then(|_| valor(&format!(r"{PANEL}\{CLSID}"), "", NOMBRE));
    paso("panel de control", panel);

    let d = r"Software\Classes\DesktopBackground\Shell\PersonalizadorBarra";
    let escritorio = valor(d, "", "Barra de tareas…")
        .and_then(|_| valor(d, "Icon", &icono))
        .and_then(|_| valor(d, "Position", "Bottom"))
        .and_then(|_| valor(&format!(r"{d}\command"), "", &orden));
    paso("clic derecho del escritorio", escritorio);
    paso("menú Inicio", crear_acceso());
    o
}

pub fn quitar_registro() {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let _ = Command::new("schtasks")
        .args(["/Delete", "/F", "/TN", TAREA])
        .creation_flags(SIN_VENTANA)
        .output();
    if let Ok(k) = hkcu.open_subkey_with_flags(RUN, winreg::enums::KEY_SET_VALUE) {
        let _ = k.delete_value("PersonalizadorBarra");
    }
    for r in [
        format!(r"Software\Classes\CLSID\{CLSID}"),
        format!(r"{PANEL}\{CLSID}"),
        r"Software\Classes\DesktopBackground\Shell\PersonalizadorBarra".to_string(),
    ] {
        let _ = hkcu.delete_subkey_all(r);
    }
    let _ = std::fs::remove_file(acceso_inicio());
}

