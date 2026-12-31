//! Corregir a mano la figura del fondo: lo que queda delante de los widgets que van por detrás.
//!
//! Es una pantalla aparte (`--pincel <pantalla>`), con el fondo a su tamaño justo: lo que se pinta es lo que luego tapa,
//! punto por punto. Vive en su propio proceso, así que la barra no carga nada de esto.

use crate::configuracion::{boton, interruptor};
use crate::figura::Figura;
use crate::tono::capa;
use crate::{di, fuerte, pantallas, tinta, tinta_suave};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, CornerRadius, CursorIcon, Event, FontId, Key, PointerButton, Pos2, Rect, Stroke, StrokeKind, TextureHandle};
use image::{GrayImage, RgbImage};
use std::sync::mpsc::{channel, Receiver};

/// Izquierda, arriba, derecha y abajo, en píxeles de la pantalla.
type Zona = (i32, i32, i32, i32);

const NADA: Zona = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);

fn une(a: Zona, b: Zona) -> Zona {
    (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
}

/// El fondo de una pantalla y lo que es figura en él.
struct Obra {
    tam: (i32, i32),
    fondo: RgbImage,
    /// De toda la imagen, a la escala de la pantalla, aunque en ella no quepa entera.
    mascara: GrayImage,
    /// Dónde empieza en ella lo que se ve.
    desde: (i32, i32),
}

impl Obra {
    /// `medidas`: las de la imagen de la que sale la figura.
    fn nueva(fondo: RgbImage, medidas: (u32, u32), f: &Figura, s: Option<crate::paisajes::Silueta>) -> Self {
        let (w, h) = (fondo.width() as i32, fondo.height() as i32);
        let e = (w as f64 / medidas.0.max(1) as f64).max(h as f64 / medidas.1.max(1) as f64);
        let toda = (((medidas.0 as f64 * e).round() as i32).max(w), ((medidas.1 as f64 * e).round() as i32).max(h));
        let desde = ((toda.0 - w) / 2, ((toda.1 - h) as f32 * f.corte()).round() as i32);
        Obra { tam: (w, h), fondo, mascara: Self::entera(s, toda), desde }
    }

    fn entera(s: Option<crate::paisajes::Silueta>, t: (i32, i32)) -> GrayImage {
        s.and_then(|s| s.trozo(t, (0, 0), t)).and_then(|v| GrayImage::from_raw(t.0 as u32, t.1 as u32, v)).unwrap_or_else(|| GrayImage::new(t.0 as u32, t.1 as u32))
    }

    fn en(&self, x: i32, y: i32) -> usize {
        (y + self.desde.1) as usize * self.mascara.width() as usize + (x + self.desde.0) as usize
    }

    /// Los puntos de ese redondel que son lo mismo que hay en su centro, sin cruzar ningún borde. A la medida de `z`.
    fn lo_mismo(&self, (cx, cy): (f32, f32), r: f32, z: Zona) -> Vec<u8> {
        let (a, b) = ((z.2 - z.0) as usize, (z.3 - z.1) as usize);
        let color = |i: usize| self.fondo.get_pixel((z.0 as usize + i % a) as u32, (z.1 as usize + i / a) as u32).0.map(i32::from);
        let lejos = |i: usize| ((z.0 as usize + i % a) as f32 - cx).hypot((z.1 as usize + i / a) as f32 - cy);
        let v: Vec<[i32; 3]> = (0..a * b).map(color).collect();
        let dentro: Vec<bool> = (0..a * b).map(|i| lejos(i) <= r).collect();
        let n = dentro.iter().filter(|d| **d).count().max(1) as f32;
        // Cuánto cambia el color ahí: en un fondo oscuro los bordes se notan menos.
        let mut varia = 0f32;
        for k in 0..3 {
            let (mut s, mut q) = (0f32, 0f32);
            for (c, _) in v.iter().zip(&dentro).filter(|d| *d.1) {
                (s, q) = (s + c[k] as f32, q + (c[k] * c[k]) as f32);
            }
            varia = varia.max((q / n - (s / n).powi(2)).max(0.0).sqrt());
        }
        let tope = (varia * 1.25).clamp(9.0, 44.0) as i32;
        let paso = (tope * 3 / 5).max(7);
        let nucleo = (r * 0.12).max(1.5);
        let semillas: Vec<usize> = (0..a * b).filter(|i| dentro[*i] && lejos(*i) <= nucleo).collect();
        let m: [i32; 3] = std::array::from_fn(|k| semillas.iter().map(|i| v[*i][k]).sum::<i32>() / semillas.len().max(1) as i32);
        let dista = |p: [i32; 3], q: [i32; 3]| (0..3).map(|k| (p[k] - q[k]).abs()).max().unwrap_or(0);
        let mut si = vec![0u8; a * b];
        semillas.iter().for_each(|i| si[*i] = 1);
        let mut cola = semillas;
        while let Some(i) = cola.pop() {
            let x = i % a;
            for (vale, j) in [(x > 0, i.wrapping_sub(1)), (x + 1 < a, i + 1), (i >= a, i.wrapping_sub(a)), (i + a < v.len(), i + a)] {
                if vale && dentro[j] && si[j] == 0 && dista(v[j], m) <= tope && dista(v[j], v[i]) <= paso {
                    si[j] = 1;
                    cola.push(j);
                }
            }
        }
        // Los huecos pequeños (una mota, un brillo) también son lo mismo.
        let hueco = (n * 0.012).max(14.0) as usize;
        let mut visto = si.clone();
        for i in 0..v.len() {
            if visto[i] != 0 || !dentro[i] {
                continue;
            }
            let (mut q, mut k, mut toca) = (vec![i], 0, false);
            visto[i] = 1;
            while k < q.len() {
                let (j, x) = (q[k], q[k] % a);
                k += 1;
                for (vale, o) in [(x > 0, j.wrapping_sub(1)), (x + 1 < a, j + 1), (j >= a, j.wrapping_sub(a)), (j + a < v.len(), j + a)] {
                    if !vale || !dentro[o] {
                        toca = true;
                    } else if visto[o] == 0 {
                        visto[o] = 1;
                        q.push(o);
                    }
                }
            }
            if !toca && q.len() <= hueco {
                q.iter().for_each(|j| si[*j] = 1);
            }
        }
        si
    }

    /// Una pincelada redonda. Con `sigue`, solo lo que es igual que el centro. Dice qué zona ha tocado.
    fn sello(&mut self, c: (f32, f32), r: f32, pone: bool, sigue: bool) -> Zona {
        let z = (
            ((c.0 - r - 1.0).floor() as i32).max(0),
            ((c.1 - r - 1.0).floor() as i32).max(0),
            ((c.0 + r + 2.0).ceil() as i32).min(self.tam.0),
            ((c.1 + r + 2.0).ceil() as i32).min(self.tam.1),
        );
        if z.0 >= z.2 || z.1 >= z.3 {
            return NADA;
        }
        let (a, b) = (z.2 - z.0, z.3 - z.1);
        let mismo = sigue.then(|| self.lo_mismo(c, r, z));
        for y in 0..b {
            for x in 0..a {
                let mut q = (r + 0.5 - ((z.0 + x) as f32 - c.0).hypot((z.1 + y) as f32 - c.1)).clamp(0.0, 1.0);
                if let (Some(m), true) = (&mismo, q > 0.0) {
                    // El borde, suavizado con los de alrededor.
                    let mut s = 0;
                    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (0, 0), (0, 0)] {
                        s += m[((y + dy).clamp(0, b - 1) * a + (x + dx).clamp(0, a - 1)) as usize] as u32;
                    }
                    q *= s as f32 / 6.0;
                }
                let (i, v) = (self.en(z.0 + x, z.1 + y), (q * 255.0).round() as u8);
                let p = &mut self.mascara.as_mut()[i];
                *p = if pone { (*p).max(v) } else { (*p).min(255 - v) };
            }
        }
        z
    }

    fn copiar(&self, z: Zona) -> Vec<u8> {
        (z.1..z.3).flat_map(|y| self.mascara.as_raw()[self.en(z.0, y)..self.en(z.0, y) + (z.2 - z.0) as usize].iter().copied()).collect()
    }

    fn pegar(&mut self, z: Zona, v: &[u8]) {
        let a = (z.2 - z.0) as usize;
        for (n, y) in (z.1..z.3).enumerate() {
            let i = self.en(z.0, y);
            self.mascara.as_mut()[i..i + a].copy_from_slice(&v[n * a..][..a]);
        }
    }

    /// Cómo se ve ese trozo: la figura con sus colores, lo demás apagado y, en medio, una placa donde hay un widget.
    fn ver(&self, z: Zona, placas: &[(String, Zona)]) -> egui::ColorImage {
        let (a, b) = ((z.2 - z.0) as usize, (z.3 - z.1) as usize);
        let mut px = Vec::with_capacity(a * b);
        for y in z.1..z.3 {
            for x in z.0..z.2 {
                let (p, m) = (self.fondo.get_pixel(x as u32, y as u32).0, self.mascara.as_raw()[self.en(x, y)] as u32);
                let hay = placas.iter().any(|(_, q)| en_redondo((x, y), *q));
                let c: [u8; 3] = std::array::from_fn(|k| {
                    let v = p[k] as u32;
                    let detras = if hay { (v * 22 + [236, 238, 246][k] * 78) / 100 } else { (v * 34 + [44, 30, 78][k] * 66) / 100 };
                    ((detras * (255 - m) + v * m + 127) / 255) as u8
                });
                px.push(Color32::from_rgb(c[0], c[1], c[2]));
            }
        }
        egui::ColorImage { size: [a, b], pixels: px }
    }
}

