//! La forma y el movimiento de los paneles. Con la barra unida al borde salen de ella como un cajón, sin hueco y con
//! las esquinas fundidas; con la barra flotante son piezas sueltas que aparecen poco a poco.

use crate::tono::capa;
use crate::{aire, filo, med, pluma, tema, tinta, vidrio_con, Borde};
use eframe::egui::emath::TSTransform;
use eframe::egui::{self, pos2, vec2, Context, CornerRadius, LayerId, Painter, Pos2, Rect, Vec2};
use std::time::Instant;

/// Radio de las esquinas, también de las que se funden con la barra.
pub const RADIO: f32 = 18.0;
/// El de las piezas sueltas: en «Ayaymama», más amplio, con una esquina casi en punta.
fn suelta() -> f32 {
    if tema::aya() { 30.0 } else { RADIO }
}
const ABRE: f32 = 0.19;
const CIERRA: f32 = 0.12;

/// Dónde va la ventana y qué parte de ella es el panel. Lo demás son las esquinas fundidas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sitio {
    pub pos: Pos2,
    pub tam: Vec2,
    pub dentro: Rect,
    borde: Borde,
    unido: bool,
    /// Toca también el marco por una punta: la del final, o la del principio.
    rincon: Option<bool>,
}

impl Sitio {
    /// `f`: lo que ocupa la barra; `mon`: la pantalla; `a`: dónde querría empezar a lo largo del borde.
    pub fn nuevo(borde: Borde, f: Rect, mon: Rect, a: f32, tam: Vec2) -> Self {
        Self::con(aire() == 0.0, borde, f, mon, a, tam, None)
    }

    /// Lo mismo con un marco alrededor, de grueso `g`: cerca de una esquina se funde también con él.
    pub fn con_marco(borde: Borde, f: Rect, mon: Rect, a: f32, tam: Vec2, g: f32) -> Self {
        Self::con(true, borde, f, mon, a, tam, Some(g))
    }

    /// En el centro de un borde, saliendo del marco. `f`: la tira del marco.
    pub fn del_marco(borde: Borde, f: Rect, mon: Rect, tam: Vec2) -> Self {
        let a = if matches!(borde, Borde::Izquierda | Borde::Derecha) { mon.center().y - tam.y / 2.0 } else { mon.center().x - tam.x / 2.0 };
        Self::con(true, borde, f, mon, a, tam, None)
    }

    fn con(unido: bool, borde: Borde, f: Rect, mon: Rect, a: f32, tam: Vec2, marco: Option<f32>) -> Self {
        let vertical = matches!(borde, Borde::Izquierda | Borde::Derecha);
        let (hueco, curva, margen) = if unido { (0.0, RADIO, RADIO + 5.0) } else { (6.0, 0.0, 12.0) };
        let (ini, fin) = if vertical { (mon.top(), mon.bottom() - tam.y) } else { (mon.left(), mon.right() - tam.x) };
        let rincon = marco.and_then(|g| {
            let cerca = g + RADIO + tema::actual().curva as f32;
            if a > fin - cerca { Some(true) } else { (a < ini + cerca).then_some(false) }
        });
        let (a, margen) = match (rincon, marco) {
            (Some(final_), Some(g)) => (if final_ { fin - g } else { ini + g }, g),
            _ => (a, margen),
        };
        let x = |v: f32| v.min(mon.right() - tam.x - margen).max(mon.left() + margen);
        let y = |v: f32| v.min(mon.bottom() - tam.y - margen).max(mon.top() + margen);
        let en = match borde {
            Borde::Izquierda => pos2(f.right() + hueco, y(a)),
            Borde::Derecha => pos2(f.left() - hueco - tam.x, y(a)),
            Borde::Abajo => pos2(x(a), f.top() - hueco - tam.y),
            Borde::Arriba => pos2(x(a), f.bottom() + hueco),
        };
        let c = if vertical { vec2(0.0, curva) } else { vec2(curva, 0.0) };
        // Por la punta que toca el marco no hay esquina que fundir con la barra: está en el otro lado, el que asoma.
        let (c0, c1) = (if rincon == Some(false) { Vec2::ZERO } else { c }, if rincon == Some(true) { Vec2::ZERO } else { c });
        // Por el lado que asoma, sitio para el filo o para esa esquina.
        let q = if rincon.is_some() { RADIO } else { 2.0 };
        let (antes, mas) = match borde {
            _ if !unido => (Vec2::ZERO, Vec2::ZERO),
            Borde::Izquierda => (Vec2::ZERO, vec2(q, 0.0)),
            Borde::Derecha => (vec2(q, 0.0), vec2(q, 0.0)),
            Borde::Abajo => (vec2(0.0, q), vec2(0.0, q)),
            Borde::Arriba => (Vec2::ZERO, vec2(0.0, q)),
        };
        Sitio { pos: en - c0 - antes, tam: tam + c0 + c1 + mas, dentro: Rect::from_min_size((c0 + antes).to_pos2(), tam), borde, unido, rincon }
    }

