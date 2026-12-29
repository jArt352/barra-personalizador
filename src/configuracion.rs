//! Ventana de configuración de la barra: elegir barra, posición, tamaño y fondo, y los complementos.

use crate::tono::{self, acento, oscuro};
use crate::complementos::Complementos;
use crate::modo::{self, Modo};
use crate::pantallas;
use crate::{
    blanco, cargar_ajustes, deslizador, guardar_todo, poner_estilo, Ajustes, Borde, TENUE, TEXTO,
    ZOOM_MAX, ZOOM_MIN,
};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Context, CornerRadius, FontId, Painter, Rect, Sense, Stroke, StrokeKind,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE};

const TITULO: &str = "Configuración de la barra de tareas";
const FONDO: Color32 = Color32::from_rgb(24, 26, 32);
const TARJETA: Color32 = Color32::from_rgb(34, 37, 45);

struct Ventana {
    modo: Modo,
    ajustes: Ajustes,
    ocupado: Arc<AtomicBool>,
    /// El color que tiene puesto.
    titulo: Option<Color32>,
    complementos: Complementos,
    /// La segunda pestaña.
    en_complementos: bool,
    /// El logo de Vorz, quien hace el programa.
    vorz: Option<egui::TextureHandle>,
}

/// La barra de título, del mismo color que la ventana.
fn pintar_titulo(f: Color32) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_BORDER_COLOR};
    unsafe {
        let Ok(h) = FindWindowW(PCWSTR::null(), &HSTRING::from(TITULO)) else { return false };
        let fondo = f.r() as u32 | (f.g() as u32) << 8 | (f.b() as u32) << 16;
        let canto = 0x0040_3A36u32;
        let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &fondo as *const u32 as *const _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &canto as *const u32 as *const _, 4);
        true
    }
}

/// Lo que cabe en la pantalla, sin la barra de título.
fn alto_libre() -> f32 {
    use windows::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSY};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CYSCREEN};
    unsafe {
        let d = GetDC(None);
        let ppp = GetDeviceCaps(Some(d), LOGPIXELSY) as f32 / 96.0;
        ReleaseDC(None, d);
        GetSystemMetrics(SM_CYSCREEN) as f32 / ppp.max(1.0) - 48.0
    }
}

pub fn abrir() -> eframe::Result {
    // Una sola ventana: si ya está abierta, se trae al frente.
    unsafe {
        if let Ok(h) = FindWindowW(PCWSTR::null(), &HSTRING::from(TITULO)) {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
            return Ok(());
        }
    }
    let mut icono = egui::IconData::default();
    if let Ok(i) = image::load_from_memory(include_bytes!("../assets/barra.ico")) {
        let i = i.to_rgba8();
        icono = egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() };
    }
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITULO)
            .with_icon(icono)
            .with_inner_size([600.0, if pantallas::todas().len() > 1 { 714f32 } else { 652.0 }.min(alto_libre())])
            .with_resizable(false)
            .with_maximize_button(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        TITULO,
        opciones,
        Box::new(|cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            crate::seguir_fondo(&cc.egui_ctx);
            pantallas::elegir(&cargar_ajustes().pantalla);
            poner_estilo(&cc.egui_ctx);
            let vorz = image::load_from_memory(include_bytes!("../assets/vorz.png")).ok().map(|i| crate::textura(&cc.egui_ctx, "vorz", 0, &i.to_rgba8()));
            Ok(Box::new(Ventana {
                vorz,
                modo: modo::actual(),
                ajustes: cargar_ajustes(),
                ocupado: Arc::new(AtomicBool::new(false)),
                titulo: None,
                complementos: Complementos::nuevo(&cc.egui_ctx),
                en_complementos: false,
            }))
        }),
    )
}