/// Dentro de una caja con las esquinas redondas.
fn en_redondo((x, y): (i32, i32), q: Zona) -> bool {
    if x < q.0 || y < q.1 || x >= q.2 || y >= q.3 {
        return false;
    }
    let r = 26.min((q.2 - q.0) / 2).min((q.3 - q.1) / 2);
    let d = |v: i32, a: i32, b: i32| (a + r - v).max(v - (b - 1 - r)).max(0);
    let (dx, dy) = (d(x, q.0, q.2), d(y, q.1, q.3));
    dx * dx + dy * dy <= (r + 1) * (r + 1)
}

/// Lo que se ha podido abrir.
struct Abierto {
    obra: Obra,
    figura: Figura,
    placas: Vec<(String, Zona)>,
    /// Ya la había corregida.
    corregida: bool,
}

/// Mira qué fondo tiene esa pantalla y, si hace falta, le busca la figura. Tarda. Nada, si con ese fondo no se puede.
fn preparar(p: &pantallas::Pantalla) -> Option<Abierto> {
    crate::win::iniciar_com();
    let q = crate::fondos::lo_puesto()?.into_iter().find(|q| q.clave == p.clave)?;
    let f = q.figura?;
    q.vista.preparar();
    f.buscar();
    let tam = (p.marco.2 - p.marco.0, p.marco.3 - p.marco.1);
    let fondo = q.vista.trozo((0, 0), tam)?;
    let s = f.silueta();
    let medidas = f.medidas(tam)?;
    let placas = crate::widgets::los_de_detras(p);
    Some(Abierto { obra: Obra::nueva(fondo, medidas, &f, s), corregida: f.corregida(), figura: f, placas })
}

