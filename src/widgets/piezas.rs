//! La fecha, y las horas y los minutos sueltos, para colocarlos cada uno donde se quiera.

use super::dibujo::{Ahora, Pincel};
use super::mas::{mezcla, rehacer};
use super::Letra;
use crate::tono::{acento, capa, segundo, sobre_acento};
use crate::{blanco, dias_del_mes, fuerte, tinta, tinta_suave, titular, idioma};
use eframe::egui::{epaint::TextShape, pos2, vec2, Align2, Color32, CornerRadius, Pos2, Rect, Shape, Stroke, Vec2};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

const C: Align2 = Align2::CENTER_CENTER;
const IZQ: Align2 = Align2::LEFT_CENTER;
const DER: Align2 = Align2::RIGHT_CENTER;

impl Pincel<'_> {
    /// Un rótulo centrado por lo que se ve de él, sea cual sea la letra. `color`: el de cada altura, de 0 (arriba) a 1.
    /// Con `solo`, no se pinta nada fuera de ahí.
    fn grande(&self, (x, y): (f32, f32), t: &str, tam: f32, color: impl Fn(f32) -> Color32, solo: Option<Rect>, de_pie: bool) {
        // Las cifras se hacen hasta un tamaño y de ahí se estiran: más grandes, solo gastarían memoria.
        let hecha = tam.min(320.0 / self.k);
        let (o, estira) = (self.en(x, y), tam / hecha);
        let l = self.ui.painter().layout_no_wrap(t.into(), self.letra_de(titular(hecha)), Color32::WHITE);
        let (centro, alto) = (l.mesh_bounds.center().to_vec2(), l.mesh_bounds.height() * estira);
        let g = solo.map_or(self.ui.painter().clone(), |r| self.ui.painter().with_clip_rect(r));
        let abajo = vec2(0.0, (1.5 * self.k).max(1.0));
        for (mas, sombra) in [(abajo, true), (Vec2::ZERO, false)] {
            if sombra && !self.sombra {
                continue;
            }
            let l = l.clone();
            rehacer(self.ui, &g, || {
                self.ui.painter().add(Shape::galley(o - centro, l, Color32::WHITE));
            }, |q| {
                let v = (q.pos - o) * estira;
                let tono = if sombra { Color32::from_black_alpha(130) } else { color(v.y / alto + 0.5) };
                q.color = tono.gamma_multiply(q.color.a() as f32 / 255.0);
                q.pos = o + mas + if de_pie { vec2(v.y, -v.x) } else { v };
            });
        }
    }

    /// Lo más grande que puede ir `t` en ese sitio.
    fn que_quepa(&self, t: &str, (ancho, alto): (f32, f32)) -> f32 {
        // Una mayúscula ocupa unas siete décimas de lo que mide la letra.
        let tam = alto / 0.72;
        tam * self.cabe(t, tam, ancho)
    }

    /// Lo mismo, pero solo el borde de cada letra.
    #[allow(clippy::too_many_arguments)]
    fn contorno(&self, (x, y): (f32, f32), t: &str, tam: f32, ancho: f32, color: Color32, solo: Option<Rect>) {
        let g = solo.map_or(self.ui.painter().clone(), |r| self.ui.painter().with_clip_rect(r));
        let l = self.propia.unwrap_or(Letra::Vorz);
        let Some(v) = l.trazos(t).or_else(|| Letra::Vorz.trazos(t)) else { return };
        let mut r = Rect::NOTHING;
        v.iter().flatten().for_each(|q| r.extend_with(*q));
        let o = self.en(x, y);
        let sombra = self.sombra.then_some((vec2(0.0, 1.2 * self.k), Color32::from_black_alpha(110), 1.6));
        for (mas, c, de_mas) in sombra.into_iter().chain([(Vec2::ZERO, color, 0.0)]) {
            for l in &v {
                let l = l.iter().map(|q| o + mas + (*q - r.center()) * tam * self.k).collect();
                g.add(Shape::closed_line(l, Stroke::new((ancho + de_mas) * self.k, c)));
            }
        }
    }

    /// Letras alrededor de un centro. `en`: dónde cae la mitad, de 0 (arriba) a 1. `dentro`: se leen desde abajo.
    fn alrededor(&self, (x, y): (f32, f32), radio: f32, en: f32, dentro: bool, t: &str, tam: f32, c: Color32) {
        let g = self.ui.painter();
        let v: Vec<_> = t.chars().map(|q| g.layout_no_wrap(q.into(), self.letra_de(fuerte(tam)), c)).collect();
        let aire = 1.4 * self.k;
        let largo: f32 = v.iter().map(|l| l.size().x + aire).sum();
        let (r, lado) = (radio * self.k, if dentro { -1.0 } else { 1.0 });
        let mut a = en * TAU - FRAC_PI_2 - lado * largo / r / 2.0;
        for l in v {
            let mitad = (l.size().x + aire) / r / 2.0;
            a += lado * mitad;
            let gira = a + lado * FRAC_PI_2;
            let (s, k) = gira.sin_cos();
            let m = l.size() / 2.0;
            let p = self.en(x, y) + vec2(a.cos(), a.sin()) * r - vec2(m.x * k - m.y * s, m.x * s + m.y * k);
            let pone = |p: Pos2, c: Color32| g.add(TextShape::new(p, l.clone(), c).with_override_text_color(c).with_angle(gira));
            if self.sombra {
                pone(p + vec2(0.0, 1.2 * self.k), Color32::from_black_alpha(130));
            }
            pone(p, c);
            a += lado * mitad;
        }
    }
}

