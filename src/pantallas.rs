//! En qué pantalla está la barra. Si la elegida no está conectada, va a la principal hasta que vuelva.

use std::sync::Mutex;
use windows::core::{BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, DISPLAY_DEVICEW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
    MONITOR_DEFAULTTONEAREST,
};

/// Izquierda, arriba, derecha y abajo, en píxeles del escritorio entero.
pub type Marco = (i32, i32, i32, i32);

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pantalla {
    /// El mismo cada vez que se conecta esa pantalla en esa toma. Vacío: la principal, sea cual sea.
    pub clave: String,
    pub marco: Marco,
}

/// La que se quiere, dónde está ahora y las que hay.
struct Estado {
    elegida: String,
    mia: Option<Marco>,
    marcos: Vec<Marco>,
    hay: Vec<Pantalla>,
}

static ESTADO: Mutex<Estado> = Mutex::new(Estado { elegida: String::new(), mia: None, marcos: vec![], hay: vec![] });

fn estado() -> std::sync::MutexGuard<'static, Estado> {
    ESTADO.lock().unwrap_or_else(|e| e.into_inner())
}

fn marco(r: RECT) -> Marco {
    (r.left, r.top, r.right, r.bottom)
}

unsafe extern "system" fn apuntar(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    unsafe {
        if GetMonitorInfoW(m, &mut i as *mut _ as *mut MONITORINFO).as_bool() {
            (*(l.0 as *mut Vec<MONITORINFOEXW>)).push(i);
        }
    }
    true.into()
}

/// Las conectadas, con la principal delante.
/// Las que hay, como las llama Windows ahora mismo.
pub fn monitores() -> Vec<isize> {
    unsafe extern "system" fn uno(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        (*(l.0 as *mut Vec<isize>)).push(m.0 as isize);
        true.into()
    }
    let mut v: Vec<isize> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(uno), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

fn conectadas() -> Vec<MONITORINFOEXW> {
    let mut v: Vec<MONITORINFOEXW> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(apuntar), LPARAM(&mut v as *mut _ as isize));
    }
    v.sort_by_key(|i| i.monitorInfo.dwFlags & 1 == 0);
    v
}

fn describir(i: &MONITORINFOEXW) -> Pantalla {
    let mut clave = String::new();
    if i.monitorInfo.dwFlags & 1 == 0 {
        // Con 1 da el identificador del monitor; «DISPLAY2» cambia de una conexión a otra.
        let mut d = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        let texto = |t: &[u16]| String::from_utf16_lossy(&t[..t.iter().position(|c| *c == 0).unwrap_or(t.len())]);
        unsafe {
            if EnumDisplayDevicesW(PCWSTR(i.szDevice.as_ptr()), 0, &mut d, 1).as_bool() {
                clave = texto(&d.DeviceID);
            }
        }
        if clave.is_empty() {
            clave = texto(&i.szDevice);
        }
    }
    Pantalla { clave, marco: marco(i.monitorInfo.rcMonitor) }
}

/// Mira si se ha conectado, quitado o movido alguna. Barato si no ha cambiado nada.
pub fn actualizar() {
    let v = conectadas();
    let marcos: Vec<Marco> = v.iter().map(|i| marco(i.monitorInfo.rcMonitor)).collect();
    let mut e = estado();
    // Un momento sin ninguna (al suspender): se sigue donde se estaba.
    if marcos.is_empty() {
        return;
    }
    if marcos != e.marcos {
        e.hay = v.iter().map(describir).collect();
        e.marcos = marcos;
    }
    e.mia = donde(&e.hay, &e.elegida);
}

pub fn donde(hay: &[Pantalla], elegida: &str) -> Option<Marco> {
    hay.iter().find(|p| p.clave == elegida).or(hay.first()).map(|p| p.marco)
}

pub fn elegir(clave: &str) {
    estado().elegida = clave.into();
    actualizar();
}

/// La pantalla donde va la barra.
pub fn mia() -> Marco {
    if let Some(m) = estado().mia {
        return m;
    }
    actualizar();
    estado().mia.unwrap_or((0, 0, 1920, 1080))
}

pub fn todas() -> Vec<Pantalla> {
    if estado().hay.is_empty() {
        actualizar();
    }
    estado().hay.clone()
}

/// La que está bajo ese punto o, si no hay ninguna, la más cercana.
pub fn en(x: i32, y: i32) -> Pantalla {
    let lejos = |m: Marco| (m.0 - x).max(x - m.2 + 1).max(0) + (m.1 - y).max(y - m.3 + 1).max(0);
    todas().into_iter().min_by_key(|p| lejos(p.marco)).unwrap_or_default()
}