/// Lo que se ha tocado.
#[derive(Clone, Copy, PartialEq)]
enum Boton {
    Poner,
    Quitar,
    Deshacer,
    Automatica,
    Mover,
    Guardar,
    Salir,
    Seguir,
}

/// Lo que se está pintando.
struct Trazo {
    pone: bool,
    ultimo: Pos2,
    antes: GrayImage,
    zona: Zona,
}

/// Lado de cada pieza de la imagen: solo se rehacen las que cambian.
const TEJA: i32 = 128;
const RADIO: (f32, f32) = (4.0, 160.0);
/// Cuántas pinceladas se pueden deshacer.
const ATRAS: usize = 60;

pub struct Pincel {
    marco: pantallas::Marco,
    llega: Receiver<Option<Abierto>>,
    hay: Option<Abierto>,
    /// Se ha mirado, y con este fondo no se puede.
    nada: bool,
    tejas: Vec<Option<TextureHandle>>,
    pone: bool,
    sigue: bool,
    radio: f32,
    trazo: Option<Trazo>,
    atras: Vec<(Zona, Vec<u8>)>,
    cambiada: bool,
    /// Como la encontró el programa: al guardar, se olvida lo corregido.
    automatica: bool,
    /// Los mandos, arriba en vez de abajo.
    arriba: bool,
    /// Se quiere salir sin haber guardado.
    pregunta: bool,
    fallo: bool,
    colocada: bool,
}

impl Pincel {
    fn nuevo(ctx: &Context, p: pantallas::Pantalla) -> Self {
        let (manda, llega) = channel();
        let (marco, ctx) = (p.marco, ctx.clone());
        std::thread::spawn(move || {
            let _ = manda.send(preparar(&p));
            ctx.request_repaint();
        });
        Self::con(marco, llega)
    }

    fn con(marco: pantallas::Marco, llega: Receiver<Option<Abierto>>) -> Self {
        Pincel { marco, llega, hay: None, nada: false, tejas: vec![], pone: true, sigue: true, radio: 36.0, trazo: None, atras: vec![], cambiada: false, automatica: false, arriba: false, pregunta: false, fallo: false, colocada: false }
    }

    fn columnas(&self) -> i32 {
        self.hay.as_ref().map_or(0, |h| (h.obra.tam.0 + TEJA - 1) / TEJA)
    }

    /// Esas piezas hay que hacerlas otra vez.
    fn ensuciar(&mut self, z: Zona) {
        let c = self.columnas();
        if z.0 < z.2 && z.1 < z.3 {
            for y in z.1 / TEJA..=(z.3 - 1) / TEJA {
                for x in z.0 / TEJA..=(z.2 - 1) / TEJA {
                    if let Some(t) = self.tejas.get_mut((y * c + x) as usize) {
                        *t = None;
                    }
                }
            }
        }
    }

    fn todo(&mut self) {
        self.tejas.iter_mut().for_each(|t| *t = None);
    }

    /// Hasta ahí, desde donde estaba. En píxeles.
    fn pintar_hasta(&mut self, a: Pos2, ppp: f32) {
        let (r, sigue) = (self.radio * ppp, self.sigue);
        let (Some(h), Some(t)) = (&mut self.hay, &mut self.trazo) else { return };
        let (d, paso) = (a - t.ultimo, (r * 0.3).max(1.0));
        let n = (d.length() / paso).ceil().max(1.0) as i32;
        let mut z = NADA;
        for i in 1..=n {
            let q = t.ultimo + d * (i as f32 / n as f32);
            z = une(z, h.obra.sello((q.x, q.y), r, t.pone, sigue));
        }
        t.ultimo = a;
        t.zona = une(t.zona, z);
        self.ensuciar(z);
    }

