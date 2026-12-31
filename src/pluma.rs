//! Las formas de «Ayaymama»: piezas que acaban en la curva de las plumas del logo, y los ojos entornados del ave.

use crate::{ambiente, desenfoque_real, tema, tono};
use eframe::egui::{self, epaint::Mesh, pos2, vec2, Color32, CornerRadius, Painter, Pos2, Rect, TextureHandle, Vec2};
use tema::Material;

/// Puntos de cada curva, menos uno.
const N: usize = 20;
/// Trozos a lo largo, para los degradados.
const M: usize = 8;
const ADENTRO: f32 = -1e3;
/// Lo menos que se redondean las esquinas.
const PUNTA: f32 = 1.6;

/// Las esquinas de los cortes y las de los extremos, para una barra de `PANEL`: la que asoma y la otra.
const ENTRE: (f32, f32) = (6.0, 10.0);
const FINAL: (f32, f32) = (9.0, 22.0);
const PANEL: f32 = 58.0;

/// Un trozo de barra con las dos puntas cortadas en S. `a` va a lo largo de la barra y `c`, desde el borde de la pantalla
/// hacia dentro. Por dentro ocupa de `a0` a `a1`; por fuera, va corrido lo que miden los cortes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pluma {
    /// De dónde salen las dos medidas, y hacia dónde van.
    pub o: Pos2,
    pub u: Vec2,
    pub v: Vec2,
    pub a0: f32,
    pub a1: f32,
    /// Lo que miden los cortes: con 0, rectos.
    pub d0: f32,
    pub d1: f32,
    pub c0: f32,
    pub c1: f32,
    /// Lo que se redondean las esquinas de cada corte: la de dentro y la de fuera.
    pub r0: (f32, f32),
    pub r1: (f32, f32),
}

/// Un punto del contorno: el centro de su redondeo, hacia dónde mira y a qué distancia queda el borde.
type Punto = ((f32, f32), (f32, f32), f32);

/// El punto `k` de `M` entre esos dos. El contorno y el relleno pasan por los mismos, o quedarían rendijas.
fn entre(a: (f32, f32), b: (f32, f32), k: usize) -> (f32, f32) {
    let f = k as f32 / M as f32;
    (a.0 * (1.0 - f) + b.0 * f, a.1 * (1.0 - f) + b.1 * f)
}

/// La curva, de dentro hacia fuera: cuánto se ha cruzado (1 es dentro) y cuánto se ha avanzado, y hacia dónde va.
fn ese(t: f32) -> ((f32, f32), (f32, f32)) {
    let u = 1.0 - t;
    let cruz = u * u * u + 3.0 * u * u * t;
    let largo = 3.0 * u * u * t * 0.7 + 3.0 * u * t * t * 0.3 + t * t * t;
    ((cruz, largo), (-6.0 * u * t, 2.1 * u * u - 2.4 * u * t + 2.1 * t * t))
}

/// La de los cortes de la barra, que llega plana a los dos lados: cuánto se ha avanzado, y cuánto sube ahí.
fn onda(t: f32) -> (f32, f32) {
    (t * t * t * (10.0 - 15.0 * t + 6.0 * t * t), 30.0 * t * t * (1.0 - t) * (1.0 - t))
}

/// En qué punto del corte se cruza esa parte del ancho, de dentro hacia fuera, y cuánto se ha avanzado.
pub fn corte(t: f32) -> (f32, f32) {
    (1.0 - t, onda(t).0)
}

/// Cuánto se ha avanzado a esa altura del corte, de 0 (el lado de dentro) a 1.
pub fn avance(altura: f32) -> f32 {
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..12 {
        let t = (lo + hi) / 2.0;
        if ese(t).0 .0 > altura { lo = t } else { hi = t }
    }
    ese(lo).0 .1
}

impl Pluma {
    fn en(&self, a: f32, c: f32) -> Pos2 {
        self.o + self.u * a + self.v * c
    }