/// Lo que dejan libre las barras en la pantalla de la nuestra.
pub fn libre() -> Option<Marco> {
    let m = mia();
    let mut i = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe {
        let h = MonitorFromPoint(POINT { x: (m.0 + m.2) / 2, y: (m.1 + m.3) / 2 }, MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(h, &mut i).as_bool().then(|| marco(i.rcWork))
    }
}

/// Cada pantalla: su clave, entera y lo que deja libre. La principal, delante.
pub fn con_libre() -> Vec<(String, Marco, Marco)> {
    conectadas().iter().map(|i| (describir(i).clave, marco(i.monitorInfo.rcMonitor), marco(i.monitorInfo.rcWork))).collect()
}

/// Las que tienen una barra y no son la principal: enteras y lo que dejan libre.
pub fn fuera_de_la_principal() -> Vec<(Marco, Marco)> {
    con_libre().into_iter().skip(1).filter(|p| p.1 != p.2).map(|p| (p.1, p.2)).collect()
}

/// La clave de esa pantalla, a partir de cómo la llama Windows.
pub fn clave_de(m: isize) -> Option<String> {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(HMONITOR(m as *mut _), &mut i as *mut _ as *mut MONITORINFO) }.as_bool().then(|| describir(&i).clave)
}

/// En qué pantalla está esa ventana, como la llama Windows.
pub fn de_ventana(h: HWND) -> isize {
    unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize }
}

/// Cómo llama Windows ahora mismo a la de la barra.
pub fn mango() -> isize {
    let m = mia();
    unsafe { MonitorFromPoint(POINT { x: (m.0 + m.2) / 2, y: (m.1 + m.3) / 2 }, MONITOR_DEFAULTTONEAREST).0 as isize }
}

/// Que Windows le diga a este proceso las medidas de verdad, sea cual sea la escala. Antes de mirar ninguna pantalla.
pub fn en_pixeles() {
    #[link(name = "user32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn SetProcessDpiAwarenessContext(c: isize) -> i32;
    }
    unsafe { SetProcessDpiAwarenessContext(-4) };
}

/// Los píxeles por punto que Windows usa en esa pantalla.
pub fn escala(m: Marco) -> Option<f32> {
    #[link(name = "shcore", kind = "raw-dylib")]
    unsafe extern "system" {
        fn GetDpiForMonitor(m: HMONITOR, tipo: i32, x: *mut u32, y: *mut u32) -> i32;
    }
    let (mut x, mut y) = (0, 0);
    unsafe {
        let h = MonitorFromPoint(POINT { x: (m.0 + m.2) / 2, y: (m.1 + m.3) / 2 }, MONITOR_DEFAULTTONEAREST);
        (GetDpiForMonitor(h, 0, &mut x, &mut y) == 0 && x > 0).then_some(x as f32 / 96.0)
    }
}

/// Cómo llamar a cada una: por dónde está respecto a la principal.
pub fn nombres(hay: &[Pantalla]) -> Vec<String> {
    let medio = |m: Marco| ((m.0 + m.2) / 2, (m.1 + m.3) / 2);
    let Some(c) = hay.first().map(|p| medio(p.marco)) else { return vec![] };
    let mut v: Vec<String> = vec![];
    for (i, p) in hay.iter().enumerate() {
        let (dx, dy) = (medio(p.marco).0 - c.0, medio(p.marco).1 - c.1);
        let base = match (dx.abs() >= dy.abs(), dx > 0, dy > 0) {
            _ if i == 0 => crate::di("Principal"),
            (true, true, _) => crate::di("De la derecha"),
            (true, false, _) => crate::di("De la izquierda"),
            (false, _, true) => crate::di("De abajo"),
            (false, _, false) => crate::di("De arriba"),
        };
        let iguales = v.iter().filter(|n| n.starts_with(base)).count();
        v.push(if iguales > 0 { format!("{base} {}", iguales + 1) } else { base.into() });
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn p(clave: &str, marco: Marco) -> Pantalla {
        Pantalla { clave: clave.into(), marco }
    }

    #[test]
    fn si_falta_la_elegida_va_a_la_principal() {
        let hay = [p("", (0, 0, 1920, 1080)), p("hdmi", (435, -1080, 2355, 0))];
        assert_eq!(donde(&hay, "hdmi"), Some(hay[1].marco));
        assert_eq!(donde(&hay[..1], "hdmi"), Some(hay[0].marco));
        assert_eq!((donde(&hay, ""), donde(&[], "hdmi")), (Some(hay[0].marco), None));
    }

    #[test]
    fn se_llaman_por_donde_estan() {
        let hay = [
            p("", (0, 0, 1920, 1080)),
            p("a", (435, -1080, 2355, 0)),
            p("b", (1920, 0, 3840, 1080)),
            p("c", (3840, 0, 5760, 1080)),
            p("d", (-1280, 100, 0, 820)),
            p("e", (0, 1080, 1920, 2160)),
        ];
        assert_eq!(nombres(&hay), ["Principal", "De arriba", "De la derecha", "De la derecha 2", "De la izquierda", "De abajo"]);
    }

    #[test]
    fn encuentra_las_de_este_equipo() {
        let v = todas();
        assert!(v.is_empty() || (v[0].clave.is_empty() && v[1..].iter().all(|p| !p.clave.is_empty())), "{v:?}");
    }
}
