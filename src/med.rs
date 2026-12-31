//! Lo que mide la barra en cada diseño, y cuánto se mueve.

use std::sync::atomic::{AtomicBool, AtomicI8, AtomicU8, Ordering::Relaxed};

use std::sync::Mutex;
use std::time::{Duration, Instant};

use eframe::egui::Pos2;
use serde::{Deserialize, Serialize};

use crate::tema;

/// El ratón que solo pasa por encima no cuenta: tiene que pararse un momento, y desde ahí ya vale hasta que salga.
#[derive(Default)]
pub struct Estancia {
    /// Dónde empezó a estar casi quieto, y cuándo.
    desde: Option<(Pos2, Instant)>,
    pub vale: bool,
}

impl Estancia {
    const ESPERA: Duration = Duration::from_millis(120);
    /// En puntos: moverse más que esto es seguir de camino.
    const CERCA: f32 = 24.0;

    /// `en`: dónde está el ratón, si está sobre la barra. Devuelve cuánto falta para que cuente.
    pub fn mirar(&mut self, en: Option<Pos2>, pulsando: bool, ahora: Instant) -> Option<Duration> {
        let Some(p) = en else {
            *self = Self::default();
            return None;
        };
        self.vale |= pulsando;
        if self.vale {
            return None;
        }
        let t = match self.desde {
            Some((q, t)) if q.distance(p) <= Self::CERCA => t,
            _ => {
                self.desde = Some((p, ahora));
                ahora
            }
        };
        let falta = Self::ESPERA.saturating_sub(ahora - t);
        self.vale = falta.is_zero();
        (!self.vale).then_some(falta)
    }
}

/// Qué pasa al poner el ratón sobre un icono. De más a menos trabajo.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Raton {
    /// Crece, y los de al lado con él.
    #[default]
    Ampliar,
    Suave,
    /// Solo cambia el fondo del icono.
    Resaltar,
    Nada,
}

/// El dibujo del botón de inicio.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Logo {
    #[default]
    Windows,
    Puntos,
    Lupa,
    /// La imagen que se haya elegido.
    Imagen,
}

/// Qué lleva el reloj de la barra.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct Reloj {
    pub segundos: bool,
    pub fecha: bool,
    /// De 12 horas.
    pub doce: bool,
}

impl Default for Reloj {
    fn default() -> Self {
        Reloj { segundos: false, fecha: true, doce: false }
    }
}

impl Reloj {
    pub fn hora(self, h: u16, m: u16, s: u16) -> String {
        let h = if self.doce { (h + 11) % 12 + 1 } else { h };
        let h = if self.doce { h.to_string() } else { format!("{h:02}") };
        if self.segundos { format!("{h}:{m:02}:{s:02}") } else { format!("{h}:{m:02}") }
    }

    /// Cuánto más ocupa a lo largo que con la hora y la fecha.
    fn de_mas(self, bloques: bool, vertical: bool) -> f32 {
        let segundos = match (bloques, vertical) {
            (true, true) => 22.0,
            (true, false) => 24.0,
            (false, true) => 0.0,
            (false, false) => 18.0,
        };
        // Arriba y abajo la fecha va debajo de la hora: quitarla no acorta nada.
        let fecha = if vertical { if bloques { -20.0 } else { -14.0 } } else { 0.0 };
        segundos * self.segundos as u8 as f32 + fecha * !self.fecha as u8 as f32
    }
}

pub const ICONOS: (f32, f32) = (0.75, 1.15);
/// En centésimas: lo que miden los iconos respecto a lo suyo, y lo que se alarga el reloj.
static TAMANO: AtomicU8 = AtomicU8::new(100);
static RELOJ: AtomicI8 = AtomicI8::new(0);
static SEGUNDOS: AtomicBool = AtomicBool::new(false);

pub fn segundos() -> bool {
    SEGUNDOS.load(Relaxed)
}

pub fn ajustar(iconos: f32, r: Reloj, vertical: bool) {
    TAMANO.store((iconos.clamp(ICONOS.0, ICONOS.1) * 100.0).round() as u8, Relaxed);
    RELOJ.store(r.de_mas(tema::bloques(), vertical) as i8, Relaxed);
    SEGUNDOS.store(r.segundos, Relaxed);
}