    fn empezar(&mut self, a: Pos2, pone: bool, ppp: f32) {
        let Some(h) = &self.hay else { return };
        self.trazo = Some(Trazo { pone, ultimo: a, antes: h.obra.mascara.clone(), zona: NADA });
        self.pregunta = false;
        self.pintar_hasta(a, ppp);
    }

    fn soltar(&mut self) {
        let (Some(t), Some(h)) = (self.trazo.take(), &mut self.hay) else { return };
        if t.zona.0 >= t.zona.2 {
            return;
        }
        let ahora = std::mem::replace(&mut h.obra.mascara, t.antes);
        let v = h.obra.copiar(t.zona);
        h.obra.mascara = ahora;
        self.apuntar(t.zona, v);
    }

    /// Lo que había ahí, para poder volver.
    fn apuntar(&mut self, z: Zona, v: Vec<u8>) {
        self.atras.push((z, v));
        if self.atras.len() > ATRAS {
            self.atras.remove(0);
        }
        (self.cambiada, self.automatica) = (true, false);
    }

    fn deshacer(&mut self) {
        let (Some((z, v)), Some(h)) = (self.atras.pop(), &mut self.hay) else { return };
        h.obra.pegar(z, &v);
        // Con todo deshecho está como al abrirla.
        (self.cambiada, self.automatica) = (!self.atras.is_empty() || self.cambiada && self.atras.len() + 1 >= ATRAS, false);
        self.ensuciar(z);
    }

    fn a_la_automatica(&mut self) {
        let Some(h) = &mut self.hay else { return };
        let todo = (0, 0, h.obra.tam.0, h.obra.tam.1);
        let v = h.obra.copiar(todo);
        let t = (h.obra.mascara.width() as i32, h.obra.mascara.height() as i32);
        h.obra.mascara = Obra::entera(h.figura.automatica(), t);
        self.apuntar(todo, v);
        self.automatica = true;
        self.todo();
    }

    /// Dice si ha quedado guardada.
    fn guardar(&mut self) -> bool {
        let Some(h) = &self.hay else { return true };
        if self.cambiada {
            let bien = if self.automatica { h.figura.olvidar_lo_corregido() } else { h.figura.corregir(&h.obra.mascara) };
            if !bien {
                self.fallo = true;
                return false;
            }
            crate::widgets::avisar(crate::widgets::Que::Fondo);
        }
        self.cambiada = false;
        true
    }

    /// Dice si hay que cerrar.
    fn pulsar(&mut self, b: Boton) -> bool {
        match b {
            Boton::Poner => self.pone = true,
            Boton::Quitar => self.pone = false,
            Boton::Seguir => self.sigue = !self.sigue,
            Boton::Mover => self.arriba = !self.arriba,
            Boton::Deshacer => self.deshacer(),
            Boton::Automatica => self.a_la_automatica(),
            Boton::Guardar => return self.guardar(),
            Boton::Salir if self.cambiada && !self.pregunta => self.pregunta = true,
            Boton::Salir => return true,
        }
        false
    }

