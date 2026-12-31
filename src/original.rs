//! Los iconos de la bandeja en el diseño original, trazados a mano.

use eframe::egui::{self, pos2, vec2, Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind};

use crate::{arco, blanco, vivo, AMBAR, K, ROJO, VERDE};

pub fn wifi(p: &Painter, c: egui::Pos2, senal: Option<u8>, hay: bool, tono: Color32) {
    let nivel = match senal {
        Some(q) => 1 + (q >= 34) as u8 + (q >= 67) as u8,
        None => 0,
    };
    let punta = pos2(c.x, c.y + 7.5 * K);
    let apagado = blanco(46);
    let ang = 0.82f32;
    for (i, r) in [6.0f32, 11.0, 16.0].iter().enumerate() {
        let col = if (i as u8) < nivel { tono } else { apagado };
        arco(p, punta, *r * K, -ang, ang, Stroke::new(1.7f32, col));
    }
    p.circle_filled(punta, 1.8, if nivel > 0 { tono } else { apagado });
    if senal.is_none() && hay {
        p.line_segment([c + vec2(-9.0, -8.0) * K, c + vec2(9.0, 9.0) * K], Stroke::new(1.7f32, vivo(ROJO)));
    }
}

pub fn volumen(p: &Painter, c: egui::Pos2, vol: f32, mudo: bool, tono: Color32) {
    let o = c + vec2(-4.0, 0.0) * K;
    p.rect_filled(Rect::from_min_max(o + vec2(-6.0, -3.6) * K, o + vec2(-1.5, 3.6) * K), CornerRadius::same(1), tono);
    p.add(egui::Shape::convex_polygon(
        vec![o + vec2(-2.0, -3.6) * K, o + vec2(3.5, -8.0) * K, o + vec2(3.5, 8.0) * K, o + vec2(-2.0, 3.6) * K],
        tono,
        Stroke::NONE,
    ));
    let centro = o + vec2(3.0, 0.0) * K;
    if mudo {
        let x = c + vec2(8.0, 0.0) * K;
        p.line_segment([x + vec2(-4.0, -4.0) * K, x + vec2(4.0, 4.0) * K], Stroke::new(1.7f32, vivo(ROJO)));
        p.line_segment([x + vec2(-4.0, 4.0) * K, x + vec2(4.0, -4.0) * K], Stroke::new(1.7f32, vivo(ROJO)));
    } else {
        let apagado = blanco(46);
        for (r, umbral) in [(5.5f32, 0.02f32), (9.5, 0.36), (13.5, 0.7)] {
            let col = if vol >= umbral { tono } else { apagado };
            let pts: Vec<egui::Pos2> = (0..=12)
                .map(|k| {
                    let a = -0.85 + 1.7 * k as f32 / 12.0;
                    pos2(centro.x + r * K * a.cos(), centro.y + r * K * a.sin())
                })
                .collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.7f32, col)));
        }
    }
}

/// Todo en píxeles enteros: es tan pequeña que a medio píxel se deshace.
pub fn bateria(p: &Painter, c: egui::Pos2, carga: u8, cargando: bool, tono: Color32) {
    let ppp = p.ctx().pixels_per_point();
    let px = |v: f32| (v * ppp).round().max(1.0) / ppp;
    let en = |q: egui::Pos2| (q * ppp).round() / ppp;
    let raya = px(1.0);
    let cuerpo = Rect::from_min_size(en(c - vec2(8.0, 4.0)), vec2(px(14.0), px(8.0)));
    p.rect_stroke(cuerpo, CornerRadius::same(2), Stroke::new(raya, tono), StrokeKind::Inside);
    let punta = Rect::from_min_size(pos2(cuerpo.right(), en(cuerpo.center() - vec2(0.0, 2.0)).y), vec2(px(1.6), px(4.0)));
    p.rect_filled(punta, CornerRadius::same(1), tono);
    let col = if cargando {
        vivo(VERDE)
    } else if carga <= 15 {
        vivo(ROJO)
    } else if carga <= 30 {
        vivo(AMBAR)
    } else {
        tono
    };
    let lleno = cuerpo.shrink(raya + px(1.0));
    // Cargando va entera de verde, con el rayo encima: con poca carga, si no, no se vería.
    let ancho = if cargando { lleno.width() } else { px((lleno.width() * carga as f32 / 100.0).max(1.5)) };
    p.rect_filled(Rect::from_min_size(lleno.min, vec2(ancho, lleno.height())), CornerRadius::ZERO, col);
    if cargando {
        let b = cuerpo.center();
        let rayo = |k: f32, tono: Color32| {
            for t in [[(1.4, -6.0), (-3.6, 0.9), (0.6, 0.9)], [(-1.4, 6.0), (3.6, -0.9), (-0.6, -0.9)]] {
                p.add(egui::Shape::convex_polygon(t.map(|(x, y)| b + vec2(x, y)).to_vec(), tono, Stroke::new(k, tono)));
            }
        };
        rayo(1.9, crate::tono::capa(0));
        rayo(0.0, tono);
    }
}
