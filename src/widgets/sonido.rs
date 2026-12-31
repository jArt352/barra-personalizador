//! El visualizador: lo que se oye, en dibujos, y lo que se puede ajustar de él.

use super::dibujo::{Datos, Hecho, Pincel};
use super::mas::mezcla;
use super::Widget;
use crate::configuracion::opcion;
use crate::oido::{self, BANDAS};
use crate::tono::{acento, capa, segundo};
use crate::{blanco, tinta, tinta_suave};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Shape, Stroke};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// Qué parte de lo que suena se mira.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Tonos {
    #[default]
    Todos,
    Graves,
    Voces,
    Agudos,
}

impl Tonos {
    const V: [(Tonos, &'static str); 4] = [(Tonos::Todos, "Todo"), (Tonos::Graves, "Graves"), (Tonos::Voces, "Voces"), (Tonos::Agudos, "Agudos")];

    fn tramo(self) -> std::ops::Range<usize> {
        match self {
            Tonos::Todos => 0..BANDAS,
            // Hasta 300 Hz, de 200 a 4000, y desde 2500.
            Tonos::Graves => 0..16,
            Tonos::Voces => 12..38,
            Tonos::Agudos => 33..BANDAS,
        }
    }
}

/// A gusto de quien lo usa. Sin tocar nada, cada estilo es como se dibujó.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sonido {
    /// Cuántas barras, puntos o columnas. Cero: las del estilo.
    pub barras: u8,
    pub grosor: f32,
    /// De seguir cada golpe (0) a moverse despacio (1).
    pub suave: f32,
    /// Cuánto se levanta con lo que suena flojo.
    pub sensible: f32,
    pub tonos: Tonos,
}

impl Default for Sonido {
    fn default() -> Self {
        Self { barras: 0, grosor: 1.0, suave: 0.5, sensible: 1.0, tonos: Tonos::Todos }
    }
}

const BARRAS: (f32, f32) = (6.0, BANDAS as f32);
const GROSOR: (f32, f32) = (0.3, 1.5);
const SENSIBLE: (f32, f32) = (0.4, 2.5);

impl Sonido {
    pub fn de_origen(&self) -> bool {
        *self == Self::default()
    }

    /// Sin valores imposibles.
    pub fn sano(mut self) -> Self {
        let en = |v: f32, (a, b): (f32, f32), si_no: f32| if v.is_finite() { v.clamp(a, b) } else { si_no };
        self.barras = if self.barras == 0 { 0 } else { self.barras.clamp(BARRAS.0 as u8, BARRAS.1 as u8) };
        self.grosor = en(self.grosor, GROSOR, 1.0);
        self.suave = en(self.suave, (0.0, 1.0), 0.5);
        self.sensible = en(self.sensible, SENSIBLE, 1.0);
        self
    }

