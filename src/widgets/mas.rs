//! Los estilos que no caben en `dibujo`: relojes y reproductores.

use super::dibujo::{mandos, punteo, Ahora, Hecho, Pincel};
use super::sonido::{alturas, repartir};
use crate::oido;
use crate::tablero::{self, Musica};
use crate::tono::{acento, capa, segundo};
use crate::{blanco, fuerte, tinta, tinta_suave, titular, idioma};
use eframe::egui::{self, epaint::Primitive, layers::ShapeIdx, pos2, vec2, Align2, Color32, Pos2, Rect, Shape, Stroke, TextureHandle};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::time::Duration;

const C: Align2 = Align2::CENTER_CENTER;
const IZQ: Align2 = Align2::LEFT_CENTER;
const DER: Align2 = Align2::RIGHT_CENTER;

pub(super) fn mezcla(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

impl Pincel<'_> {
    /// Un trozo de circunferencia; `de` y `hasta` van de 0 a 1 y empiezan arriba.
    fn arco(&self, (x, y): (f32, f32), r: f32, de: f32, hasta: f32, ancho: f32, c: Color32) {
        let n = ((hasta - de).abs() * 72.0).ceil().max(1.0) as usize;
        let v = (0..=n).map(|i| self.polar((x, y), r, de + (hasta - de) * i as f32 / n as f32)).collect();
        self.ui.painter().add(Shape::line(v, Stroke::new(ancho * self.k, c)));
    }

    pub(super) fn polar(&self, (x, y): (f32, f32), r: f32, v: f32) -> Pos2 {
        let a = v * TAU - FRAC_PI_2;
        self.en(x + r * a.cos(), y + r * a.sin())
    }

    pub(super) fn punto(&self, x: f32, y: f32, r: f32, c: Color32) {
        self.ui.painter().circle_filled(self.en(x, y), r * self.k, c);
    }

    pub(super) fn barra(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color32) {
        self.ui.painter().rect_filled(self.caja(x, y, w, h), self.radio(r), c);
    }

    fn foto(&self, foto: Option<&TextureHandle>, en: Rect, radio: f32) {
        match foto {
            Some(t) => egui::Image::new(t).corner_radius(self.radio(radio)).paint_at(self.ui, en),
            None => {
                self.ui.painter().rect_filled(en, self.radio(radio), blanco(14));
                self.ui.painter().text(en.center(), C, "♪", egui::FontId::proportional(en.height() * 0.36), tinta_suave());
            }
        }
    }
}

/// Pone en `donde` lo que pinta `dibujar`, pasando cada punto por `cambia`: así se tuerce o se colorea de una vez, letras incluidas.
pub(super) fn rehacer(ui: &egui::Ui, donde: &egui::Painter, dibujar: impl FnOnce(), mut cambia: impl FnMut(&mut egui::epaint::Vertex)) {
    let (ctx, capa) = (ui.ctx(), ui.layer_id());
    let desde = ctx.graphics_mut(|g| g.entry(capa).next_idx()).0;
    dibujar();
    let formas = ctx.graphics_mut(|g| {
        let l = g.entry(capa);
        let mut v = vec![];
        for i in desde..l.next_idx().0 {
            l.mutate_shape(ShapeIdx(i), |f| v.push(egui::epaint::ClippedShape { clip_rect: f.clip_rect, shape: std::mem::replace(&mut f.shape, Shape::Noop) }));
        }
        v
    });
    for q in ctx.tessellate(formas, ctx.pixels_per_point()) {
        if let Primitive::Mesh(mut m) = q.primitive {
            m.vertices.iter_mut().for_each(&mut cambia);
            donde.add(Shape::mesh(m));
        }
    }
}

// ---------------------------------------------------------------- relojes

/// Los números de un panel de puntos: siete filas de cinco.
const PUNTOS: [[u8; 7]; 10] = [
    [14, 17, 19, 21, 25, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 2, 4, 8, 31],
    [31, 2, 4, 2, 1, 17, 14],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14],
    [6, 8, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 2, 12],
];

