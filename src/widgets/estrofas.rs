//! Más maneras de ver la letra de la canción. Las de siempre están en `cantada`.

use super::cantada::{encendida, palabras, poner, suave, PASO};
use super::dibujo::{Hecho, Pincel};
use super::mas::{mezcla, rehacer};
use crate::letra::{cantado, Linea};
use crate::tono::{acento, capa, segundo, sobre_acento};
use crate::{fuerte, tinta, tinta_suave, titular};
use eframe::egui::{epaint::TextShape, pos2, text::CCursor, text::LayoutJob, vec2, Align, Color32, CornerRadius, FontId, Galley, Shape, TextFormat, Vec2};
use std::sync::Arc;
use std::time::Duration;

/// Lo que se está cantando.
pub(super) struct Verso<'a> {
    pub todas: &'a [Linea],
    pub i: Option<usize>,
    pub l: &'a Linea,
    /// Cuándo termina la línea, y por dónde va la canción.
    pub fin: f64,
    /// Cuándo llega la línea siguiente.
    pub siguiente: f64,
    pub s: f64,
    pub hecho: f32,
    pub sonando: bool,
}

/// Lo que tarda una palabra en llegar a su sitio.
const SALTO: f64 = 0.22;
/// Los tamaños a los que se hacen las letras grandes. De ahí se encogen: con uno por palabra, no pararían de llenar memoria.
const HECHAS: [f32; 6] = [128.0, 96.0, 72.0, 54.0, 40.0, 28.0];

/// En qué segundo se llega a esa letra de la línea.
fn llega(l: &Linea, fin: f64, letras: f32) -> f64 {
    let (mut a, mut b) = (l.t, fin.max(l.t));
    for _ in 0..24 {
        let m = (a + b) / 2.0;
        if cantado(l, fin, m) > letras { b = m } else { a = m }
    }
    b
}

/// Las palabras, con la letra en la que empieza cada una.
fn sueltas(t: &str) -> Vec<(&str, f32)> {
    let mut n = 0;
    let mut v = vec![];
    for q in t.split_inclusive(' ') {
        if !q.trim().is_empty() {
            v.push((q.trim(), n as f32));
        }
        n += q.chars().count();
    }
    v
}

impl Verso<'_> {
    /// La palabra por la que se va, lo que lleva puesta (0 a 1) y cuándo toca la siguiente.
    fn palabra(&self, v: &[(&str, f32)]) -> (usize, f32, f64) {
        let n = v.iter().rposition(|p| p.1 <= self.hecho).unwrap_or(0);
        let de = if n == 0 { self.l.t } else { llega(self.l, self.fin, v[n].1) };
        let luego = v.get(n + 1).map_or(self.fin, |p| llega(self.l, self.fin, p.1));
        (n, if self.i.is_some() { ((self.s - de) / SALTO).clamp(0.0, 1.0) as f32 } else { 1.0 }, luego)
    }

    fn citar(&self, h: &mut Hecho, en_marcha: bool, luego: f64) {
        // Cantada la última, no queda nada que mover.
        let luego = if luego > self.s { luego } else { self.siguiente };
        if self.sonando {
            h.luego = Some(if en_marcha { Duration::from_millis(33) } else { Duration::from_secs_f64((luego - self.s).clamp(0.03, 3600.0)) });
        }
    }

    fn texto(&self) -> &str {
        if self.l.texto.trim().is_empty() { "♪" } else { self.l.texto.trim_end() }
    }
}

/// Lo pone centrado por lo que se ve de él, más grande o más pequeño de como está hecho. `tono` recibe cada punto, en
/// píxeles, y dice cuánto se ve.
fn estirar(p: &Pincel, (x, y): (f32, f32), g: &Arc<Galley>, escala: f32, tono: impl Fn(f32) -> f32) {
    let (o, c) = (p.en(x, y), g.mesh_bounds.center().to_vec2());
    let donde = p.ui.painter();
    for sombra in [true, false] {
        if sombra && !p.sombra {
            continue;
        }
        let g = g.clone();
        let baja = if sombra { vec2(0.0, (1.6 * p.k).max(1.0)) } else { Vec2::ZERO };
        rehacer(
            p.ui,
            donde,
            || {
                donde.add(Shape::galley(o - c, g, Color32::WHITE));
            },
            |q| {
                q.pos = o + (q.pos - o) * escala + baja;
                let a = tono(q.pos.x);
                q.color = if sombra { Color32::from_black_alpha((q.color.a() as f32 * 0.5 * a) as u8) } else { q.color.gamma_multiply(a) };
            },
        );
    }
}