    /// Lo que se levanta algo con esa fuerza. Lo más fuerte llega siempre arriba y no se pasa.
    fn fuerza(&self, v: f32) -> f32 {
        if self.sensible == 1.0 { v } else { v.powf(1.0 / self.sensible) }
    }
}

/// Cómo se llaman en ese estilo, y cuántas trae. El de pulso no tiene.
fn de_serie(estilo: usize) -> Option<(&'static str, u8)> {
    Some(match estilo {
        0 => (crate::di("Barras"), 32),
        1 => (crate::di("Barras"), 24),
        2 => (crate::di("Detalle"), 16),
        3 => (crate::di("Barras"), 32),
        4 => (crate::di("Puntos"), 24),
        5 => (crate::di("Columnas"), 16),
        _ => return None,
    })
}

// ---------------------------------------------------------------- lo que se oye

/// Dónde iba cada tono en un visualizador que lleva su propio ritmo.
pub struct Estela {
    id: u32,
    v: [f32; BANDAS],
    en: Instant,
}

/// Algo que parece música, para ver cómo queda cuando no suena nada.
fn de_muestra(t: f32) -> [f32; BANDAS] {
    std::array::from_fn(|i| {
        let x = i as f32 / BANDAS as f32;
        let golpe = (1.0 - (t * 2.0).fract()).powi(3) * (1.0 - x * 2.2).max(0.0);
        let voz = (0.5 + 0.5 * (t * 2.3 + i as f32 * 0.7).sin()) * (-(x - 0.45 - 0.10 * (t * 0.9).sin()).powi(2) * 22.0).exp() * 0.85;
        let brillo = (0.5 + 0.5 * (t * 9.0 + i as f32 * 2.1).sin()) * x * 0.45;
        (0.10 + golpe * 0.85 + voz + brillo).min(1.0)
    })
}

pub(super) fn alturas(h: &mut Hecho) -> [f32; BANDAS] {
    let v = oido::niveles().0;
    citar(h, &v);
    v
}

fn citar(h: &mut Hecho, v: &[f32; BANDAS]) {
    let suena = v.iter().any(|v| *v > 0.01);
    h.luego = Some(Duration::from_millis(if suena { 33 } else { 300 }));
}

/// Un paso hacia lo que suena ahora. `n`: cuántos ratos de 30 ms han pasado.
fn seguir(v: &mut [f32; BANDAS], ahora: &[f32; BANDAS], suave: f32, n: f32) {
    // En el medio, lo mismo que hace `oido`.
    let entre = |a: f32, b: f32, c: f32| if suave < 0.5 { a * (b / a).powf(suave * 2.0) } else { b * (c / b).powf(suave * 2.0 - 1.0) };
    let (sube, baja) = (entre(0.97, 0.62, 0.10), entre(0.25, 0.055, 0.010));
    let sube = 1.0 - (1.0 - sube).powf(n);
    for (a, v) in v.iter_mut().zip(ahora) {
        *a = if *v > *a { *a + (v - *a) * sube } else { (*a - baja * n).max(*v) };
    }
}

fn a_su_ritmo(id: u32, s: &Sonido, d: &mut Datos, h: &mut Hecho) -> [f32; BANDAS] {
    let (mut v, mut crudo) = oido::niveles();
    let muestra = d.edita == Some(id) && v.iter().all(|v| *v < 0.01);
    let mut t = d.desde.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
    #[cfg(test)]
    let muestra = match std::env::var("SUENA").ok().and_then(|s| s.parse::<f32>().ok()) {
        Some(mas) => {
            t += mas;
            true
        }
        None => muestra,
    };
    t %= 600.0;
    if muestra {
        (v, crudo) = (de_muestra(t), de_muestra(t));
    }
    if s.suave == 0.5 {
        d.estelas.retain(|e| e.id != id);
    } else {
        let ya = Instant::now();
        let i = d.estelas.iter().position(|e| e.id == id).unwrap_or_else(|| {
            d.estelas.push(Estela { id, v, en: ya });
            d.estelas.len() - 1
        });
        let e = &mut d.estelas[i];
        let n = ya.duration_since(e.en).as_secs_f32().min(0.3) / 0.033;
        seguir(&mut e.v, &crudo, s.suave, n);
        e.en = ya;
        v = e.v;
    }
    citar(h, &v);
    v
}

/// Lo reparte en `n`: junta las que sobran o rellena entre las que hay.
pub(super) fn repartir(v: &[f32], n: usize) -> Vec<f32> {
    if n <= v.len() {
        return (0..n)
            .map(|i| {
                let (a, b) = (i * v.len() / n, ((i + 1) * v.len() / n).max(i * v.len() / n + 1));
                v[a..b].iter().sum::<f32>() / (b - a) as f32
            })
            .collect();
    }
    let ultima = v.len() - 1;
    (0..n)
        .map(|i| {
            let x = ((i as f32 + 0.5) / n as f32 * v.len() as f32 - 0.5).clamp(0.0, ultima as f32);
            let a = x as usize;
            v[a] + (v[(a + 1).min(ultima)] - v[a]) * (x - a as f32)
        })
        .collect()
}

// ---------------------------------------------------------------- los dibujos

pub(super) fn visualizador(p: &Pincel, id: u32, estilo: usize, s: Sonido, d: &mut Datos, h: &mut Hecho) {
    let todas = a_su_ritmo(id, &s, d, h).map(|v| s.fuerza(v));
    let v = &todas[s.tonos.tramo()];
    let n = if s.barras > 0 { s.barras as usize } else { de_serie(estilo).map_or(3, |q| q.1 as usize) };
    let g = p.ui.painter();
    let tono = |t: f32| mezcla(segundo(), acento(), t);
    // Lo que ocupa cada una de su hueco: siempre queda un hilo entre dos.
    let ancha = |hueco: f32, parte: f32| (hueco * parte * s.grosor).min(hueco * 0.94);
    let ultima = (n - 1) as f32;
    match estilo {
        // Barras
        0 => {
            let hueco = 272.0 / n as f32;
            let w = ancha(hueco, 5.6 / 8.5);
            for (i, v) in repartir(v, n).into_iter().enumerate() {
                let alto = 5.0 + 81.0 * v;
                p.barra(13.55 + hueco * (i as f32 + 0.5) - w / 2.0, 98.0 - alto, w, alto, (w / 2.0).min(7.0), tono(i as f32 / ultima));
            }
        }
        // Espejo: los graves en el centro.
        1 => {
            let hueco = 136.8 / n as f32;
            let w = ancha(hueco, 3.8 / 5.7);
            for (i, v) in repartir(v, n).into_iter().enumerate() {
                let alto = 5.0 + 84.0 * v;
                for lado in [-1.0, 1.0] {
                    p.barra(150.0 + lado * hueco * (i as f32 + 3.0 / 5.7) - w / 2.0, 55.0 - alto / 2.0, w, alto, (w / 2.0).min(7.0), tono(1.0 - i as f32 / ultima));
                }
            }
        }
        // Onda: una línea suave con su relleno.
        2 => {
            let q = repartir(v, n);
            let alto = |x: f32| {
                let x = x * ultima;
                let i = (x as usize).min(n - 2);
                let t = x - i as f32;
                let (a, b, c, d) = (q[i.saturating_sub(1)], q[i], q[i + 1], q[(i + 2).min(n - 1)]);
                let y = b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)));
                92.0 - 74.0 * y.clamp(0.0, 1.0)
            };
            let pasos = (n * 3).max(80);
            let puntos: Vec<Pos2> = (0..=pasos).map(|i| i as f32 / pasos as f32).map(|x| p.en(14.0 + 272.0 * x, alto(x))).collect();
            let mut m = egui::Mesh::default();
            for (i, q) in puntos.iter().enumerate() {
                let fuerza = ((97.0 * p.k - q.y) / (80.0 * p.k)).clamp(0.05, 1.0);
                m.colored_vertex(*q, acento().gamma_multiply(0.15 + 0.50 * fuerza));
                m.colored_vertex(pos2(q.x, 97.0 * p.k), segundo().gamma_multiply(0.04));
                if i > 0 {
                    let n = 2 * i as u32;
                    m.add_triangle(n - 2, n - 1, n);
                    m.add_triangle(n - 1, n, n + 1);
                }
            }
            g.add(m);
            g.add(Shape::line(puntos, Stroke::new(2.6 * s.grosor * s.grosor * p.k, acento())));
        }
        // Círculo
        3 => {
            let q = repartir(v, n);
            let trazo = ancha(5.3 * 32.0 / n as f32, 3.2 / 5.3);
            for i in 0..2 * n {
                // De arriba abajo por los dos lados.
                let j = if i < n { i } else { 2 * n - 1 - i };
                let a = (i as f32 + 0.5) / (2 * n) as f32;
                let l = 3.0 + 34.0 * q[j];
                g.line_segment([p.polar((100.0, 100.0), 54.0, a), p.polar((100.0, 100.0), 54.0 + l, a)], Stroke::new(trazo * p.k, tono(1.0 - j as f32 / ultima)));
            }
            let golpe = repartir(v, 6)[0];
            p.punto(100.0, 100.0, 26.0 + 16.0 * golpe, acento().gamma_multiply(0.16 + 0.30 * golpe));
            p.punto(100.0, 100.0, 18.0 + 10.0 * golpe, acento());
        }
        // Puntos
        4 => {
            let hueco = 277.2 / n as f32;
            let r = (ancha(hueco, 7.8 / 11.55) / 2.0).min(9.0);
            for (i, v) in repartir(v, n).into_iter().enumerate() {
                let x = 11.225 + hueco * (i as f32 + 0.5);
                let y = 92.0 - 72.0 * v;
                for n in 0..4 {
                    let q = y + (92.0 - y) * n as f32 / 4.0;
                    p.punto(x, q, r * (1.0 - n as f32 / 6.0), tono(i as f32 / ultima).gamma_multiply(1.0 - 0.24 * n as f32));
                }
            }
        }
        // Bloques, como en un equipo de música.
        5 => {
            let hueco = 273.6 / n as f32;
            let w = ancha(hueco, 14.0 / 17.1);
            for (i, v) in repartir(v, n).into_iter().enumerate() {
                let hasta = ((v * 10.0).round() as usize).max(1);
                for n in 0..10 {
                    let c = if n < hasta { mezcla(segundo(), acento(), n as f32 / 9.0) } else { blanco(18) };
                    // En los estrechos las esquinas redondas no se ven, y son lo que más cuesta.
                    p.barra(12.45 + hueco * (i as f32 + 0.5) - w / 2.0, 90.0 - 8.4 * n as f32, w, 6.0, if w < 11.0 { 0.0 } else { 1.6 }, c);
                }
            }
        }
        // Pulso: tres ondas alrededor de un punto, una por graves, medios y agudos.
        _ => {
            let q = repartir(v, 3);
            for (n, (v, r)) in q.iter().zip([26.0, 38.0, 50.0]).enumerate() {
                let r = r + 14.0 * v;
                g.circle_stroke(p.en(72.0, 72.0), r * p.k, Stroke::new((1.6 + 6.0 * v) * s.grosor * p.k, tono(1.0 - n as f32 / 2.0).gamma_multiply(0.30 + 0.70 * v)));
            }
            p.punto(72.0, 72.0, 13.0 + 9.0 * q[0], acento());
        }
    }
}