/// Cierra esta ventana si está abierta, para poder cambiar el programa.
pub fn cerrar() {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    unsafe {
        if let Ok(h) = FindWindowW(PCWSTR::null(), &HSTRING::from(TITULO)) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
}

/// Una pantalla en miniatura con su barra.
fn miniatura(p: &Painter, r: Rect, propia: bool, borde: Borde) {
    p.rect_filled(r, CornerRadius::same(8), Color32::from_rgb(44, 62, 104));
    p.circle_filled(r.center() + vec2(18.0, 6.0), 26.0, Color32::from_rgb(58, 84, 140));
    p.circle_filled(r.center() + vec2(-6.0, 14.0), 20.0, Color32::from_rgb(72, 102, 168));
    if propia {
        let vertical = matches!(borde, Borde::Izquierda | Borde::Derecha);
        let (largo, grueso) = if vertical { (r.height() * 0.66, 13.0) } else { (r.width() * 0.56, 13.0) };
        let c = match borde {
            Borde::Izquierda => pos2(r.left() + 11.0, r.center().y),
            Borde::Derecha => pos2(r.right() - 11.0, r.center().y),
            Borde::Arriba => pos2(r.center().x, r.top() + 11.0),
            Borde::Abajo => pos2(r.center().x, r.bottom() - 11.0),
        };
        let tam = if vertical { vec2(grueso, largo) } else { vec2(largo, grueso) };
        let b = Rect::from_center_size(c, tam);
        p.rect_filled(b, CornerRadius::same(5), Color32::from_rgba_unmultiplied(14, 16, 22, 205));
        p.rect_stroke(b, CornerRadius::same(5), Stroke::new(1.0f32, blanco(70)), StrokeKind::Inside);
        for i in 0..4 {
            let d = (i as f32 - 1.5) * 12.0;
            let q = if vertical { c + vec2(0.0, d) } else { c + vec2(d, 0.0) };
            let tono = [acento(), Color32::from_rgb(255, 176, 92), Color32::from_rgb(120, 224, 160), blanco(200)][i];
            p.rect_filled(Rect::from_center_size(q, vec2(7.0, 7.0)), CornerRadius::same(2), tono);
        }
    } else {
        let b = Rect::from_min_max(pos2(r.left(), r.bottom() - 13.0), r.max);
        p.rect_filled(
            b,
            CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 },
            Color32::from_rgb(28, 30, 38),
        );
        for i in 0..5 {
            let q = b.center() + vec2((i as f32 - 2.0) * 11.0, 0.0);
            p.rect_filled(Rect::from_center_size(q, vec2(6.0, 6.0)), CornerRadius::same(1), blanco(150));
        }
    }
}

fn tarjeta(ui: &mut egui::Ui, titulo: &str, sub: &str, elegida: bool, propia: bool, borde: Borde) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(270.0, 206.0), Sense::click());
    let p = ui.painter();
    let fondo = if elegida { oscuro(TARJETA).lerp_to_gamma(acento(), 0.12) } else { oscuro(TARJETA) };
    p.rect_filled(r, CornerRadius::same(14), fondo);
    let canto = if elegida {
        Stroke::new(2.0f32, acento())
    } else {
        Stroke::new(1.0f32, blanco(if resp.hovered() { 60 } else { 22 }))
    };
    p.rect_stroke(r, CornerRadius::same(14), canto, StrokeKind::Inside);
    let m = Rect::from_min_size(r.min + vec2(16.0, 16.0), vec2(r.width() - 32.0, 118.0));
    miniatura(p, m, propia, borde);
    let c = pos2(r.left() + 27.0, m.bottom() + 28.0);
    p.circle_stroke(c, 8.0, Stroke::new(1.6f32, if elegida { acento() } else { TENUE }));
    if elegida {
        p.circle_filled(c, 4.2, acento());
    }
    p.text(c + vec2(18.0, 0.0), Align2::LEFT_CENTER, titulo, FontId::proportional(15.5), TEXTO);
    p.text(c + vec2(18.0, 21.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.5), TENUE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn fila<R>(ui: &mut egui::Ui, titulo: &str, sub: &str, contenido: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut o = None;
    fila_en(ui, 0.0, titulo, sub, TENUE, |ui| o = Some(contenido(ui)));
    o.unwrap()
}

/// Con hueco a la izquierda para un icono, y más alta si lo lleva. Devuelve dónde está.
pub fn fila_en(ui: &mut egui::Ui, hueco: f32, titulo: &str, sub: &str, tono: Color32, contenido: impl FnOnce(&mut egui::Ui)) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(552.0, if hueco > 0.0 { 68.0 } else { 54.0 }), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(12), oscuro(TARJETA));
    p.rect_stroke(r, CornerRadius::same(12), Stroke::new(1.0f32, blanco(16)), StrokeKind::Inside);
    p.text(r.left_center() + vec2(16.0 + hueco, -9.0), Align2::LEFT_CENTER, titulo, FontId::proportional(14.5), TEXTO);
    p.text(r.left_center() + vec2(16.0 + hueco, 11.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.0), tono);
    let mut hijo = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r.shrink2(vec2(14.0, 6.0)))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    contenido(&mut hijo);
    r
}

