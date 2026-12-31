//! Cuánto se mueve todo: tres perfiles, y el de menos gasto solo cuando conviene (con la batería o con un juego).
//! Lo mira cada proceso de la barra por su cuenta, y manda lo que se elija en la principal.

use crate::widgets::Clase;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Perfil {
    /// Nada se mueve solo.
    Minimo,
    #[default]
    Normal,
    /// Todo tan fluido como se pueda.
    Completo,
}

/// Cuándo se ahorra por la batería.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Bateria {
    Nunca,
    /// Cuando Windows pone su ahorro de batería.
    #[default]
    Ahorro,
    SinEnchufar,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct Gasto {
    pub perfil: Perfil,
    pub bateria: Bateria,
    /// Con un juego o un vídeo a pantalla completa.
    pub completa: bool,
}

impl Default for Gasto {
    fn default() -> Self {
        Gasto { perfil: Perfil::Normal, bateria: Bateria::Ahorro, completa: true }
    }
}

/// Por qué se está gastando menos de lo elegido.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Motivo {
    Bateria,
    Completa,
}

/// Cómo está el equipo.
#[derive(Clone, Copy, Default)]
struct Equipo {
    enchufado: bool,
    ahorro: bool,
    completa: bool,
}

impl Gasto {
    fn toca(&self, e: Equipo) -> (Perfil, Option<Motivo>) {
        let bateria = match self.bateria {
            Bateria::Nunca => false,
            Bateria::Ahorro => e.ahorro,
            Bateria::SinEnchufar => e.ahorro || !e.enchufado,
        };
        match self.perfil {
            Perfil::Minimo => (Perfil::Minimo, None),
            _ if bateria => (Perfil::Minimo, Some(Motivo::Bateria)),
            _ if self.completa && e.completa => (Perfil::Minimo, Some(Motivo::Completa)),
            p => (p, None),
        }
    }
}

/// Lo que lleva a pantalla completa. Una captura o un panel que se abre y se cierra no cuentan.
const FIRME: Duration = Duration::from_secs(5);

fn equipo(desde: &mut Option<Instant>) -> Equipo {
    let mut s = SYSTEM_POWER_STATUS::default();
    let bien = unsafe { GetSystemPowerStatus(&mut s) }.is_ok();
    *desde = if crate::vivo::algo_a_pantalla_completa() && !nuestra() { desde.or_else(|| Some(Instant::now())) } else { None };
    // Sin saberlo, como si estuviera enchufado.
    Equipo { enchufado: !bien || s.ACLineStatus != 0, ahorro: bien && s.SystemStatusFlag == 1, completa: desde.is_some_and(|t| t.elapsed() >= FIRME) }
}

/// Lo que está delante es de la barra, como el lanzador.
fn nuestra() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};
    let mut t = [0u16; 32];
    let n = unsafe { GetWindowTextW(GetForegroundWindow(), &mut t) }.max(0) as usize;
    String::from_utf16_lossy(&t[..n]).starts_with("Personalizador")
}

static NIVEL: AtomicU8 = AtomicU8::new(Perfil::Normal as u8);

struct Visto {
    de: Option<SystemTime>,
    gasto: Option<Gasto>,
    desde: Option<Instant>,
}

static VISTO: Mutex<Visto> = Mutex::new(Visto { de: None, gasto: None, desde: None });

/// Mira lo elegido, también el idioma, y cómo está el equipo. Dice si ha cambiado. Cuesta muy poco: se llama un par de veces por segundo.
pub fn mirar() -> bool {
    let mut v = VISTO.lock().unwrap_or_else(|e| e.into_inner());
    let de = std::fs::metadata(crate::ruta_ajustes(None)).and_then(|m| m.modified()).ok();
    let mut otra = false;
    if v.gasto.is_none() || de != v.de {
        let a = crate::otras::principal();
        (v.de, v.gasto) = (de, Some(a.gasto));
        otra = crate::idioma::poner(&a.idioma);
    }
    let e = equipo(&mut v.desde);
    let n = v.gasto.unwrap_or_default().toca(e).0 as u8;
    NIVEL.swap(n, Relaxed) != n || otra
}

/// Para la ventana de configuración: con qué perfil está ahora la barra.
pub fn como_esta(g: &Gasto, desde: &mut Option<Instant>) -> (Perfil, Option<Motivo>) {
    g.toca(equipo(desde))
}

pub fn ahora() -> Perfil {
    match NIVEL.load(Relaxed) {
        0 => Perfil::Minimo,
        2 => Perfil::Completo,
        _ => Perfil::Normal,
    }
}

#[cfg(test)]
pub fn poner(p: Perfil) {
    NIVEL.store(p as u8, Relaxed);
}

pub fn minimo() -> bool {
    ahora() == Perfil::Minimo
}

/// Cada cuánto se vuelve a dibujar un widget que lo ha pedido para dentro de `d`.
pub fn ritmo(p: Perfil, clase: Clase, d: Duration) -> Duration {
    let ms = Duration::from_millis;
    match (p, clase) {
        (Perfil::Minimo, Clase::Visualizador) => d.max(ms(100)),
        // La letra sigue a la canción: solo pierde suavidad.
        (Perfil::Minimo, Clase::Cancion) => d.max(ms(66)),
        (Perfil::Minimo, Clase::Equipo | Clase::Ajeno(_)) => d.max(ms(5000)),
        (Perfil::Completo, Clase::Visualizador | Clase::Cancion) if d <= ms(33) => ms(16),
        _ => d,
    }
}

