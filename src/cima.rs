//! El panel de arriba del diseño «Una pieza»: sale del marco al llevar el ratón al centro del borde de arriba, sin
//! quitarle el foco a nadie, y se recoge al apartarlo. Mientras no se ve, no existe su ventana.

use crate::cajon::{Movimiento, Sitio};
use crate::miniaturas::sin_marco;
use crate::tablero::{self, boton_de_musica, cielo, dibujar_cielo, recortado, recortado_en, Orden, Tablero};
use crate::tono::{acento, capa, segundo, sobre_acento};
use crate::{ambiente, blanco, dia_semana, dias_del_mes, fuerte, glifo, hwnd, mi_pantalla, pantallas, recortar_panel, tema, tinta, tinta_suave, titular, Barra, Borde, Panel};
use eframe::egui::{self, pos2, vec2, Align2, Context, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::SetWindowSubclass;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE};

const TITULO: &str = "PersonalizadorBarra cima";
const HUECO: f32 = 8.0;
const AIRE: f32 = 12.0;
/// Hora, mes, equipo, tiempo y música.
const ANCHOS: [f32; 5] = [104.0, 222.0, 92.0, 158.0, 158.0];
const ALTO: f32 = 214.0;
/// Lo que espera al apartar el ratón, por si vuelve.
const AGUANTA: Duration = Duration::from_millis(320);

static MIRAR: AtomicBool = AtomicBool::new(false);
static PEDIDO: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
pub struct Cima {
    mov: Option<Movimiento>,
    ventana: isize,
    sitio: Option<Rect>,
    fuera: Option<Instant>,
}

impl Cima {
    pub fn abierta(&self) -> bool {
        self.mov.is_some()
    }

    pub fn cerrar(&mut self) {
        if let Some(m) = &mut self.mov {
            m.cerrar();
        }
    }
}

fn medida() -> Vec2 {
    vec2(ANCHOS.iter().sum::<f32>() + HUECO * (ANCHOS.len() - 1) as f32 + 2.0 * AIRE, ALTO + 2.0 * AIRE)
}

fn raton() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.ok().map(|_| (p.x, p.y))
}

/// En lo más alto, en el tercio central.
fn toca(p: (i32, i32), m: pantallas::Marco) -> bool {
    let tercio = (m.2 - m.0) / 3;
    (m.1..m.1 + 3).contains(&p.1) && (m.0 + tercio..m.2 - tercio).contains(&p.0)
}

/// Lo llama el vigía en cada vuelta. Con una ventana maximizada ahí están sus pestañas y botones: hay que quedarse más.
pub fn en_lo_alto(vueltas: &mut u32) -> bool {
    let ahi = MIRAR.load(Relaxed)
        && raton().is_some_and(|p| toca(p, pantallas::mia()))
        && [VK_LBUTTON, VK_RBUTTON].iter().all(|k| unsafe { GetAsyncKeyState(k.0 as i32) } >= 0);
    *vueltas = if ahi { *vueltas + 1 } else { 0 };
    let ya = ahi && *vueltas == if crate::llena_la_pantalla(pantallas::mia()) { 6 } else { 2 };
    if ya {
        PEDIDO.store(true, Relaxed);
    }
    ya
}

impl Barra {
    /// La tira del marco en ese borde, en puntos: de ahí salen los cajones.
    pub fn orilla(&self, b: Borde, mon: Rect, ppp: f32) -> Rect {
        if let (true, Some(f)) = (b == self.borde, self.franja) {
            return f / ppp;
        }
        let g = self.marco.grosor() as f32 / ppp;
        match b {
            Borde::Arriba => mon.with_max_y(mon.top() + g),
            Borde::Abajo => mon.with_min_y(mon.bottom() - g),
            Borde::Izquierda => mon.with_max_x(mon.left() + g),
            Borde::Derecha => mon.with_min_x(mon.right() - g),
        }
    }