// ---------------------------------------------------------------- los mandos

/// Una raya con un botón que se arrastra. `centro`: desde dónde se llena.
pub(super) fn deslizador(ui: &mut egui::Ui, ancho: f32, v: f32, (a, b): (f32, f32), centro: f32) -> Option<f32> {
    let (r, resp) = ui.allocate_exact_size(vec2(ancho, 20.0), Sense::click_and_drag());
    let (x0, x1) = (r.left() + 8.0, r.right() - 8.0);
    let en = |v: f32| x0 + (v - a) / (b - a) * (x1 - x0);
    let g = ui.painter();
    let raya = |x: f32, y: f32| Rect::from_min_max(pos2(x.min(y), r.center().y - 2.5), pos2(x.max(y), r.center().y + 2.5));
    g.rect_filled(raya(x0, x1), CornerRadius::same(3), capa(3));
    g.rect_filled(raya(en(centro), en(v)), CornerRadius::same(3), acento());
    g.circle_filled(pos2(en(v), r.center().y), if resp.hovered() || resp.dragged() { 8.0 } else { 7.0 }, Color32::WHITE);
    let p = resp.on_hover_cursor(CursorIcon::PointingHand).interact_pointer_pos()?;
    let n = a + ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0) * (b - a);
    (n != v).then_some(n)
}

