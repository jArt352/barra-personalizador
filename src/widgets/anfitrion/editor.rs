//! Cambiar un widget ahí mismo, en el escritorio: un marco con tiradores a su alrededor y, al lado, un panel. Todo se ve al
//! momento. Las dos ventanas y sus letras existen solo mientras se edita.

use super::*;
use crate::configuracion::{boton, opcion};
use crate::tono::{acento, capa};
use crate::widgets::sonido::{self, deslizador, Sonido};
use crate::widgets::{colores, como_se_llama, giro, letras, letras_que_hay, FONDOS};
use crate::{fuerte, tinta, tinta_suave};
use eframe::egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle};
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Lo que mide el panel.
const PANEL: (f32, f32) = (332.0, 740.0);
/// Lo que sobresale el marco alrededor del widget.
const FUERA: f32 = 46.0;
const TAMANO: (f32, f32) = (0.6, 2.5);

/// Lo que se ha tocado en el panel.
enum Cambio {
    Orden(Orden),
    Tamano(f32),
    Inclina([f32; 3]),
    Sonido(Sonido),
    Deshacer,
    Archivo,
    Listo,
}

/// Lo que se está arrastrando del marco.
enum Tira {
    /// Desde qué punto se mide, a qué distancia se cogió, el tamaño que tenía y qué parte de la caja no se mueve.
    Esquina(Pos2, f32, f32, (f32, f32)),
    /// El centro, y los grados que hay entre donde se cogió y el giro.
    Giro(Pos2, f32),
}

struct Hoja {
    h: isize,
    lamina: Lamina,
    sitio: (i32, i32),
    tam: (i32, i32),
    toques: Toques,
    proxima: Option<Instant>,
}

impl Drop for Hoja {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(hwnd(self.h));
        }
    }
}

impl Hoja {
    fn nueva(n: u64, escribe: bool) -> Option<Self> {
        let h = unsafe { CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST, CLASE, w!("Editar widget"), WS_POPUP, 0, 0, 10, 10, None, None, None, None).ok()? };
        if escribe {
            unsafe { SetWindowLongPtrW(h, GWLP_USERDATA, 1) };
        }
        let h = h.0 as isize;
        let Some(lamina) = Lamina::nueva(h, n) else {
            unsafe {
                let _ = DestroyWindow(hwnd(h));
            }
            return None;
        };
        Some(Hoja { h, lamina, sitio: (0, 0), tam: (0, 0), toques: Toques::default(), proxima: Some(Instant::now()) })
    }

    fn poner(&self) {
        unsafe {
            ORDENANDO.set(true);
            let _ = SetWindowPos(hwnd(self.h), Some(HWND_TOPMOST), self.sitio.0, self.sitio.1, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            ORDENANDO.set(false);
        }
    }
}

pub(super) struct Editor {
    pub id: u32,
    /// Como estaba al empezar.
    antes: Widget,
    taller: Taller,
    panel: Hoja,
    marco: Hoja,
    /// Las esquinas del widget y el tirador de giro, dentro del marco.
    puntos: ([Pos2; 4], Pos2),
    tira: Option<Tira>,
    /// Dónde está de verdad la parte que no se mueve: con números enteros se iría corriendo.
    ancla: Option<((f32, f32), (f32, f32), (i32, i32))>,
    estado: Estado,
    llegan: Receiver<Llega>,
    manda: Sender<Llega>,
    /// El panel ya ha estado delante: si ahora hay otra ventana, se cierra.
    delante: bool,
}

enum Llega {
    Letras(Vec<Letra>),
    Nueva(Option<Letra>),
}

/// Lo que recuerda el panel.
#[derive(Default)]
pub(crate) struct Estado {
    pub letras: Option<Vec<Letra>>,
    busca: String,
    muestras: HashMap<&'static str, Option<TextureHandle>>,
    /// La letra que se eligió de un archivo no se entiende.
    mala: bool,
}

/// Dónde está el ratón.
fn raton(_s: &Suceso) -> Pos2 {
    // En las pruebas no se mueve el de verdad: vale lo que dice el mensaje.
    #[cfg(test)]
    unsafe {
        let mut r = Default::default();
        let _ = GetWindowRect(hwnd(_s.h), &mut r);
        pos2((r.left + (_s.l & 0xffff) as i16 as i32) as f32, (r.top + (_s.l >> 16 & 0xffff) as i16 as i32) as f32)
    }
    #[cfg(not(test))]
    {
        let mut c = POINT::default();
        let _ = unsafe { GetCursorPos(&mut c) };
        pos2(c.x as f32, c.y as f32)
    }
}