    /// La ventana, justo encima de su pantalla: con varias de distinta escala, winit no acierta.
    fn colocar(&mut self) {
        use windows::core::HSTRING;
        use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};
        let m = self.marco;
        if let Ok(h) = unsafe { FindWindowW(None, &HSTRING::from(di(TITULO))) } {
            self.colocada = true;
            unsafe {
                let _ = SetWindowPos(h, None, m.0, m.1, m.2 - m.0, m.3 - m.1, SWP_NOACTIVATE | SWP_NOZORDER);
                let _ = SetForegroundWindow(h);
            }
        }
    }

    /// Dice si hay que cerrar.
    fn ui(&mut self, ctx: &Context) -> bool {
        if let Ok(h) = self.llega.try_recv() {
            self.nada = h.is_none();
            self.hay = h;
            let filas = self.hay.as_ref().map_or(0, |h| (h.obra.tam.1 + TEJA - 1) / TEJA);
            self.tejas = vec![None; (self.columnas() * filas) as usize];
        }
        let ppp = ctx.pixels_per_point();
        let mut cerrar = false;
        let encima = ctx.is_pointer_over_area();
        if self.hay.is_some() {
            let sucesos = ctx.input(|i| i.events.clone());
            for s in sucesos {
                let px = |p: Pos2| pos2(p.x * ppp, p.y * ppp);
                match s {
                    Event::PointerMoved(p) => self.pintar_hasta(px(p), ppp),
                    Event::PointerButton { pos, button: b @ (PointerButton::Primary | PointerButton::Secondary), pressed: true, .. } if !encima && self.trazo.is_none() => {
                        self.empezar(px(pos), self.pone == (b == PointerButton::Primary), ppp)
                    }
                    Event::PointerButton { pressed: false, .. } | Event::PointerGone | Event::WindowFocused(false) => self.soltar(),
                    Event::MouseWheel { delta, .. } => self.radio = (self.radio * 1.12f32.powf(delta.y)).clamp(RADIO.0, RADIO.1),
                    Event::Key { key: Key::Z, pressed: true, modifiers, .. } if modifiers.command && self.trazo.is_none() => self.deshacer(),
                    Event::Key { key: Key::Enter, pressed: true, .. } if self.trazo.is_none() => cerrar |= self.pulsar(Boton::Guardar),
                    _ => {}
                }
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) && self.trazo.is_none() {
            cerrar |= if self.pregunta { std::mem::take(&mut self.pregunta) && false } else { self.pulsar(Boton::Salir) };
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(Color32::from_rgb(18, 16, 28))).show(ctx, |ui| self.lamina(ui, ppp, encima));
        if self.trazo.is_none() {
            if let Some(b) = self.mandos(ctx) {
                cerrar |= self.pulsar(b);
                ctx.request_repaint();
            }
        }
        cerrar
    }

    fn lamina(&mut self, ui: &mut egui::Ui, ppp: f32, encima: bool) {
        let p = ui.painter().clone();
        let todo = ui.max_rect();
        let c = self.columnas();
        let Some(h) = &self.hay else {
            let t = if self.nada { di("Con este fondo no se puede. Hace falta una imagen quieta que llene la pantalla.") } else { di("Buscando la figura del fondo…") };
            p.text(todo.center() - vec2(0.0, 20.0), Align2::CENTER_CENTER, t, fuerte(16.0), Color32::WHITE);
            return;
        };
        let (w, a) = h.obra.tam;
        for (i, t) in self.tejas.iter_mut().enumerate() {
            let (x, y) = (i as i32 % c * TEJA, i as i32 / c * TEJA);
            let z = (x, y, (x + TEJA).min(w), (y + TEJA).min(a));
            let t = t.get_or_insert_with(|| ui.ctx().load_texture("teja", h.obra.ver(z, &h.placas), egui::TextureOptions::NEAREST));
            let en = Rect::from_min_max(pos2(z.0 as f32, z.1 as f32) / ppp, pos2(z.2 as f32, z.3 as f32) / ppp);
            p.image(t.id(), en, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        for (n, z) in &h.placas {
            let r = Rect::from_min_max(pos2(z.0 as f32, z.1 as f32) / ppp, pos2(z.2 as f32, z.3 as f32) / ppp);
            p.rect_stroke(r, CornerRadius::same((26.0 / ppp) as u8), Stroke::new(1.5_f32, Color32::from_white_alpha(120)), StrokeKind::Middle);
            let g = p.layout_no_wrap(n.clone(), fuerte(12.0), Color32::WHITE);
            let donde = if r.top() > 30.0 { r.left_top() + vec2(0.0, -26.0) } else { r.left_bottom() + vec2(0.0, 6.0) };
            p.rect_filled(Rect::from_min_size(donde, g.size() + vec2(16.0, 6.0)), CornerRadius::same(10), Color32::from_black_alpha(170));
            p.galley(donde + vec2(8.0, 3.0), g, Color32::WHITE);
        }
        if encima && self.trazo.is_none() {
            return;
        }
        // El redondel de lo que se va a pintar, a la vista sobre claro y sobre oscuro.
        if let Some(q) = ui.ctx().pointer_latest_pos() {
            ui.ctx().set_cursor_icon(CursorIcon::None);
            let pone = self.trazo.as_ref().map_or(self.pone, |t| t.pone);
            p.circle_stroke(q, self.radio + 1.0, Stroke::new(3.0_f32, Color32::from_black_alpha(120)));
            p.circle_stroke(q, self.radio, Stroke::new(1.5_f32, Color32::WHITE));
            let s = Stroke::new(2.0_f32, Color32::WHITE);
            p.circle_filled(q, 8.0, Color32::from_black_alpha(110));
            p.line_segment([q - vec2(4.0, 0.0), q + vec2(4.0, 0.0)], s);
            if pone {
                p.line_segment([q - vec2(0.0, 4.0), q + vec2(0.0, 4.0)], s);
            }
        }
    }

    fn mandos(&mut self, ctx: &Context) -> Option<Boton> {
        let mut o = None;
        let (ancla, baja) = if self.arriba { (Align2::CENTER_TOP, 18.0) } else { (Align2::CENTER_BOTTOM, -18.0) };
        egui::Area::new("mandos".into()).anchor(ancla, vec2(0.0, baja)).order(egui::Order::Foreground).fade_in(false).show(ctx, |ui| {
            egui::Frame::NONE.fill(capa(0)).corner_radius(24).stroke(Stroke::new(1.0_f32, capa(3))).inner_margin(egui::Margin::symmetric(18, 14)).show(ui, |ui| {
                ui.set_max_width((ctx.screen_rect().width() - 80.0).min(640.0));
                ui.spacing_mut().interact_size.y = 32.0;
                ui.spacing_mut().item_spacing = vec2(8.0, 9.0);
                let da = |ui: &mut egui::Ui, t: &str, pral: bool, b: Boton, o: &mut Option<Boton>| {
                    if boton(ui, t, pral) {
                        *o = Some(b);
                    }
                };
                if self.hay.is_none() {
                    return da(ui, di("Cerrar"), true, Boton::Salir, &mut o);
                }
                if self.pregunta || self.fallo {
                    let t = if self.fallo { di("No se ha podido guardar.") } else { di("Hay cambios sin guardar.") };
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(t).font(fuerte(13.5)).color(tinta()));
                        ui.add_space(10.0);
                        da(ui, di("Guardar"), true, Boton::Guardar, &mut o);
                        da(ui, di("Salir sin guardar"), false, Boton::Salir, &mut o);
                        if boton(ui, di("Seguir pintando"), false) {
                            (self.pregunta, self.fallo) = (false, false);
                        }
                    });
                    return;
                }
                let detras = self.hay.as_ref().is_some_and(|h| !h.placas.is_empty());
                let t = if detras { di("Lo que se ve con sus colores queda delante de tus widgets. Con el botón derecho se hace lo contrario y con la rueda cambia el tamaño.") } else { di("Lo que se ve con sus colores quedará delante de los widgets que pongas por detrás. Con el botón derecho se hace lo contrario y con la rueda cambia el tamaño.") };
                ui.label(egui::RichText::new(t).font(FontId::proportional(12.5)).color(tinta_suave()));
                ui.horizontal(|ui| {
                    da(ui, di("Añadir"), self.pone, Boton::Poner, &mut o);
                    da(ui, di("Quitar"), !self.pone, Boton::Quitar, &mut o);
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(di("Tamaño")).font(FontId::proportional(12.5)).color(tinta_suave()));
                    // Los pequeños se eligen con más detalle.
                    let mut v = ((self.radio - RADIO.0) / (RADIO.1 - RADIO.0)).sqrt();
                    if crate::deslizador(ui, &mut v, 130.0).0 {
                        self.radio = RADIO.0 + v * v * (RADIO.1 - RADIO.0);
                    }
                    ui.add_space(8.0);
                    let mut s = self.sigue;
                    if interruptor(ui, &mut s) {
                        o = Some(Boton::Seguir);
                    }
                    ui.label(egui::RichText::new(di("Seguir los bordes")).font(FontId::proportional(12.5)).color(tinta())).on_hover_text(di("Pinta solo lo que tiene el color de debajo del centro, sin pasarse del borde"));
                });
                ui.horizontal(|ui| {
                    if !self.atras.is_empty() {
                        da(ui, di("Deshacer"), false, Boton::Deshacer, &mut o);
                    }
                    if !self.automatica && (self.cambiada || self.hay.as_ref().is_some_and(|h| h.corregida)) {
                        da(ui, di("Volver a la automática"), false, Boton::Automatica, &mut o);
                    }
                    da(ui, if self.arriba { di("Mover abajo") } else { di("Mover arriba") }, false, Boton::Mover, &mut o);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        da(ui, di("Guardar"), true, Boton::Guardar, &mut o);
                        da(ui, di("Cancelar"), false, Boton::Salir, &mut o);
                    });
                });
            });
        });
        o
    }
}