    pub fn cima_ui(&mut self, ctx: &Context, libre: bool) {
        // Con la barra arriba, ahí están sus iconos.
        MIRAR.store(tema::una_pieza() && !self.esconder && self.borde != Borde::Arriba, Relaxed);
        if PEDIDO.swap(false, Relaxed) && libre && !self.cima.abierta() && !ambiente::pantalla_completa() {
            self.cima = Cima { mov: Some(Movimiento::nuevo()), ..Default::default() };
        }
        let Some(mov) = &mut self.cima.mov else { return };
        if self.panel.is_some() || self.lanzador.abierto() || self.tapada.is_some() || !tema::una_pieza() {
            mov.cerrar();
        }
        let ppp = ctx.pixels_per_point();
        let mon = mi_pantalla() / ppp;
        let f = self.orilla(Borde::Arriba, mon, ppp);
        let sitio = Sitio::del_marco(Borde::Arriba, f, mon, medida());
        let caja = Rect::from_min_size((sitio.pos * ppp).round(), (sitio.tam * ppp).round());
        // Vale también la tira de arriba, que deja pasar el ratón.
        let vale = Rect::from_min_max(pos2(caja.left(), mon.top() * ppp - 1.0), caja.max).expand2(vec2(0.0, 6.0));
        let dentro = raton().is_some_and(|p| vale.contains(pos2(p.0 as f32, p.1 as f32)));
        self.cima.fuera = if dentro { None } else { self.cima.fuera.or(Some(Instant::now())) };
        if let (Some(m), true) = (&mut self.cima.mov, self.cima.fuera.is_some_and(|t| t.elapsed() > AGUANTA)) {
            m.cerrar();
        }
        let colocar = |v: isize| unsafe {
            let (x, y, w, al) = (caja.min.x as i32, caja.min.y as i32, caja.width() as i32, caja.height() as i32);
            let _ = SetWindowPos(hwnd(v), Some(HWND_TOPMOST), x, y, w, al, SWP_NOACTIVATE);
            recortar_panel(hwnd(v), w, al, 0, true);
        };
        if self.cima.sitio.replace(caja) != Some(caja) && self.cima.ventana != 0 {
            colocar(self.cima.ventana);
        }
        let (ventana, mov) = (&mut self.cima.ventana, self.cima.mov.as_ref());
        let tablero = &mut self.tablero;
        let mut pide = None;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("cima"),
            egui::ViewportBuilder::default()
                .with_title(TITULO)
                .with_inner_size(sitio.tam)
                .with_position(sitio.pos)
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_active(false)
                .with_taskbar(false)
                .with_resizable(false),
            |ctx, _| {
                if *ventana == 0 {
                    *ventana = crate::otras::ventana_mia(TITULO).map_or(0, |h| h.0 as isize);
                    if *ventana != 0 {
                        let _ = unsafe { SetWindowSubclass(hwnd(*ventana), Some(sin_marco), 1, 0) };
                        colocar(*ventana);
                    }
                }
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let plano = ui.layer_id();
                    sitio.pintar(ui.painter());
                    pide = contenido(ui, sitio.dentro.shrink(AIRE), tablero);
                    if let Some(m) = mov {
                        m.mover(ui.ctx(), plano, &sitio);
                    }
                });
            },
        );
        ctx.request_repaint_after(Duration::from_millis(100));
        if self.cima.mov.as_ref().is_some_and(|m| m.cerrado()) {
            self.cima = Cima::default();
            if self.panel != Some(Panel::Calendario) {
                self.tablero.cerrar();
            }
            ctx.request_repaint();
        }
        if let Some(tiempo) = pide {
            self.cima = Cima::default();
            self.alternar_panel(ctx, Panel::Calendario);
            if tiempo {
                self.tablero.con_pronostico();
            }
        }
    }
}

/// Las cinco tarjetas. Devuelve algo si se pide el panel grande: `true`, por el tiempo.
fn contenido(ui: &mut Ui, r: Rect, t: &mut Tablero) -> Option<bool> {
    t.empezar(ui.ctx());
    let mut x = r.left();
    let c = ANCHOS.map(|a| {
        let q = Rect::from_min_size(pos2(x, r.top()), vec2(a, r.height()));
        x += a + HUECO;
        q
    });
    for q in c {
        ui.painter().rect_filled(q, crate::pluma::hoja(16), capa(1));
    }
    hora_ui(ui, c[0]);
    let mes = mes_ui(ui, c[1]);
    equipo_ui(ui, c[2], t);
    let tiempo = tiempo_ui(ui, c[3], t);
    musica_ui(ui, c[4], t);
    if tiempo { Some(true) } else { mes.then_some(false) }
}