impl Editor {
    pub fn es_suya(&self, h: isize) -> bool {
        h == self.panel.h || h == self.marco.h
    }

    /// Al lado del widget, donde quepa.
    fn sitio_del_panel(&mut self, c: Caja, libre: Caja) {
        let (w, h) = self.panel.tam;
        let aire = (FUERA * self.taller.escala) as i32;
        let x = if c.2 + aire + w <= libre.2 {
            c.2 + aire
        } else if c.0 - aire - w >= libre.0 {
            c.0 - aire - w
        } else if libre.2 - c.2 > c.0 - libre.0 {
            libre.2 - w - 8
        } else {
            libre.0 + 8
        };
        self.panel.sitio = (x, c.1.clamp(libre.1 + 8, (libre.3 - h - 8).max(libre.1 + 8)));
        self.panel.poner();
    }
}

impl Mundo {
    pub(super) fn editar(&mut self, id: u32) {
        self.cerrar_editor();
        let Some(p) = self.placas.iter().find(|p| p.w.id == id) else { return };
        let q = pantallas::en(p.sitio.0 + p.tam.0 / 2, p.sitio.1 + p.tam.1 / 2);
        let libre = pantallas::con_libre().into_iter().find(|x| x.1 == q.marco).map_or(q.marco, |x| x.2);
        let (Some(mut panel), Some(marco)) = (Hoja::nueva(1, true), Hoja::nueva(2, false)) else { return };
        let mut taller = Taller::default();
        taller.escala = pantallas::escala(q.marco).unwrap_or(1.0);
        crate::poner_estilo(&taller.ctx);
        panel.tam = ((PANEL.0 * taller.escala) as i32, ((PANEL.1 * taller.escala) as i32).min(libre.3 - libre.1 - 16));
        let (manda, llegan) = channel();
        let (m, h) = (manda.clone(), self.anfitrion);
        std::thread::spawn(move || {
            let _ = m.send(Llega::Letras(letras::todas()));
            despertar(h);
        });
        let mut e = Editor {
            id,
            antes: p.w.clone(),
            taller,
            panel,
            marco,
            puntos: Default::default(),
            tira: None,
            ancla: None,
            estado: Estado::default(),
            llegan,
            manda,
            delante: false,
        };
        e.sitio_del_panel(p.caja(), libre);
        unsafe {
            let _ = SetForegroundWindow(hwnd(e.panel.h));
        }
        self.editor = Some(e);
        // Un visualizador se mueve mientras se edita, aunque no suene nada.
        self.datos.edita = Some(id);
        if let Some(p) = self.placas.iter_mut().find(|p| p.w.id == id) {
            p.proxima = Some(Instant::now());
        }
    }

    pub(super) fn cerrar_editor(&mut self) {
        if self.editor.take().is_some() {
            self.datos.edita = None;
            CURSOR.set(IDC_ARROW);
            self.guardar();
            self.colocar();
        }
    }

    /// Han cambiado las ventanas de delante: si se ha pasado a otra cosa, se acaba.
    pub(super) fn frente_del_editor(&mut self) {
        let Some(e) = &mut self.editor else { return };
        let f = unsafe { GetForegroundWindow() };
        // El cuadro de elegir un archivo es suyo.
        let suya = |h: HWND| e.es_suya(h.0 as isize);
        if suya(f) || suya(unsafe { GetAncestor(f, GA_ROOTOWNER) }) {
            e.delante = true;
        } else if e.delante && !self.placas.iter().any(|p| p.h == f.0 as isize) {
            self.cerrar_editor();
        }
    }