    /// Las piezas de una barra que va de `ini` a `fin` cortada por `cortes`. `tip`: lo que miden las dos puntas.
    pub fn de_barra(base: Pluma, (ini, fin): (f32, f32), cortes: &[f32], corte: f32, hueco: f32, tip: f32) -> Vec<Pluma> {
        let k = (base.c1 - base.c0) / PANEL;
        let de = |(asoma, otra): (f32, f32)| (asoma * k, otra * k);
        let al_reves = |(a, b): (f32, f32)| (b, a);
        let extremo = if tip > 0.0 { de(FINAL) } else { (PUNTA, PUNTA) };
        let mut v = vec![];
        let (mut a0, mut d0, mut r0) = (ini, tip, extremo);
        for c in cortes {
            v.push(Pluma { a0, d0, r0, a1: c - (corte + hueco) / 2.0, d1: corte, r1: al_reves(de(ENTRE)), ..base });
            (a0, d0, r0) = (c - (corte - hueco) / 2.0, corte, de(ENTRE));
        }
        v.push(Pluma { a0, d0, r0, a1: fin - tip, d1: tip, r1: al_reves(extremo), ..base });
        v
    }

    /// Uno de los dos cortes, de dentro hacia fuera. `k`: 1 el del final, -1 el del principio.
    fn lado(&self, k: f32) -> Vec<Punto> {
        let (a, d, r) = if k > 0.0 { (self.a1, self.d1, self.r1) } else { (self.a0, self.d0, self.r0) };
        let ancho = self.c1 - self.c0;
        let justo = |r: f32| r.clamp(PUNTA, (ancho / 2.0 - 0.5).max(PUNTA));
        let (ra, rb) = (justo(r.0), justo(r.1));
        // Lo que mira hacia fuera ahí: a lo largo y a lo ancho.
        let normal = |t: f32| {
            let sube = d * onda(t).1;
            let l = ancho.hypot(sube);
            (ancho / l * k, sube / l * k)
        };
        // Dónde empieza el redondeo que toca a la vez la curva y el lado recto.
        let busca = |r: f32, meta: f32| {
            let (mut lo, mut hi) = (0.0f32, 1.0f32);
            for _ in 0..20 {
                let t = (lo + hi) / 2.0;
                if ancho * (1.0 - t) - normal(t).1 * r > meta { lo = t } else { hi = t }
            }
            lo
        };
        let (t0, t1) = (busca(ra, ancho - ra), busca(rb, rb));
        (0..=N)
            .map(|i| {
                let f = i as f32 / N as f32;
                let (t, r) = (t0 + (t1 - t0) * f, ra + (rb - ra) * f);
                let n = normal(t);
                ((a + d * onda(t).0 - n.0 * r, self.c0 + ancho * (1.0 - t) - n.1 * r), n, r)
            })
            .collect()
    }

    /// El contorno: el centro de cada redondeo, lo que mira hacia fuera y su radio.
    fn contorno(&self) -> Vec<(Pos2, Vec2, f32)> {
        use std::f32::consts::{PI, TAU};
        let mut r: Vec<Punto> = vec![];
        let mut giro = |(p, _, radio): Punto, de: f32, a: f32| {
            for k in 0..=8 {
                let g = de + (a - de) * k as f32 / 8.0;
                r.push((p, (g.sin(), g.cos()), radio));
            }
        };
        // Los ángulos se cuentan desde el lado de dentro: ahí es 0, el final de la barra PI/2, el de fuera PI.
        let angulo = |q: &Punto| q.1 .0.atan2(q.1 .1).rem_euclid(TAU);
        let (fin, mut ini) = (self.lado(1.0), self.lado(-1.0));
        ini.reverse();
        giro(fin[0], 0.0, angulo(&fin[0]));
        fin[1..N].iter().for_each(|q| giro(*q, angulo(q), angulo(q)));
        giro(fin[N], angulo(&fin[N]), PI);
        let radio = |a: &Punto, b: &Punto, k: usize| a.2 + (b.2 - a.2) * k as f32 / M as f32;
        (1..M).rev().for_each(|k| giro((entre(ini[0].0, fin[N].0, k), (0.0, 0.0), radio(&ini[0], &fin[N], k)), PI, PI));
        giro(ini[0], PI, angulo(&ini[0]));
        ini[1..N].iter().for_each(|q| giro(*q, angulo(q), angulo(q)));
        giro(ini[N], angulo(&ini[N]), TAU);
        (1..M).for_each(|k| giro((entre(ini[N].0, fin[0].0, k), (0.0, 0.0), radio(&ini[N], &fin[0], k)), 0.0, 0.0));
        r.dedup();
        r.into_iter().map(|((a, c), (na, nc), radio)| (self.en(a, c), self.u * na + self.v * nc, radio)).collect()
    }