/// De los tamaños de `HECHAS`, el menor que no haga falta agrandar; y cuánto hay que estirarlo.
fn hecha(p: &Pincel, tam: f32) -> (f32, f32) {
    let t = HECHAS.iter().rev().copied().find(|t| *t >= tam * 0.98).unwrap_or(HECHAS[0]).min(320.0 / p.k);
    (t, tam / t)
}

fn en_una(p: &Pincel, l: LayoutJob) -> Arc<Galley> {
    p.ui.fonts(|f| f.layout_job(l))
}

/// De una en una, tan grandes como quepan.
pub(super) fn palabra(p: &Pincel, (w, alto): (f32, f32), v: &Verso, h: &mut Hecho) {
    let t = v.texto().to_string();
    let todas = sueltas(&t);
    let (n, puesta, luego) = v.palabra(&todas);
    v.citar(h, puesta < 1.0, luego);
    let Some((q, _)) = todas.get(n) else { return };
    let tam = 118.0f32.min(alto / 0.95);
    let (hecha, estira) = hecha(p, tam * p.cabe(q, tam, w - 20.0));
    let g = en_una(p, LayoutJob::simple_singleline(q.to_string(), p.letra_de(titular(hecha)), if n % 2 == 0 { tinta() } else { acento() }));
    let llega = suave(puesta);
    estirar(p, (w / 2.0, alto / 2.0 + 10.0 * (1.0 - llega)), &g, estira * (0.80 + 0.20 * llega), |_| 0.25 + 0.75 * llega);
}

/// En qué filas partir la línea para que ocupen lo más parecido: la más larga, lo más corta posible.
fn filas(largos: &[usize], cuantas: usize) -> Vec<usize> {
    let caben = |tope: usize| {
        let (mut v, mut va) = (vec![0], 0);
        for (i, n) in largos.iter().enumerate() {
            if va > 0 && va + n > tope {
                v.push(i);
                va = 0;
            }
            va += n;
        }
        v
    };
    let total: usize = largos.iter().sum();
    let de = largos.iter().copied().max().unwrap_or(1).max(total.div_ceil(cuantas.max(1)));
    (de..=total.max(de)).map(caben).find(|v| v.len() <= cuantas).unwrap_or_else(|| vec![0])
}

/// Como un cartel: cada fila, de lado a lado.
pub(super) fn cartel(p: &Pincel, (w, alto): (f32, f32), v: &Verso, sube: f32) {
    let vacia = Linea { texto: "♪".into(), ..v.l.clone() };
    let l = if v.l.texto.trim().is_empty() { &vacia } else { v.l };
    let q: Vec<(String, u8)> = palabras(l, v.hecho).map(|(t, n)| (t.to_uppercase(), n)).collect();
    let largos: Vec<usize> = q.iter().map(|t| t.0.chars().count()).collect();
    const AIRE: f32 = 13.0;
    let (ancho, tope) = (w - 24.0, alto - 20.0);
    // De cada manera de partirla, la que más llena sin salirse.
    let mejor = (1..=6.min(q.len().max(1)))
        .map(|n| {
            let mut c = filas(&largos, n);
            c.push(q.len());
            let f: Vec<_> = c.windows(2).map(|c| (c[0]..c[1], 0.0)).collect();
            let f: Vec<(std::ops::Range<usize>, f32)> = f
                .into_iter()
                .map(|(r, _)| {
                    let t: String = q[r.clone()].iter().map(|t| t.0.as_str()).collect();
                    (r, 118.0 * p.cabe(t.trim_end(), 118.0, ancho))
                })
                .collect();
            let mide = f.iter().map(|f| f.1 * 0.72).sum::<f32>() + AIRE * (f.len() - 1) as f32;
            (f, mide)
        })
        .min_by(|a, b| {
            let mal = |m: f32| if m > tope { (m - tope) * 3.0 } else { tope - m };
            mal(a.1).total_cmp(&mal(b.1))
        });
    let Some((f, mide)) = mejor else { return };
    let e = (tope / mide).min(1.0);
    let mut y = (alto - mide * e) / 2.0;
    for (n, (r, tam)) in f.iter().enumerate() {
        let (hecha, estira) = hecha(p, tam * e);
        let mut j = LayoutJob::default();
        for (i, (t, luz)) in q[r.clone()].iter().enumerate() {
            let t = if i + 1 == r.len() { t.trim_end() } else { t };
            let viva = if n % 2 == 0 { acento() } else { mezcla(acento(), segundo(), 0.8) };
            j.append(t, 0.0, TextFormat::simple(p.letra_de(titular(hecha)), tinta().gamma_multiply(0.42).lerp_to_gamma(viva, *luz as f32 / super::cantada::PASOS)));
        }
        let mitad = tam * e * 0.36;
        y += mitad;
        // Entra cada fila por un lado.
        let lado = if n % 2 == 0 { -1.0 } else { 1.0 };
        estirar(p, (w / 2.0 + 18.0 * sube * lado, y), &en_una(p, j), estira, |_| 1.0 - 0.85 * sube);
        y += mitad + AIRE * e;
    }
}