pub(super) fn reloj(p: &Pincel, estilo: usize, t: &Ahora, h: &mut Hecho) {
    let fecha = idioma::fecha(t.semana, t.dia, t.mes as usize);
    let cifras = [t.hora / 10, t.hora % 10, t.minuto / 10, t.minuto % 10];
    let hhmm = format!("{:02}:{:02}", t.hora, t.minuto);
    let g = p.ui.painter();
    let suave = if p.sombra { tinta() } else { tinta_suave() };
    let (de_hora, de_minuto) = (((t.hora % 12) as f32 + t.minuto as f32 / 60.0) / 12.0, t.minuto as f32 / 60.0);
    match estilo {
        // Palabras
        3 => {
            let [a, b, c] = idioma::hora_dicha(t.hora, t.minuto);
            p.texto(22.0, 30.0, IZQ, &a, 17.0, suave, 250.0);
            p.texto_en(22.0, 68.0, IZQ, &b, titular(38.0 * p.cabe(&b, 38.0, 258.0)), acento(), 262.0);
            p.texto_en(22.0, 108.0, IZQ, &c, fuerte(24.0), tinta(), 262.0);
        }
        // Fichas
        4 => {
            for (i, v) in cifras.iter().enumerate() {
                let x = 18.0 + 64.0 * i as f32 + if i > 1 { 12.0 } else { 0.0 };
                p.barra(x, 16.0, 58.0, 86.0, 12.0, capa(2));
                p.barra(x, 16.0, 58.0, 43.0, 12.0, capa(3));
                p.barra(x, 47.0, 58.0, 12.0, 0.0, capa(3));
                p.texto_en(x + 29.0, 59.0, C, &v.to_string(), titular(50.0), if i < 2 { acento() } else { tinta() }, 60.0);
                p.barra(x, 58.0, 58.0, 2.2, 0.0, capa(0));
                for q in [x - 1.0, x + 55.0] {
                    p.barra(q, 54.0, 4.0, 10.0, 2.0, capa(0));
                }
            }
        }
        // Anillos
        5 => {
            for (r, v, c) in [(60.0, de_minuto, acento()), (48.0, de_hora, segundo())] {
                g.circle_stroke(p.en(72.0, 72.0), r * p.k, Stroke::new(7.0 * p.k, blanco(26)));
                if v > 0.004 {
                    p.arco((72.0, 72.0), r, 0.0, v, 7.0, c);
                    for v in [0.0, v] {
                        g.circle_filled(p.polar((72.0, 72.0), r, v), 3.5 * p.k, c);
                    }
                }
            }
            p.texto_en(72.0, 68.0, C, &hhmm, fuerte(21.0), tinta(), 80.0);
            p.texto(72.0, 87.0, C, &format!("{} {}", idioma::dias()[t.semana], t.dia), 11.0, suave, 70.0);
        }
        // Matriz
        6 => {
            let (paso, r) = (9.6, 3.5);
            for (i, v) in cifras.iter().enumerate() {
                let x = 26.0 + (i as f32 * 6.0 + if i > 1 { 2.0 } else { 0.0 }) * paso;
                for (y, fila) in PUNTOS[*v as usize].iter().enumerate() {
                    for k in 0..5 {
                        let si = fila >> (4 - k) & 1 == 1;
                        p.punto(x + k as f32 * paso, 24.0 + y as f32 * paso, r, if !si { blanco(16) } else if i < 2 { acento() } else { tinta() });
                    }
                }
            }
            for y in [2.0, 4.0] {
                p.punto(26.0 + 12.0 * paso, 24.0 + y * paso, r, segundo());
            }
            p.texto(150.0, 104.0, C, &fecha, 12.5, suave, 270.0);
        }
        // Números
        7 => {
            let o = (100.0, 100.0);
            for i in 0..60 {
                let grande = i % 5 == 0;
                g.line_segment([p.polar(o, if grande { 84.0 } else { 87.0 }, i as f32 / 60.0), p.polar(o, 91.0, i as f32 / 60.0)], Stroke::new(if grande { 2.2 } else { 1.0 } * p.k, blanco(if grande { 170 } else { 70 })));
            }
            for i in 1..=12 {
                let q = p.polar(o, 70.0, i as f32 / 12.0) / p.k;
                p.texto_en(q.x, q.y, C, &i.to_string(), fuerte(16.0), if i % 3 == 0 { tinta() } else { suave }, 30.0);
            }
            p.texto(100.0, 138.0, C, &format!("{} {}", idioma::dias()[t.semana], t.dia), 11.5, segundo(), 60.0);
            for (v, l, ancho, c) in [(de_hora, 44.0, 6.0, tinta()), (de_minuto, 64.0, 4.0, acento())] {
                let (a, b) = (p.polar(o, -10.0, v), p.polar(o, l, v));
                g.line_segment([a, b], Stroke::new(ancho * p.k, c));
                for q in [a, b] {
                    g.circle_filled(q, ancho / 2.0 * p.k, c);
                }
            }
            p.punto(100.0, 100.0, 5.5, tinta());
        }
        // Línea
        8 => {
            p.texto_en(20.0, 28.0, IZQ, &hhmm, titular(27.0), acento(), 120.0);
            g.line_segment([p.en(124.0, 16.0), p.en(124.0, 40.0)], Stroke::new(1.5 * p.k, blanco(60)));
            p.texto(138.0, 28.0, IZQ, &format!("{} {}", idioma::dias()[t.semana], idioma::dia_y_mes(t.dia, idioma::meses_largo()[t.mes as usize - 1])), 13.5, suave, 150.0);
        }
        // Gigante
        9 => {
            p.texto_en(210.0, 76.0, C, &hhmm, titular(112.0 * p.cabe("00:00", 112.0, 404.0)), tinta(), 900.0);
            p.texto_en(210.0, 152.0, C, &fecha, fuerte(19.0), acento(), 400.0);
        }
        // Panorama: de lado a lado, con la fecha arriba para que la figura del fondo pueda taparlo por abajo.
        15 => {
            let dia: String = idioma::dias_largo()[t.semana].to_uppercase().chars().flat_map(|c| [c, '\u{2009}']).collect();
            p.texto_en(310.0, 14.0, C, &format!("{dia}  ·  {}", idioma::dia_y_mes(t.dia, idioma::meses_largo()[t.mes as usize - 1]).to_uppercase()), fuerte(15.0), tinta(), 600.0);
            let tam = 190.0 * p.cabe("00:00", 190.0, 600.0);
            // Como en la torre: hasta un tamaño, y de ahí se estira.
            let hecha = tam.min(320.0 / p.k);
            let (o, estira) = (p.en(310.0, 98.0), tam / hecha);
            rehacer(p.ui, p.ui.painter(), || p.texto_en(310.0, 98.0, C, &hhmm, titular(hecha), Color32::WHITE, 1600.0), |q| {
                q.pos = o + (q.pos - o) * estira;
                if q.color.r() > 0 {
                    q.color = mezcla(tinta(), mezcla(tinta(), acento(), 0.55), (q.pos.y - o.y) / (tam * 0.72 * p.k) + 0.5).gamma_multiply(q.color.a() as f32 / 255.0);
                }
            });
        }
        // Día
        10 => {
            let v = (t.hora * 60 + t.minuto) as f32 / 1440.0;
            p.texto_en(18.0, 32.0, IZQ, &hhmm, titular(32.0), tinta(), 160.0);
            p.texto(282.0, 24.0, DER, idioma::dias_largo()[t.semana], 13.0, segundo(), 120.0);
            p.texto(282.0, 42.0, DER, &crate::frase!("{:.0} % del día", v * 100.0), 11.5, suave, 120.0);
            for i in 0..24 {
                let (x, lleno) = (18.0 + 11.0 * i as f32, (v * 24.0 - i as f32).clamp(0.0, 1.0));
                p.barra(x, 64.0, 8.5, 22.0, 3.0, blanco(26));
                if lleno > 0.05 {
                    p.barra(x, 64.0 + 22.0 * (1.0 - lleno), 8.5, 22.0 * lleno, 3.0, mezcla(segundo(), acento(), i as f32 / 23.0));
                }
            }
            for (i, q) in ["0", "6", "12", "18"].iter().enumerate() {
                p.texto(22.0 + 66.0 * i as f32, 98.0, C, q, 9.5, suave, 30.0);
            }
        }
        // Segundos
        11 => {
            h.luego = h.luego.map(|l| Duration::from_millis(l.as_millis() as u64 % 1000 + 5));
            for i in 0..60 {
                let si = i <= t.segundo;
                g.line_segment([p.polar((72.0, 72.0), 55.0, i as f32 / 60.0), p.polar((72.0, 72.0), 63.0, i as f32 / 60.0)], Stroke::new(2.6 * p.k, if si { mezcla(segundo(), acento(), i as f32 / 59.0) } else { blanco(30) }));
            }
            p.texto_en(72.0, 64.0, C, &hhmm, titular(27.0), tinta(), 100.0);
            p.texto_en(72.0, 90.0, C, &format!("{:02}", t.segundo), fuerte(16.0), acento(), 60.0);
        }
        // Órbita
        12 => {
            let o = (72.0, 72.0);
            for (r, v, q, c) in [(58.0, de_minuto, 7.0, acento()), (39.0, de_hora, 9.0, segundo())] {
                g.circle_stroke(p.en(o.0, o.1), r * p.k, Stroke::new(1.4 * p.k, blanco(54)));
                // La estela que deja.
                for i in 1..14 {
                    let c = c.gamma_multiply(0.5 * (1.0 - i as f32 / 14.0));
                    g.circle_filled(p.polar(o, r, v - 0.009 * i as f32), q * (0.72 - 0.035 * i as f32) * p.k, c);
                }
                g.circle_filled(p.polar(o, r, v), q * p.k, c);
            }
            p.punto(72.0, 72.0, 15.0, blanco(24));
            p.texto_en(72.0, 72.0, C, &t.hora.to_string(), fuerte(15.0), tinta(), 30.0);
        }
        // Torre: la hora sobre los minutos, tan grande como quepa.
        14 => {
            let (centros, abajo) = ([96.0, 268.0], 384.0);
            // Las cifras se hacen hasta un tamaño y de ahí se estiran: más grandes, solo gastarían memoria.
            let tam = 216.0f32.min(320.0 / p.k);
            let estira = 216.0 / tam;
            for (y, v, (de, a)) in [(centros[0], t.hora, (tinta(), mezcla(tinta(), acento(), 0.75))), (centros[1], t.minuto, (acento(), mezcla(acento(), segundo(), 0.85)))] {
                let o = p.en(200.0, y);
                rehacer(p.ui, p.ui.painter(), || p.texto_en(200.0, y, C, &format!("{v:02}"), titular(tam), Color32::WHITE, 900.0), |q| {
                    q.pos = o + (q.pos - o) * estira;
                    // La sombra es negra y se queda como está.
                    if q.color.r() > 0 {
                        q.color = mezcla(de, a, (q.pos.y - o.y) / (154.0 * p.k) + 0.5).gamma_multiply(q.color.a() as f32 / 255.0);
                    }
                });
            }
            let dia: String = idioma::dias_largo()[t.semana].to_uppercase().chars().flat_map(|c| [c, '\u{2009}']).collect();
            p.texto_en(200.0, abajo, C, &format!("{dia}  ·  {}", idioma::dia_y_mes(t.dia, idioma::meses_largo()[t.mes as usize - 1]).to_uppercase()), fuerte(14.0), tinta(), 390.0);
        }
        // Binario
        _ => {
            for (i, v) in cifras.iter().enumerate() {
                let x = 45.0 + 58.0 * i as f32 + if i > 1 { 34.0 } else { 0.0 };
                for b in 0..4 {
                    // La primera de las horas solo llega a 2, y la de los minutos, a 5.
                    if (i == 0 && b > 1) || (i == 2 && b > 2) {
                        continue;
                    }
                    let si = v >> b & 1 == 1;
                    p.punto(x, 82.0 - 21.0 * b as f32, 7.6, if si { if i < 2 { acento() } else { segundo() } } else { blanco(24) });
                }
                p.texto(x, 102.0, C, &v.to_string(), 11.0, suave, 24.0);
            }
        }
    }
}