    /// Los puntos del borde, `mas` hacia fuera.
    pub fn borde(&self, mas: f32) -> Vec<Pos2> {
        self.contorno().into_iter().map(|(p, n, r)| p + n * (r + mas)).collect()
    }

    /// Lo de dentro, sin el redondeo.
    fn cuerpo(&self, m: &mut Mesh, color: &dyn Fn(Pos2) -> Color32) {
        let ini = m.vertices.len() as u32;
        for ((a, ..), (b, ..)) in self.lado(-1.0).into_iter().zip(self.lado(1.0)) {
            for k in 0..=M {
                let (a, c) = entre(a, b, k);
                let p = self.en(a, c);
                m.colored_vertex(p, color(p));
            }
        }
        let f = M as u32 + 1;
        for i in 0..N as u32 {
            for k in 0..M as u32 {
                let a = ini + i * f + k;
                m.add_triangle(a, a + 1, a + f);
                m.add_triangle(a + 1, a + f, a + f + 1);
            }
        }
    }

    /// Anillos alrededor: a qué distancia del borde, y qué parte del color. `ADENTRO` llega hasta el cuerpo.
    fn anillos(&self, m: &mut Mesh, v: &[(f32, f32)], color: &dyn Fn(Pos2) -> Color32) {
        let c = self.contorno();
        let (ini, n) = (m.vertices.len() as u32, c.len() as u32);
        for (mas, k) in v {
            for (p, d, r) in &c {
                let q = *p + *d * (r + mas).max(0.0);
                m.colored_vertex(q, color(q).gamma_multiply(*k));
            }
        }
        for j in 0..v.len() as u32 - 1 {
            for i in 0..n {
                let (a, b) = (ini + j * n + i, ini + j * n + (i + 1) % n);
                m.add_triangle(a, b, a + n);
                m.add_triangle(b, a + n, b + n);
            }
        }
    }

    pub fn llenar(&self, p: &Painter, color: impl Fn(Pos2) -> Color32) {
        let f = 0.5 / p.ctx().pixels_per_point();
        let mut m = Mesh::default();
        self.cuerpo(&mut m, &color);
        self.anillos(&mut m, &[(ADENTRO, 1.0), (-f, 1.0), (f, 0.0)], &color);
        p.add(m);
    }

    /// Una raya por dentro del borde.
    pub fn filo(&self, p: &Painter, grueso: f32, color: impl Fn(Pos2) -> Color32) {
        let f = 0.5 / p.ctx().pixels_per_point();
        let mut m = Mesh::default();
        // Si no llega a un píxel, el suavizado de un lado se montaría sobre el del otro: entonces es una sola cresta, más tenue.
        if grueso - 2.0 * f > 0.1 {
            self.anillos(&mut m, &[(-grueso - f, 0.0), (-grueso + f, 1.0), (-f, 1.0), (f, 0.0)], &color);
        } else {
            self.anillos(&mut m, &[(-grueso - f, 0.0), (-grueso / 2.0, (grueso / (2.0 * f)).min(1.0)), (f, 0.0)], &color);
        }
        p.add(m);
    }

    /// Se apaga hacia fuera, igual que la de las demás formas.
    pub fn sombra(&self, p: &Painter) {
        let negro = |capas: f32| (1.0 - (1.0 - 11.0f32 / 255.0).powf(capas)) * 255.0;
        let todo = negro(7.0);
        let color = |_: Pos2| Color32::from_black_alpha(todo.round() as u8);
        let mut m = Mesh::default();
        self.cuerpo(&mut m, &color);
        let v: Vec<(f32, f32)> = [(ADENTRO, 1.0), (0.3, 1.0)].into_iter().chain((1..=7).map(|k| (k as f32 * 0.8, negro(7.5 - k as f32) / todo))).chain([(6.1, 0.0)]).collect();
        self.anillos(&mut m, &v, &color);
        p.add(m);
    }

    /// Un color que va de `a` a `b` en diagonal, desde la punta de dentro.
    pub fn diagonal(&self, a: Color32, b: Color32) -> impl Fn(Pos2) -> Color32 {
        let (o, u, v) = (self.en(self.a0, self.c0), self.u, self.v);
        let (largo, ancho) = ((self.a1 + self.d1 - self.a0).max(1.0), (self.c1 - self.c0).max(1.0));
        move |q| {
            let d = q - o;
            let t = ((d.x * u.x + d.y * u.y) / largo * 0.72 + (d.x * v.x + d.y * v.y) / ancho * 0.28).clamp(0.0, 1.0);
            mezcla(a, b, t)
        }
    }
}

