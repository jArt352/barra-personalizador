//! El botón de música: maneja «VorzLetras», un programa aparte, solo si está instalado.
//! Se entienden por su archivo de ajustes, su ventana, una señal y sus argumentos.

use std::path::PathBuf;
use std::process::Command;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetWindowRgnBox, NULLREGION};
use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

const TITULO: PCWSTR = w!("VorzLetras · Reproductor");
const SENAL: PCWSTR = w!("Local\\VorzLetrasAlternar");

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Ajustes {
    activo: bool,
    exe: PathBuf,
}

/// Sus ajustes, solo si el programa sigue donde dice.
fn ajustes() -> Option<Ajustes> {
    let f = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"VorzLetras\ajustes.json");
    let a: Ajustes = serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()?;
    a.exe.is_file().then_some(a)
}

fn ventana() -> Option<HWND> {
    unsafe { FindWindowW(PCWSTR::null(), TITULO).ok() }
}

fn llamar(args: &[&str]) {
    if let Some(a) = ajustes() {
        let _ = Command::new(a.exe).args(args).spawn();
    }
}

pub fn instalado() -> bool {
    ajustes().is_some()
}

pub fn activo() -> bool {
    ajustes().is_some_and(|a| a.activo)
}

/// Está abierto y a la vista (escondido tiene una región vacía).
pub fn visible() -> bool {
    ventana().is_some_and(|h| unsafe { GetWindowRgnBox(h, &mut RECT::default()) != NULLREGION })
}

/// Lo enseña o lo esconde. Si estaba cerrado o desactivado, lo abre.
pub fn alternar() {
    if ventana().is_none() || !activo() {
        return llamar(&[]);
    }
    unsafe {
        if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, SENAL) {
            let _ = SetEvent(e);
            let _ = CloseHandle(e);
        }
    }
}

pub fn poner(si: bool) {
    llamar(if si { &[] } else { &["--desactivar"] });
}

/// Estaba abierto y ha desaparecido sin que nadie lo desactivara: un error. `visto` recuerda si
/// ha llegado a estar abierto; si no, abrirlo es cosa suya y no de la barra.
pub fn se_ha_caido(visto: &mut bool) -> bool {
    let (abierto, activo) = (ventana().is_some(), activo());
    *visto = activo && (abierto || *visto);
    *visto && !abierto
}

pub fn reabrir() {
    llamar(&["--inicio"]);
}

/// Windows hace esperar a las apps de inicio. Si esta es una de ellas, sale ya con la barra.
pub fn adelantar_inicio() {
    let run = r"Software\Microsoft\Windows\CurrentVersion\Run";
    let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(run);
    if k.and_then(|k| k.get_value::<String, _>("VorzLetras")).is_ok() && activo() {
        reabrir();
    }
}