// ---------------------------------------------------------------- música

/// Una tarjeta vista de lado. Con el ratón encima se vuelve hacia él.
pub(super) fn inclinada(p: &Pincel, m: Option<&Musica>, foto: Option<&TextureHandle>, parte: f32, d: &mut super::dibujo::Datos) {
    let ctx = p.ui.ctx();
    let c = p.en(200.0, 112.0);
    let raton = ctx.input(|i| i.pointer.latest_pos()).filter(|_| p.ui.rect_contains_pointer(p.caja(0.0, 0.0, 400.0, 230.0)));
    // Giros de lado y de arriba abajo, en grados.
    let quiere = raton.map_or((-19.0, 7.0), |q| ((q.x - c.x) / (200.0 * p.k) * 13.0, -(q.y - c.y) / (115.0 * p.k) * 9.0));
    let id = egui::Id::new(("inclinada", ctx.viewport_id()));
    let va = |n: u8, v: f32| ctx.animate_value_with_time(id.with(n), v, 0.22).to_radians();
    let ((sy, cy), (sx, cx)) = (va(0, quiere.0).sin_cos(), va(1, quiere.1).sin_cos());
    let (sz, cz) = va(2, if raton.is_some() { 0.0 } else { -4.0 }).sin_cos();
    let lejos = 720.0 * p.k;
    let en = |q: Pos2| {
        let q = q - c;
        let (x, y) = (q.x * cz - q.y * sz, q.x * sz + q.y * cz);
        let (x, z) = (x * cy, x * sy);
        let (y, z) = (y * cx - z * sx, y * sx + z * cx);
        c + vec2(x, y) * (lejos / (lejos + z))
    };
    let botones = [(tablero::Orden::Anterior, 196.0), (tablero::Orden::Pausa, 236.0), (tablero::Orden::Siguiente, 276.0)];
    // Se pulsa donde se ve.
    let pulsa = botones.map(|(o, x)| (o, x, m.map(|_| p.boton("inclinada", x as usize, en(p.en(x + 10.0, 154.0)), 17.0))));
    let g = p.ui.painter();
    let q = p.con_sombra(false);
    rehacer(
        p.ui,
        g,
        || {
            let todo = p.caja(40.0, 36.0, 320.0, 152.0);
            let r = p.radio(22.0);
            for (baja, sale, a) in [(16.0, 4.0, 90), (6.0, 1.0, 70)] {
                g.add(egui::epaint::RectShape::filled(todo.translate(vec2(0.0, baja * p.k)).expand(sale * p.k), r, Color32::from_black_alpha(a)).with_blur_width(2.0 * baja * p.k));
            }
            g.rect_filled(todo, r, capa(0));
            // Un reflejo que cruza la tarjeta.
            let luz = |x: f32, ancho: f32, a: u8| {
                g.add(Shape::convex_polygon(vec![p.en(x + 44.0, 37.0), p.en(x + 44.0 + ancho, 37.0), p.en(x + ancho, 187.0), p.en(x, 187.0)], Color32::from_rgba_premultiplied(a, a, a, a), Stroke::NONE));
            };
            luz(216.0, 46.0, 9);
            luz(272.0, 14.0, 13);
            g.rect_stroke(todo, r, Stroke::new((1.0 * p.k).max(1.0), Color32::from_rgba_premultiplied(52, 52, 52, 52)), egui::StrokeKind::Inside);
            q.foto(foto, p.caja(53.0, 49.0, 126.0, 126.0), 14.0);
            let Some(m) = m else {
                q.texto_en(196.0, 98.0, IZQ, crate::di("No suena nada"), fuerte(16.0), tinta(), 150.0);
                q.texto(196.0, 121.0, IZQ, crate::di("Pon algo de música"), 12.5, tinta_suave(), 150.0);
                return;
            };
            q.texto_en(196.0, 66.0, IZQ, &m.titulo, fuerte(17.0), tinta(), 150.0);
            q.texto(196.0, 88.0, IZQ, &m.artista, 13.0, tinta_suave(), 150.0);
            if m.dura > 1.0 {
                let hora = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
                tablero::barra(g, p.caja(196.0, 107.0, 148.0, 4.0), parte, acento());
                q.texto(196.0, 123.0, IZQ, &hora(m.segundo()), 10.5, tinta_suave(), 60.0);
                q.texto(344.0, 123.0, DER, &hora(m.dura), 10.5, tinta_suave(), 60.0);
            }
            for (o, x, b) in &pulsa {
                let c = p.en(*x + 10.0, 154.0);
                let encima = b.as_ref().is_some_and(|b| b.hovered());
                if matches!(o, tablero::Orden::Pausa) {
                    g.circle_filled(c, 16.0 * p.k, blanco(if encima { 22 } else { 8 }));
                } else if encima {
                    g.circle_filled(c, 15.0 * p.k, blanco(10));
                }
                tablero::boton_de_musica(g, c, *o, m.sonando, p.k);
            }
        },
        |v| v.pos = en(v.pos),
    );
    if let Some((o, ..)) = pulsa.iter().find(|q| q.2.as_ref().is_some_and(|b| b.clicked())) {
        d.tablero.mandar(*o);
    }
}

