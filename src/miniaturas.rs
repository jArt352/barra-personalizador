//! Las ventanas abiertas de un programa, en vivo, junto a su icono. La imagen la pone Windows (DWM) directamente
//! sobre la tarjeta: no se captura nada, y mientras está a la vista no gasta procesador.

use crate::*;
use windows::Win32::Foundation::LRESULT;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

/// Las que se ven a la vez. Si hay más, se pasa por ellas con la rueda o con las flechas del pie.
const TOPE: usize = 12;
const TITULO: &str = "PersonalizadorBarra miniaturas";
const FOTO: egui::Vec2 = vec2(232.0, 130.5);
const AIRE: f32 = 9.0;
const CABECERA: f32 = 30.0;
const HUECO: f32 = 6.0;
const ESQUINA: f32 = 18.0;
/// El pie que dice cuáles se ven, cuando no están todas.
const PIE: f32 = 30.0;
/// Lo que se espera con el ratón quieto en un icono antes de enseñarlas.
const ESPERA: Duration = Duration::from_millis(420);
/// Lo que se espera en otro icono, sin acercarse al panel, antes de cambiar a sus ventanas.
const CRUCE: Duration = Duration::from_millis(130);

struct Foto {
    ventana: isize,
    enlace: isize,
    sitio: RECT,
}

#[derive(Default)]
struct Fotos(Vec<Foto>);

impl Fotos {
    /// Enseña `ventana` centrada en `zona` (píxeles dentro de `destino`), sin deformarla. Dice si se ve.
    fn poner(&mut self, destino: HWND, ventana: isize, zona: RECT) -> bool {
        unsafe {
            let i = match self.0.iter().position(|f| f.ventana == ventana) {
                Some(i) => i,
                None => {
                    let Ok(enlace) = DwmRegisterThumbnail(destino, hwnd(ventana)) else { return false };
                    self.0.push(Foto { ventana, enlace, sitio: RECT::default() });
                    self.0.len() - 1
                }
            };
            let f = &mut self.0[i];
            let Ok(t) = DwmQueryThumbnailSourceSize(f.enlace) else { return false };
            // Minimizada desde el principio, Windows solo tiene su barra de título.
            let se_ve = t.cx > 0 && t.cy > 60;
            let sitio = if se_ve { ajustar((t.cx, t.cy), zona) } else { RECT { right: 1, ..Default::default() } };
            if sitio != f.sitio {
                f.sitio = sitio;
                let p = DWM_THUMBNAIL_PROPERTIES {
                    dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                    rcDestination: sitio,
                    opacity: 255,
                    fVisible: se_ve.into(),
                    ..Default::default()
                };
                let _ = DwmUpdateThumbnailProperties(f.enlace, &p);
            }
            se_ve
        }
    }

    fn quedarse(&mut self, ids: &[isize]) {
        self.0.retain(|f| {
            let sigue = ids.contains(&f.ventana);
            if !sigue {
                let _ = unsafe { DwmUnregisterThumbnail(f.enlace) };
            }
            sigue
        });
    }
}

impl Drop for Fotos {
    fn drop(&mut self) {
        self.quedarse(&[]);
    }
}