    /// Cambia algo del que se edita sin guardar aún. `parte`: la de su caja que no se mueve, de 0 a 1.
    fn vivo(&mut self, parte: (f32, f32), f: impl FnOnce(&mut Widget)) {
        let Some(e) = &mut self.editor else { return };
        let Some(p) = self.placas.iter_mut().find(|p| p.w.id == e.id) else { return };
        let punto = match e.ancla {
            Some((q, punto, sitio)) if q == parte && sitio == p.sitio => punto,
            _ => (p.sitio.0 as f32 + p.tam.0 as f32 * parte.0, p.sitio.1 as f32 + p.tam.1 as f32 * parte.1),
        };
        let marco = pantallas::en(p.sitio.0 + p.tam.0 / 2, p.sitio.1 + p.tam.1 / 2).marco;
        f(&mut p.w);
        p.escalar(marco);
        p.sitio = ((punto.0 - p.tam.0 as f32 * parte.0).round() as i32, (punto.1 - p.tam.1 as f32 * parte.1).round() as i32);
        p.w.sitio = Some((p.sitio.0 - marco.0, p.sitio.1 - marco.1));
        p.proxima = Some(p.pintada + RITMO);
        e.ancla = Some((parte, punto, p.sitio));
        e.panel.proxima = Some(Instant::now());
        self.sin_guardar = Some(Instant::now());
    }

    /// Ya está donde se quería: a su sitio, sin pisar a nadie.
    fn asentar(&mut self) {
        let Some(i) = self.editor.as_ref().and_then(|e| self.placas.iter().position(|p| p.w.id == e.id)) else { return };
        self.soltar(i);
    }

    /// Lo que llega a sus ventanas. Dice si era para ellas.
    pub(super) fn suceso_del_editor(&mut self, s: &Suceso) -> bool {
        let Some(e) = &mut self.editor else { return false };
        let k = e.taller.escala;
        if s.h == e.panel.h {
            let pos = pos2((s.l & 0xffff) as i16 as f32, (s.l >> 16 & 0xffff) as i16 as f32) / k;
            if s.m == WM_KEYDOWN && VIRTUAL_KEY(s.w as u16) == VK_ESCAPE {
                self.cerrar_editor();
                return true;
            }
            if e.panel.toques.tomar(s, pos, &mut self.copia) {
                e.panel.proxima = Some(Instant::now());
            }
            return true;
        }
        if s.h != e.marco.h {
            return false;
        }
        let r = raton(s);
        let en = pos2(r.x - e.marco.sitio.0 as f32, r.y - e.marco.sitio.1 as f32);
        match s.m {
            WM_LBUTTONDOWN => {
                let Some(p) = self.placas.iter().find(|p| p.w.id == e.id) else { return true };
                let c = p.caja();
                let centro = pos2((c.0 + c.2) as f32 / 2.0, (c.1 + c.3) as f32 / 2.0);
                let cerca = |q: Pos2| q.distance(en) < 15.0 * k;
                if cerca(e.puntos.1) {
                    e.tira = Some(Tira::Giro(centro, (r - centro).angle().to_degrees() - p.w.inclina[2]));
                } else if e.puntos.0.into_iter().any(cerca) {
                    // Se queda quieta la esquina de enfrente.
                    let parte = ((r.x < centro.x) as u8 as f32, (r.y < centro.y) as u8 as f32);
                    let fija = pos2(c.0 as f32 + (c.2 - c.0) as f32 * parte.0, c.1 as f32 + (c.3 - c.1) as f32 * parte.1);
                    e.tira = Some(Tira::Esquina(fija, r.distance(fija).max(1.0), p.w.tam, parte));
                }
            }
            WM_MOUSEMOVE => match e.tira {
                Some(Tira::Esquina(fija, d, tam, parte)) => {
                    // De dos en dos por ciento: cada tamaño necesita sus letras.
                    let t = (tam * r.distance(fija) / d * 50.0).round() / 50.0;
                    self.vivo(parte, |w| w.tam = t.clamp(TAMANO.0, TAMANO.1));
                }
                Some(Tira::Giro(centro, d)) => {
                    let g = (r - centro).angle().to_degrees() - d;
                    let g = (g + 180.0).rem_euclid(360.0) - 180.0;
                    let g = if g.abs() < 2.5 { 0.0 } else { g.clamp(-giro::TOPES[2], giro::TOPES[2]) };
                    self.vivo((0.5, 0.5), |w| w.inclina[2] = g);
                }
                None => {
                    let i = e.puntos.0.iter().position(|q| q.distance(en) < 15.0 * k);
                    CURSOR.set(match i {
                        Some(0 | 2) => IDC_SIZENWSE,
                        Some(_) => IDC_SIZENESW,
                        None => IDC_HAND,
                    });
                }
            },
            WM_LBUTTONUP | WM_CAPTURECHANGED => {
                if e.tira.take().is_some() {
                    e.ancla = None;
                    self.asentar();
                }
            }
            _ => {}
        }
        true
    }