pub(super) fn musica(p: &Pincel, estilo: usize, m: &Musica, foto: Option<&TextureHandle>, d: &mut super::dibujo::Datos, h: &mut Hecho) {
    let parte = if m.dura > 1.0 { (m.segundo() / m.dura) as f32 } else { 0.0 }.clamp(0.0, 1.0);
    let g = p.ui.painter();
    match estilo {
        // Cápsula
        5 => {
            p.foto(foto, p.caja(9.0, 9.0, 46.0, 46.0), 23.0);
            g.circle_stroke(p.en(32.0, 32.0), 25.5 * p.k, Stroke::new(2.6 * p.k, blanco(30)));
            if parte > 0.004 {
                p.arco((32.0, 32.0), 25.5, 0.0, parte, 2.6, acento());
            }
            p.texto_en(68.0, 23.0, IZQ, &m.titulo, fuerte(13.5), tinta(), 122.0);
            p.texto(68.0, 41.0, IZQ, &m.artista, 11.5, tinta_suave(), 122.0);
            mandos(p, m, d, 210.0, 32.0, 32.0);
        }
        // Cartel: la portada llena el fondo.
        6 => {
            let todo = p.caja(0.0, 0.0, 300.0, 150.0);
            if let Some(t) = foto {
                egui::Image::new(t).uv(Rect::from_min_max(pos2(0.0, 0.25), pos2(1.0, 0.75))).corner_radius(p.radio(24.0)).paint_at(p.ui, todo);
            }
            g.rect_filled(todo, p.radio(24.0), Color32::from_black_alpha(if foto.is_some() { 128 } else { 60 }));
            p.texto_en(20.0, 44.0, IZQ, &m.titulo, fuerte(23.0), Color32::WHITE, 260.0);
            p.texto(20.0, 70.0, IZQ, &m.artista, 14.0, Color32::from_white_alpha(205), 260.0);
            crate::tema::a_oscuras(true, || {
                mandos(p, m, d, 34.0, 107.0, 38.0);
                if m.dura > 1.0 {
                    let hora = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
                    p.texto(280.0, 107.0, DER, &format!("{} / {}", hora(m.segundo()), hora(m.dura)), 11.5, Color32::from_white_alpha(205), 100.0);
                    tablero::barra(g, p.caja(20.0, 131.0, 260.0, 3.5), parte, acento());
                }
            });
        }
        // Aro
        7 => {
            p.foto(foto, p.caja(38.0, 16.0, 124.0, 124.0), 62.0);
            let o = (100.0, 78.0);
            g.circle_stroke(p.en(o.0, o.1), 68.0 * p.k, Stroke::new(4.0 * p.k, blanco(30)));
            if parte > 0.003 {
                p.arco(o, 68.0, 0.0, parte, 4.0, acento());
                g.circle_filled(p.polar(o, 68.0, parte), 5.0 * p.k, acento());
            }
            p.texto_en(100.0, 164.0, C, &m.titulo, fuerte(14.0), tinta(), 180.0);
            p.texto(100.0, 182.0, C, &m.artista, 11.5, tinta_suave(), 180.0);
            // Al pulsar la portada se para o sigue.
            punteo(p, m, d, (100.0, 78.0), 26.0);
        }
        9 => inclinada(p, Some(m), foto, parte, d),
        // Corte: la portada acaba en la curva del logo de Vorz.
        10 => {
            crate::pluma::portada(g, p.caja(0.0, 0.0, 154.0, 140.0), 24.0 * p.k, 40.0 * p.k, foto);
            if foto.is_none() {
                crate::pluma::ave(g, p.en(60.0, 70.0), 74.0 * p.k, Color32::WHITE);
            }
            p.texto_en(168.0, 30.0, IZQ, &m.titulo, fuerte(15.0), tinta(), 122.0);
            p.texto(168.0, 50.0, IZQ, &m.artista, 12.0, tinta_suave(), 122.0);
            for (i, (o, x)) in [(tablero::Orden::Anterior, 304.0), (tablero::Orden::Pausa, 339.0), (tablero::Orden::Siguiente, 374.0)].into_iter().enumerate() {
                let c = p.en(x, 40.0);
                let r = p.boton("mando", i, c, if i == 1 { 19.0 } else { 15.0 });
                if i == 1 {
                    let (n, lado) = ((13.0 * p.k) as u8, Rect::from_center_size(c, vec2(38.0, 38.0) * p.k));
                    let forma = egui::CornerRadius { ne: crate::pluma::punta_de(n), ..egui::CornerRadius::same(n) };
                    // Al revés que el resto: claro sobre oscuro, y al revés en el modo claro.
                    g.rect_filled(lado, forma, if r.hovered() { acento() } else { tinta() });
                    let claro = crate::tema::claro();
                    if claro {
                        crate::tema::a_oscuras(true, || tablero::boton_de_musica(g, c, o, m.sonando, p.k));
                    } else {
                        crate::tema::sobre_vidrio(true, || tablero::boton_de_musica(g, c, o, m.sonando, p.k));
                    }
                } else {
                    if r.hovered() {
                        g.circle_filled(c, 15.0 * p.k, blanco(30));
                    }
                    tablero::boton_de_musica(g, c, o, m.sonando, p.k);
                }
                if r.clicked() {
                    d.tablero.mandar(o);
                }
            }
            super::dibujo::onda_en(p, &m.clave(), parte, (148.0, 86.0, 234.0));
            if m.dura > 1.0 {
                let hora = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
                p.texto(148.0, 121.0, IZQ, &hora(m.segundo()), 11.0, tinta_suave(), 60.0);
                p.texto(382.0, 121.0, DER, &hora(m.dura), 11.0, tinta_suave(), 60.0);
            }
        }
        // Ecualizador
        _ => {
            p.foto(foto, p.caja(14.0, 14.0, 54.0, 54.0), 11.0);
            p.texto_en(80.0, 31.0, IZQ, &m.titulo, fuerte(14.0), tinta(), 118.0);
            p.texto(80.0, 50.0, IZQ, &m.artista, 12.0, tinta_suave(), 118.0);
            mandos(p, m, d, 214.0, 41.0, 32.0);
            let v = if m.sonando { alturas(h) } else { [0.0; oido::BANDAS] };
            for (i, v) in repartir(&v, 32).into_iter().enumerate() {
                let (x, alto) = (15.0 + 8.5 * i as f32, 4.0 + 34.0 * v);
                let pasado = (i as f32 + 0.5) / 32.0 <= parte;
                p.barra(x, 117.0 - alto, 5.6, alto, 2.8, if pasado { acento() } else { mezcla(acento(), blanco(60), 0.72) });
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_hora_se_dice_bien() {
        let d = |h, m| idioma::hora_dicha(h, m).join(" ");
        assert_eq!(d(13, 0), "Es la una en punto");
        assert_eq!(d(0, 15), "Son las doce y cuarto");
        assert_eq!(d(22, 30), "Son las diez y media");
        assert_eq!(d(9, 1), "Son las nueve y uno");
        assert_eq!(d(7, 40), "Son las siete y cuarenta");
        assert_eq!(d(3, 59), "Son las tres y cincuenta y nueve");
        // Todas caben en los nombres que hay.
        (0..24).for_each(|h| (0..60).for_each(|m| assert!(!idioma::hora_dicha(h, m)[1].is_empty())));
    }
}