/// Lo cantado brilla como un tubo encendido.
pub(super) fn neon(p: &Pincel, (w, alto): (f32, f32), v: &Verso, sube: f32, una: &dyn Fn((Color32, Color32)) -> Arc<Galley>) {
    // Apagado, pero que se lea también sobre una imagen oscura.
    let apagada = if p.sombra { mezcla(acento(), Color32::from_gray(150), 0.55).gamma_multiply(0.80) } else { mezcla(acento(), tinta_suave(), 0.55).gamma_multiply(0.75) };
    let brillo = una((Color32::TRANSPARENT, Color32::WHITE));
    let (x, y) = (w / 2.0, alto / 2.0);
    let c = p.en(x, y) - vec2(0.0, brillo.size().y / 2.0);
    let se_ve = 1.0 - 0.8 * sube;
    if v.hecho > 0.0 {
        let q = p.ui.painter();
        rehacer(
            p.ui,
            q,
            || {
                for (r, a, cuantos) in [(7.5, 0.055, 12), (4.0, 0.10, 10), (1.8, 0.16, 8)] {
                    for i in 0..cuantos {
                        let g = std::f32::consts::TAU * i as f32 / cuantos as f32;
                        q.add(TextShape::new(c + vec2(g.cos(), g.sin()) * r * p.k, brillo.clone(), Color32::WHITE).with_opacity_factor(a * se_ve));
                    }
                }
            },
            |q| q.color = acento().gamma_multiply(q.color.a() as f32 / 255.0),
        );
    }
    poner(p, x, y, una((apagada, mezcla(acento(), Color32::WHITE, 0.72))), se_ve);
}

/// Se escribe letra a letra.
pub(super) fn maquina(p: &Pincel, (w, alto): (f32, f32), v: &Verso, h: &mut Hecho) {
    let t = v.texto();
    let total = t.chars().count();
    let van = if v.l.texto.trim().is_empty() { total } else { (v.hecho.floor() as usize + 1).min(total) };
    let luego = if van < total { llega(v.l, v.fin, van as f32) } else { v.fin };
    v.citar(h, false, luego);
    let letra = |t: f32| p.letra_de(FontId::monospace(t));
    let corte = t.char_indices().nth(van).map_or(t.len(), |c| c.0);
    let hacer = |tam: f32, c: Color32| {
        let mut j = LayoutJob::default();
        j.wrap.max_width = (w - 62.0) * p.k;
        // Lo que falta también cuenta: así nada salta de fila al escribirse.
        j.append(&t[..corte], 0.0, TextFormat::simple(letra(tam), c));
        j.append(&t[corte..], 0.0, TextFormat::simple(letra(tam), Color32::TRANSPARENT));
        en_una(p, j)
    };
    let tam = [21.0, 18.0, 15.0].into_iter().find(|t| hacer(*t, tinta()).rows.len() <= 2).unwrap_or(13.0);
    if let Some(a) = v.i.and_then(|i| v.todas.get(i.checked_sub(1)?)).filter(|l| !l.texto.trim().is_empty()) {
        p.texto_en(42.0, 22.0, eframe::egui::Align2::LEFT_CENTER, &a.texto, FontId::monospace(12.5), tinta_suave().gamma_multiply(0.8), w - 62.0);
    }
    let g = hacer(tam, tinta());
    let y = 40.0 + (alto - 50.0 - g.size().y / p.k) / 2.0;
    p.texto_en(20.0, y + g.rows[0].rect.height() / p.k / 2.0, eframe::egui::Align2::LEFT_CENTER, ">", FontId::monospace(tam), acento(), 20.0);
    let r = g.pos_from_ccursor(CCursor::new(van)).translate(p.en(42.0, y).to_vec2());
    let fila = g.size().y / g.rows.len().max(1) as f32;
    poner(p, 42.0, y + g.size().y / p.k / 2.0, g, 1.0);
    let ancho = 0.52 * tam * p.k;
    let bloque = eframe::egui::Rect::from_min_size(pos2(r.left() + 1.5 * p.k, r.center().y - fila * 0.40), vec2(ancho, fila * 0.80));
    p.ui.painter().rect_filled(bloque, p.radio(2.0), acento());
}