/// El tablero de arriba y el del calendario, en `DONDE`.
#[cfg(test)]
#[test]
#[ignore]
fn tableros_en_foto() {
    assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
    let mut taller = eframe::Taller::default();
    crate::poner_estilo(&taller.ctx);
    for (nombre, w, h) in [("cima", ANCHOS.iter().sum::<f32>() + 4.0 * HUECO, ALTO), ("tablero", tablero::ANCHO, 434.0), ("pronostico", tablero::ANCHO, 434.0)] {
        let mut l = eframe::Lamina::nueva(0, 1).unwrap();
        let mut t = Tablero::default();
        if nombre == "pronostico" {
            t.con_pronostico();
        }
        for n in 0..12 {
            taller.dibujar(&mut l, (0, 0), (w as i32 + 20, h as i32 + 20), Default::default(), |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE.fill(capa(0))).show(ctx, |ui| {
                    let r = Rect::from_min_size(pos2(10.0, 10.0), vec2(w, h));
                    if nombre == "cima" { contenido(ui, r, &mut t); } else { t.ui(ui, r, &mut false) }
                });
                if n == 11 {
                    crate::revisa(ctx, nombre);
                }
            });
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
        crate::foto(&l, nombre);
    }
}

fn hora_ui(ui: &Ui, r: Rect) {
    let (t, p, c) = (unsafe { GetLocalTime() }, ui.painter(), r.center().x);
    let dia = crate::idioma::dias_largo()[(t.wDayOfWeek as usize).min(6)];
    let medio = Align2::CENTER_CENTER;
    p.text(pos2(c, r.top() + 44.0), medio, format!("{:02}", t.wHour), titular(40.0), acento());
    p.text(pos2(c, r.top() + 90.0), medio, format!("{:02}", t.wMinute), titular(40.0), tinta());
    p.text(pos2(c, r.top() + 130.0), medio, dia, fuerte(14.0), segundo());
    p.text(pos2(c, r.top() + 149.0), medio, crate::idioma::fecha_corta(t.wDay, t.wMonth as usize), FontId::proportional(13.0), tinta_suave());
    p.text(pos2(c, r.bottom() - 32.0), medio, crate::di("Encendido"), FontId::proportional(11.0), tinta_suave());
    p.text(pos2(c, r.bottom() - 17.0), medio, tablero::encendido(), fuerte(12.0), tinta());
}

fn tablero_mes(m: u16) -> &'static str {
    crate::idioma::meses_largo()[(m.max(1) as usize - 1).min(11)]
}

/// El mes, con lo que asoma del anterior y del siguiente. Pulsarlo abre el calendario.
fn mes_ui(ui: &Ui, r: Rect) -> bool {
    let t = unsafe { GetLocalTime() };
    let (a, m, hoy) = (t.wYear as i32, t.wMonth.clamp(1, 12) as u32, t.wDay as i32);
    let resp = ui.interact(r, Id::new("cima-mes"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r, crate::pluma::hoja(16), blanco(8));
    }
    p.text(pos2(r.center().x, r.top() + 19.0), Align2::CENTER_CENTER, format!("{} {a}", tablero_mes(t.wMonth)), fuerte(13.5), acento());
    let (paso, alto) = ((r.width() - 20.0) / 7.0, 25.5);
    let en = |col: i32, y: f32| pos2(r.left() + 10.0 + paso * (col as f32 + 0.5), r.top() + y);
    for (k, d) in crate::idioma::dias_corto().iter().enumerate() {
        p.text(en(k as i32, 41.0), Align2::CENTER_CENTER, d.to_lowercase(), fuerte(10.5), tinta_suave());
    }
    let (primero, dm) = (dia_semana(a, m, 1) as i32, dias_del_mes(a, m) as i32);
    let dp = if m == 1 { 31 } else { dias_del_mes(a, m - 1) as i32 };
    for k in 0..42 {
        let d = k - primero + 1;
        let (n, otro) = if d < 1 { (dp + d, true) } else if d > dm { (d - dm, true) } else { (d, false) };
        let c = en(k % 7, 62.0 + alto * (k / 7) as f32);
        let es = !otro && n == hoy;
        if es {
            p.circle_filled(c, 11.5, acento());
        }
        let tono = if es { sobre_acento() } else if otro { blanco(62) } else { tinta() };
        p.text(c, Align2::CENTER_CENTER, n.to_string(), if es { fuerte(12.0) } else { FontId::proportional(12.0) }, tono);
    }
    resp.clicked()
}