    /// Cuándo hay que volver a dibujar algo suyo.
    pub(super) fn cita_del_editor(&self) -> Option<Instant> {
        self.editor.as_ref().and_then(|e| e.panel.proxima.into_iter().chain(e.marco.proxima).min())
    }

    /// El marco sigue al widget, y el panel se dibuja si toca.
    pub(super) fn llevar_editor(&mut self) {
        let Some(mut e) = self.editor.take() else { return };
        let Some(p) = self.placas.iter().find(|p| p.w.id == e.id) else { return };
        let (mut cambios, k, ya) = (vec![], e.taller.escala, Instant::now());
        while let Ok(l) = e.llegan.try_recv() {
            match l {
                Llega::Letras(v) => e.estado.letras = Some(v),
                Llega::Nueva(Some(l)) => {
                    let v = e.estado.letras.get_or_insert_default();
                    if !v.contains(&l) {
                        v.insert(0, l);
                    }
                    e.estado.busca.clear();
                    e.estado.mala = false;
                    cambios.push(Cambio::Orden(Orden::Letra(e.id, Some(l))));
                }
                Llega::Nueva(None) => e.estado.mala = true,
            }
            e.panel.proxima = Some(ya);
        }

        let f = (FUERA * k).round() as i32;
        let (sitio, tam) = ((p.sitio.0 - f, p.sitio.1 - f), (p.tam.0 + 2 * f, p.tam.1 + 2 * f));
        let d = p.dentro;
        let de = |x: i32, y: i32| {
            let q = pos2(x as f32, y as f32);
            p.postura.as_ref().map_or(q, |g| g.afuera(q)) + vec2(f as f32, f as f32)
        };
        let v = [de(0, 0), de(d.0, 0), de(d.0, d.1), de(0, d.1)];
        // El de giro, por arriba; pegado al borde de la pantalla, por abajo.
        let arriba = p.sitio.1 - pantallas::en(p.sitio.0 + p.tam.0 / 2, p.sitio.1 + p.tam.1 / 2).marco.1 > f;
        let (a, b, c) = if arriba { (v[0], v[1], v[3]) } else { (v[3], v[2], v[0]) };
        let medio = a.lerp(b, 0.5);
        let sube = (a - c).normalized() * 28.0 * k;
        let puntos = (v, medio + sube);
        let (otro, movido) = (tam != e.marco.tam || puntos != e.puntos, sitio != e.marco.sitio);
        (e.marco.sitio, e.marco.tam, e.puntos) = (sitio, tam, puntos);
        if otro || e.marco.proxima.take().is_some() {
            e.taller.dibujar(&mut e.marco.lamina, sitio, tam, RawInput::default(), |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| marco_ui(ui.painter(), v.map(|q| q / k), medio / k, puntos.1 / k));
            });
        }
        if movido || otro {
            e.marco.poner();
        }

        if e.panel.proxima.is_some_and(|t| t <= ya) {
            e.panel.proxima = None;
            let t = &mut e.panel.toques;
            let entra = RawInput { events: std::mem::take(&mut t.entrada), focused: t.foco, modifiers: teclas(), ..Default::default() };
            let (estado, w) = (&mut e.estado, &p.w);
            let s = e.taller.dibujar(&mut e.panel.lamina, e.panel.sitio, e.panel.tam, entra, |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| cambios.extend(panel_ui(ui, w, estado)));
            });
            e.panel.proxima = s.otra_vez.map(|d| Instant::now() + d.max(RITMO));
            if let Some(t) = s.copiado {
                self.copia.poner(t);
            }
            CURSOR.set(match s.cursor {
                CursorIcon::PointingHand => IDC_HAND,
                CursorIcon::Text => IDC_IBEAM,
                _ => IDC_ARROW,
            });
        }
        let (manda, panel) = (e.manda.clone(), e.panel.h);
        self.editor = Some(e);
        for c in cambios {
            match c {
                Cambio::Orden(o) => self.cumplir(o),
                Cambio::Tamano(t) => self.vivo((0.5, 0.5), |w| w.tam = t),
                Cambio::Inclina(g) => self.vivo((0.5, 0.5), |w| w.inclina = g),
                Cambio::Sonido(s) => self.vivo((0.5, 0.5), |w| w.sonido = s),
                Cambio::Listo => return self.cerrar_editor(),
                Cambio::Deshacer => {
                    self.guardar();
                    let Some(e) = &mut self.editor else { return };
                    e.ancla = None;
                    if let Some(w) = self.lista.puestos.iter_mut().find(|w| w.id == e.id) {
                        *w = Widget { texto: w.texto.clone(), ..e.antes.clone() };
                    }
                    self.lista.guardar();
                    self.poner_al_dia();
                }
                Cambio::Archivo => {
                    let (m, h) = (manda.clone(), self.anfitrion);
                    std::thread::spawn(move || {
                        if let Some(f) = crate::archivos::elegir(crate::archivos::Que::Letra, panel) {
                            let _ = m.send(Llega::Nueva(letras::anadir(&f)));
                            despertar(h);
                        }
                    });
                }
            }
            if let Some(e) = &mut self.editor {
                e.panel.proxima = Some(Instant::now());
            }
        }
        // Se ha soltado lo que se arrastraba en el panel.
        if let Some(e) = self.editor.as_mut().filter(|e| e.tira.is_none() && !e.taller.ctx.input(|i| i.pointer.any_down())) {
            if e.ancla.take().is_some() {
                self.asentar();
            }
        }
    }
}