/// En una sola fila que corre: la palabra que se canta siempre queda en medio.
pub(super) fn cinta(p: &Pincel, (w, alto): (f32, f32), v: &Verso, sube: f32, h: &mut Hecho) {
    let t = v.texto().to_string();
    let todas = sueltas(&t);
    let (n, puesta, luego) = v.palabra(&todas);
    v.citar(h, puesta < 1.0 || sube > 0.0, luego);
    if todas.is_empty() {
        return;
    }
    let letra = p.letra_de(titular(34.0));
    let mide = |c: usize| {
        let q: String = t.chars().take(c).collect();
        en_una(p, LayoutJob::simple_singleline(q, letra.clone(), Color32::WHITE)).size().x
    };
    let medio = |n: usize| (mide(todas[n].1 as usize) + mide(todas[n].1 as usize + todas[n].0.chars().count())) / 2.0;
    let mut j = LayoutJob::default();
    for (i, (q, _)) in todas.iter().enumerate() {
        let c = if i == n { acento() } else { tinta().gamma_multiply(if i < n { 0.45 } else { 0.72 }) };
        j.append(q, 0.0, TextFormat::simple(letra.clone(), c));
        if i + 1 < todas.len() {
            j.append(" ", 0.0, TextFormat::simple(letra.clone(), c));
        }
    }
    let g = en_una(p, j);
    let va = if n == 0 { medio(0) } else { medio(n - 1) + (medio(n) - medio(n - 1)) * suave(puesta) };
    // `estirar` centra por lo que se ve.
    let x = w / 2.0 + (g.mesh_bounds.center().x - va) / p.k;
    let (ancho, k) = (w * p.k, p.k);
    let se_ve = 1.0 - 0.8 * sube;
    estirar(p, (x, alto / 2.0), &g, 1.0, |x| se_ve * (x.min(ancho - x) / (90.0 * k)).clamp(0.0, 1.0));
}

/// Como una conversación: cada línea, un mensaje.
pub(super) fn burbujas(p: &Pincel, (w, alto): (f32, f32), v: &Verso, sube: f32) {
    let Some(i) = v.i else { return p.texto(w / 2.0, alto / 2.0, eframe::egui::Align2::CENTER_CENTER, "♪", 26.0, acento(), 60.0) };
    let (px, py, aire) = (15.0 * p.k, 9.0 * p.k, 9.0 * p.k);
    let mut abajo = (alto - 10.0) * p.k;
    let q = p.con_sombra(false);
    for n in 0..6 {
        let Some(j) = i.checked_sub(n) else { break };
        let l = &v.todas[j];
        let mio = j % 2 == 0;
        let (fondo, tono) = if mio { (acento(), sobre_acento()) } else { (capa(2), tinta()) };
        let l = if l.texto.trim().is_empty() { Linea { texto: "♪".into(), ..l.clone() } } else { l.clone() };
        let hecho = if n == 0 { v.hecho } else { f32::MAX };
        let g = en_una(p, encendida(&l, hecho, q.letra_de(fuerte(16.0)), (w * 0.72) * p.k, Align::Min, (tono.gamma_multiply(0.45), tono)));
        let caja = g.size() + vec2(px, py) * 2.0;
        // La nueva sube desde abajo y empuja a las demás.
        if n == 0 {
            abajo += (caja.y + aire) * sube;
        }
        let y = abajo - caja.y;
        let se_ve = (y / (26.0 * p.k)).clamp(0.0, 1.0) * if n == 0 { 1.0 - sube } else { 1.0 - 0.10 * n as f32 };
        abajo = y - aire;
        if se_ve < 0.02 {
            continue;
        }
        let x = if mio { w * p.k - caja.x - 10.0 * p.k } else { 10.0 * p.k };
        let r = p.radio(17.0);
        let pico = p.radio(5.0).nw;
        let r = if mio { CornerRadius { se: pico, ..r } } else { CornerRadius { sw: pico, ..r } };
        p.ui.painter().rect_filled(eframe::egui::Rect::from_min_size(pos2(x, y), caja), r, fondo.gamma_multiply(se_ve));
        poner(&q, (x + px) / p.k, (y + caja.y / 2.0) / p.k, g, se_ve);
    }
}