    /// El radio con que se recorta la ventana.
    pub fn recorte(&self) -> f32 {
        if self.unido { 0.0 } else { suelta() }
    }

    pub fn pintar(&self, p: &Painter) {
        let (r, n) = (self.dentro, RADIO as u8);
        if !self.unido {
            vidrio_con(p, r, suelta() as u8);
            return self.marca(p);
        }
        // `u`, a lo largo del borde; `v`, hacia fuera de la barra. Las dos esquinas que tocan la barra.
        let (e, v, puntas) = match self.borde {
            Borde::Izquierda => (CornerRadius { ne: n, se: n, ..CornerRadius::ZERO }, vec2(1.0, 0.0), [(r.left_top(), vec2(0.0, -1.0)), (r.left_bottom(), vec2(0.0, 1.0))]),
            Borde::Derecha => (CornerRadius { nw: n, sw: n, ..CornerRadius::ZERO }, vec2(-1.0, 0.0), [(r.right_top(), vec2(0.0, -1.0)), (r.right_bottom(), vec2(0.0, 1.0))]),
            Borde::Abajo => (CornerRadius { nw: n, ne: n, ..CornerRadius::ZERO }, vec2(0.0, -1.0), [(r.left_bottom(), vec2(-1.0, 0.0)), (r.right_bottom(), vec2(1.0, 0.0))]),
            Borde::Arriba => (CornerRadius { sw: n, se: n, ..CornerRadius::ZERO }, vec2(0.0, 1.0), [(r.left_top(), vec2(-1.0, 0.0)), (r.right_top(), vec2(1.0, 0.0))]),
        };
        // La punta que toca el marco va la segunda.
        let puntas = if self.rincon == Some(false) { [puntas[1], puntas[0]] } else { puntas };
        // Entra un poco en la barra, para que no se vea la junta.
        let mut r = r.union(r.translate(-v * 3.0));
        if self.rincon.is_some() {
            r = r.union(r.translate(puntas[1].1 * RADIO));
        }
        p.rect_filled(r, e, capa(0));
        p.add(fundida(puntas[0].0, puntas[0].1, v));
        match self.rincon {
            Some(_) => p.add(fundida(puntas[1].0 + v * self.hondo(), v, -puntas[1].1)),
            None => p.add(fundida(puntas[1].0, puntas[1].1, v)),
        };
        if tema::pieza() {
            let ancho = 1.0 / p.ctx().pixels_per_point();
            p.add(egui::Shape::line(contorno(puntas[0].0, puntas[1].0, puntas[1].1, v, self.hondo(), ancho / 2.0, self.rincon.is_some()), egui::Stroke::new(ancho, filo())));
        }
    }

    /// En «Ayaymama», el ave muy tenue en el fondo de los paneles altos.
    fn marca(&self, p: &Painter) {
        let r = self.dentro;
        if tema::aya() && r.height() > 400.0 {
            let alto = r.height() * 0.62;
            pluma::ave(&p.with_clip_rect(r.shrink(2.0)), pos2(r.right() - alto * 0.17, r.bottom() - alto * 0.42), alto, tinta().gamma_multiply(if tema::claro() { 0.05 } else { 0.035 }));
        }
    }

    /// Lo que sale del borde.
    fn hondo(&self) -> f32 {
        if matches!(self.borde, Borde::Izquierda | Borde::Derecha) { self.dentro.width() } else { self.dentro.height() }
    }
}