/// El rectángulo más grande con esas proporciones, centrado en la zona. Una ventana pequeña no se agranda.
fn ajustar((an, al): (i32, i32), z: RECT) -> RECT {
    let (zw, zh) = ((z.right - z.left) as f32, (z.bottom - z.top) as f32);
    let k = (zw / an as f32).min(zh / al as f32).min(1.0);
    let (w, h) = ((an as f32 * k).round() as i32, (al as f32 * k).round() as i32);
    let (x, y) = (z.left + (zw as i32 - w) / 2, z.top + (zh as i32 - h) / 2);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

/// Columnas y filas a la vista para `n` tarjetas: a lo largo de la barra mientras quepan, y nunca más de `TOPE`.
fn reparto(n: usize, vertical: bool, pantalla: egui::Vec2) -> (usize, usize) {
    let t = tarjeta();
    let caben = |largo: f32, una: f32| (((largo - 20.0 - HUECO) / (una + HUECO)) as usize).max(1);
    // La barra ocupa unos 90 puntos en un lado; el pie, unos pocos abajo.
    let (dx, dy) = if vertical { (90.0, 0.0) } else { (0.0, 90.0) };
    let (cx, cy) = (caben(pantalla.x - dx, t.x), caben(pantalla.y - dy - PIE, t.y));
    if vertical {
        let filas = n.min(cy).clamp(1, 4);
        (n.div_ceil(filas).min(cx).min(TOPE / filas), filas)
    } else {
        let columnas = n.min(cx).clamp(1, if n > TOPE { 4 } else { 5 });
        (columnas, n.div_ceil(columnas).min(cy).min(TOPE.div_ceil(columnas)))
    }
}

/// Al pulsar en una ventana recortada que no toma el foco, Windows le pinta encima su barra de título. Aquí no hay
/// marco que pintar ni que activar.
pub unsafe extern "system" fn sin_marco(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    // Sin nombre en la documentación: con ellos el tema dibuja el título y el borde.
    const TITULO_DEL_TEMA: u32 = 0xAE;
    const BORDE_DEL_TEMA: u32 = 0xAF;
    match msg {
        WM_NCPAINT | TITULO_DEL_TEMA | BORDE_DEL_TEMA => LRESULT(0),
        WM_NCACTIVATE => LRESULT(1),
        _ => unsafe { DefSubclassProc(h, msg, w, l) },
    }
}

/// Lo mismo para los paneles, que sí toman el foco: hay que enterarse de que se activan, pero sin pintarlo (el -1).
/// Se ve cuando Windows no les da el foco y, en su lugar, los hace parpadear.
pub unsafe extern "system" fn sin_titulo(h: HWND, msg: u32, w: WPARAM, l: LPARAM, id: usize, d: usize) -> LRESULT {
    match msg {
        WM_NCACTIVATE => unsafe { DefSubclassProc(h, msg, w, LPARAM(-1)) },
        _ => unsafe { sin_marco(h, msg, w, l, id, d) },
    }
}

fn tarjeta() -> egui::Vec2 {
    vec2(FOTO.x + 2.0 * AIRE, FOTO.y + CABECERA + 2.0 * AIRE)
}

/// Las que están a la vista.
pub struct Abiertas {
    clave: String,
    /// El icono, en puntos de pantalla.
    ancla: Rect,
    /// Pedidas con un clic: aguantan más al apartar el ratón.
    fijas: bool,
    visto: Instant,
    ventana: isize,
    /// Dónde está el panel, en píxeles de pantalla.
    caja: Rect,
    /// Con qué medida y para qué icono se colocó: mientras no cambie, no se mueve.
    colocado: (egui::Vec2, Rect, egui::Pos2),
    /// La primera fila a la vista, si no caben todas; sin decidir hasta el primer dibujo.
    fila: Option<usize>,
    /// Lo que ha girado la rueda sin llegar todavía a una fila.
    rueda: f32,
    /// De camino al panel por encima de otro icono: lo más cerca que ha llegado el ratón, y cuándo.
    cruce: Option<(f32, Instant)>,
    fotos: Fotos,
}

#[derive(Default)]
pub struct Miniaturas {
    abiertas: Option<Abiertas>,
    espera: Option<(String, Instant)>,
    /// Este icono acaba de usarse: no se enseñan otra vez hasta que el ratón salga de él.
    callado: Option<String>,
}

impl Abiertas {
    /// El ratón pasa por otro icono: ¿va hacia el panel? Yendo en diagonal a una tarjeta se rozan los vecinos.
    fn de_camino(&mut self, borde: Borde, (x, y): (f32, f32)) -> bool {
        let falta = match borde {
            Borde::Izquierda => self.caja.left() - x,
            Borde::Derecha => x - self.caja.right(),
            Borde::Abajo => y - self.caja.bottom(),
            Borde::Arriba => self.caja.top() - y,
        };
        match self.cruce {
            Some((antes, cuando)) if falta > antes - 2.0 => cuando.elapsed() < CRUCE,
            _ => {
                self.cruce = Some((falta, Instant::now()));
                true
            }
        }
    }
}

impl Miniaturas {
    pub fn de(&self, clave: &str) -> bool {
        self.abiertas.as_ref().is_some_and(|a| a.clave == clave)
    }

    pub fn a_la_vista(&self) -> bool {
        self.abiertas.is_some()
    }

    fn cerrar(&mut self) {
        if let Some(a) = self.abiertas.take() {
            self.callado = Some(a.clave);
        }
        self.espera = None;
    }
}

impl Barra {
    /// `sobre`: el icono bajo el ratón. `pulsado`: el que se acaba de pulsar. `libre`: no hay nada más abierto.
    pub fn miniaturas_ui(&mut self, ctx: &Context, huecos: &[Hueco], sobre: Option<(usize, Rect)>, pulsado: Option<(usize, Rect)>, libre: bool) {
        let m = &mut self.miniaturas;
        if !libre {
            m.cerrar();
            return;
        }
        // Al soltar el botón, el icono pulsado puede no contar como «bajo el ratón» en ese dibujo.
        let sobre = pulsado.or(sobre).filter(|(i, _)| huecos[*i].tipo == Tipo::App);
        if m.callado.as_ref().is_some_and(|c| sobre.is_none_or(|(i, _)| huecos[i].clave != *c)) {
            m.callado = None;
        }
        let mut abrir: Option<(usize, Rect, bool)> = None;
        if let Some((i, rect)) = sobre {
            let h = &huecos[i];
            let suyas = !h.ventanas.is_empty();
            if pulsado.is_some() {
                if h.ventanas.len() < 2 || m.abiertas.as_ref().is_some_and(|a| a.fijas && a.clave == h.clave) {
                    m.cerrar();
                    m.callado = Some(h.clave.clone());
                } else {
                    abrir = Some((i, rect, true));
                }
            } else if !suyas {
                m.abiertas = None;
                m.espera = None;
            } else if let Some(a) = &mut m.abiertas {
                // Ya hay unas a la vista: al pasar a otro icono se cambia casi sin esperar.
                if a.clave == h.clave {
                    a.cruce = None;
                } else if a.de_camino(self.borde, cursor_en_pantalla()) {
                    a.visto = Instant::now();
                    ctx.request_repaint_after(CRUCE);
                } else {
                    abrir = Some((i, rect, false));
                }
            } else if m.callado.is_none() {
                let desde = match &m.espera {
                    Some((c, t)) if *c == h.clave => *t,
                    _ => {
                        m.espera = Some((h.clave.clone(), Instant::now()));
                        Instant::now()
                    }
                };
                match ESPERA.checked_sub(desde.elapsed()) {
                    Some(falta) if !falta.is_zero() => ctx.request_repaint_after(falta),
                    _ => abrir = Some((i, rect, false)),
                }
            }
        } else {
            m.espera = None;
        }
        if let Some((i, rect, fijas)) = abrir {
            let clave = huecos[i].clave.clone();
            let ancla = rect.translate(self.posicion.to_vec2());
            (m.espera, m.callado) = (None, None);
            match &mut m.abiertas {
                Some(a) => {
                    if a.clave != clave {
                        a.fila = None;
                    }
                    (a.clave, a.ancla, a.fijas, a.visto, a.cruce) = (clave, ancla, fijas, Instant::now(), None);
                }
                None => {
                    m.abiertas = Some(Abiertas {
                        clave,
                        ancla,
                        fijas,
                        visto: Instant::now(),
                        ventana: 0,
                        caja: Rect::NOTHING,
                        colocado: (egui::Vec2::ZERO, Rect::NOTHING, egui::Pos2::ZERO),
                        fila: None,
                        rueda: 0.0,
                        cruce: None,
                        fotos: Fotos::default(),
                    })
                }
            }
        }

        let Some(mut a) = m.abiertas.take() else { return };
        let Some(h) = huecos.iter().find(|h| h.clave == a.clave).filter(|h| !h.ventanas.is_empty()) else { return };
        let (cx, cy) = cursor_en_pantalla();
        let ppp = ctx.pixels_per_point();
        // Entre el icono y el panel hay un hueco que el ratón tiene que poder cruzar.
        let dentro = a.caja.expand(18.0 * ppp).contains(pos2(cx, cy));
        if dentro || sobre.is_some_and(|(i, _)| huecos[i].clave == a.clave) {
            a.visto = Instant::now();
        } else if a.visto.elapsed().as_millis() > if a.fijas { 900 } else { 240 } {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        if self.dibujar_miniaturas(ctx, h, &mut a) {
            self.miniaturas.callado = Some(a.clave);
        } else {
            self.miniaturas.abiertas = Some(a);
        }
    }

    /// Dice si ya se eligió una y hay que cerrarlas.
    fn dibujar_miniaturas(&mut self, ctx: &Context, h: &Hueco, a: &mut Abiertas) -> bool {
        let ppp = ctx.pixels_per_point();
        let mon = mi_pantalla() / ppp;
        let vertical = matches!(self.borde, Borde::Izquierda | Borde::Derecha);
        let n = h.ventanas.len();
        let (columnas, filas) = reparto(n, vertical, mon.size());
        let hay_mas = n > columnas * filas;
        let tope_fila = n.div_ceil(columnas).saturating_sub(filas);
        let frente = unsafe { GetForegroundWindow().0 as isize };
        // Se empieza donde esté la ventana en uso, para no tener que buscarla.
        let en_uso = || h.ventanas.iter().position(|v| *v == frente).map_or(0, |k| (k / columnas + 1).saturating_sub(filas));
        let mut fila = a.fila.unwrap_or_else(en_uso).min(tope_fila);
        let t = tarjeta();
        let tam = vec2(
            columnas as f32 * (t.x + HUECO) - HUECO + 2.0 * HUECO,
            filas as f32 * (t.y + HUECO) - HUECO + 2.0 * HUECO + if hay_mas { PIE } else { 0.0 },
        );
        let f = self.franja.map_or(a.ancla, |r| Rect::from_min_max(r.min / ppp, r.max / ppp));
        let centrar = |c: f32, largo: f32, m: egui::Rangef| (c - largo / 2.0).min(m.max - largo - 10.0).max(m.min + 10.0);
        let c = a.ancla.center();
        let mut pos = match self.borde {
            Borde::Izquierda => pos2(f.right() + 14.0, centrar(c.y, tam.y, mon.y_range())),
            Borde::Derecha => pos2(f.left() - 14.0 - tam.x, centrar(c.y, tam.y, mon.y_range())),
            Borde::Abajo => pos2(centrar(c.x, tam.x, mon.x_range()), f.top() - 14.0 - tam.y),
            Borde::Arriba => pos2(centrar(c.x, tam.x, mon.x_range()), f.bottom() + 14.0),
        };
        let (medida, icono, antes) = a.colocado;
        if icono == a.ancla {
            if medida == tam {
                pos = antes;
            } else {
                // Al cerrar una encoge: sin apartarse del ratón, para poder seguir con las demás.
                let (x, y) = cursor_en_pantalla();
                let q = pos2(x, y) / ppp;
                if a.caja.contains(pos2(x, y)) {
                    let cerca = |p: f32, largo: f32, q: f32| p.clamp(q - largo + 20.0, q - 20.0);
                    if vertical {
                        pos.y = cerca(pos.y, tam.y, q.y);
                    } else {
                        pos.x = cerca(pos.x, tam.x, q.x);
                    }
                }
            }
        }
        a.colocado = (tam, a.ancla, pos);
        let caja = Rect::from_min_size((pos * ppp).round(), (tam * ppp).round());
        let cambia = caja != a.caja;
        a.caja = caja;
        let colocar = |v: isize| unsafe {
            let (x, y, w, al) = (caja.min.x as i32, caja.min.y as i32, caja.width() as i32, caja.height() as i32);
            let _ = SetWindowPos(hwnd(v), Some(HWND_TOPMOST), x, y, w, al, SWP_NOACTIVATE);
            recortar_panel(hwnd(v), w, al, (ESQUINA * ppp).round() as i32, true);
        };
        // Antes de dibujar: así el contenido ya sale con la medida nueva.
        if cambia && a.ventana != 0 {
            colocar(a.ventana);
        }
        let (mut elegida, mut fuera, mut de_menu) = (None, None, None);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("miniaturas"),
            egui::ViewportBuilder::default()
                .with_title(TITULO)
                .with_inner_size(tam)
                .with_position(pos)
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_active(false)
                .with_taskbar(false)
                .with_resizable(false),
            |ctx, _| {
                if a.ventana == 0 {
                    a.ventana = crate::otras::ventana_mia(TITULO).map_or(0, |h| h.0 as isize);
                    if a.ventana != 0 {
                        let _ = unsafe { SetWindowSubclass(hwnd(a.ventana), Some(sin_marco), 1, 0) };
                        colocar(a.ventana);
                    }
                }
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let r = ui.max_rect();
                    vidrio_con(ui.painter(), r, ESQUINA as u8);
                    if hay_mas {
                        pie(ui, r, n, columnas, filas, tope_fila, &mut fila, &mut a.rueda);
                    }
                    let desde = fila * columnas;
                    let a_la_vista = &h.ventanas[desde..(desde + columnas * filas).min(n)];
                    a.fotos.quedarse(a_la_vista);
                    for (k, id) in a_la_vista.iter().enumerate() {
                        // Con más de las que caben van por filas, que es como se mueven.
                        let (col, fila) = if vertical && !hay_mas { (k / filas, k % filas) } else { (k % columnas, k / columnas) };
                        let min = r.min + vec2(HUECO + col as f32 * (t.x + HUECO), HUECO + fila as f32 * (t.y + HUECO));
                        let rc = Rect::from_min_size(min, t);
                        let titulo = self.ventanas.iter().find(|w| w.id == *id).map_or(h.nombre.as_str(), |w| &w.titulo);
                        let resp = ui.interact(rc, Id::new(("miniatura", *id)), Sense::click());
                        let aspa = Rect::from_center_size(pos2(rc.right() - 21.0, rc.top() + AIRE + 11.0), vec2(24.0, 24.0));
                        let cierra = ui.interact(aspa, Id::new(("cerrar-miniatura", *id)), Sense::click());
                        let encima = resp.hovered() || cierra.hovered();
                        let p = ui.painter();
                        if encima || *id == frente {
                            p.rect_filled(rc, crate::pluma::hoja(13), velo(if encima { 34 } else { 16 }));
                        }
                        if *id == frente {
                            p.rect_stroke(rc, crate::pluma::hoja(13), Stroke::new(1.5f32, acento()), StrokeKind::Inside);
                        }
                        let ic = Rect::from_center_size(pos2(rc.left() + AIRE + 10.0, aspa.center().y), vec2(20.0, 20.0));
                        let dibujo = self.tex.get(&h.ruta).and_then(|t| t.as_ref()).map(|t| t.id());
                        let todo = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                        if let Some(d) = dibujo {
                            p.image(d, ic, todo, Color32::WHITE);
                        }
                        let x = if dibujo.is_some() { ic.right() + 8.0 } else { ic.left() };
                        let fin = if encima { aspa.left() - 4.0 } else { rc.right() - AIRE - 2.0 };
                        let mut j = egui::text::LayoutJob::simple_singleline(titulo.to_string(), FontId::proportional(13.0), tinta());
                        j.wrap = egui::text::TextWrapping::truncate_at_width(fin - x);
                        let g = p.layout_job(j);
                        p.galley(pos2(x, ic.center().y - g.size().y / 2.0), g, tinta());
                        if encima {
                            if cierra.hovered() {
                                p.rect_filled(aspa, CornerRadius::same(8), Color32::from_rgb(196, 43, 28));
                            }
                            let tono = Stroke::new(1.5f32, if cierra.hovered() { Color32::WHITE } else { tinta_suave() });
                            let c = aspa.center();
                            p.line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], tono);
                            p.line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], tono);
                        }
                        let zona = Rect::from_min_size(rc.min + vec2(AIRE, AIRE + CABECERA), FOTO);
                        let px = |v: f32| (v * ppp).round() as i32;
                        let z = RECT { left: px(zona.left()), top: px(zona.top()), right: px(zona.right()), bottom: px(zona.bottom()) };
                        if a.ventana == 0 || !a.fotos.poner(hwnd(a.ventana), *id, z) {
                            // Sin imagen (minimizada antes de abrir la barra): su icono en grande.
                            p.rect_filled(zona, CornerRadius::same(8), blanco(10));
                            if let Some(d) = dibujo {
                                p.image(d, Rect::from_center_size(zona.center() - vec2(0.0, 8.0), vec2(48.0, 48.0)), todo, Color32::WHITE);
                            }
                            let c = pos2(zona.center().x, zona.bottom() - 18.0);
                            p.text(c, egui::Align2::CENTER_CENTER, crate::di("Minimizada"), FontId::proportional(12.0), tinta_suave());
                        }
                        if cierra.clicked() || resp.middle_clicked() {
                            fuera = Some(*id);
                        } else if resp.clicked() {
                            elegida = Some(*id);
                        } else if resp.secondary_clicked() {
                            de_menu = Some(*id);
                        }
                    }
                });
            },
        );
        a.fila = Some(fila);
        if let Some(id) = fuera {
            cerrar_ventanas(&[id]);
            self.vigia.ya();
        }
        if let Some(id) = elegida {
            traer(id);
        }
        if let Some(id) = de_menu {
            let mut v: Vec<menu::Nodo> = mover::menu(&pantallas::todas(), mover::donde_estan(&[id]).as_deref(), &[id]).into_iter().collect();
            v.push(menu::orden(crate::di("Cerrar ventana"), Accion::CerrarVentanas(vec![id])));
            let fr = self.franja.unwrap_or(Rect::NOTHING);
            let z = (fr.left() as i32, fr.top() as i32, fr.right() as i32, fr.bottom() as i32);
            self.menu_abierto = Some(menu::abrir(v, self.borde, z, ctx.clone()));
        }
        elegida.is_some() || de_menu.is_some()
    }
}