// ---------------------------------------------------------------- lo que gasta

/// Lo que ocupan y trabajan todos los procesos de la barra, menos este.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Medida {
    pub memoria: u64,
    /// Milisegundos de procesador desde que arrancaron.
    trabajo: f64,
    en: Instant,
}

pub fn medir() -> Option<Medida> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2};
    use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let esta = std::env::current_exe().ok()?.to_string_lossy().to_lowercase();
    let mut m = Medida { memoria: 0, trabajo: 0.0, en: Instant::now() };
    let v = crate::ocultos::procesos();
    for (p, _) in v.iter().filter(|p| p.0 != std::process::id() && p.1.to_lowercase() == esta) {
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, *p) else { continue };
            let mut c = PROCESS_MEMORY_COUNTERS_EX2 { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
            // Un Windows antiguo no sabe decir la que es solo suya.
            if GetProcessMemoryInfo(h, &mut c as *mut _ as *mut _, c.cb).is_ok() {
                m.memoria += c.PrivateWorkingSetSize as u64;
            }
            let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetProcessTimes(h, &mut a, &mut b, &mut k, &mut u).is_ok() {
                let t = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 10_000.0;
                m.trabajo += t(k) + t(u);
            }
            let _ = CloseHandle(h);
        }
    }
    (m.trabajo > 0.0).then_some(m)
}

impl Medida {
    /// Qué parte de todo el procesador se ha usado desde la anterior, en tanto por ciento.
    pub fn uso(&self, antes: &Medida) -> Option<f64> {
        let pasa = self.en.duration_since(antes.en).as_secs_f64() * 1000.0;
        let nucleos = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        (pasa > 500.0 && self.trabajo >= antes.trabajo).then(|| (self.trabajo - antes.trabajo) / pasa / nucleos * 100.0)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Elegir otro en la configuración, que es otro programa, llega a la barra que ya está abierta.
    #[test]
    #[ignore]
    fn el_idioma_llega_solo() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa-idioma"));
        for (l, abrir) in [("de", "Öffnen"), ("fr", "Ouvrir"), ("es", "Abrir")] {
            crate::guardar_en(None, &crate::Ajustes { idioma: l.into(), ..crate::otras::principal() });
            let ya = std::time::Instant::now();
            while crate::di("Abrir") != abrir {
                assert!(ya.elapsed().as_secs() < 8, "{l}");
                mirar();
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            println!("{l}: {} ms", ya.elapsed().as_millis());
        }
    }

    #[test]
    fn se_ahorra_solo_cuando_toca() {
        let e = |enchufado, ahorro, completa| Equipo { enchufado, ahorro, completa };
        let g = Gasto::default();
        // De fábrica, sin enchufar y sin el ahorro de Windows todo sigue igual.
        assert_eq!(g.toca(e(true, false, false)), (Perfil::Normal, None));
        assert_eq!(g.toca(e(false, false, false)), (Perfil::Normal, None));
        assert_eq!(g.toca(e(false, true, false)), (Perfil::Minimo, Some(Motivo::Bateria)));
        assert_eq!(g.toca(e(true, false, true)), (Perfil::Minimo, Some(Motivo::Completa)));
        let g = Gasto { perfil: Perfil::Completo, bateria: Bateria::SinEnchufar, completa: false };
        assert_eq!(g.toca(e(true, false, true)), (Perfil::Completo, None));
        assert_eq!(g.toca(e(false, false, false)), (Perfil::Minimo, Some(Motivo::Bateria)));
        assert_eq!(Gasto { bateria: Bateria::Nunca, ..g }.toca(e(false, true, true)), (Perfil::Completo, None));
        // Elegido a mano no hay motivo que contar.
        assert_eq!(Gasto { perfil: Perfil::Minimo, ..g }.toca(e(false, true, true)), (Perfil::Minimo, None));
    }

    #[test]
    fn el_ritmo_solo_toca_lo_que_se_mueve() {
        let ms = Duration::from_millis;
        assert_eq!(ritmo(Perfil::Normal, Clase::Visualizador, ms(33)), ms(33));
        assert_eq!(ritmo(Perfil::Minimo, Clase::Visualizador, ms(33)), ms(100));
        assert_eq!(ritmo(Perfil::Completo, Clase::Visualizador, ms(33)), ms(16));
        // Sin sonido no corre más, y un reloj nunca se atrasa.
        assert_eq!(ritmo(Perfil::Completo, Clase::Visualizador, ms(300)), ms(300));
        assert_eq!(ritmo(Perfil::Minimo, Clase::Reloj, ms(400)), ms(400));
    }

    #[test]
    fn unos_ajustes_de_antes_se_entienden() {
        assert_eq!(serde_json::from_str::<Gasto>("{}").unwrap(), Gasto::default());
        assert_eq!(serde_json::from_str::<Gasto>(r#"{"perfil":"Minimo"}"#).unwrap(), Gasto { perfil: Perfil::Minimo, ..Default::default() });
    }

    /// Lo que cuesta cada mirada.
    #[test]
    #[ignore]
    fn cuanto_cuesta() {
        let t = Instant::now();
        for _ in 0..200 {
            mirar();
        }
        println!("mirar: {:?}", t.elapsed() / 200);
        let t = Instant::now();
        println!("medir: {:?} en {:?}", medir().is_some(), t.elapsed());
    }
}