/// Las horas o los minutos, sueltos. Con el mismo estilo, los dos hacen juego.
pub(super) fn suelta(p: &Pincel, estilo: usize, t: &Ahora, minutos: bool) {
    let v = if minutos { t.minuto } else { t.hora };
    let n = format!("{v:02}");
    let (arriba, abajo) = if minutos { (acento(), segundo()) } else { (tinta(), acento()) };
    let (c, o) = (if minutos { acento() } else { tinta() }, (160.0, 75.0));
    let tam = p.que_quepa("00", (308.0, 136.0));
    let degradado = |v: f32| mezcla(arriba, abajo, v * 0.8);
    match estilo {
        // Contorno
        1 => p.contorno(o, &n, tam * 0.97, 3.0, c, None),
        // Relleno: se va llenando con lo que lleva la hora, o el día.
        2 => {
            let parte = if minutos { v as f32 / 60.0 } else { (t.hora * 60 + t.minuto) as f32 / 1440.0 };
            let alto = tam * 0.72;
            let y = o.1 + alto * (0.5 - parte);
            p.grande(o, &n, tam, |_| blanco(62), None, false);
            p.grande(o, &n, tam, |v| mezcla(arriba, abajo, v), Some(p.caja(0.0, y, 320.0, 150.0 - y)), false);
        }
        // Franjas: enteras por arriba y cada vez más finas hacia abajo.
        3 => {
            let alto = tam * 0.76;
            let y = o.1 - alto / 2.0;
            p.grande(o, &n, tam, degradado, Some(p.caja(0.0, 0.0, 320.0, y + alto * 0.42)), false);
            for i in 0..5 {
                let de = 0.455 + 0.112 * i as f32;
                p.grande(o, &n, tam, degradado, Some(p.caja(0.0, y + alto * de, 320.0, alto * (0.080 - 0.011 * i as f32))), false);
            }
        }
        // Eco: el borde se repite por detrás, cada vez más tenue.
        4 => {
            let tam = tam * 0.86;
            for i in (1..=3).rev() {
                let d = 7.0 * i as f32;
                p.contorno((o.0 - 11.0 + d, o.1 - 10.0 + d), &n, tam, 1.8, mezcla(acento(), segundo(), i as f32 / 3.0).gamma_multiply(0.95 - 0.25 * i as f32), None);
            }
            p.grande((o.0 - 11.0, o.1 - 10.0), &n, tam, |_| c, None, false);
        }
        // Palabra
        5 => {
            let t = idioma::numero(if minutos { v } else { (v + 11) % 12 + 1 });
            let t = if t == "uno" && !minutos { "una".into() } else { t };
            // A lo ancho, sin pasarse de lo que mide la más larga de las cortas.
            p.grande((210.0, 35.0), &t, p.que_quepa(&t, (408.0, 44.0)), degradado, None, false);
        }
        // Grande
        _ => p.grande(o, &n, tam, degradado, None, false),
    }
}

/// Días desde el uno de enero del año uno, para restar fechas.
fn cuenta(a: i32, m: u32, d: u32) -> i64 {
    let b = a as i64 - 1;
    b * 365 + b / 4 - b / 100 + b / 400 + (1..m).map(|m| dias_del_mes(a, m) as i64).sum::<i64>() + d as i64
}

/// Por dónde va la luna, de 0 (nueva) a 1.
fn luna(a: i32, m: u32, d: u32) -> f32 {
    // Desde la nueva del 6 de enero de 2000, a las 18:14; se mira a mediodía.
    let dias = (cuenta(a, m, d) - cuenta(2000, 1, 6)) as f64 - 0.26;
    (dias / 29.530_588_853).rem_euclid(1.0) as f32
}