/// El canto del cajón, de una junta a la otra, separado `d` hacia fuera. `a` y `b`, donde toca el borde; `u`, de una a otra.
/// Con `rincon`, por el lado de `b` sigue por el marco.
fn contorno(a: Pos2, b: Pos2, u: Vec2, v: Vec2, hondo: f32, d: f32, rincon: bool) -> Vec<Pos2> {
    const N: usize = 14;
    let mut r = vec![];
    let mut arco = |c: Pos2, de: Vec2, a: Vec2, radio: f32| {
        r.extend((0..=N).map(|i| {
            let (s, k) = (std::f32::consts::FRAC_PI_2 * i as f32 / N as f32).sin_cos();
            c + (de * k + a * s) * radio
        }))
    };
    arco(a + (v - u) * RADIO, -v, u, RADIO - d);
    arco(a + u * RADIO + v * (hondo - RADIO), -u, v, RADIO + d);
    if rincon {
        arco(b + v * hondo + (v - u) * RADIO, -v, u, RADIO - d);
        return r;
    }
    arco(b - u * RADIO + v * (hondo - RADIO), v, u, RADIO + d);
    arco(b + (v + u) * RADIO, -u, -v, RADIO - d);
    r
}

/// Una esquina al revés: lo que queda entre dos lados y un cuarto de círculo, con el filo suavizado.
fn fundida(c: Pos2, u: Vec2, v: Vec2) -> egui::Mesh {
    const N: u32 = 12;
    let (tono, centro) = (capa(0), c + (u + v) * RADIO);
    let mut m = egui::Mesh::default();
    m.colored_vertex(c - (u + v) * 2.0, tono);
    for i in 0..=N {
        let (s, k) = (std::f32::consts::FRAC_PI_2 * i as f32 / N as f32).sin_cos();
        let d = u * k + v * s;
        m.colored_vertex(centro - d * (RADIO + 0.4), tono);
        m.colored_vertex(centro - d * (RADIO - 0.4), egui::Color32::TRANSPARENT);
    }
    for i in 0..N {
        let a = 1 + 2 * i;
        m.add_triangle(0, a, a + 2);
        m.add_triangle(a, a + 1, a + 2);
        m.add_triangle(a + 1, a + 2, a + 3);
    }
    m
}

/// Abrirse y cerrarse. Solo se dibuja de más mientras dura.
pub struct Movimiento {
    abre: Instant,
    cierra: Option<Instant>,
}

impl Movimiento {
    pub fn nuevo() -> Self {
        Movimiento { abre: Instant::now(), cierra: None }
    }

    pub fn cerrar(&mut self) {
        self.cierra.get_or_insert_with(Instant::now);
    }

    pub fn cerrando(&self) -> bool {
        self.cierra.is_some()
    }

    pub fn cerrado(&self) -> bool {
        self.cierra.is_some_and(|t| !med::animar() || t.elapsed().as_secs_f32() >= CIERRA)
    }

    /// Cuánto se ve, de 0 a 1.
    fn parte(&self) -> f32 {
        if !med::animar() {
            return if self.cerrando() { 0.0 } else { 1.0 };
        }
        let suave = |t: f32| 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
        let dentro = suave(self.abre.elapsed().as_secs_f32() / ABRE);
        dentro * self.cierra.map_or(1.0, |t| 1.0 - (t.elapsed().as_secs_f32() / CIERRA).clamp(0.0, 1.0).powi(2))
    }

    /// Con cuánta opacidad va. Junto a la barra entra desplazándose, así que se ve del todo.
    pub fn opacidad(&self, s: &Sitio) -> f32 {
        if s.unido { 1.0 } else { self.parte() }
    }