/// Lo que se ajusta de un visualizador, en ese ancho. Va igual en la configuración y en el escritorio.
pub(super) fn mandos(ui: &mut egui::Ui, w: &Widget, ancho: f32) -> Option<Sonido> {
    let (s, mut n) = (w.sonido, w.sonido);
    let fila = |ui: &mut egui::Ui, t: &str, valor: String, v: f32, tope: (f32, f32), centro: f32| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (r, _) = ui.allocate_exact_size(vec2(88.0, 24.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, t, FontId::proportional(12.5), tinta_suave());
            let q = deslizador(ui, ancho - 88.0 - 50.0, v, tope, centro);
            let (r, _) = ui.allocate_exact_size(vec2(50.0, 24.0), Sense::hover());
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, valor, FontId::proportional(12.5), tinta());
            q
        })
        .inner
    };
    // De cinco en cinco por ciento: arrastrar no escribe el archivo a cada punto.
    let paso = |v: f32| (v * 20.0).round() / 20.0;
    let porciento = |v: f32| format!("{:.0} %", v * 100.0);
    if let Some((t, serie)) = de_serie(w.estilo) {
        let hay = if s.barras == 0 { serie } else { s.barras };
        if let Some(v) = fila(ui, t, hay.to_string(), hay as f32, BARRAS, BARRAS.0) {
            let v = v.round() as u8;
            n.barras = if v == serie { 0 } else { v };
        }
    }
    if let Some(v) = fila(ui, crate::di("Grosor"), porciento(s.grosor), s.grosor, GROSOR, GROSOR.0) {
        n.grosor = paso(v);
    }
    if let Some(v) = fila(ui, crate::di("Suavidad"), porciento(s.suave), s.suave, (0.0, 1.0), 0.0) {
        n.suave = paso(v);
    }
    if let Some(v) = fila(ui, crate::di("Sensibilidad"), porciento(s.sensible), s.sensible, SENSIBLE, SENSIBLE.0) {
        n.sensible = paso(v);
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (q, t) in Tonos::V {
            if opcion(ui, crate::di(t), (ancho - 15.0).min(300.0) / 4.0, s.tonos == q) {
                n.tonos = q;
            }
        }
    });
    if !s.de_origen() && opcion(ui, crate::di("Como venía"), 104.0, false) {
        n = Sonido::default();
    }
    (n != s).then_some(n)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_bandas_se_reparten_sin_perder_ninguna() {
        let v: [f32; BANDAS] = std::array::from_fn(|i| i as f32);
        assert_eq!((repartir(&v, 48), repartir(&v, 16)[15]), (v.to_vec(), 46.0));
        assert!(repartir(&v, 32).is_sorted());
        // Con menos tonos que barras, se rellena sin salirse.
        let q = repartir(&v[33..], 48);
        assert!(q.len() == 48 && q.is_sorted() && q[0] == 33.0 && q[47] == 47.0, "{q:?}");
        for t in Tonos::V {
            assert!(t.0.tramo().len() >= 6 && t.0.tramo().end <= BANDAS);
        }
    }

    #[test]
    fn suave_tarda_mas_y_nunca_se_pasa() {
        let (uno, cero) = ([1.0; BANDAS], [0.0; BANDAS]);
        let tarda = |suave: f32, de: [f32; BANDAS], a: &[f32; BANDAS]| {
            let mut v = de;
            (1..2000).find(|_| {
                seguir(&mut v, a, suave, 1.0);
                assert!((0.0..=1.0).contains(&v[0]));
                (v[0] - a[0]).abs() < 0.02
            })
        };
        let sube = [0.0, 0.5, 1.0].map(|s| tarda(s, cero, &uno).unwrap());
        let baja = [0.0, 0.5, 1.0].map(|s| tarda(s, uno, &cero).unwrap());
        assert!(sube.is_sorted() && baja.is_sorted() && sube[2] > 4 * sube[1] && baja[2] > 3 * baja[1], "{sube:?} {baja:?}");
        // En el medio, como `oido`.
        let mut v = cero;
        seguir(&mut v, &uno, 0.5, 1.0);
        assert!((v[0] - 0.62).abs() < 1e-4);
        // Lo flojo se levanta más, y lo fuerte no pasa de arriba.
        let s = |sensible| Sonido { sensible, ..Default::default() };
        assert!(s(2.0).fuerza(0.2) > 0.4 && s(0.5).fuerza(0.2) < 0.1 && s(2.5).fuerza(1.0) == 1.0 && s(1.0).fuerza(0.37) == 0.37);
    }

    /// Mientras se edita se mueve, aunque el equipo esté callado.
    #[test]
    fn al_editarlo_se_mueve() {
        let (mut d, mut h) = (Datos { edita: Some(5), ..Default::default() }, Hecho::default());
        for suave in [0.5, 0.9] {
            let v = a_su_ritmo(5, &Sonido { suave, ..Default::default() }, &mut d, &mut h);
            assert!(v.iter().any(|v| *v > 0.05) && h.luego == Some(Duration::from_millis(33)));
        }
        assert_eq!(d.estelas.len(), 1);
    }

    #[test]
    fn lo_imposible_se_arregla() {
        let s: Sonido = serde_json::from_str(r#"{"barras":200,"grosor":-4,"suave":7}"#).unwrap();
        assert_eq!(s.sano(), Sonido { barras: 48, grosor: 0.3, suave: 1.0, ..Default::default() });
        assert_eq!(Sonido { sensible: f32::NAN, barras: 2, ..Default::default() }.sano(), Sonido { barras: 6, ..Default::default() });
    }
}