impl eframe::App for Pincel {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if !self.colocada {
            self.colocar();
        }
        // También con Alt + F4: lo pintado no se pierde sin preguntar.
        if ctx.input(|i| i.viewport().close_requested()) && !self.pulsar(Boton::Salir) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.ui(ctx) {
            self.cambiada = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

const TITULO: &str = "Corregir la figura del fondo";

/// `--pincel <pantalla>`: en la que haga ese número.
pub fn abrir(n: usize) -> eframe::Result {
    pantallas::en_pixeles();
    let hay = pantallas::todas();
    let Some(p) = hay.get(n).or(hay.first()).cloned() else { return Ok(()) };
    if !crate::una_sola_vez("Local\\PersonalizadorPincel") {
        return Ok(());
    }
    let (e, m) = (pantallas::escala(p.marco).unwrap_or(1.0), p.marco);
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(di(TITULO))
            .with_position(pos2(m.0 as f32, m.1 as f32) / e)
            .with_inner_size(vec2((m.2 - m.0) as f32, (m.3 - m.1) as f32) / e)
            .with_decorations(false)
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        di(TITULO),
        opciones,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            crate::seguir_fondo(&cc.egui_ctx);
            crate::poner_estilo(&cc.egui_ctx);
            Ok(Box::new(Pincel::nuevo(&cc.egui_ctx, p)))
        }),
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::paisajes::{Silueta, TODOS};
    use image::{Luma, Rgb};