fn despertar(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_APP, WPARAM(Que::Dibujar as usize), LPARAM(0));
    }
}

fn marco_ui(g: &egui::Painter, v: [Pos2; 4], medio: Pos2, giro: Pos2) {
    let (sombra, claro) = (Stroke::new(3.0_f32, Color32::from_black_alpha(90)), Stroke::new(1.5_f32, acento()));
    for s in [sombra, claro] {
        for i in 0..4 {
            g.line_segment([v[i], v[(i + 1) % 4]], s);
        }
        g.line_segment([medio, giro], s);
    }
    for q in v.into_iter().chain([giro]) {
        g.circle_filled(q, 8.5, Color32::from_black_alpha(70));
        g.circle(q, 6.5, Color32::WHITE, Stroke::new(2.0_f32, acento()));
    }
}

fn rotulo(ui: &mut egui::Ui, t: &str, valor: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(PANEL.0 - 32.0, 16.0), Sense::hover());
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, t, fuerte(12.5), tinta_suave());
    ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, valor, FontId::proportional(12.5), tinta_suave());
}

/// Un cuadro donde se arrastra hacia dónde mira el widget, con una tarjeta que lo enseña.
fn mirador(ui: &mut egui::Ui, g: [f32; 3]) -> Option<[f32; 3]> {
    let (r, resp) = ui.allocate_exact_size(vec2(148.0, 104.0), Sense::click_and_drag());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(14), capa(1));
    let tenue = Stroke::new(1.0_f32, capa(3));
    p.line_segment([r.center_top() + vec2(0.0, 10.0), r.center_bottom() - vec2(0.0, 10.0)], tenue);
    p.line_segment([r.left_center() + vec2(10.0, 0.0), r.right_center() - vec2(10.0, 0.0)], tenue);
    let t = (72, 46);
    let v = [(0, 0), (t.0, 0), t, (0, t.1)].map(|(x, y)| pos2(x as f32, y as f32));
    let q = giro::postura(t, g);
    let mide = q.as_ref().map_or(t, |q| q.tam);
    let v = v.map(|c| q.as_ref().map_or(c, |q| q.afuera(c)) + r.center().to_vec2() - vec2(mide.0 as f32, mide.1 as f32) / 2.0);
    p.add(egui::Shape::convex_polygon(v.to_vec(), acento().gamma_multiply(0.35), Stroke::new(1.5_f32, acento())));
    let alcance = r.size() / 2.0 - vec2(12.0, 12.0);
    let bola = r.center() + vec2(-g[1] / giro::TOPES[1] * alcance.x, g[0] / giro::TOPES[0] * alcance.y);
    p.circle_filled(bola, 6.0, Color32::WHITE);
    let c = resp.on_hover_cursor(CursorIcon::PointingHand).interact_pointer_pos()?;
    let d = c - r.center();
    let recto = |v: f32| if v.abs() < 3.0 { 0.0 } else { v.round() };
    let n = [recto((d.y / alcance.y).clamp(-1.0, 1.0) * giro::TOPES[0]), recto(-(d.x / alcance.x).clamp(-1.0, 1.0) * giro::TOPES[1]), g[2]];
    (n != g).then_some(n)
}