pub fn boton(ui: &mut egui::Ui, texto: &str, principal: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(78.0, 32.0), Sense::click());
    let f = if principal { acento() } else { blanco(if resp.hovered() { 28 } else { 14 }) };
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(9), if principal && resp.hovered() { f.lerp_to_gamma(Color32::WHITE, 0.18) } else { f });
    let c = if principal { Color32::from_rgb(18, 22, 32) } else { TEXTO };
    p.text(r.center(), Align2::CENTER_CENTER, texto, FontId::proportional(13.0), c);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn pestana(ui: &mut egui::Ui, texto: &str, puesta: bool) -> bool {
    let g = ui.painter().layout_no_wrap(texto.into(), FontId::proportional(21.0), Color32::PLACEHOLDER);
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(0.0, 9.0), Sense::click());
    ui.painter().galley(r.min, g, if puesta || resp.hovered() { TEXTO } else { TENUE });
    if puesta {
        let raya = Rect::from_min_max(pos2(r.left(), r.bottom() - 3.0), r.max);
        ui.painter().rect_filled(raya, CornerRadius::same(2), acento());
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn interruptor(ui: &mut egui::Ui, v: &mut bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(42.0, 22.0), Sense::click());
    if resp.clicked() {
        *v = !*v;
    }
    let t = ui.ctx().animate_bool(resp.id, *v);
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(11), if *v { acento() } else { blanco(36) });
    let x = r.left() + 11.0 + t * (r.width() - 22.0);
    p.circle_filled(pos2(x, r.center().y), 7.5, if *v { Color32::from_rgb(18, 22, 32) } else { blanco(220) });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Un botón de una fila de opciones. Dice si se acaba de elegir.
fn opcion(ui: &mut egui::Ui, t: &str, ancho: f32, elegida: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ancho, 32.0), Sense::click());
    let p = ui.painter();
    let f = if elegida { acento() } else { blanco(if resp.hovered() { 28 } else { 14 }) };
    p.rect_filled(r, CornerRadius::same(9), f);
    let c = if elegida { Color32::from_rgb(18, 22, 32) } else { TEXTO };
    p.text(r.center(), Align2::CENTER_CENTER, t, FontId::proportional(13.0), c);
    resp.clicked() && !elegida
}

impl Ventana {
    fn elegir(&mut self, m: Modo, ctx: &Context) {
        if self.modo == m || self.ocupado.swap(true, Ordering::Relaxed) {
            return;
        }
        self.modo = m;
        let (ocupado, ctx) = (self.ocupado.clone(), ctx.clone());
        std::thread::spawn(move || {
            match m {
                Modo::Propia => modo::usar_barra(),
                Modo::Windows => modo::usar_windows(),
            }
            ocupado.store(false, Ordering::Relaxed);
            ctx.request_repaint();
        });
    }
}