    /// Un cuadrado claro en un fondo oscuro, sin figura.
    fn cuadro() -> Obra {
        let i = RgbImage::from_fn(320, 180, |x, y| if (100..200).contains(&x) && (40..140).contains(&y) { Rgb([200, 190, 180]) } else { Rgb([30, 40, 60]) });
        Obra::nueva(i, (320, 180), &Figura::Nuestra(&TODOS[0]), None)
    }

    #[test]
    fn se_pone_y_se_quita() {
        let mut o = cuadro();
        let z = o.sello((50.0, 50.0), 10.0, true, false);
        let en = |o: &Obra, x, y| o.mascara.as_raw()[o.en(x, y)];
        assert_eq!((en(&o, 50, 50), en(&o, 58, 50), en(&o, 62, 50)), (255, 255, 0));
        assert!(z.0 <= 40 && z.2 >= 60);
        o.sello((50.0, 50.0), 4.0, false, false);
        assert_eq!((en(&o, 50, 50), en(&o, 58, 50)), (0, 255));
        // Fuera de la pantalla no hace nada, y en la esquina no se sale.
        assert_eq!(o.sello((-50.0, 20.0), 10.0, true, true), NADA);
        o.sello((0.0, 0.0), 12.0, true, true);
        assert_eq!(en(&o, 0, 0), 255);
    }

    #[test]
    fn no_se_pasa_del_borde() {
        let mut o = cuadro();
        // Cerca de la esquina del cuadrado, con un pincel que lo desborda.
        o.sello((108.0, 60.0), 20.0, true, true);
        let en = |x, y| o.mascara.as_raw()[o.en(x, y)];
        assert_eq!((en(120, 60), en(101, 60), en(97, 60), en(92, 60)), (255, 255, 0, 0));
    }

    /// Un fondo más ancho que la pantalla, y una vertical, que Windows corta más por abajo.
    #[test]
    fn cae_donde_toca() {
        let f = Figura::Suya("x.jpg".into());
        let punto = |w: u32, h: u32, x: u32, y: u32| Silueta::de(GrayImage::from_fn(w, h, move |a, b| Luma([if a / 10 == x / 10 && b / 10 == y / 10 { 255 } else { 0 }])));
        for (m, (x, y)) in [((400, 100), (200, 50)), ((200, 400), (100, 120))] {
            let o = Obra::nueva(RgbImage::new(200, 100), m, &f, Some(punto(m.0, m.1, x, y)));
            // Lo mismo que taparía sin haberla corregido.
            let t = punto(m.0, m.1, x, y).trozo((200, 100), (0, 0), (200, 100)).unwrap();
            let v = o.copiar((0, 0, 200, 100));
            assert!(v.iter().any(|v| *v == 255) && t.iter().zip(&v).all(|(a, b)| a.abs_diff(*b) < 60), "{m:?}");
            // Y guardada, igual.
            let s = Silueta::a_mano(o.mascara.clone(), f.corte()).trozo((200, 100), (0, 0), (200, 100)).unwrap();
            assert!(s.iter().zip(&v).all(|(a, b)| a.abs_diff(*b) < 90), "{m:?}");
        }
    }

    fn con(o: Obra) -> Pincel {
        let t = o.tam;
        let (m, r) = channel();
        m.send(Some(Abierto { obra: o, figura: Figura::Nuestra(&TODOS[0]), placas: vec![], corregida: false })).unwrap();
        Pincel::con((0, 0, t.0, t.1), r)
    }

