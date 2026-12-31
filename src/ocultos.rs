//! Los programas que trabajan en segundo plano: los que tienen ahora un icono en la bandeja de Windows, que con esta
//! barra no se ve. Se buscan solo al abrir su panel.

use crate::{descripcion_exe, exe_del_proceso, nombre_de, win};
use std::collections::HashMap;
use std::path::Path;
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::UI::Shell::{Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, FindWindowExW, GetWindowThreadProcessId, HWND_MESSAGE};

#[derive(Clone, Debug, PartialEq)]
pub struct Oculto {
    pub nombre: String,
    pub exe: String,
}

const SEGURIDAD: &str = "securityhealthsystray.exe";

fn archivo(ruta: &str) -> String {
    ruta.rsplit('\\').next().unwrap_or_default().to_lowercase()
}

/// Las piezas de Windows no se abren ni se cierran, y los de Vorz ya tienen su botón.
fn cuenta(exe: &str) -> bool {
    let (r, n) = (exe.to_lowercase(), archivo(exe));
    n == SEGURIDAD || !(r.contains(":\\windows\\") || matches!(n.as_str(), "personalizador-dock.exe" | "vorzletras.exe" | "vorztokens.exe"))
}

/// Windows guarda las carpetas conocidas por su número: «{6D80…}\Programa\programa.exe».
fn completa(ruta: &str) -> String {
    let partes = ruta.strip_prefix('{').and_then(|r| r.split_once("}\\"));
    let Some((id, resto)) = partes else { return ruta.into() };
    guid(id).and_then(|g| win::carpeta_conocida(&g)).map_or_else(|| ruta.into(), |c| c.join(resto).to_string_lossy().into())
}

fn guid(t: &str) -> Option<GUID> {
    let t: String = t.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    (t.len() == 32).then(|| u128::from_str_radix(&t, 16).ok().map(GUID::from_u128)).flatten()
}

/// ¿Tiene ahora mismo un icono?
fn vive(h: HWND, id: u32, g: GUID) -> bool {
    let q = NOTIFYICONIDENTIFIER { cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32, hWnd: h, uID: id, guidItem: g };
    unsafe { Shell_NotifyIconGetRect(&q).is_ok() }
}

/// Las ventanas de cada programa, también las que no son para verlas.
fn ventanas() -> HashMap<u32, Vec<isize>> {
    unsafe extern "system" fn una(h: HWND, l: LPARAM) -> windows::core::BOOL {
        (*(l.0 as *mut Vec<isize>)).push(h.0 as isize);
        true.into()
    }
    let mut v: Vec<isize> = vec![];
    unsafe {
        let _ = EnumWindows(Some(una), LPARAM(&mut v as *mut _ as isize));
        let mut h = None;
        while let Ok(x) = FindWindowExW(Some(HWND_MESSAGE), h, PCWSTR::null(), PCWSTR::null()) {
            v.push(x.0 as isize);
            h = Some(x);
        }
    }
    let mut r: HashMap<u32, Vec<isize>> = HashMap::new();
    for h in v {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(crate::hwnd(h), Some(&mut pid)) };
        r.entry(pid).or_default().push(h);
    }
    r
}

/// Lo que está en marcha: número y archivo.
pub fn procesos() -> Vec<(u32, String)> {
    let (mut v, mut n) = (vec![0u32; 4096], 0u32);
    if unsafe { EnumProcesses(v.as_mut_ptr(), (v.len() * 4) as u32, &mut n) }.is_err() {
        return vec![];
    }
    v.truncate(n as usize / 4);
    v.into_iter().filter(|p| *p != 0).map(|p| (p, exe_del_proceso(p))).filter(|p| !p.1.is_empty()).collect()
}

pub fn lista() -> Vec<Oculto> {
    let Ok(k) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"Control Panel\NotifyIconSettings") else { return vec![] };
    let (en_marcha, ventanas) = (procesos(), ventanas());
    let mut v: Vec<Oculto> = vec![];
    for s in k.enum_keys().flatten().filter_map(|n| k.open_subkey(n).ok()) {
        let ruta = completa(&s.get_value::<String, _>("ExecutablePath").unwrap_or_default());
        let n = archivo(&ruta);
        // Al actualizarse, algunos cambian de carpeta: entonces vale el nombre.
        let exacto = en_marcha.iter().any(|p| p.1.eq_ignore_ascii_case(&ruta));
        let suyos = || en_marcha.iter().filter(|p| if exacto { p.1.eq_ignore_ascii_case(&ruta) } else { archivo(&p.1) == n });
        let Some((_, exe)) = suyos().next().filter(|p| cuenta(&p.1)) else { continue };
        if v.iter().any(|o| o.exe.eq_ignore_ascii_case(exe)) {
            continue;
        }
        let si = match s.get_value::<String, _>("IconGuid").ok().and_then(|t| guid(&t)) {
            Some(g) => vive(HWND::default(), 0, g),
            None => {
                let id = s.get_value::<u32, _>("UID").unwrap_or(0);
                suyos().filter_map(|p| ventanas.get(&p.0)).flatten().any(|h| vive(crate::hwnd(*h), id, GUID::zeroed()))
            }
        };
        if si {
            let nombre = if n == SEGURIDAD { Some(crate::di("Seguridad de Windows").into()) } else { descripcion_exe(exe) };
            v.push(Oculto { nombre: nombre.unwrap_or_else(|| nombre_de(Path::new(exe))), exe: exe.clone() });
        }
    }
    v.sort_by_key(|o| o.nombre.to_lowercase());
    v
}

impl Oculto {
    /// Lo que hay que abrir para verlo.
    pub fn ruta(&self) -> String {
        if archivo(&self.exe) == SEGURIDAD { "windowsdefender:".into() } else { crate::iconos::ruta_estable(&self.exe) }
    }

    pub fn se_puede_terminar(&self) -> bool {
        archivo(&self.exe) != SEGURIDAD
    }
}

/// Termina el programa aunque no responda.
pub fn terminar(exe: &str) {
    for (pid, _) in procesos().into_iter().filter(|p| p.1.eq_ignore_ascii_case(exe)) {
        crate::terminar_proceso(pid);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn rutas_y_filtro() {
        assert_eq!(guid("F38BF404-1D43-42F2-9305-67DE0B28FC23"), guid("{f38bf404-1d43-42f2-9305-67de0b28fc23}"));
        assert_eq!(guid("nada"), None);
        assert!(completa(r"{F38BF404-1D43-42F2-9305-67DE0B28FC23}\explorer.exe").to_lowercase().ends_with(r":\windows\explorer.exe"));
        assert_eq!(completa(r"C:\a\b.exe"), r"C:\a\b.exe");
        assert!(cuenta(r"C:\Program Files\Spotify\Spotify.exe") && cuenta(r"C:\Windows\System32\SecurityHealthSystray.exe"));
        assert!(!cuenta(r"C:\Windows\explorer.exe") && !cuenta(r"D:\x\VorzTokens.exe"));
    }

    #[test]
    #[ignore]
    fn los_de_este_equipo() {
        win::iniciar_com();
        let t = std::time::Instant::now();
        let v = lista();
        println!("{} en {:?}", v.len(), t.elapsed());
        v.iter().for_each(|o| println!("{o:?}"));
    }
}