/// Procesador, memoria y disco, en columnas.
fn equipo_ui(ui: &Ui, r: Rect, t: &Tablero) {
    let e = t.equipo();
    let parte = |(a, b): (u64, u64)| if b == 0 { 0.0 } else { a as f32 / b as f32 };
    let p = ui.painter();
    for (i, (v, g, que)) in [(e.procesador, '\u{E950}', crate::di("Procesador")), (parte(e.memoria), '\u{E964}', crate::di("Memoria")), (parte(e.disco), '\u{EDA2}', crate::di("Disco"))].into_iter().enumerate() {
        let x = r.left() + r.width() * (i as f32 + 0.5) / 3.0 + (1.0 - i as f32) * 2.0;
        let pista = Rect::from_min_max(pos2(x - 3.0, r.top() + 34.0), pos2(x + 3.0, r.bottom() - 34.0));
        let tono = [acento(), tinta(), segundo()][i];
        p.text(pos2(x, r.top() + 19.0), Align2::CENTER_CENTER, format!("{:.0}%", v * 100.0), fuerte(10.5), tinta());
        p.rect_filled(pista, CornerRadius::same(3), capa(3));
        let lleno = pista.with_min_y(pista.bottom() - (pista.height() * v.clamp(0.0, 1.0)).max(6.0));
        p.rect_filled(lleno, CornerRadius::same(3), tono);
        glifo(p, pos2(x, r.bottom() - 18.0), g, 14.0, tono);
        let zona = Rect::from_center_size(pos2(x, r.center().y), vec2(r.width() / 3.0, r.height()));
        ui.interact(zona, Id::new(("cima-equipo", i)), Sense::hover()).on_hover_text(que);
    }
}