/// Lo que lleva la bandeja, en el orden de siempre.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Parte {
    Ocultos,
    Escritorios,
    Programas,
    Temperatura,
    Avisos,
    Mayus,
    Idioma,
    Wifi,
    Volumen,
    Bateria,
    Apagado,
    Repisa,
}

pub const PARTES: [Parte; 12] =
    [Parte::Ocultos, Parte::Escritorios, Parte::Programas, Parte::Temperatura, Parte::Repisa, Parte::Avisos, Parte::Mayus, Parte::Idioma, Parte::Wifi, Parte::Volumen, Parte::Bateria, Parte::Apagado];

impl Parte {
    pub fn nombre(self) -> &'static str {
        [crate::di("Programas en segundo plano"), crate::di("Escritorios virtuales"), crate::di("VorzLetras y VorzTokens"), crate::di("Temperatura"), crate::di("Avisos"), crate::di("Bloq Mayús"), crate::di("Idioma"), "Wi-Fi", crate::di("Volumen"), crate::di("Batería"), crate::di("Apagado"), crate::di("Repisa")][self as usize]
    }

    /// Las demás se ponen y se quitan en su propia fila.
    pub fn se_quita(self) -> bool {
        matches!(self, Parte::Idioma | Parte::Wifi | Parte::Volumen | Parte::Bateria)
    }
}

/// Todas una vez: las que falten, detrás de la que llevan siempre delante.
pub fn en_orden(v: &[Parte]) -> [Parte; 12] {
    let mut r: Vec<Parte> = vec![];
    v.iter().for_each(|p| if !r.contains(p) { r.push(*p) });
    for (i, p) in PARTES.iter().enumerate() {
        if !r.contains(p) {
            let en = if i == 0 { 0 } else { r.iter().position(|q| *q == PARTES[i - 1]).map_or(r.len(), |k| k + 1) };
            r.insert(en, *p);
        }
    }
    std::array::from_fn(|i| r[i])
}

static ORDEN: Mutex<([Parte; 12], u16)> = Mutex::new((PARTES, 0));

pub fn ordenar(v: &[Parte], sin: &[Parte]) {
    let quitadas = sin.iter().filter(|p| p.se_quita()).fold(0, |a, p| a | 1 << *p as u16);
    *ORDEN.lock().unwrap_or_else(|e| e.into_inner()) = (en_orden(v), quitadas);
}

/// Las que van, en su orden.
pub fn partes() -> impl Iterator<Item = Parte> {
    let (v, sin) = *ORDEN.lock().unwrap_or_else(|e| e.into_inner());
    v.into_iter().filter(move |p| sin & 1 << *p as u16 == 0)
}

static RATON: AtomicU8 = AtomicU8::new(0);
static ANIMAR: AtomicBool = AtomicBool::new(true);

pub fn mover(r: Raton, animar: bool) {
    RATON.store(r as u8, Relaxed);
    ANIMAR.store(animar, Relaxed);
}

/// El saltito al abrir, los paneles que se deslizan y los iconos que se recolocan.
pub fn animar() -> bool {
    ANIMAR.load(Relaxed) && !crate::gasto::minimo()
}

/// Con el perfil de menos gasto, los iconos se resaltan sin crecer.
fn raton() -> u8 {
    let r = RATON.load(Relaxed);
    if crate::gasto::minimo() { r.max(Raton::Resaltar as u8) } else { r }
}

pub fn resaltar() -> bool {
    raton() != Raton::Nada as u8
}

/// Cuánto crece el icono bajo el cursor.
pub fn escala_max() -> f32 {
    escala_de(raton(), segun(1.55, 1.5, 1.18, 1.30), segun(1.18, 1.18, 1.09, 1.12))
}

fn escala_de(raton: u8, ampliar: f32, suave: f32) -> f32 {
    match raton {
        0 => ampliar,
        1 => suave,
        _ => 1.0,
    }
}

fn segun(original: f32, bloques: f32, pieza: f32, aya: f32) -> f32 {
    if tema::aya() { aya } else if tema::pieza() { pieza } else if tema::bloques() { bloques } else { original }
}

/// Un icono en reposo.
pub fn base() -> f32 {
    segun(46.0, 36.0, 28.0, 39.0) * TAMANO.load(Relaxed) as f32 / 100.0
}

/// Entre iconos.
pub fn hueco() -> f32 {
    segun(6.0, 9.0, 10.0, 9.0)
}