/// Blanco con esa parte de alfa.
fn luz(a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(a, a, a, a)
}

/// Una pieza de la barra. `calida`: la del botón de inicio, con el color del kit.
pub fn pieza(p: &Painter, q: &Pluma, calida: bool, sobre: bool) {
    let (claro, material) = (tema::claro(), tema::actual().material);
    let (hay, brillo) = (ambiente::presencia(), ambiente::luz());
    let estorba = ((if claro { 1.0 - brillo } else { brillo }) * 1.6).min(1.0);
    let (libre, con_ventana) = match material {
        Material::Solido => (1.0, 1.0),
        Material::Transparente => (if claro { 0.42 } else { 0.22 }, 0.18 + 0.50 * estorba),
        Material::Cristal => (if desenfoque_real() { 0.64 } else { 0.86 }, 0.66 + 0.24 * estorba),
    };
    let k = libre + (con_ventana - libre) * hay;
    let k = if material == Material::Solido { 1.0 } else { (k * tema::actual().tapa()).min(1.0) };
    let velado = |c: Color32, k: f32| c.gamma_multiply(k.min(1.0));
    if calida {
        let (a, b) = tono::brasa();
        let k = if material == Material::Transparente { 0.80 } else { 1.0 };
        q.llenar(p, q.diagonal(velado(b, k), velado(a, k)));
        q.llenar(p, q.diagonal(luz(if sobre { 92 } else { 62 }), luz(if sobre { 26 } else { 0 })));
    } else {
        q.llenar(p, q.diagonal(velado(tono::capa(if claro { 0 } else { 2 }), k), velado(tono::capa(if claro { 1 } else { 0 }), k * 1.10)));
        if material == Material::Cristal {
            q.llenar(p, q.diagonal(luz(if claro { 60 } else { 20 }), luz(0)));
            // Donde acaba el desenfoque, que no sabe suavizar los bordes, el vidrio es casi opaco.
            if desenfoque_real() {
                q.filo(p, 2.2, |_| velado(tono::capa(if claro { 0 } else { 1 }), 0.86));
            }
        }
    }
    if material != Material::Transparente {
        let (a, b) = if claro { (150, 70) } else if calida { (130, 40) } else { (84, 34) };
        q.filo(p, 0.85, q.diagonal(luz(a), luz(b)));
    }
}

/// Las esquinas de lo que no es la barra: en «Ayaymama», tres redondas y una casi en punta.
pub fn hoja(radio: u8) -> CornerRadius {
    if tema::aya() { CornerRadius { ne: punta_de(radio), ..CornerRadius::same(radio) } } else { CornerRadius::same(radio) }
}

pub fn punta_de(radio: u8) -> u8 {
    (radio as f32 * 0.28).round().max(2.0) as u8
}

/// El ave de Vorz, de ese alto y ese color.
pub fn ave(p: &Painter, c: Pos2, alto: f32, color: Color32) {
    #[derive(Clone, Default)]
    struct Hechas(Vec<(u32, TextureHandle)>);
    let px = ((alto * p.ctx().pixels_per_point() / 2.0).round() as u32 * 2).clamp(8, 880);
    let id = egui::Id::new("ave-de-vorz");
    let mut v = p.ctx().data(|d| d.get_temp::<Hechas>(id)).unwrap_or_default();
    let i = v.0.iter().position(|h| h.0 == px).unwrap_or_else(|| {
        let Ok(i) = image::load_from_memory(include_bytes!("../assets/vorz-forma.png")) else { return usize::MAX };
        let i = image::imageops::resize(&i.to_luma8(), (px as f32 * i.width() as f32 / i.height() as f32).round().max(1.0) as u32, px, image::imageops::FilterType::CatmullRom);
        let q = i.pixels().map(|p| Color32::from_rgba_premultiplied(p.0[0], p.0[0], p.0[0], p.0[0])).collect();
        let t = p.ctx().load_texture("ave", egui::ColorImage { size: [i.width() as usize, i.height() as usize], pixels: q }, egui::TextureOptions::LINEAR);
        // Al cambiar el tamaño de la barra, las que ya no se usan sobran.
        if v.0.len() >= 6 {
            drop(v.0.remove(0));
        }
        v.0.push((px, t));
        p.ctx().data_mut(|d| d.insert_temp(id, v.clone()));
        v.0.len() - 1
    });
    let Some((_, t)) = v.0.get(i) else { return };
    let tam = t.size_vec2() / p.ctx().pixels_per_point();
    let k = p.ctx().pixels_per_point();
    let en = Rect::from_min_size(((c - tam / 2.0) * k).round() / k, tam);
    p.image(t.id(), en, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), color);
}