fn tiempo_ui(ui: &Ui, r: Rect, t: &mut Tablero) -> bool {
    let (lugar, tiempo) = t.clima(ui.ctx());
    let resp = ui.interact(r, Id::new("cima-tiempo"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(r, crate::pluma::hoja(16), blanco(8));
    }
    let c = r.center().x;
    let centro = |y: f32, g: std::sync::Arc<egui::Galley>| {
        p.galley(pos2(c - g.size().x / 2.0, r.top() + y - g.size().y / 2.0), g, tinta());
    };
    match (lugar, tiempo) {
        (Some(l), Some(t)) => {
            let (que, dicho) = cielo(t.codigo);
            centro(19.0, recortado_en(ui, &l, fuerte(13.5), acento(), r.width() - 20.0));
            dibujar_cielo(p, pos2(c - 30.0, r.top() + 62.0), 24.0, que, t.de_dia);
            p.text(pos2(c + 4.0, r.top() + 62.0), Align2::LEFT_CENTER, format!("{}°", t.temp), titular(28.0), tinta());
            centro(98.0, recortado(ui, dicho, 12.5, tinta_suave(), r.width() - 16.0));
            let dias: Vec<_> = t.dias.iter().take(4).enumerate().collect();
            let paso = (r.width() - 16.0) / dias.len().max(1) as f32;
            for (i, d) in dias {
                let x = r.left() + 8.0 + paso * (i as f32 + 0.5);
                p.text(pos2(x, r.top() + 128.0), Align2::CENTER_CENTER, tablero::nombre_dia(i, d), FontId::proportional(11.0), tinta_suave());
                dibujar_cielo(p, pos2(x, r.top() + 148.0), 9.5, cielo(d.codigo).0, true);
                p.text(pos2(x, r.top() + 168.0), Align2::CENTER_CENTER, format!("{}°", d.max), fuerte(11.5), tinta());
                p.text(pos2(x, r.top() + 184.0), Align2::CENTER_CENTER, format!("{}°", d.min), FontId::proportional(11.0), tinta_suave());
            }
        }
        (Some(_), None) => centro(ALTO / 2.0, recortado(ui, crate::di("Consultando el tiempo…"), 12.5, tinta_suave(), r.width() - 16.0)),
        (None, _) => {
            centro(ALTO / 2.0 - 9.0, recortado_en(ui, crate::di("El tiempo"), fuerte(13.5), tinta(), r.width() - 16.0));
            centro(ALTO / 2.0 + 10.0, recortado(ui, crate::di("Pulsa para elegir ciudad"), 12.0, tinta_suave(), r.width() - 16.0));
        }
    }
    resp.clicked()
}

/// La portada en un círculo, con lo que lleva sonado alrededor.
fn musica_ui(ui: &Ui, r: Rect, t: &mut Tablero) {
    let (m, portada) = t.musica(ui.ctx());
    let p = ui.painter();
    let c = pos2(r.center().x, r.top() + 64.0);
    const RADIO: f32 = 42.0;
    match &portada {
        Some(t) => egui::Image::new(t).corner_radius(RADIO as u8).paint_at(ui, Rect::from_center_size(c, Vec2::splat(RADIO * 2.0))),
        None => {
            p.circle_filled(c, RADIO, capa(2));
            p.text(c, Align2::CENTER_CENTER, "♪", FontId::proportional(28.0), tinta_suave());
        }
    }
    let Some(m) = m else {
        p.text(pos2(c.x, r.top() + 136.0), Align2::CENTER_CENTER, crate::di("No suena nada"), FontId::proportional(12.5), tinta_suave());
        return;
    };
    arco(p, c, RADIO + 7.0, 1.0, capa(3));
    if m.dura > 1.0 {
        arco(p, c, RADIO + 7.0, (m.segundo() / m.dura) as f32, acento());
    }
    for (y, g) in [(134.0, recortado_en(ui, &m.titulo, fuerte(13.0), tinta(), r.width() - 20.0)), (152.0, recortado(ui, &m.artista, 12.0, tinta_suave(), r.width() - 20.0))] {
        p.galley(pos2(c.x - g.size().x / 2.0, r.top() + y - g.size().y / 2.0), g, tinta());
    }
    for (i, o) in [Orden::Anterior, Orden::Pausa, Orden::Siguiente].into_iter().enumerate() {
        let q = pos2(c.x + 38.0 * (i as f32 - 1.0), r.bottom() - 26.0);
        let resp = ui.interact(Rect::from_center_size(q, vec2(34.0, 34.0)), Id::new(("cima-mando", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() || i == 1 {
            p.circle_filled(q, 16.0, if resp.hovered() { capa(3) } else { capa(2) });
        }
        boton_de_musica(p, q, o, m.sonando, 1.0);
        if resp.clicked() {
            t.mandar(o);
        }
    }
}

/// Un trazo que empieza arriba y gira hacia la derecha. `v`, qué parte de la vuelta.
fn arco(p: &egui::Painter, c: Pos2, radio: f32, v: f32, tono: egui::Color32) {
    const N: usize = 72;
    let v = v.clamp(0.0, 1.0);
    let n = ((N as f32 * v).ceil() as usize).max(1);
    let puntos = (0..=n).map(|i| {
        let (s, k) = (std::f32::consts::TAU * v * i as f32 / n as f32).sin_cos();
        c + vec2(s, -k) * radio
    });
    p.add(egui::Shape::line(puntos.collect(), Stroke::new(3.0f32, tono)));
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_sale_en_el_centro_de_arriba() {
        let m = (435, -1080, 2355, 0);
        assert!(toca((1395, -1080), m) && toca((1395, -1078), m));
        assert!(!toca((1395, -1070), m) && !toca((500, -1080), m) && !toca((2300, -1080), m) && !toca((1395, 0), m));
    }
}