fn nombre_de_la_luna(v: f32) -> &'static str {
    // Las cuatro con nombre propio duran más o menos un día.
    const N: [(f32, &str); 8] = [
        (0.020, "Luna nueva"),
        (0.230, "Creciente"),
        (0.270, "Cuarto creciente"),
        (0.480, "Gibosa creciente"),
        (0.520, "Luna llena"),
        (0.730, "Gibosa menguante"),
        (0.770, "Cuarto menguante"),
        (0.980, "Menguante"),
    ];
    N.iter().find(|n| v < n.0).unwrap_or(&N[0]).1
}

/// `sur`: el sitio elegido para el tiempo está en ese hemisferio, donde la luna crece por el otro lado.
pub(super) fn fecha(p: &Pincel, estilo: usize, t: &Ahora, sur: bool) {
    let (dia, mes) = (idioma::dias_largo()[t.semana], idioma::meses_largo()[t.mes as usize - 1]);
    let (gdia, gmes) = (dia.to_uppercase(), mes.to_uppercase());
    let (dcorto, mcorto) = (idioma::dias()[t.semana], idioma::meses()[t.mes as usize - 1].to_uppercase());
    let n = t.dia.to_string();
    let suave = if p.sombra { tinta() } else { tinta_suave() };
    let g = p.ui.painter();
    let vivo = |v: f32| mezcla(tinta(), acento(), v * 0.8);
    match estilo {
        // Número
        1 => {
            p.grande((130.0, 82.0), &n, p.que_quepa("00", (244.0, 128.0)), |v| mezcla(acento(), segundo(), v * 0.85), None, false);
            p.texto_en(130.0, 168.0, C, &format!("{gdia}  ·  {gmes}"), fuerte(16.0), tinta(), 256.0);
        }
        // Renglón
        2 => {
            p.texto_en(18.0, 24.0, IZQ, &dcorto.to_uppercase(), titular(20.0), acento(), 90.0);
            p.texto_en(150.0, 24.0, C, &n, titular(24.0), tinta(), 70.0);
            p.texto_en(282.0, 24.0, DER, &mcorto, titular(20.0), segundo(), 90.0);
        }
        // Hoja
        3 => {
            p.barra(14.0, 14.0, 116.0, 32.0, 10.0, acento());
            p.barra(14.0, 34.0, 116.0, 12.0, 0.0, acento());
            p.con_sombra(false).texto_en(72.0, 30.0, C, &gmes, fuerte(12.5), sobre_acento(), 110.0);
            // De una pieza: sobre el cristal líquido es translúcida.
            let r = p.radio(10.0);
            g.rect_filled(p.caja(14.0, 46.0, 116.0, 92.0), CornerRadius { nw: 0, ne: 0, ..r }, capa(2));
            for x in [42.0, 102.0] {
                p.barra(x - 2.5, 7.0, 5.0, 15.0, 2.5, suave);
            }
            p.grande((72.0, 86.0), &n, p.que_quepa("00", (86.0, 44.0)), |_| tinta(), None, false);
            p.texto(72.0, 124.0, C, dia, 12.5, suave, 108.0);
        }
        // Semana
        4 => {
            p.texto_en(20.0, 24.0, IZQ, &idioma::mes_y_ano(mes, t.ano), fuerte(13.0), segundo(), 260.0);
            for i in 0..7 {
                let x = 33.0 + 39.0 * i as f32;
                let d = t.dia as i32 + i - t.semana as i32;
                let (antes, este) = (if t.mes == 1 { 31 } else { dias_del_mes(t.ano, t.mes - 1) as i32 }, dias_del_mes(t.ano, t.mes) as i32);
                let (d, fuera) = if d < 1 { (d + antes, true) } else if d > este { (d - este, true) } else { (d, false) };
                let hoy = i as usize == t.semana;
                if hoy {
                    p.barra(x - 17.0, 40.0, 34.0, 54.0, 14.0, acento());
                }
                let c = if hoy { sobre_acento() } else if fuera { suave.gamma_multiply(0.6) } else { tinta() };
                let q = p.con_sombra(p.sombra && !hoy);
                q.texto(x, 54.0, C, idioma::dias_corto()[i as usize], 10.5, if hoy { c } else { suave }, 32.0);
                q.texto_en(x, 76.0, C, &d.to_string(), fuerte(16.0), c, 32.0);
            }
        }
        // Frase
        5 => {
            p.texto(20.0, 26.0, IZQ, &crate::frase!("Hoy es {dia}"), 16.0, suave, 260.0);
            let v = idioma::numero(t.dia);
            p.texto_en(20.0, 62.0, IZQ, &v, titular(34.0 * p.cabe(&v, 34.0, 262.0)), acento(), 264.0);
            p.texto_en(20.0, 100.0, IZQ, &crate::frase!("de {mes}"), fuerte(20.0), tinta(), 260.0);
        }
        // Año: un punto por semana, y el mes en el que se está.
        6 => {
            let largo = cuenta(t.ano, 12, 31) - cuenta(t.ano, 1, 1) + 1;
            let va = cuenta(t.ano, t.mes, t.dia) - cuenta(t.ano, 1, 1) + 1;
            p.texto_en(20.0, 28.0, IZQ, &t.ano.to_string(), titular(24.0), tinta(), 130.0);
            p.texto(280.0, 20.0, DER, &crate::frase!("día {va} de {largo}"), 12.5, segundo(), 140.0);
            p.texto(280.0, 37.0, DER, &if va == largo { crate::di("hoy termina").into() } else { crate::frase!("quedan {}", largo - va) }, 11.5, suave, 140.0);
            let mut antes = 0.0;
            for m in 1..=12 {
                let d = dias_del_mes(t.ano, m) as f32;
                let x = 20.0 + 21.8 * (m - 1) as f32;
                let lleno = ((va as f32 - antes) / d).clamp(0.0, 1.0);
                antes += d;
                p.barra(x, 56.0, 19.4, 30.0, 6.0, blanco(26));
                if lleno > 0.02 {
                    let h = (30.0 * lleno).max(4.0);
                    p.barra(x, 86.0 - h, 19.4, h, 6.0f32.min(h / 2.0), mezcla(segundo(), acento(), m as f32 / 12.0));
                }
                let l = idioma::meses_largo()[m as usize - 1].chars().take(1).collect::<String>().to_uppercase();
                p.texto(x + 9.7, 98.0, C, &l, 10.0, if m == t.mes { tinta() } else { suave }, 20.0);
            }
        }
        // Columna: el día de la semana, de pie.
        7 => {
            p.grande((48.0, 150.0), &gdia, p.que_quepa(&gdia, (272.0, 58.0)), vivo, None, true);
            p.texto_en(48.0, 322.0, C, &n, titular(38.0 * p.cabe("00", 38.0, 88.0)), acento(), 94.0);
            p.texto_en(48.0, 354.0, C, &mcorto, fuerte(15.0), tinta(), 90.0);
        }
        // Luna
        8 => {
            let v = luna(t.ano, t.mes, t.dia);
            let (o, r) = (p.en(72.0, 56.0), 35.0 * p.k);
            g.circle_filled(o, r * 1.16, blanco(10));
            g.circle_filled(o, r, Color32::from_rgb(52, 56, 74));
            // Media vuelta por el borde encendido y la otra por la línea de sombra.
            let lado = if (v < 0.5) != sur { 1.0 } else { -1.0 };
            let ancho = (v * TAU).cos();
            let punto = |i: usize, x: f32| {
                let a = PI * i as f32 / 40.0;
                pos2(o.x + lado * r * a.sin() * x, o.y - r * a.cos())
            };
            let luz = Color32::from_rgb(244, 240, 222);
            for i in 1..38 {
                // De tira en tira, porque el conjunto no siempre es convexo, y montadas para que no se vea la unión.
                g.add(Shape::convex_polygon([(i, 1.0), (i + 1, 1.0), (i + 2, 1.0), (i + 2, ancho), (i + 1, ancho), (i, ancho)].map(|(i, x)| punto(i, x)).to_vec(), luz, Stroke::NONE));
            }
            for (x, y, q) in [(-0.30, -0.28, 0.20), (0.26, 0.10, 0.15), (-0.12, 0.42, 0.12), (0.34, -0.44, 0.09), (-0.52, 0.16, 0.09)] {
                g.circle_filled(o + vec2(x, y) * r, q * r, Color32::from_black_alpha(20));
            }
            p.texto_en(72.0, 107.0, C, crate::di(nombre_de_la_luna(v)), fuerte(12.5), tinta(), 136.0);
            p.texto(72.0, 125.0, C, &format!("{dcorto} {}", idioma::dia_y_mes(t.dia, mes)), 11.5, suave, 136.0);
        }
        // Sello
        9 => {
            let o = (100.0, 100.0);
            for (r, a) in [(94.0, 2.6), (64.0, 1.6)] {
                g.circle_stroke(p.en(o.0, o.1), r * p.k, Stroke::new(a * p.k, acento()));
            }
            p.alrededor(o, 79.0, 0.0, false, &gdia, 17.0, tinta());
            p.alrededor(o, 79.0, 0.5, true, &format!("{gmes} {}", t.ano), 14.0, tinta());
            for v in [0.25, 0.75] {
                let q = p.polar(o, 79.0, v);
                g.circle_filled(q, 3.2 * p.k, segundo());
            }
            p.grande(o, &n, p.que_quepa("00", (98.0, 60.0)), |v| mezcla(acento(), segundo(), v * 0.85), None, false);
        }
        // Día: el nombre y el mes junto al número, y la semana en puntos.
        11 => {
            let ancho = p.que_quepa("00", (58.0, 38.0));
            p.grande((46.0, 40.0), &n, ancho, |_| tinta(), None, false);
            p.texto_en(86.0, 30.0, IZQ, dia, fuerte(14.0), acento(), 98.0);
            p.texto(86.0, 50.0, IZQ, mes, 12.5, suave, 98.0);
            for i in 0..7 {
                let q = p.en(21.0 + 25.6 * i as f32, 79.0);
                if i == t.semana {
                    // El de hoy, el ojo abierto.
                    crate::pluma::ojo(g, q, vec2(1.0, 0.0), 19.0 * p.k, 1.0, acento());
                } else {
                    g.circle_filled(q, 2.6 * p.k, if i < t.semana { acento().gamma_multiply(0.55) } else { blanco(60) });
                }
            }
        }
        // Contorno: el número vacío, con el día por delante.
        10 => {
            let tam = p.que_quepa(&gdia, (290.0, 30.0));
            // El número deja libre el renglón del día.
            let aire = tam * 0.36 + 7.0;
            for r in [p.caja(0.0, 0.0, 300.0, 80.0 - aire), p.caja(0.0, 80.0 + aire, 300.0, 110.0 - aire)] {
                p.contorno((150.0, 80.0), &n, p.que_quepa("00", (280.0, 146.0)), 2.8, acento(), Some(r));
            }
            p.grande((150.0, 80.0), &gdia, tam, |_| tinta(), None, false);
            p.texto_en(150.0, 170.0, C, &format!("{gmes} {}", t.ano), fuerte(15.0), tinta(), 280.0);
        }
        // Cartel
        _ => {
            p.grande((210.0, 48.0), &gdia, p.que_quepa(&gdia, (408.0, 76.0)), vivo, None, false);
            p.texto_en(210.0, 118.0, C, &idioma::fecha_con_ano(t.dia, t.mes as usize, t.ano), fuerte(20.0), acento(), 408.0);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::dia_semana;

    #[test]
    fn la_luna_va_por_donde_debe() {
        // Nueva, llena y cuartos conocidos, con un día de margen.
        for (a, m, d, v) in [(2024, 4, 8, 0.0), (2025, 3, 14, 0.5), (2025, 9, 7, 0.5), (2026, 8, 12, 0.0), (2024, 12, 8, 0.25), (2024, 12, 22, 0.75)] {
            let q = luna(a, m, d);
            assert!((q - v + 0.5).rem_euclid(1.0) - 0.5 < 0.04 && (q - v + 0.5).rem_euclid(1.0) - 0.5 > -0.04, "{a}-{m}-{d}: {q}");
        }
        assert_eq!([0.0, 0.25, 0.5, 0.75, 0.99].map(nombre_de_la_luna), ["Luna nueva", "Cuarto creciente", "Luna llena", "Cuarto menguante", "Luna nueva"]);
    }

    #[test]
    fn cuenta_los_dias() {
        assert_eq!(cuenta(2024, 12, 31) - cuenta(2024, 1, 1) + 1, 366);
        assert_eq!(cuenta(2026, 1, 1) - cuenta(2025, 12, 31), 1);
        assert_eq!((idioma::numero(31), idioma::numero(30), idioma::numero(0), idioma::numero(42)), ("treinta y uno".into(), "treinta".into(), "cero".into(), "cuarenta y dos".into()));
        // La semana de la tabla y la del calendario son la misma.
        assert_eq!(cuenta(2026, 12, 31).rem_euclid(7) as u32, dia_semana(2026, 12, 31));
    }

    #[test]
    fn hay_bordes_en_cualquier_letra() {
        let v = Letra::Vorz.trazos("08").unwrap();
        // El cero son dos vueltas, y el ocho, tres.
        assert_eq!(v.len(), 5);
        for l in Letra::TODAS.into_iter().filter(|l| l.esta()) {
            assert!(l.trazos("31").is_some_and(|v| !v.is_empty()), "{l:?}");
        }
    }
}