/// Un rectángulo relleno de degradado, con la hoja por forma y algo de brillo: lo encendido.
pub fn brasa(p: &Painter, r: Rect, radio: u8, sobre: bool) {
    let (a, b) = tono::brasa();
    let k = if sobre { 0.12 } else { 0.0 };
    let (a, b) = (a.lerp_to_gamma(Color32::WHITE, k), b.lerp_to_gamma(Color32::WHITE, k));
    crate::degradado(p, r, hoja(radio), a, b);
    if tema::claro() {
        return;
    }
    p.rect_stroke(r, hoja(radio), egui::Stroke::new(1.0f32, Color32::from_white_alpha(46)), egui::StrokeKind::Inside);
}

/// Un deslizador grueso, lleno hasta un corte en S. Devuelve (ha cambiado, se ha soltado).
pub fn deslizador(ui: &mut egui::Ui, v: &mut f32, ancho: f32, alto: f32) -> (Rect, bool, bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(ancho, alto), egui::Sense::click_and_drag());
    let (ini, fin) = (r.left() + alto * 0.5, r.right() - alto * 0.5);
    let mut cambio = false;
    if resp.is_pointer_button_down_on() || resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            *v = ((p.x - ini) / (fin - ini)).clamp(0.0, 1.0);
            cambio = true;
        }
    }
    let p = ui.painter();
    let e = hoja((alto * 0.36) as u8);
    p.rect_filled(r, e, tono::capa(if resp.hovered() { 2 } else { 1 }));
    // Lo lleno: el mismo rectángulo, hasta donde corta la curva.
    let x = ini + (fin - ini) * v.clamp(0.0, 1.0);
    let (a, b) = tono::brasa();
    let d = alto * 0.55;
    let f = 0.5 / p.ctx().pixels_per_point();
    let mut m = Mesh::default();
    let n = 2 * N as u32;
    for i in 0..=n {
        let y = i as f32 / n as f32;
        let corte = (x + d * (avance(y) - 0.5)).min(r.right());
        let yy = r.top() + alto * y;
        // El borde de la izquierda, con sus esquinas.
        let radio = |q: u8, dy: f32| { let q = q as f32; if dy < q { q - (q * q - (q - dy) * (q - dy)).max(0.0).sqrt() } else { 0.0 } };
        let izq = r.left() + radio(e.nw, yy - r.top()).max(radio(e.sw, r.bottom() - yy));
        let der = r.right() - radio(e.ne, yy - r.top()).max(radio(e.se, r.bottom() - yy));
        let corte = corte.min(der).max(izq);
        let tono = |x: f32| mezcla(a, b, ((x - r.left()) / (x.max(corte) - r.left()).max(1.0)).clamp(0.0, 1.0));
        for (x, k) in [(izq - f, 0.0), (izq + f, 1.0), (corte - f, 1.0), (corte + f, 0.0)] {
            m.colored_vertex(pos2(x, yy), tono(x.min(corte)).gamma_multiply(k));
        }
    }
    for i in 0..n {
        for k in 0..3 {
            let a = i * 4 + k;
            m.add_triangle(a, a + 1, a + 4);
            m.add_triangle(a + 1, a + 4, a + 5);
        }
    }
    p.add(m);
    (r, cambio, resp.drag_stopped() || resp.clicked())
}