/// El nombre de esa letra escrito con ella: lo dibuja Windows, y así no hay que cargarlas todas.
fn muestra(l: Letra, (w, h): (i32, i32)) -> Option<egui::ColorImage> {
    use windows::Win32::Graphics::Gdi::*;
    let nombre = l.nombre();
    let (cara, gruesa) = nombre.split_once(" · ").map_or((nombre, false), |n| (n.0, true));
    let cab = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
    unsafe {
        if let Letra::Otra(f) = l {
            if f.archivo.starts_with(crate::datos()) {
                AddFontResourceExW(&windows::core::HSTRING::from(f.archivo.as_path()), FR_PRIVATE, None);
            }
        }
        let dc = CreateCompatibleDC(None);
        let mut p = std::ptr::null_mut();
        let mapa = CreateDIBSection(None, &BITMAPINFO { bmiHeader: cab, ..Default::default() }, DIB_RGB_COLORS, &mut p, None, 0).ok();
        let letra = CreateFontW(-(h * 6 / 10), 0, 0, 0, if gruesa { 700 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET, OUT_TT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, &windows::core::HSTRING::from(cara));
        let r = mapa.map(|m| {
            let (a, b) = (SelectObject(dc, m.into()), SelectObject(dc, letra.into()));
            SetTextColor(dc, windows::Win32::Foundation::COLORREF(0x00ff_ffff));
            SetBkMode(dc, TRANSPARENT);
            let mut t: Vec<u16> = l.se_llama().encode_utf16().collect();
            let mut c = windows::Win32::Foundation::RECT { left: 2, top: 0, right: w, bottom: h };
            DrawTextW(dc, &mut t, &mut c, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
            let _ = GdiFlush();
            let px = std::slice::from_raw_parts(p as *const u32, (w * h) as usize).iter().map(|p| Color32::from_white_alpha((p >> 8) as u8)).collect();
            SelectObject(dc, b);
            SelectObject(dc, a);
            let _ = DeleteObject(m.into());
            egui::ColorImage { size: [w as usize, h as usize], pixels: px }
        });
        let _ = DeleteObject(letra.into());
        let _ = DeleteDC(dc);
        r
    }
}

fn letras_ui(ui: &mut egui::Ui, w: &Widget, e: &mut Estado, alto: f32) -> Option<Cambio> {
    let mut o = None;
    let ancho = PANEL.0 - 32.0;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(ancho - 100.0, 32.0), Sense::hover());
        ui.painter().rect_filled(r, CornerRadius::same(12), capa(1));
        let caja = egui::TextEdit::singleline(&mut e.busca).frame(false).hint_text(crate::di("Buscar una letra")).font(FontId::proportional(13.0)).vertical_align(egui::Align::Center);
        ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(12.0, 4.0)))).add_sized(r.shrink2(vec2(12.0, 4.0)).size(), caja);
        if opcion(ui, crate::di("Archivo…"), 92.0, false) {
            o = Some(Cambio::Archivo);
        }
    });
    if e.mala {
        ui.label(egui::RichText::new(crate::di("Ese archivo no es una letra que se pueda usar.")).size(12.0).color(tinta_suave()));
    }
    let busca = e.busca.trim().to_lowercase();
    let v: Vec<Option<Letra>> = letras_que_hay()
        .chain(e.letras.iter().flatten().copied().map(Some))
        .filter(|l| busca.is_empty() || como_se_llama(*l).to_lowercase().contains(&busca))
        .collect();
    // Los nombres ya vistos ocupan: de vez en cuando se sueltan.
    if e.muestras.len() > 90 {
        e.muestras.clear();
    }
    const FILA: f32 = 30.0;
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical().auto_shrink(false).max_height(alto).show_rows(ui, FILA, v.len(), |ui, filas| {
        for l in &v[filas] {
            let (r, resp) = ui.allocate_exact_size(vec2(ancho - 10.0, FILA), Sense::click());
            let puesta = w.letra == *l;
            let p = ui.painter();
            if puesta || resp.hovered() {
                p.rect_filled(r.shrink2(vec2(0.0, 1.0)), CornerRadius::same(10), if puesta { acento() } else { capa(1) });
            }
            let tono = if puesta { crate::tono::sobre_acento() } else { tinta() };
            let propia = matches!(l, None | Some(Letra::Vorz | Letra::Segoe));
            let k = ui.ctx().pixels_per_point();
            let t = l.filter(|_| !propia).and_then(|l| {
                let t = e.muestras.entry(l.nombre()).or_insert_with(|| {
                    let i = muestra(l, (((ancho - 30.0) * k) as i32, (FILA * k) as i32))?;
                    Some(ui.ctx().load_texture(l.nombre(), i, egui::TextureOptions::LINEAR))
                });
                t.as_ref().map(TextureHandle::id)
            });
            match t {
                Some(t) => {
                    let c = Rect::from_min_size(r.min + vec2(10.0, 0.0), vec2(ancho - 30.0, FILA));
                    p.image(t, c, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tono);
                }
                None => {
                    let letra = FontId::new(15.0, l.filter(|_| propia).map(Letra::familia).unwrap_or_default());
                    p.text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, como_se_llama(*l), letra, tono);
                }
            }
            if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                o = Some(Cambio::Orden(Orden::Letra(w.id, *l)));
            }
        }
    });
    o
}

