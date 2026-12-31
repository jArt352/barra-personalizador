//! La letra de la canción: cada palabra se enciende cuando se canta.

use super::dibujo::{Datos, Hecho, Pincel};
use super::estrofas::{self, Verso};
use super::Clase;
use crate::letra::{actual, cantado, Letra, Linea};
use crate::tono::acento;
use crate::{blanco, titular, tinta, tinta_suave};
use eframe::egui::{self, text::LayoutJob, vec2, Align, Align2, Color32, FontId, Galley, TextFormat};
use std::sync::Arc;
use std::time::Duration;

/// Lo que tarda una línea en ocupar su sitio.
pub(super) const PASO: f64 = 0.35;
/// En cuántos pasos se enciende una palabra.
pub(super) const PASOS: f32 = 4.0;

pub(super) fn suave(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Cada palabra con lo encendida que está. Va a saltos: entre uno y otro no hay nada nuevo que pintar.
pub(super) fn palabras(l: &Linea, hecho: f32) -> impl Iterator<Item = (&str, u8)> {
    let mut n = 0.0;
    l.texto.split_inclusive(' ').map(move |q| {
        let largo = q.chars().count() as f32;
        let t = ((hecho - n) / (largo * 0.8).max(1.0)).clamp(0.0, 1.0);
        n += largo;
        (q, (t * PASOS).round() as u8)
    })
}

/// Dentro de cuánto cambia algo de lo encendido, como mucho en `tope`.
fn siguiente_paso(l: &Linea, fin: f64, s: f64, tope: f64) -> f64 {
    let como = |s: f64| palabras(l, cantado(l, fin, s)).map(|p| p.1 as u32).sum::<u32>();
    let ya = como(s);
    let mut d = 0.03;
    while d < tope && como(s + d) == ya {
        d += 0.01;
    }
    d.min(tope).max(0.03)
}

/// La línea, con lo cantado encendido.
pub(super) fn encendida(l: &Linea, hecho: f32, letra: FontId, ancho: f32, a: Align, (apagada, viva): (Color32, Color32)) -> LayoutJob {
    let mut j = LayoutJob { halign: a, ..Default::default() };
    j.wrap.max_width = ancho;
    for (q, t) in palabras(l, hecho) {
        j.append(q, 0.0, TextFormat::simple(letra.clone(), apagada.lerp_to_gamma(viva, t as f32 / PASOS)));
    }
    j
}

/// Con la letra más grande con la que cabe en esas filas. El tamaño se mira con la línea apagada, que no cambia: egui
/// recuerda esas medidas de una vez para otra.
fn cabe(p: &Pincel, tams: &[f32], filas: usize, hecho: f32, hacer: impl Fn(FontId, f32) -> LayoutJob) -> Arc<Galley> {
    p.ui.fonts(|f| {
        let letra = |t: f32| p.letra_de(titular(t));
        let tam = tams.iter().copied().find(|t| f.layout_job(hacer(letra(*t), 0.0)).rows.len() <= filas).or(tams.last().copied()).unwrap_or(15.0);
        f.layout_job(hacer(letra(tam), hecho))
    })
}

pub(super) fn poner(p: &Pincel, x: f32, y: f32, g: Arc<Galley>, alfa: f32) {
    let (c, s) = (p.en(x, y) - vec2(0.0, g.size().y / 2.0), (1.6 * p.k).max(1.0));
    let q = p.ui.painter();
    if p.sombra {
        q.add(egui::epaint::TextShape::new(c + vec2(0.0, s), g.clone(), Color32::BLACK).with_override_text_color(Color32::from_black_alpha((120.0 * alfa) as u8)));
    }
    q.add(egui::epaint::TextShape::new(c, g, Color32::WHITE).with_opacity_factor(alfa));
}

pub(super) fn letra(p: &Pincel, estilo: usize, d: &mut Datos, h: &mut Hecho) {
    let (w, alto) = Clase::Cancion.medida(estilo);
    let (m, _) = d.tablero.musica(p.ui.ctx());
    let aviso = |t: &str| p.texto(w / 2.0, alto / 2.0, Align2::CENTER_CENTER, t, 15.0, if p.sombra { blanco(190) } else { tinta_suave() }, w - 24.0);
    let Some(m) = m else { return aviso(crate::di("Aquí sale la letra de lo que suene")) };
    let v = match d.letra.de(p.ui.ctx(), &m) {
        Letra::Hay(v) => v,
        Letra::Buscando => {
            h.luego = Some(Duration::from_secs(2));
            return aviso(crate::di("Buscando la letra…"));
        }
        Letra::SinRed => {
            h.luego = Some(Duration::from_secs(21));
            return aviso(crate::di("No se puede consultar la letra ahora"));
        }
        Letra::Instrumental => return aviso(crate::di("♪  Instrumental")),
        Letra::NoHay => return aviso(crate::di("Esta canción no tiene letra con tiempos")),
    };
    let s = m.segundo() + 0.12;
    let i = actual(&v, s);
    let siguiente = v.get(i.map_or(0, |i| i + 1)).map_or(f64::INFINITY, |l| l.t);
    let vacia = Linea { t: 0.0, texto: String::new(), palabras: vec![] };
    let l = i.map_or(&vacia, |i| &v[i]);
    let fin = if siguiente.is_finite() { siguiente } else { l.t + 6.0 };
    let hecho = cantado(l, fin, s);
    let t = if i.is_some() { ((s - l.t) / PASO) as f32 } else { 1.0 };
    if m.sonando {
        let falta = (siguiente - s).clamp(0.03, 3600.0);
        h.luego = Some(Duration::from_secs_f64(if t < 1.0 { 0.033 } else if hecho < l.texto.chars().count() as f32 { siguiente_paso(l, fin, s, falta) } else { falta }));
    }
    let sube = 1.0 - suave(t);
    if let Some(c) = crate::unison::credito().filter(|_| i.is_some_and(|i| i + 1 == v.len())) {
        return de_unison(p, (w, alto), &c, 1.0 - 0.8 * sube, h);
    }
    let (apagada, viva) = (tinta().gamma_multiply(if p.sombra { 0.52 } else { 0.40 }), acento());
    let texto = |l: &Linea| if l.texto.trim().is_empty() { Linea { texto: "♪".into(), ..l.clone() } } else { l.clone() };
    let verso = Verso { todas: &v, i, l, fin, siguiente, s, hecho, sonando: m.sonando };
    let una = |l: &Linea, hecho: f32, tams: &[f32], filas: usize, ancho: f32, a: Align| cabe(p, tams, filas, hecho, |f, hecho| encendida(&texto(l), hecho, f, ancho * p.k, a, (apagada, viva)));
    match estilo {
        // Renglón
        1 => poner(p, w / 2.0, alto / 2.0 + 14.0 * sube, una(l, hecho, &[26.0, 22.0, 18.0, 15.0, 12.0], 1, w - 24.0, Align::Center), 1.0 - 0.8 * sube),
        // Columna: la que se canta, arriba del centro, y las demás se van apagando.
        2 => {
            let centro = i.map_or(-1, |i| i as i32);
            let filas: Vec<_> = (-2..=4)
                .filter_map(|n| {
                    let l = v.get(usize::try_from(centro + n).ok()?)?;
                    let hecho = if n < 0 { f32::MAX } else if n == 0 { hecho } else { 0.0 };
                    Some((n, una(l, hecho, &[21.0, 18.0, 15.0], 2, w - 36.0, Align::Min)))
                })
                .collect();
            let aire = 13.0 * p.k;
            let antes: f32 = filas.iter().filter(|f| f.0 < 0).map(|f| f.1.size().y + aire).sum();
            // Al cambiar de línea, todas suben lo que ocupaba la anterior.
            let salto = filas.iter().find(|f| f.0 == -1).map_or(0.0, |f| f.1.size().y + aire);
            let mut y = 118.0 * p.k - antes + salto * sube;
            for (n, g) in filas {
                let (medio, mide) = ((y + g.size().y / 2.0) / p.k, g.size().y / p.k);
                y += g.size().y + aire;
                let fuera = (medio - mide / 2.0 - 8.0).min(alto - 8.0 - medio - mide / 2.0);
                let brillo = [0.22, 0.40, 1.0, 0.85, 0.62, 0.42, 0.26][(n + 2) as usize] * (fuera / 14.0 + 1.0).clamp(0.0, 1.0);
                if brillo > 0.02 {
                    poner(p, 18.0, medio, g, brillo);
                }
            }
        }
        3 => estrofas::palabra(p, (w, alto), &verso, h),
        4 => estrofas::cartel(p, (w, alto), &verso, sube),
        5 => estrofas::neon(p, (w, alto), &verso, sube, &|c| cabe(p, &[40.0, 34.0, 28.0, 23.0, 19.0], 2, hecho, |f, hecho| encendida(&texto(l), hecho, f, (w - 50.0) * p.k, Align::Center, c))),
        6 => estrofas::maquina(p, (w, alto), &verso, h),
        7 => estrofas::cinta(p, (w, alto), &verso, sube, h),
        8 => estrofas::burbujas(p, (w, alto), &verso, sube),
        9 => {
            let c = (Color32::from_white_alpha(150), Color32::WHITE);
            estrofas::subtitulo(p, (w, alto), sube, cabe(p, &[25.0, 22.0, 19.0, 16.0], 2, hecho, |f, hecho| encendida(&texto(l), hecho, f, (w - 40.0) * p.k, Align::Center, c)));
        }
        // Encendida: la de ahora, grande, entre la anterior y la siguiente.
        _ => {
            let menor = |i: Option<usize>, y: f32, alfa: f32| {
                if let Some(l) = i.and_then(|i| v.get(i)).filter(|l| !l.texto.trim().is_empty()) {
                    p.texto(w / 2.0, y, Align2::CENTER_CENTER, &l.texto, 15.0, if p.sombra { tinta() } else { tinta_suave() }.gamma_multiply(alfa), w - 60.0);
                }
            };
            menor(i.and_then(|i| i.checked_sub(1)), 20.0 + 16.0 * sube, 0.50);
            menor(Some(i.map_or(0, |i| i + 1)), alto - 20.0 + 12.0 * sube, 0.70 * (1.0 - sube));
            poner(p, w / 2.0, alto / 2.0 + 22.0 * sube, una(l, hecho, &[37.0, 32.0, 27.0, 23.0, 19.0], 2, w - 40.0, Align::Center), 1.0 - 0.75 * sube);
        }
    }
}

/// Al acabar la canción, de dónde ha salido la letra y quién la envió: las dos cosas se pueden pulsar.
fn de_unison(p: &Pincel, (w, alto): (f32, f32), c: &crate::unison::Credito, alfa: f32, h: &mut Hecho) {
    let f = p.letra_de(FontId::proportional(15.0));
    let corto = if c.nombre.chars().count() > 20 { c.nombre.chars().take(19).chain(['…']).collect() } else { c.nombre.clone() };
    let tinta = if p.sombra { blanco(235) } else { tinta() };
    let partes = [(crate::di("Letra de Unison").to_string(), Some(&c.letra)), (" · ".into(), None), (crate::frase!("enviada por {corto}"), c.persona.as_ref())];
    let g = partes.map(|(t, u)| (p.ui.painter().layout_no_wrap(t, f.clone(), Color32::WHITE), u));
    let mut x = w / 2.0 - g.iter().map(|g| g.0.size().x).sum::<f32>() / p.k / 2.0;
    for (i, (g, u)) in g.into_iter().enumerate() {
        let (ancho, mide) = (g.size().x / p.k, g.size().y / p.k);
        let mut color = tinta;
        if let Some(u) = u {
            let r = p.ui.interact(p.caja(x, alto / 2.0 - mide / 2.0 - 5.0, ancho, mide + 10.0), egui::Id::new(("unison", i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.hovered() {
                color = acento();
            }
            if r.clicked() {
                h.web = Some(u.clone());
            }
            let (y, s) = (alto / 2.0 + mide / 2.0, egui::Stroke::new(p.k.max(1.0), color.gamma_multiply(0.7 * alfa)));
            p.ui.painter().line_segment([p.en(x, y), p.en(x + ancho, y)], s);
        }
        let en = p.en(x, alto / 2.0) - vec2(0.0, g.size().y / 2.0);
        if p.sombra {
            p.ui.painter().galley_with_override_text_color(en + vec2(0.0, (1.5 * p.k).max(1.0)), g.clone(), Color32::from_black_alpha((130.0 * alfa) as u8));
        }
        p.ui.painter().galley_with_override_text_color(en, g, color.gamma_multiply(alfa));
        x += ancho;
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_enciende_palabra_a_palabra() {
        let l = Linea { t: 0.0, texto: "uno dos tres".into(), palabras: vec![(0.0, 0), (1.0, 4), (2.0, 8)] };
        let en = |s: f64| palabras(&l, cantado(&l, 4.0, s)).map(|p| p.1).collect::<Vec<_>>();
        assert_eq!((en(0.0), en(1.0), en(1.45), en(3.9)), (vec![0, 0, 0], vec![4, 0, 0], vec![4, 2, 0], vec![4, 4, 4]));
        // Se vuelve a dibujar cuando cambia algo, no antes, y nunca más tarde de lo pedido.
        let d = siguiente_paso(&l, 4.0, 1.0, 9.0);
        assert!(en(1.0 + d) != en(1.0) && en(1.0 + d - 0.02) == en(1.0), "{d}");
        assert_eq!(siguiente_paso(&l, 4.0, 3.9, 0.5), 0.5);
    }
}