/// Una imagen con las esquinas de la izquierda redondas y el corte en S a la derecha, de `corte` de ancho.
pub fn portada(p: &Painter, r: Rect, radio: f32, corte: f32, foto: Option<&TextureHandle>) {
    let f = 0.5 / p.ctx().pixels_per_point();
    let mut m = foto.map_or_else(Mesh::default, |t| Mesh::with_texture(t.id()));
    let (a, b) = tono::brasa();
    // Lo que sobra de la imagen, por los lados.
    let tam = foto.map_or(vec2(1.0, 1.0), |t| t.size_vec2());
    let k = (r.width() / tam.x).max(r.height() / tam.y);
    let (u, v) = (r.width() / tam.x / k, r.height() / tam.y / k);
    let n = (r.height() * p.ctx().pixels_per_point() / 2.0).clamp(24.0, 160.0) as u32;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let y = r.top() + r.height() * t;
        let cerca = (y - r.top()).min(r.bottom() - y);
        let izq = r.left() + if cerca < radio { radio - (radio * radio - (radio - cerca) * (radio - cerca)).max(0.0).sqrt() } else { 0.0 };
        let der = r.right() - corte * (1.0 - avance(t));
        for (x, k) in [(izq - f, 0.0), (izq + f, 1.0), (der - f, 1.0), (der + f, 0.0)] {
            let q = pos2(x, y);
            if foto.is_some() {
                let uv = pos2(0.5 + ((x - r.left()) / r.width() - 0.5) * u, 0.5 + (t - 0.5) * v);
                m.vertices.push(egui::epaint::Vertex { pos: q, uv, color: Color32::WHITE.gamma_multiply(k) });
            } else {
                m.colored_vertex(q, mezcla(b, a, t).gamma_multiply(k));
            }
        }
    }
    for i in 0..n {
        for k in 0..3 {
            let a = i * 4 + k;
            m.add_triangle(a, a + 1, a + 4);
            m.add_triangle(a + 1, a + 4, a + 5);
        }
    }
    p.add(m);
}

fn mezcla(a: Color32, b: Color32, t: f32) -> Color32 {
    let k = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(k(a.r(), b.r()), k(a.g(), b.g()), k(a.b(), b.b()), k(a.a(), b.a()))
}