/// Como en el cine: cada fila sobre su propia franja oscura.
pub(super) fn subtitulo(p: &Pincel, (w, alto): (f32, f32), sube: f32, g: Arc<Galley>) {
    let c = p.en(w / 2.0, alto / 2.0) - vec2(0.0, g.size().y / 2.0);
    let se_ve = 1.0 - 0.8 * sube;
    for f in &g.rows {
        // Sin contar el espacio del final: descentraría la franja.
        let mut letras = f.glyphs.iter().filter(|q| q.chr != ' ');
        let Some(primera) = letras.next() else { continue };
        let mut r = f.rect;
        (r.min.x, r.max.x) = (primera.pos.x, letras.next_back().unwrap_or(primera).max_x());
        let r = r.translate(c.to_vec2());
        p.ui.painter().rect_filled(r.expand2(vec2(13.0, 2.5) * p.k), p.radio(8.0), Color32::from_black_alpha((205.0 * se_ve) as u8));
    }
    poner(&p.con_sombra(false), w / 2.0, alto / 2.0, g, se_ve);
}

/// Lo que falta para que una línea recién llegada esté en su sitio, de 1 a 0.
pub(super) fn por_llegar(t: f64) -> f32 {
    1.0 - suave((t / PASO) as f32)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_filas_quedan_parejas() {
        // Tres filas de unas veinte letras, sin dejar ninguna palabra fuera.
        let v = [3, 9, 3, 10, 4, 3, 4, 3, 3, 7];
        let f = filas(&v, 3);
        assert_eq!((f.len(), f[0]), (3, 0));
        let mut c = f.clone();
        c.push(v.len());
        let s: Vec<usize> = c.windows(2).map(|c| v[c[0]..c[1]].iter().sum()).collect();
        assert!(s.iter().all(|s| (12..=20).contains(s)), "{s:?}");
        assert_eq!((filas(&v, 1), filas(&[5], 4), filas(&[], 2)), (vec![0], vec![0], vec![0]));
    }

    #[test]
    fn cada_palabra_a_su_hora() {
        let l = Linea { t: 10.0, texto: "uno dos  tres".into(), palabras: vec![(10.0, 0), (11.0, 4), (12.0, 9)] };
        let p = sueltas(&l.texto);
        assert_eq!(p, [("uno", 0.0), ("dos", 4.0), ("tres", 9.0)]);
        let v = |s: f64| Verso { todas: &[], i: Some(0), l: &l, fin: 14.0, siguiente: 14.0, s, hecho: cantado(&l, 14.0, s), sonando: true };
        let (n, puesta, luego) = v(11.05).palabra(&p);
        assert!(n == 1 && puesta > 0.1 && puesta < 0.4 && (luego - 12.0).abs() < 0.02, "{n} {puesta} {luego}");
        assert_eq!((v(10.0).palabra(&p).0, v(13.9).palabra(&p).0, v(13.9).palabra(&p).2), (0, 2, 14.0));
        // Entre una palabra y otra, nada que dibujar.
        let mut h = Hecho::default();
        v(11.5).citar(&mut h, false, luego);
        assert!((h.luego.unwrap().as_secs_f64() - 0.5).abs() < 0.03);
        // Y tras la última línea, tampoco.
        Verso { siguiente: f64::INFINITY, ..v(20.0) }.citar(&mut h, false, 14.0);
        assert_eq!(h.luego.unwrap().as_secs(), 3600);
    }
}