fn panel_ui(ui: &mut egui::Ui, w: &Widget, e: &mut Estado) -> Option<Cambio> {
    let mut o = None;
    let todo = ui.max_rect();
    ui.painter().rect_filled(todo, CornerRadius::same(22), capa(0));
    ui.painter().rect_stroke(todo, CornerRadius::same(22), Stroke::new(1.0_f32, capa(3)), StrokeKind::Inside);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(todo.shrink2(vec2(16.0, 14.0))));
    let ui = &mut ui;
    ui.spacing_mut().item_spacing = vec2(8.0, 7.0);
    let ancho = PANEL.0 - 32.0;

    let (r, _) = ui.allocate_exact_size(vec2(ancho, 24.0), Sense::hover());
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, w.clase.nombre(), fuerte(16.0), tinta());

    // El estilo, pasando de uno a otro.
    let v = w.clase.estilos();
    let (r, _) = ui.allocate_exact_size(vec2(ancho, 34.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(12), capa(1));
    let solo = v.len() < 2;
    let dice = if solo { w.clase.detalle().to_string() } else { format!("{}  ·  {}", crate::di(v[w.estilo]), crate::frase!("{} de {}", w.estilo + 1, v.len())) };
    let g = crate::tablero::recortado(ui, &dice, 13.0, tinta(), ancho - if solo { 24.0 } else { 80.0 });
    ui.painter().galley(r.center() - g.size() / 2.0, g, tinta());
    for (x, flecha, mas) in [(r.left() + 20.0, "\u{e76b}", v.len() - 1), (r.right() - 20.0, "\u{e76c}", 1)].into_iter().filter(|_| !solo) {
        let c = Rect::from_center_size(pos2(x, r.center().y), vec2(36.0, 30.0));
        let resp = ui.interact(c, ui.id().with(flecha), Sense::click());
        crate::glifo(ui.painter(), c.center(), flecha.chars().next().unwrap_or(' '), 12.0, if resp.hovered() { tinta() } else { tinta_suave() });
        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            o = Some(Cambio::Orden(Orden::Estilo(w.id, (w.estilo + mas) % v.len())));
        }
    }

    rotulo(ui, crate::di("Tamaño"), &format!("{:.0} %", w.tam * 100.0));
    if let Some(t) = deslizador(ui, ancho, w.tam, TAMANO, TAMANO.0) {
        let t = (t * 50.0).round() / 50.0;
        if t != w.tam {
            o = Some(Cambio::Tamano(t));
        }
    }

    rotulo(ui, crate::di("Inclinación"), "");
    ui.horizontal(|ui| {
        if let Some(g) = mirador(ui, w.inclina) {
            o = Some(Cambio::Inclina(g));
        }
        ui.vertical(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(ancho - 156.0, 18.0), Sense::hover());
            ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, crate::frase!("Giro  {:.0}°", w.inclina[2]), FontId::proportional(12.5), tinta_suave());
            let t = giro::TOPES[2];
            if let Some(g) = deslizador(ui, ancho - 156.0, w.inclina[2], (-t, t), 0.0) {
                let g = if g.abs() < 3.0 { 0.0 } else { g.round() };
                if g != w.inclina[2] {
                    o = Some(Cambio::Inclina([w.inclina[0], w.inclina[1], g]));
                }
            }
            ui.add_space(8.0);
            if !giro::plano(&w.inclina) && boton(ui, crate::di("Recto"), false) {
                o = Some(Cambio::Orden(Orden::Recto(w.id)));
            }
        });
    });

    rotulo(ui, crate::di("Fondo"), "");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (f, t) in FONDOS {
            let t = if f == Fondo::Liquido { crate::di("Líquido") } else { crate::di(t) };
            let a = ui.painter().layout_no_wrap(t.to_string(), fuerte(12.5), tinta()).size().x + 20.0;
            if opcion(ui, t, a, w.fondo == f) {
                o = Some(Cambio::Orden(Orden::Fondo(w.id, f)));
            }
        }
    });

    rotulo(ui, crate::di("Color"), "");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 1.0;
        for c in colores() {
            let (r, resp) = ui.allocate_exact_size(vec2(27.0, 28.0), Sense::click());
            let tono = c.map_or_else(acento, |c| crate::tono::con(c.valor(), acento));
            ui.painter().circle_filled(r.center(), 9.0, tono);
            if c.is_none() {
                // El de la barra, con un punto.
                ui.painter().circle_filled(r.center(), 3.0, capa(0));
            }
            if w.color == c || resp.hovered() {
                ui.painter().circle_stroke(r.center(), 12.0, Stroke::new(1.8_f32, if w.color == c { tinta() } else { tinta_suave() }));
            }
            if resp.on_hover_text(c.map_or(crate::di("El de la barra"), |c| c.nombre())).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                o = Some(Cambio::Orden(Orden::Color(w.id, c)));
            }
        }
    });

    rotulo(ui, crate::di("Figura del fondo"), "");
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let detras = w.por_detras();
        for (t, puesta, orden) in [
            (crate::di("Por delante"), !detras, Orden::Delante(w.id, true)),
            (crate::di("Por detrás"), detras, Orden::Delante(w.id, false)),
            (crate::di("Corregirla…"), false, Orden::Figura(w.id)),
        ] {
            if opcion(ui, t, (ancho - 10.0) / 3.0, puesta) {
                o = Some(Cambio::Orden(orden));
            }
        }
    });

    // No lleva letras: en su lugar, cómo se mueve.
    if w.clase == Clase::Visualizador {
        rotulo(ui, crate::di("Sonido"), "");
        if let Some(s) = sonido::mandos(ui, w, ancho) {
            o = Some(Cambio::Sonido(s));
        }
        return pie(ui, todo).or(o);
    }

    rotulo(ui, crate::di("Letra"), if e.letras.is_none() { crate::di("Buscando las instaladas…") } else { "" });
    let queda = ui.available_height() - 32.0 - 7.0 - 32.0 - 12.0 - if e.mala { 22.0 } else { 0.0 };
    ui.scope(|ui| {
        if let Some(c) = letras_ui(ui, w, e, queda.max(60.0)) {
            o = Some(c);
        }
    });
    pie(ui, todo).or(o)
}