/// Un ojo entornado, a lo largo de `u`. `abre`: de 0, una rendija, a 1, con su pupila y algo de luz.
pub fn ojo(p: &Painter, c: Pos2, u: Vec2, largo: f32, abre: f32, color: Color32) {
    let (w, f) = (u.rot90(), 0.5 / p.ctx().pixels_per_point());
    let mut m = Mesh::default();
    // Tiras a lo ancho: a cada altura, hasta dónde llega el color y hasta dónde se apaga.
    let mut lente = |largo: f32, medio: f32, luz: f32, tono: Color32| {
        const FILAS: u32 = 16;
        let ini = m.vertices.len() as u32;
        for i in 0..=FILAS {
            let t = i as f32 / FILAS as f32;
            let x = 4.0 * t * (1.0 - t) * medio;
            let e = c + u * (t - 0.5) * largo;
            let (dentro, fuera, tapa) = if luz > 0.0 { (0.0, x, 1.0) } else { ((x - f).max(0.0), x + f, (x / f).min(1.0)) };
            for (d, k) in [(-fuera, 0.0), (-dentro, tapa), (dentro, tapa), (fuera, 0.0)] {
                m.colored_vertex(e + w * d, tono.gamma_multiply(k));
            }
        }
        for i in 0..FILAS {
            for k in 0..3 {
                let a = ini + i * 4 + k;
                m.add_triangle(a, a + 1, a + 4);
                m.add_triangle(a + 1, a + 4, a + 5);
            }
        }
    };
    // Más grande, también más alto.
    let g = (largo / 25.0).max(0.8);
    if abre > 0.02 {
        lente(largo * 1.5, 7.5 * g, 1.0, color.gamma_multiply(0.34 * abre));
    }
    lente(largo, (1.0 + 1.5 * abre) * g, 0.0, color);
    if abre > 0.5 {
        lente(largo * 0.40, 1.1 * abre * g, 0.0, Color32::from_rgb(22, 12, 44));
    }
    p.add(m);
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn una(d0: f32, d1: f32) -> Pluma {
        Pluma { o: pos2(0.0, 0.0), u: vec2(0.0, 1.0), v: vec2(1.0, 0.0), a0: 10.0, a1: 200.0, d0, d1, c0: 0.0, c1: 60.0, r0: (7.0, 13.0), r1: (13.0, 7.0) }
    }

    #[test]
    fn el_contorno_no_se_sale_ni_se_cruza() {
        for (d0, d1) in [(26.0, 22.0), (0.0, 22.0), (22.0, 0.0), (0.0, 0.0)] {
            let v = una(d0, d1).borde(0.0);
            assert!(v.iter().all(|p| (-0.01..=60.01).contains(&p.x) && p.y >= 9.9 && p.y <= 200.1 + d1), "{d0} {d1}");
            // Siempre en el mismo sentido: el área es la de un trozo recto con esa separación.
            let area: f32 = (0..v.len()).map(|i| (v[i], v[(i + 1) % v.len()])).map(|(a, b)| a.x * b.y - b.x * a.y).sum::<f32>().abs() / 2.0;
            let recta = 60.0 * (190.0 + (d1 - d0) / 2.0);
            assert!((area - recta).abs() < recta * 0.03, "{d0} {d1}: {area} {recta}");
        }
    }

    #[test]
    fn las_piezas_encajan() {
        let v = Pluma::de_barra(una(0.0, 0.0), (0.0, 600.0), &[90.0, 400.0, 500.0], 34.0, 5.0, 60.0);
        assert_eq!(v.len(), 4);
        assert_eq!((v[0].a0, v[3].a1 + v[3].d1), (0.0, 600.0));
        for q in v.windows(2) {
            // El mismo hueco por dentro que por fuera.
            assert_eq!(q[1].a0 - q[0].a1, 5.0);
            assert_eq!(q[1].d0, q[0].d1);
        }
    }

    /// Un relleno a medias cubre todo por igual: ni agujeros ni montas entre el cuerpo y su borde.
    #[test]
    fn el_relleno_es_parejo() {
        let mut t = eframe::Taller::default();
        for i in 0..80 {
            t.escala = [1.0, 1.2125, 1.25, 1.5][i % 4];
            let f = i as f32 * 0.137;
            let q = Pluma { o: pos2(13.0 + f, 9.0 + f / 3.0), a1: 170.0 + f, d0: 30.0, d1: 24.0, ..una(0.0, 0.0) };
            let Some(mut l) = eframe::Lamina::nueva(0, 1) else { return };
            t.dibujar(&mut l, (0, 0), (420, 420), egui::RawInput::default(), |ctx| {
                q.llenar(&ctx.layer_painter(egui::LayerId::background()), |_| luz(100));
            });
            let px = l.copia().1;
            assert!(px.iter().all(|c| c >> 24 <= 101), "{i}");
            // Por dentro de cada fila, desde que empieza hasta que acaba, no falta ninguno.
            for fila in px.chunks(420) {
                let v: Vec<u32> = fila.iter().map(|c| c >> 24).collect();
                let llenos: Vec<usize> = (0..420).filter(|x| v[*x] >= 99).collect();
                if let (Some(a), Some(b)) = (llenos.first(), llenos.last()) {
                    assert!(v[*a..=*b].iter().all(|c| *c > 0), "{i}");
                }
            }
        }
    }

    /// Un filo tenue no puede pintar dos veces el mismo píxel, ni salirse de su color, caiga donde caiga.
    #[test]
    fn el_filo_no_se_repite() {
        let mut t = eframe::Taller::default();
        for i in 0..160 {
            t.escala = [1.0, 1.2125, 1.25, 1.4550, 1.5][i % 5];
            let f = i as f32 * 0.137;
            let (o, u, v) = match i % 4 {
                0 => (pos2(13.0 + f, 8.0 + f / 3.0), vec2(0.0, 1.0), vec2(1.0, 0.0)),
                1 => (pos2(80.7 + f, 8.0), vec2(0.0, 1.0), vec2(-1.0, 0.0)),
                2 => (pos2(8.0, 13.3 + f), vec2(1.0, 0.0), vec2(0.0, 1.0)),
                _ => (pos2(8.0 + f / 3.0, 80.7 + f), vec2(1.0, 0.0), vec2(0.0, -1.0)),
            };
            let Some(mut l) = eframe::Lamina::nueva(0, 1) else { return };
            t.dibujar(&mut l, (0, 0), (400, 400), egui::RawInput::default(), |ctx| {
                let p = ctx.layer_painter(egui::LayerId::background());
                for q in Pluma::de_barra(Pluma { o, u, v, a0: 0.0, a1: 0.0, d0: 0.0, d1: 0.0, c0: 0.0, c1: 56.26 + f / 50.0, r0: (0.0, 0.0), r1: (0.0, 0.0) }, (0.0, 260.0 + f), &[70.0 + f, 170.0], 22.0, 6.0, 26.0) {
                    q.filo(&p, 0.85, q.diagonal(luz(76), luz(26)));
                }
            });
            let copia = l.copia().1;
            let mayor = copia.iter().map(|c| c >> 24).max().unwrap();
            assert!((40..=80).contains(&mayor), "{i}: {mayor}");
            assert!(copia.iter().all(|c| c & 255 <= (c >> 24) + 1), "{i}");
        }
    }
}