/// Relleno del panel: lo que dejan los iconos.
pub fn margen() -> f32 {
    (panel() - base()) / 2.0
}

/// Lo que mide la barra de ancho.
pub fn panel() -> f32 {
    segun(68.0, 56.0, 46.0, 62.0)
}

/// A qué distancia sigue creciendo el vecino.
pub fn alcance() -> f32 {
    segun(92.0, 74.0, 58.0, 70.0)
}

/// Largo que ocupa el reloj.
pub fn reloj() -> f32 {
    segun(64.0, 72.0, 68.0, 72.0) + RELOJ.load(Relaxed) as f32
}

/// Esquinas del panel.
pub fn radio() -> u8 {
    (segun(20.0, 18.0, 16.0, 24.0) * tema::actual().esquinas as f32 / 100.0).round() as u8
}

/// Franja con el asa de puntitos.
pub fn asa() -> f32 {
    segun(15.0, 12.0, 12.0, if punta() > 0.0 { 24.0 } else { 12.0 })
}

/// En «Ayaymama», lo que mide el corte entre dos piezas y lo que dejan en medio.
pub const CORTE: f32 = 24.0;

pub fn rendija() -> f32 {
    if tema::actual().forma == tema::Forma::Islas { 10.0 } else { 5.0 }
}

/// Lo que miden sus puntas: de lado a lado de la pantalla no lleva.
pub fn punta() -> f32 {
    if tema::aya() && tema::actual().forma != tema::Forma::Completa { 30.0 } else { 0.0 }
}

/// El sitio del corte que separa el botón de inicio de los programas.
pub fn salto() -> f32 {
    if tema::aya() { 28.0 } else { 0.0 }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn pasar_de_largo_no_cuenta() {
        let (t, ms) = (Instant::now(), Duration::from_millis);
        let en = |x: f32, y: f32| Some(Pos2::new(x, y));
        // Cruza la barra en 60 ms.
        let mut e = Estancia::default();
        for i in 0..5u64 {
            e.mirar(en(i as f32 * 12.0, 300.0), false, t + ms(i * 15));
            assert!(!e.vale);
        }
        e.mirar(None, false, t + ms(75));
        // La recorre deprisa de punta a punta.
        for i in 0..40u64 {
            e.mirar(en(20.0, i as f32 * 25.0), false, t + ms(100 + i * 16));
            assert!(!e.vale);
        }
        // Se para: cuenta al poco, y sigue contando aunque luego se mueva.
        assert!(e.mirar(en(20.0, 980.0), false, t + ms(740)).is_some());
        assert!(e.mirar(en(20.0, 982.0), false, t + ms(870)).is_none() && e.vale);
        e.mirar(en(20.0, 300.0), false, t + ms(880));
        assert!(e.vale);
        e.mirar(None, false, t + ms(900));
        assert!(!e.vale);
        // Pulsar vale siempre.
        e.mirar(en(20.0, 300.0), true, t + ms(910));
        assert!(e.vale);
    }

    #[test]
    fn la_hora_como_se_quiera() {
        let r = Reloj::default();
        assert_eq!(r.hora(0, 5, 9), "00:05");
        let r = Reloj { doce: true, segundos: true, ..r };
        assert_eq!([r.hora(0, 5, 9), r.hora(12, 0, 0), r.hora(23, 59, 59)], ["12:05:09", "12:00:00", "11:59:59"]);
        assert_eq!(Reloj::default().de_mas(true, true), 0.0);
    }

    #[test]
    fn el_orden_lleva_siempre_todo() {
        assert_eq!(en_orden(&[]), PARTES);
        let v = en_orden(&[Parte::Volumen, Parte::Ocultos, Parte::Volumen]);
        assert_eq!(&v[..2], &[Parte::Volumen, Parte::Bateria]);
        assert!(PARTES.iter().all(|p| v.contains(p)));
        assert_eq!(en_orden(&v), v);
    }

    #[test]
    fn sin_ampliar_el_icono_no_crece() {
        for (b, s) in [(1.55, 1.18), (1.5, 1.18), (1.18, 1.09)] {
            let e = [Raton::Ampliar, Raton::Suave, Raton::Resaltar, Raton::Nada].map(|r| escala_de(r as u8, b, s));
            assert!(e[0] > e[1] && e[1] > 1.0 && e[2] == 1.0 && e[3] == 1.0);
        }
    }
}