impl eframe::App for Ventana {
    fn update(&mut self, ctx: &Context, _f: &mut eframe::Frame) {
        let fondo = oscuro(FONDO);
        if self.titulo != Some(fondo) && pintar_titulo(fondo) {
            self.titulo = Some(fondo);
        }
        let marco = egui::Frame::NONE.fill(fondo).inner_margin(egui::Margin::same(24));
        egui::CentralPanel::default().frame(marco).show(ctx, |ui| {
            // Solo se desplaza si la pantalla es baja.
            egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                if let Some(v) = &self.vorz {
                    let tam = v.size_vec2() * (36.0 / v.size_vec2().y);
                    let r = Rect::from_min_size(pos2(ui.max_rect().right() - tam.x, ui.max_rect().top() - 6.0), tam);
                    ui.painter().image(v.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    for (t, otra) in [("Barra de tareas", false), ("Complementos", true)] {
                        if pestana(ui, t, self.en_complementos == otra) {
                            self.en_complementos = otra;
                        }
                    }
                });
                let sub = if self.en_complementos {
                    "Otros programas de Vorz, gratuitos. Se descargan de su página de GitHub al instalarlos."
                } else {
                    "Elige qué barra usa este equipo. El cambio se aplica al momento y se mantiene al reiniciar."
                };
                ui.label(egui::RichText::new(sub).size(13.0).color(TENUE));
                ui.add_space(6.0);
                if self.en_complementos {
                    return self.complementos.ui(ui);
                }
                let mut elegir = None;
                ui.horizontal(|ui| {
                    let propia = self.modo == Modo::Propia;
                    if tarjeta(ui, "Personalizador", "Flotante, de vidrio y adaptable", propia, true, self.ajustes.borde) {
                        elegir = Some(Modo::Propia);
                    }
                    if tarjeta(ui, "Windows", "La barra normal del sistema", !propia, false, self.ajustes.borde) {
                        elegir = Some(Modo::Windows);
                    }
                });
                if let Some(m) = elegir {
                    self.elegir(m, ctx);
                }
                ui.add_space(8.0);

                let mut guardar = false;
                let activa = self.modo == Modo::Propia;
                ui.add_enabled_ui(activa, |ui| {
                    if !activa {
                        ui.set_opacity(0.45);
                    }
                    fila(ui, "Posición", "Borde de la pantalla", |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        // De derecha a izquierda.
                        for (b, t) in [
                            (Borde::Derecha, "Derecha"),
                            (Borde::Arriba, "Arriba"),
                            (Borde::Abajo, "Abajo"),
                            (Borde::Izquierda, "Izquierda"),
                        ] {
                            if opcion(ui, t, 78.0, self.ajustes.borde == b) {
                                self.ajustes.borde = b;
                                guardar = true;
                            }
                        }
                    });
                    let hay = pantallas::todas();
                    if hay.len() > 1 {
                        fila(ui, "Pantalla", "Dónde se muestra", |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            // De derecha a izquierda. No caben más.
                            for (p, t) in hay.iter().zip(pantallas::nombres(&hay)).take(4).rev() {
                                if opcion(ui, &t, if hay.len() > 3 { 96.0 } else { 106.0 }, p.marco == pantallas::mia()) {
                                    self.ajustes.pantalla = p.clave.clone();
                                    pantallas::elegir(&p.clave);
                                    guardar = true;
                                }
                            }
                        });
                    }
                    let sub = format!("{} %", (self.ajustes.zoom * 100.0).round());
                    fila(ui, "Tamaño", &sub, |ui| {
                        let mut v = (self.ajustes.zoom - ZOOM_MIN) / (ZOOM_MAX - ZOOM_MIN);
                        let (cambia, suelta) = deslizador(ui, &mut v, 324.0);
                        if cambia {
                            self.ajustes.zoom = ZOOM_MIN + v * (ZOOM_MAX - ZOOM_MIN);
                        }
                        guardar |= suelta;
                    });
                    fila(ui, "Fondo adaptable", "Continúa los colores de lo que tenga al lado", |ui| {
                        guardar |= interruptor(ui, &mut self.ajustes.ambiente);
                    });
                });
                let mut colores = tono::activo();
                fila(ui, "Colores del fondo de pantalla", "Los mismos en la barra, VorzLetras y VorzTokens", |ui| {
                    if interruptor(ui, &mut colores) {
                        tono::poner(colores);
                    }
                });
                ui.add_enabled_ui(activa, |ui| {
                    if !activa {
                        ui.set_opacity(0.45);
                    }
                    let sub = concat!("Versión ", env!("CARGO_PKG_VERSION"), ". Las nuevas se ponen cuando no usas el equipo");
                    fila(ui, "Actualizar el programa solo", sub, |ui| {
                        guardar |= interruptor(ui, &mut self.ajustes.actualizar);
                    });
                });
                if guardar {
                    guardar_todo(&self.ajustes);
                }
            });
        });

        // Si la barra se mueve o se redimensiona a mano, aquí se refleja.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.ajustes = cargar_ajustes();
            pantallas::elegir(&self.ajustes.pantalla);
            if !self.ocupado.load(Ordering::Relaxed) {
                self.modo = modo::actual();
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(700));
    }
}