    /// Una pincelada con el ratón, y vuelta atrás.
    #[test]
    fn se_deshace() {
        let ctx = Context::default();
        crate::poner_estilo(&ctx);
        let mut p = con(cuadro());
        let mut v = |e: Vec<Event>| {
            let entra = egui::RawInput { events: e, screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0))), ..Default::default() };
            let _ = ctx.run(entra, |ctx| assert!(!p.ui(ctx)));
            let h = p.hay.as_ref().unwrap();
            (h.obra.mascara.iter().filter(|m| **m > 127).count(), p.atras.len(), p.cambiada)
        };
        let b = |x: f32, button, pressed| Event::PointerButton { pos: pos2(x, 70.0), button, pressed, modifiers: Default::default() };
        assert_eq!(v(vec![]), (0, 0, false));
        v(vec![Event::PointerMoved(pos2(140.0, 70.0))]);
        let uno = v(vec![b(140.0, PointerButton::Primary, true), Event::PointerMoved(pos2(170.0, 90.0)), b(170.0, PointerButton::Primary, false)]);
        assert!(uno.0 > 3000 && uno.1 == 1 && uno.2, "{uno:?}");
        // Con el derecho se quita.
        let dos = v(vec![b(150.0, PointerButton::Secondary, true), b(150.0, PointerButton::Secondary, false)]);
        assert!(dos.0 < uno.0 && dos.1 == 2);
        let z = || Event::Key { key: Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::COMMAND };
        assert_eq!(v(vec![z()]), uno);
        assert_eq!(v(vec![z()]), (0, 0, false));
    }

    /// Lo pintado se guarda, vale en vez de lo encontrado, y se puede volver. En una carpeta de datos aparte.
    #[test]
    #[ignore]
    fn se_guarda() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        let f = Figura::Nuestra(TODOS.iter().find(|p| p.clave == "surfista").unwrap());
        let suma = |f: &Figura| f.silueta().unwrap().trozo((1920, 1080), (0, 0), (1920, 1080)).map_or(0, |v| v.iter().map(|v| *v as u64).sum::<u64>());
        f.olvidar_lo_corregido();
        let antes = suma(&f);
        let mut o = Obra::nueva(RgbImage::new(1920, 1080), f.medidas((1920, 1080)).unwrap(), &f, f.silueta());
        o.sello((200.0, 200.0), 100.0, true, false);
        assert!(f.corregir(&o.mascara) && f.corregida() && f.lista());
        let ahora = suma(&f);
        println!("{antes} -> {ahora}");
        assert!(ahora > antes + 7_000_000);
        // Guardada otra vez sin tocarla, no cambia.
        let o = Obra::nueva(RgbImage::new(1920, 1080), f.medidas((1920, 1080)).unwrap(), &f, f.silueta());
        assert!(f.corregir(&o.mascara) && suma(&f) == ahora);
        assert!(f.olvidar_lo_corregido() && !f.corregida() && suma(&f) == antes);
    }

    /// La pantalla entera con varios fondos, y lo que tarda cada pincelada. En `DONDE`.
    #[test]
    #[ignore]
    fn en_fotos() {
        let mut t = eframe::Taller::default();
        t.escala = 1.25;
        crate::poner_estilo(&t.ctx);
        crate::colores(&t.ctx);
        // Un trazo por encima de algo que no es figura, en cada uno.
        for (c, v) in [("surfista", [(1500.0, 200.0), (1700.0, 260.0)]), ("caballero", [(960.0, 640.0), (1010.0, 760.0)]), ("ave", [(400.0, 700.0), (640.0, 760.0)])] {
            let Some(p) = TODOS.iter().find(|p| p.clave == c) else { continue };
            let f = Figura::Nuestra(p);
            let i = RgbImage::from_raw(1920, 1080, p.dibujar(1920, 1080, &p.suyos, true)).unwrap();
            let (m, r) = channel();
            let placas = vec![(di("Música").to_string(), (700, 420, 1180, 640)), (di("Reloj").to_string(), (1380, 90, 1800, 300))];
            m.send(Some(Abierto { obra: Obra::nueva(i, f.medidas((1920, 1080)).unwrap(), &f, f.silueta()), figura: f, placas, corregida: true })).unwrap();
            let mut q = Pincel::con((0, 0, 1920, 1080), r);
            let mut l = eframe::Lamina::nueva(0, 1).unwrap();
            let mut dibuja = |q: &mut Pincel, e: Vec<Event>| {
                let ya = std::time::Instant::now();
                t.dibujar(&mut l, (0, 0), (1920, 1080), egui::RawInput { events: e, ..Default::default() }, |ctx| { q.ui(ctx); });
                ya.elapsed().as_secs_f64() * 1e3
            };
            dibuja(&mut q, vec![]);
            dibuja(&mut q, vec![]);
            let pt = |p: (f32, f32)| pos2(p.0 / 1.25, p.1 / 1.25);
            let b = |p, pressed| Event::PointerButton { pos: pt(p), button: PointerButton::Primary, pressed, modifiers: Default::default() };
            let mut peor = dibuja(&mut q, vec![Event::PointerMoved(pt(v[0])), b(v[0], true)]);
            for n in 1..=8 {
                let k = n as f32 / 8.0;
                peor = f64::max(peor, dibuja(&mut q, vec![Event::PointerMoved(pt((v[0].0 + (v[1].0 - v[0].0) * k, v[0].1 + (v[1].1 - v[0].1) * k)))]));
            }
            dibuja(&mut q, vec![b(v[1], false)]);
            dibuja(&mut q, vec![]);
            dibuja(&mut q, vec![]);
            t.dibujar(&mut l, (0, 0), (1920, 1080), Default::default(), |ctx| {
                q.ui(ctx);
                crate::revisa(ctx, "pincel");
            });
            println!("{c}: lo más lento, {peor:.1} ms");
            crate::foto(&l, &format!("pincel-{c}"));
        }
        // Lo demás que puede decir.
        for (n, q) in [("nada", None), ("pregunta", Some(cuadro()))] {
            let mut q = match q {
                Some(o) => con(o),
                None => {
                    let (m, r) = channel();
                    m.send(None).unwrap();
                    Pincel::con((0, 0, 320, 180), r)
                }
            };
            let mut l = eframe::Lamina::nueva(0, 2).unwrap();
            for i in 0..3 {
                t.dibujar(&mut l, (0, 0), (1200, 700), Default::default(), |ctx| {
                    q.ui(ctx);
                    q.pregunta = n == "pregunta";
                    if i == 2 {
                        crate::revisa(ctx, "pincel");
                    }
                });
            }
            crate::foto(&l, &format!("pincel-{n}"));
        }
    }
}
