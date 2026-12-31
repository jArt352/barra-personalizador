//! Los atajos de teclado de cada uno: qué teclas y qué hacen. Se le piden a Windows, que avisa solo de esas: aquí no se
//! mira nada más de lo que se escribe. No van en las copias ni en las plantillas, para que un archivo ajeno no traiga ninguno.

use crate::datos;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetPropW, SetPropW};

/// Cuántos se guardan.
pub const TOPE: usize = 40;
/// Desde este número son los de aquí; los de antes, del lanzador.
pub const PRIMERO: i32 = 100;
/// Una propiedad de la ventana de configuración: está esperando una combinación.
pub const ESPERA: PCWSTR = w!("VorzTeclas");

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Combo {
    pub control: bool,
    pub alt: bool,
    pub mayus: bool,
    pub windows: bool,
    /// Como la llama Windows.
    pub tecla: u8,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Funcion {
    Lanzador,
    Rapidos,
    Calendario,
    Repisa,
    Escritorio,
    Esconder,
    Recorte,
    Fondo,
    Luz,
    Silencio,
    SubirVolumen,
    BajarVolumen,
    Pausa,
    Siguiente,
    Anterior,
    Bloquear,
    Suspender,
    Configurar,
}

impl Funcion {
    pub const TODAS: [(Funcion, char, &str); 18] = [
        (Funcion::Lanzador, '\u{E721}', "Abrir el lanzador"),
        (Funcion::Rapidos, '\u{E9E9}', "Ajustes rápidos"),
        (Funcion::Calendario, '\u{E787}', "Calendario y tiempo"),
        (Funcion::Repisa, '\u{E7B8}', "Abrir la repisa"),
        (Funcion::Escritorio, '\u{E7F4}', "Mostrar el escritorio"),
        (Funcion::Esconder, '\u{E890}', "Ocultar o fijar la barra"),
        (Funcion::Recorte, '\u{E722}', "Recorte de pantalla"),
        (Funcion::Fondo, '\u{E8B1}', "Siguiente fondo"),
        (Funcion::Luz, '\u{E793}', "Modo claro u oscuro"),
        (Funcion::Silencio, '\u{E74F}', "Silenciar"),
        (Funcion::SubirVolumen, '\u{E995}', "Subir el volumen"),
        (Funcion::BajarVolumen, '\u{E993}', "Bajar el volumen"),
        (Funcion::Pausa, '\u{E768}', "Pausar o seguir la música"),
        (Funcion::Siguiente, '\u{E893}', "Siguiente canción"),
        (Funcion::Anterior, '\u{E892}', "Canción anterior"),
        (Funcion::Bloquear, '\u{E72E}', "Bloquear el equipo"),
        (Funcion::Suspender, '\u{E708}', "Suspender el equipo"),
        (Funcion::Configurar, '\u{E713}', "Configuración de la barra"),
    ];

    pub fn ficha(self) -> (char, &'static str) {
        Self::TODAS.iter().find(|f| f.0 == self).map_or((' ', ""), |f| (f.1, f.2))
    }

    /// Se repite mientras se mantiene.
    fn sigue(self) -> bool {
        matches!(self, Funcion::SubirVolumen | Funcion::BajarVolumen)
    }

    /// Se hace pulsando otras teclas: hay que esperar a que se suelten las del atajo.
    fn teclea(self) -> bool {
        matches!(self, Funcion::Escritorio | Funcion::Pausa | Funcion::Siguiente | Funcion::Anterior)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub enum Que {
    Programa { nombre: String, ruta: String },
    /// Un archivo o una carpeta.
    Sitio(String),
    Web(String),
    Hacer(Funcion),
}

impl Que {
    pub fn nombre(&self) -> String {
        match self {
            Que::Programa { nombre, .. } => nombre.clone(),
            Que::Sitio(r) => std::path::Path::new(r).file_name().map_or(r.clone(), |n| n.to_string_lossy().into_owned()),
            Que::Web(d) => d.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').into(),
            Que::Hacer(f) => crate::di(f.ficha().1).into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Atajo {
    pub combo: Combo,
    pub que: Que,
}

/// Lo que se ha escrito, como dirección. Solo páginas: nada de programas ni de otros protocolos.
pub fn direccion(t: &str) -> Option<String> {
    let t = t.trim();
    let resto = match t.split_once("://") {
        Some((p, r)) if p.eq_ignore_ascii_case("https") || p.eq_ignore_ascii_case("http") => r,
        Some(_) => return None,
        None => t,
    };
    let sitio = resto.split(['/', '?', '#']).next().unwrap_or("");
    let bien = !resto.contains(|c: char| c.is_whitespace() || c.is_control() || c == '"') && sitio.len() > 3 && !sitio.contains(['@', '\\']);
    let punto = sitio.rsplit_once('.').is_some_and(|(a, b)| !a.is_empty() && b.split(':').next().is_some_and(|b| b.len() > 1));
    (bien && punto).then(|| if t.contains("://") { t.into() } else { format!("https://{t}") })
}

const NOMBRES: [(u8, &str); 22] = [
    (0x08, "Retroceso"),
    (0x0D, "Intro"),
    (0x13, "Pausa"),
    (0x20, "Espacio"),
    (0x21, "Re Pág"),
    (0x22, "Av Pág"),
    (0x23, "Fin"),
    (0x24, "Inicio"),
    (0x25, "Izquierda"),
    (0x26, "Arriba"),
    (0x27, "Derecha"),
    (0x28, "Abajo"),
    (0x2C, "Impr Pant"),
    (0x2D, "Insert"),
    (0x2E, "Supr"),
    (0x6A, "Núm *"),
    (0x6B, "Núm +"),
    (0x6D, "Núm -"),
    (0x6E, "Núm ."),
    (0x6F, "Núm /"),
    (0x91, "Bloq Despl"),
    (0x90, "Bloq Núm"),
];

/// Ninguna de control, ni Tab, Escape o Bloq Mayús, que Windows usa para lo suyo.
fn nombre_de(t: u8) -> Option<String> {
    Some(match t {
        0x30..=0x39 | 0x41..=0x5A => (t as char).to_string(),
        0x60..=0x69 => crate::frase!("Núm {}", t - 0x60),
        0x70..=0x87 => format!("F{}", t - 0x6F),
        0xBA..=0xC0 | 0xDB..=0xDF | 0xE2 => {
            let c = unsafe { MapVirtualKeyW(t as u32, MAPVK_VK_TO_CHAR) } & 0x7FFF;
            char::from_u32(c).filter(|c| !c.is_control())?.to_uppercase().to_string()
        }
        _ => crate::idioma::di_de(NOMBRES.iter().find(|n| n.0 == t)?.1, "tecla").into(),
    })
}

impl Combo {
    /// Cada tecla, como se escribe en el teclado.
    pub fn partes(&self) -> Vec<String> {
        let c = [(self.windows, "Windows"), (self.control, "Ctrl"), (self.alt, "Alt"), (self.mayus, crate::di("Mayús"))];
        c.iter().filter(|c| c.0).map(|c| c.1.to_string()).chain(nombre_de(self.tecla)).collect()
    }

    pub fn nombre(&self) -> String {
        self.partes().join(" + ")
    }

    /// Lo que no se puede usar, y por qué.
    pub fn vale(&self) -> Result<(), &'static str> {
        const FALTA: &str = "Añade Ctrl, Alt, Mayús o Windows: sola, los programas dejarían de recibirla.";
        if nombre_de(self.tecla).is_none() {
            return Err(crate::di("Esa tecla no se puede usar."));
        }
        if self.windows {
            if matches!(self.tecla, 0x30..=0x39) && !self.control && !self.alt {
                return Err(crate::di("Windows + número abre los programas de la barra."));
            }
            return Ok(());
        }
        // De F13 en adelante no las usa nadie: son de teclados con teclas para esto.
        if matches!(self.tecla, 0x7C..=0x87) {
            return Ok(());
        }
        match (self.control || self.alt, self.control as u8 + self.alt as u8 + self.mayus as u8) {
            (_, 0) => Err(FALTA),
            (false, _) | (_, 1) => Err(crate::di("Añade otra más: esa ya la usan muchos programas.")),
            _ if self.control && self.alt && self.tecla == 0x2E => Err(crate::di("Esa es de Windows.")),
            _ => Ok(()),
        }
    }

    /// Lo que se escribe con ella: Ctrl + Alt es lo mismo que Alt Gr.
    pub fn escribe(&self) -> Option<char> {
        if !self.control || !self.alt || self.windows {
            return None;
        }
        let mut como = [0u8; 256];
        let puestas = [(VK_CONTROL, true), (VK_LCONTROL, true), (VK_MENU, true), (VK_RMENU, true), (VK_SHIFT, self.mayus)];
        puestas.iter().filter(|p| p.1).for_each(|p| como[p.0 .0 as usize] = 0x80);
        let mut b = [0u16; 8];
        // El 4 es para no dejar a medias la tilde que se esté escribiendo.
        let n = unsafe {
            let fila = GetKeyboardLayout(0);
            ToUnicodeEx(self.tecla as u32, MapVirtualKeyExW(self.tecla as u32, MAPVK_VK_TO_VSC, Some(fila)), &como, &mut b, 4, Some(fila))
        };
        (n != 0).then(|| char::from_u32(b[0] as u32)).flatten().filter(|c| !c.is_control())
    }

    fn de_windows(&self) -> HOT_KEY_MODIFIERS {
        let m = [(self.control, MOD_CONTROL), (self.alt, MOD_ALT), (self.mayus, MOD_SHIFT), (self.windows, MOD_WIN)];
        m.iter().filter(|m| m.0).fold(HOT_KEY_MODIFIERS(0), |a, m| a | m.1)
    }

    /// Nadie la tiene ya. Se prueba a pedirla y se devuelve.
    pub fn libre(&self) -> bool {
        const PRUEBA: i32 = 90;
        unsafe {
            let bien = RegisterHotKey(None, PRUEBA, self.de_windows() | MOD_NOREPEAT, self.tecla as u32).is_ok();
            if bien {
                let _ = UnregisterHotKey(None, PRUEBA);
            }
            bien
        }
    }

    fn junto(&self) -> usize {
        1 << 16 | (self.control as usize) << 8 | (self.alt as usize) << 9 | (self.mayus as usize) << 10 | (self.windows as usize) << 11 | self.tecla as usize
    }

    pub fn separado(n: usize) -> Option<Combo> {
        let si = |b: usize| n & 1 << b != 0;
        si(16).then(|| Combo { control: si(8), alt: si(9), mayus: si(10), windows: si(11), tecla: n as u8 })
    }

    /// Lo que está pulsado ahora en esta ventana. Sin otra tecla que las de control, `tecla` es 0.
    pub fn pulsado() -> Combo {
        let si = |t: VIRTUAL_KEY| unsafe { GetKeyState(t.0 as i32) < 0 };
        let tecla = (8..=0xFEu8).find(|t| nombre_de(*t).is_some() && si(VIRTUAL_KEY(*t as u16))).unwrap_or(0);
        Combo { control: si(VK_CONTROL), alt: si(VK_MENU), mayus: si(VK_SHIFT), windows: si(VK_LWIN) || si(VK_RWIN), tecla }
    }
}

pub fn archivo() -> PathBuf {
    datos().join("atajos.json")
}

fn leer(t: &str) -> Vec<Atajo> {
    // Uno que no se entienda, de una versión más nueva, no se lleva a los demás.
    let v: Vec<serde_json::Value> = serde_json::from_str(t).unwrap_or_default();
    v.into_iter().filter_map(|v| serde_json::from_value(v).ok()).take(TOPE).collect()
}

pub fn cargar() -> Vec<Atajo> {
    std::fs::read_to_string(archivo()).map(|t| leer(&t)).unwrap_or_default()
}

pub fn guardar(v: &[Atajo]) -> Result<(), String> {
    let t = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    let nuevo = archivo().with_extension("nuevo");
    std::fs::write(&nuevo, t).and_then(|_| std::fs::rename(&nuevo, archivo())).map_err(|e| crate::frase!("No se ha podido guardar: {e}"))
}

// ---------------------------------------------------------------- en la barra

static LISTA: Mutex<Vec<Atajo>> = Mutex::new(vec![]);
/// Cambia con la lista.
static VUELTA: AtomicU32 = AtomicU32::new(0);
static PEDIDOS: Mutex<Vec<(Que, Instant)>> = Mutex::new(vec![]);
/// Los que tiene ya otro programa y aún no se han dicho.
static OCUPADOS: Mutex<Vec<String>> = Mutex::new(vec![]);

pub fn vuelta() -> u32 {
    VUELTA.load(Ordering::Acquire)
}

/// Si ha cambiado el archivo, lo vuelve a leer. Dice si hay que pedirlos otra vez.
pub fn mirar(visto: &mut Option<SystemTime>) -> bool {
    let de = std::fs::metadata(archivo()).and_then(|m| m.modified()).ok();
    if de == *visto {
        return false;
    }
    *visto = de;
    let v = cargar();
    let Ok(mut l) = LISTA.lock() else { return false };
    if *l == v {
        return false;
    }
    *l = v;
    VUELTA.fetch_add(1, Ordering::AcqRel);
    true
}

/// Los pide a Windows, desde el hilo que los espera. Devuelve los que hay que soltar después.
pub fn pedir() -> Vec<i32> {
    let v = LISTA.lock().map(|l| l.clone()).unwrap_or_default();
    let (mut mios, mut ocupados) = (vec![], vec![]);
    for (i, a) in (PRIMERO..).zip(&v) {
        if a.combo.vale().is_err() {
            continue;
        }
        let una_vez = if matches!(a.que, Que::Hacer(f) if f.sigue()) { HOT_KEY_MODIFIERS(0) } else { MOD_NOREPEAT };
        match unsafe { RegisterHotKey(None, i, a.combo.de_windows() | una_vez, a.combo.tecla as u32) } {
            Ok(()) => mios.push(i),
            Err(_) => ocupados.push(a.combo.nombre()),
        }
    }
    if let Ok(mut o) = OCUPADOS.lock() {
        *o = ocupados;
    }
    mios
}

pub fn hay_ocupados() -> bool {
    OCUPADOS.lock().is_ok_and(|o| !o.is_empty())
}

pub fn ocupados() -> Vec<String> {
    OCUPADOS.lock().map(|mut o| std::mem::take(&mut *o)).unwrap_or_default()
}

/// Windows avisa de que se ha pulsado uno.
pub fn llega(i: i32) {
    let Some(a) = LISTA.lock().ok().and_then(|l| l.get((i - PRIMERO) as usize).cloned()) else { return };
    unsafe {
        // Se está eligiendo una combinación: se le dice cuál, y no se hace nada.
        let v = GetForegroundWindow();
        if !GetPropW(v, ESPERA).is_invalid() {
            let _ = SetPropW(v, ESPERA, Some(HANDLE(a.combo.junto() as *mut _)));
            return;
        }
    }
    if let Ok(mut p) = PEDIDOS.lock() {
        // Si la barra no da abasto, los de más no se guardan para luego.
        if p.len() < 8 {
            p.push((a.que, Instant::now()));
        }
    }
}

/// Lo que toca hacer ahora, y si queda algo esperando a que se suelten las teclas.
pub fn pedidos() -> (Vec<Que>, bool) {
    let Ok(mut p) = PEDIDOS.lock() else { return (vec![], false) };
    if p.is_empty() {
        return (vec![], false);
    }
    let pulsada = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].iter().any(|t| unsafe { GetAsyncKeyState(t.0 as i32) < 0 });
    let espera = |q: &(Que, Instant)| pulsada && matches!(q.0, Que::Hacer(f) if f.teclea()) && q.1.elapsed() < Duration::from_secs(2);
    let (luego, ya): (Vec<_>, Vec<_>) = p.drain(..).partition(espera);
    *p = luego;
    (ya.into_iter().map(|q| q.0).collect(), !p.is_empty())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn c(t: &str, tecla: u8) -> Combo {
        Combo { control: t.contains('c'), alt: t.contains('a'), mayus: t.contains('m'), windows: t.contains('w'), tecla }
    }

    #[test]
    fn las_que_valen() {
        for (t, k) in [("ca", 0x4B), ("cm", 0x31), ("am", 0x70), ("w", 0x4A), ("wm", 0x31 + 0x10), ("wc", 0x31), ("", 0x7C), ("cam", 0x20)] {
            assert_eq!(c(t, k).vale(), Ok(()), "{t} {k:x}");
        }
        // Una sola de control, ninguna, Mayús, las de Windows, Tab, Escape y las de control sueltas.
        for (t, k) in [("c", 0x43), ("a", 0x73), ("", 0x41), ("", 0x70), ("m", 0x41), ("w", 0x31), ("wm", 0x30), ("ca", 0x2E), ("ca", 0x09), ("cm", 0x1B), ("ca", 0x11), ("ca", 0), ("ca", 0x01), ("ca", 0x14)] {
            assert!(c(t, k).vale().is_err(), "{t} {k:x}");
        }
    }

    #[test]
    fn se_leen_como_en_el_teclado() {
        assert_eq!(c("cam", 0x4B).nombre(), "Ctrl + Alt + Mayús + K");
        assert_eq!((c("w", 0x25).nombre(), c("ca", 0x7B).nombre(), c("ca", 0x65).nombre()), ("Windows + Izquierda".into(), "Ctrl + Alt + F12".into(), "Ctrl + Alt + Núm 5".into()));
        for k in 0..=255 {
            for t in ["", "ca", "wm"] {
                assert_eq!(Combo::separado(c(t, k).junto()), Some(c(t, k)));
            }
        }
        assert_eq!((Combo::separado(0), Combo::separado(1)), (None, None));
    }

    /// De verdad, con teclas que no tiene ningún teclado: el que ya tiene otro se dice, y los demás siguen.
    #[test]
    #[ignore]
    fn se_piden_a_windows() {
        let otro = c("cam", 0x85);
        assert!(otro.libre() && otro.libre());
        unsafe { RegisterHotKey(None, 1, otro.de_windows(), otro.tecla as u32).unwrap() };
        assert!(!otro.libre());
        let v = [otro, c("cam", 0x86), c("", 0x41), c("cam", 0x87)];
        *LISTA.lock().unwrap() = v.iter().map(|c| Atajo { combo: *c, que: Que::Hacer(Funcion::Luz) }).collect();
        assert_eq!(pedir(), [PRIMERO + 1, PRIMERO + 3]);
        assert!(hay_ocupados());
        assert_eq!((ocupados(), hay_ocupados()), (vec!["Ctrl + Alt + Mayús + F22".to_string()], false));
        llega(PRIMERO + 1);
        llega(PRIMERO + 9);
        assert_eq!(pedidos(), (vec![Que::Hacer(Funcion::Luz)], false));
    }

    #[test]
    fn solo_paginas() {
        assert_eq!(direccion(" github.com/a?b=1 ").as_deref(), Some("https://github.com/a?b=1"));
        assert_eq!(direccion("http://a.es:80").as_deref(), Some("http://a.es:80"));
        for t in ["", "hola", "file:///c:/a.exe", "javascript://a.es", "c:\\a.exe", "a b.com", "https://", "x@y.com", "calc.exe\" /c", ".com", "ms-settings:display"] {
            assert_eq!(direccion(t), None, "{t}");
        }
    }

    #[test]
    fn uno_raro_no_se_lleva_a_los_demas() {
        let v = vec![Atajo { combo: c("ca", 0x4B), que: Que::Hacer(Funcion::Luz) }, Atajo { combo: c("w", 0x4A), que: Que::Web("https://a.es".into()) }];
        let mut t = serde_json::to_value(&v).unwrap();
        assert_eq!(leer(&t.to_string()), v);
        t.as_array_mut().unwrap().insert(1, serde_json::json!({"combo": {"tecla": 75}, "que": {"Hacer": "Volar"}}));
        t.as_array_mut().unwrap().insert(0, serde_json::json!({"combo": {"tecla": 9000}, "que": {"Hacer": "Luz"}}));
        assert_eq!(leer(&t.to_string()), v);
        assert!(leer("").is_empty() && leer("{}").is_empty());
        assert!(Funcion::TODAS.iter().all(|f| f.0.ficha() == (f.1, f.2)));
    }
}
