//! Instalar, actualizar y quitar la Barra. Todo es del usuario actual, sin permisos de administrador.

use crate::{configuracion, modo, novedades};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;
use windows::core::HSTRING;
use windows::Win32::UI::WindowsAndMessaging::*;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const NOMBRE: &str = "Barra Personalizador";
const QUITAR: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\BarraPersonalizador";

fn yo() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

fn instalada() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(r"Programs\Personalizador\Personalizador-Dock.exe")
}

/// Es la copia instalada, y no una descargada o recién compilada.
pub fn es_la_instalada() -> bool {
    matches!((yo().canonicalize(), instalada().canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn aviso(texto: &str, estilo: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(texto), &HSTRING::from(NOMBRE), estilo | MB_SETFOREGROUND) }
}

/// Doble clic en una copia que no es la instalada: nunca cambia la barra sin preguntar.
/// Devuelve si esta es la instalada y hay que seguir.
pub fn ofrecer() -> bool {
    let (este, exe) = (yo(), instalada());
    if cfg!(debug_assertions) || es_la_instalada() {
        return true;
    }
    if exe.exists() && std::fs::read(&este).ok() == std::fs::read(&exe).ok() {
        let _ = Command::new(exe).spawn();
        return false;
    }
    let texto = if exe.exists() {
        crate::frase!("Ya tienes la {NOMBRE} instalada.\n\n¿Quieres cambiarla por esta versión ({})? Tus ajustes se conservan.", env!("CARGO_PKG_VERSION"))
    } else {
        crate::frase!(
            "¿Quieres instalar la {NOMBRE}?\n\nSe usará en lugar de la barra de tareas de Windows, que solo se oculta. \
             Puedes volver a ella cuando quieras: menú Inicio → Configuración de la barra de tareas.\n\n\
             Se quita desde Configuración → Aplicaciones instaladas."
        )
    };
    if aviso(&texto, MB_YESNO | MB_ICONQUESTION) == IDYES {
        if let Err(e) = instalar() {
            aviso(&crate::frase!("No se pudo instalar.\n\n{e}"), MB_ICONERROR);
        }
    }
    false
}

pub fn instalar() -> Result<(), String> {
    let turno = modo::relevar();
    let r = cambiar();
    if r.is_err() && !modo::en_marcha() {
        modo::devolver();
    }
    drop(turno);
    r
}

fn cambiar() -> Result<(), String> {
    let exe = instalada();
    configuracion::cerrar();
    modo::cerrar_barra();
    if let Some(d) = exe.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    if yo() != exe {
        // Primero al lado y luego se cambia de golpe: si se corta la luz, no queda a medias.
        let copia = exe.with_extension("nuevo");
        let mut r = std::fs::copy(yo(), &copia).map(|_| ());
        // Al cerrarse, Windows tarda un momento en soltar el archivo.
        for _ in 0..if r.is_ok() { 20 } else { 0 } {
            r = std::fs::rename(&copia, &exe);
            if r.is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        if let Err(e) = r {
            // Se queda como estaba: la versión anterior vuelve a abrirse.
            let _ = std::fs::remove_file(&copia);
            if Command::new(&exe).arg("--inicio").spawn().is_ok() {
                std::thread::sleep(Duration::from_millis(600));
            }
            return Err(format!("cambiar: {e}"));
        }
    }
    let _ = Command::new(&exe).arg("--registrar").status();
    let quitar = RegKey::predef(HKEY_CURRENT_USER).open_subkey(QUITAR);
    novedades::apuntar(quitar.and_then(|k| k.get_value("DisplayVersion")).ok());
    let entrada = || -> std::io::Result<()> {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(QUITAR)?;
        k.set_value("DisplayName", &NOMBRE)?;
        k.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))?;
        k.set_value("Publisher", &"Vorz")?;
        k.set_value("DisplayIcon", &format!("{},0", exe.display()))?;
        k.set_value("UninstallString", &format!("\"{}\" --desinstalar", exe.display()))?;
        k.set_value("NoModify", &1u32)?;
        k.set_value("NoRepair", &1u32)
    };
    entrada().map_err(|e| format!("registro: {e}"))?;
    Command::new(&exe).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Devuelve la barra de Windows y quita el programa. Los ajustes se quedan en su carpeta.
pub fn desinstalar() {
    configuracion::cerrar();
    modo::usar_windows();
    modo::quitar_registro();
    let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(QUITAR);
    crate::tema::olvidar();
    crate::tono::olvidar();
    let _ = std::fs::remove_dir_all(crate::iconos::carpeta_copias());
    let exe = instalada();
    if let (true, Some(carpeta)) = (exe.exists(), exe.parent()) {
        // Un programa no puede borrarse a sí mismo: lo hace la consola un par de segundos después.
        // `rmdir` sin /s solo quita la carpeta si se queda vacía.
        let orden = format!("/c ping -n 3 127.0.0.1 >nul & del \"{}\" & rmdir \"{}\"", exe.display(), carpeta.display());
        let _ = Command::new("cmd").raw_arg(orden).creation_flags(0x0800_0000).spawn();
    }
}