fn pie(ui: &mut egui::Ui, todo: Rect) -> Option<Cambio> {
    let mut o = None;
    let pie = Rect::from_min_max(pos2(todo.left() + 16.0, todo.bottom() - 46.0), pos2(todo.right() - 16.0, todo.bottom() - 14.0));
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(pie).layout(egui::Layout::right_to_left(egui::Align::Center)));
    if boton(&mut ui, crate::di("Listo"), true) {
        o = Some(Cambio::Listo);
    }
    if opcion(&mut ui, crate::di("Dejarlo como estaba"), 160.0, false) {
        o = Some(Cambio::Deshacer);
    }
    o
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// El panel y el marco, en `DONDE`.
    #[test]
    #[ignore]
    fn en_foto() {
        let mut t = Taller::default();
        t.escala = 1.25;
        crate::poner_estilo(&t.ctx);
        let w = std::env::var("LISTA").unwrap_or_else(|_| r#"{"id":1,"clase":"Musica","estilo":3,"fondo":"Liquido","tam":1.2,"inclina":[12,-26,6]}"#.into());
        let w: Widget = serde_json::from_str(&w).unwrap();
        let mut e = Estado { letras: Some(letras::todas()), ..Default::default() };
        let mut l = Lamina::nueva(0, 1).unwrap();
        for _ in 0..3 {
            t.dibujar(&mut l, (0, 0), ((PANEL.0 * 1.25) as i32, (std::env::var("ALTO").map_or(PANEL.1, |a| a.parse().unwrap()) * 1.25) as i32), RawInput::default(), |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| drop(panel_ui(ui, &w, &mut e)));
                crate::revisa(ctx, "editor");
            });
        }
        crate::foto(&l, "editor");
    }
}