    /// Al acabar de dibujar: desplaza lo dibujado. No sirve `set_transform_layer`: esa posición se comparte entre
    /// ventanas, y se llevaba también la barra.
    pub fn mover(&self, ctx: &Context, capa: LayerId, s: &Sitio) {
        let t = self.parte();
        if t < 1.0 {
            ctx.request_repaint();
        }
        if t >= 1.0 || !s.unido {
            return;
        }
        let falta = 1.0 - t;
        let d = match s.borde {
            Borde::Izquierda => vec2(-s.tam.x * falta, 0.0),
            Borde::Derecha => vec2(s.tam.x * falta, 0.0),
            Borde::Abajo => vec2(0.0, s.tam.y * falta),
            Borde::Arriba => vec2(0.0, -s.tam.y * falta),
        };
        let k = ctx.pixels_per_point();
        let d = TSTransform::from_translation((d * k).round() / k);
        ctx.graphics_mut(|g| g.entry(capa).transform(d));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_canto_va_de_una_junta_a_la_otra() {
        let (a, b) = (pos2(100.0, 0.0), pos2(400.0, 0.0));
        let c = contorno(a, b, vec2(1.0, 0.0), vec2(0.0, 1.0), 200.0, 0.0, false);
        assert!(c[0].distance(pos2(100.0 - RADIO, 0.0)) < 0.01 && c[c.len() - 1].distance(pos2(400.0 + RADIO, 0.0)) < 0.01);
        assert!((c.iter().map(|p| p.y).fold(0.0, f32::max) - 200.0).abs() < 0.01);
        // Sin saltos entre un arco y el siguiente que no sean un lado recto.
        assert!(c.windows(2).all(|w| w[0].distance(w[1]) < 4.0 || (w[0].x - w[1].x).abs() < 0.01 || (w[0].y - w[1].y).abs() < 0.01));
    }

    #[test]
    fn cerca_de_la_esquina_se_funde_con_el_marco() {
        let mon = Rect::from_min_size(pos2(0.0, 0.0), vec2(1500.0, 860.0));
        let (f, tam) = (Rect::from_min_max(pos2(0.0, 0.0), pos2(46.0, 860.0)), vec2(340.0, 400.0));
        let en = |a: f32| Sitio::con_marco(Borde::Izquierda, f, mon, a, tam, 7.0);
        let real = |s: Sitio| s.dentro.translate(s.pos.to_vec2());
        let (abajo, arriba, medio) = (en(5000.0), en(0.0), en(230.0));
        assert_eq!((abajo.rincon, arriba.rincon, medio.rincon), (Some(true), Some(false), None));
        // Llega justo al marco, sin rendija, y la ventana no lo pisa.
        assert_eq!((real(abajo).bottom(), real(arriba).top(), real(medio).top()), (853.0, 7.0, 230.0));
        assert_eq!((abajo.pos.y + abajo.tam.y, arriba.pos.y), (853.0, 7.0));
        for s in [abajo, arriba, medio] {
            assert!(s.dentro.size() == tam && real(s).left() == 46.0);
        }
        let c = contorno(pos2(0.0, 0.0), pos2(300.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0), 200.0, 0.0, true);
        assert!(c[c.len() - 1].distance(pos2(300.0, 200.0 + RADIO)) < 0.01);
    }

    #[test]
    fn el_cajon_no_deja_hueco_ni_se_sale() {
        let mon = Rect::from_min_size(pos2(0.0, 0.0), vec2(1500.0, 860.0));
        let tam = vec2(340.0, 400.0);
        for (borde, f) in [
            (Borde::Izquierda, Rect::from_min_max(pos2(0.0, 0.0), pos2(56.0, 860.0))),
            (Borde::Derecha, Rect::from_min_max(pos2(1444.0, 0.0), pos2(1500.0, 860.0))),
            (Borde::Arriba, Rect::from_min_max(pos2(0.0, 0.0), pos2(1500.0, 56.0))),
            (Borde::Abajo, Rect::from_min_max(pos2(0.0, 804.0), pos2(1500.0, 860.0))),
        ] {
            for a in [-500.0, 300.0, 5000.0] {
                let s = Sitio::con(true, borde, f, mon, a, tam, None);
                let ventana = Rect::from_min_size(s.pos, s.tam);
                assert!(mon.contains_rect(ventana), "{s:?}");
                assert_eq!(s.dentro.size(), tam);
                let junto = match borde {
                    Borde::Izquierda => ventana.left() - f.right(),
                    Borde::Derecha => ventana.right() - f.left(),
                    Borde::Arriba => ventana.top() - f.bottom(),
                    Borde::Abajo => ventana.bottom() - f.top(),
                };
                assert_eq!(junto, 0.0);
                assert_eq!(Sitio::con(false, borde, f, mon, a, tam, None).tam, tam);
            }
        }
    }
}