/// «1–12 de 15», con una flecha a cada lado. También atiende a la rueda, que vale en todo el panel.
#[allow(clippy::too_many_arguments)]
fn pie(ui: &mut egui::Ui, r: Rect, n: usize, columnas: usize, filas: usize, tope: usize, fila: &mut usize, rueda: &mut f32) {
    const PASO: f32 = 40.0;
    *rueda += ui.ctx().input(|i| i.raw_scroll_delta.y);
    let pasos = (*rueda / PASO).trunc();
    *rueda -= pasos * PASO;
    let mut mover = -pasos as isize;
    let y = r.bottom() - HUECO / 2.0 - PIE / 2.0;
    for (lado, sirve) in [(-1.0f32, *fila > 0), (1.0, *fila < tope)] {
        let b = Rect::from_center_size(pos2(r.center().x + lado * 78.0, y), vec2(34.0, 24.0));
        let resp = ui.interact(b, Id::new(("pasar-miniaturas", lado > 0.0)), Sense::click());
        if sirve && resp.hovered() {
            ui.painter().rect_filled(b, CornerRadius::same(8), velo(34));
        }
        if sirve && resp.clicked() {
            mover += lado as isize;
        }
        let tono = Stroke::new(1.5f32, if sirve { tinta() } else { blanco(40) });
        let c = b.center();
        ui.painter().line_segment([c + vec2(-5.0, -2.5 * lado), c + vec2(0.0, 2.5 * lado)], tono);
        ui.painter().line_segment([c + vec2(0.0, 2.5 * lado), c + vec2(5.0, -2.5 * lado)], tono);
    }
    let nueva = fila.saturating_add_signed(mover).min(tope);
    if nueva != *fila {
        *fila = nueva;
        ui.ctx().request_repaint();
    }
    let desde = *fila * columnas;
    let texto = crate::frase!("{}–{} de {n}", desde + 1, (desde + columnas * filas).min(n));
    ui.painter().text(pos2(r.center().x, y), egui::Align2::CENTER_CENTER, texto, FontId::proportional(13.0), tinta_suave());
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_imagen_no_se_deforma_ni_se_sale() {
        let z = RECT { left: 10, top: 20, right: 242, bottom: 150 };
        assert_eq!(ajustar((1920, 1080), z), RECT { left: 10, top: 20, right: 241, bottom: 150 });
        let alta = ajustar((400, 1000), z);
        assert_eq!((alta.right - alta.left, alta.bottom - alta.top), (52, 130));
        assert_eq!(alta.left - z.left, z.right - alta.right);
        // Una pequeña se queda como está.
        assert_eq!(ajustar((100, 80), z), RECT { left: 76, top: 45, right: 176, bottom: 125 });
    }

    #[test]
    fn siempre_caben() {
        for pantalla in [vec2(1920.0, 1080.0), vec2(1280.0, 720.0), vec2(1097.0, 617.0)] {
            for vertical in [true, false] {
                for n in 1..=40 {
                    let (c, f) = reparto(n, vertical, pantalla);
                    assert!(c >= 1 && f >= 1);
                    let t = tarjeta();
                    let pie = if n > c * f { PIE } else { 0.0 };
                    let (w, h) = (c as f32 * (t.x + HUECO) + HUECO, f as f32 * (t.y + HUECO) + HUECO + pie);
                    let (dx, dy) = if vertical { (90.0, 0.0) } else { (0.0, 90.0) };
                    assert!(w < pantalla.x - dx && h < pantalla.y - dy, "{n}: {w}×{h} en {pantalla}");
                    if pantalla.y > 1000.0 {
                        assert!(c * f >= n.min(TOPE), "{n} en {c}×{f}");
                    }
                    // La última fila siempre se alcanza.
                    let tope = n.div_ceil(c).saturating_sub(f);
                    assert!((tope + f) * c >= n && tope * c < n);
                }
            }
        }
    }
}
