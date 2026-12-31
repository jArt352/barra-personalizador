//! El control de volumen y brillo del borde de la pantalla: sale al cambiar uno de los dos o, si se elige, al llevar
//! el ratón al borde. Mientras no se ve, no existe su ventana.

use crate::miniaturas::sin_marco;
use crate::tono::acento;
use crate::{ambiente, blanco, hwnd, icono_volumen, mi_pantalla, pantallas, recortar_panel, sistema, tinta, tinta_suave, vidrio_con, Barra, Borde, Panel};
use eframe::egui::{self, pos2, vec2, Align2, Context, CornerRadius, FontId, Id, Painter, Pos2, Rect, Sense, Stroke, Ui};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::SetWindowSubclass;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Modo {
    No,
    #[default]
    Cambia,
    Borde,
}

const TITULO: &str = "PersonalizadorBarra lateral";
const ANCHO: f32 = 62.0;
const ALTO: f32 = 232.0;
const ESQUINA: f32 = 20.0;
const DURA: Duration = Duration::from_millis(1700);
const FUNDE: f32 = 0.13;

/// Si hay que mirar el borde, y cuál.
static MIRAR: AtomicU8 = AtomicU8::new(0);
static PEDIDO: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, PartialEq)]
struct Niveles {
    volumen: f32,
    mudo: bool,
    brillo: Option<u8>,
}

#[derive(Default)]
pub struct Lateral {
    pub modo: Modo,
    visto: Option<Niveles>,
    /// Cuál se enseña: volumen, brillo.
    que: (bool, bool),
    desde: Option<Instant>,
    hasta: Option<Instant>,
    ventana: isize,
    sitio: Option<Rect>,
}

/// Qué ha cambiado. El brillo que ajusta solo el sensor de luz va de poco en poco, y no cuenta.
fn distinto(a: Niveles, b: Niveles) -> (bool, bool) {
    let brillo = matches!((a.brillo, b.brillo), (Some(x), Some(y)) if x.abs_diff(y) >= 4);
    ((a.volumen - b.volumen).abs() > 0.004 || a.mudo != b.mudo, brillo)
}

/// En el último píxel del borde, en el tercio central.
fn toca(p: (i32, i32), m: pantallas::Marco, izquierda: bool) -> bool {
    let tercio = (m.3 - m.1) / 3;
    (if izquierda { p.0 == m.0 } else { p.0 == m.2 - 1 }) && (m.1 + tercio..m.3 - tercio).contains(&p.1)
}

/// Lo llama el vigía en cada vuelta: dice si el ratón lleva un momento parado en el borde, sin pulsar nada.
pub fn en_el_borde(vueltas: &mut u32) -> bool {
    let lado = MIRAR.load(Relaxed);
    let mut p = POINT::default();
    let ahi = lado != 0
        && unsafe { GetCursorPos(&mut p) }.is_ok()
        && toca((p.x, p.y), pantallas::mia(), lado == 2)
        && [VK_LBUTTON, VK_RBUTTON].iter().all(|k| unsafe { GetAsyncKeyState(k.0 as i32) } >= 0);
    *vueltas = if ahi { *vueltas + 1 } else { 0 };
    if *vueltas == 3 {
        PEDIDO.store(true, Relaxed);
    }
    *vueltas == 3
}

fn icono_brillo(p: &Painter, c: Pos2, tono: egui::Color32) {
    p.circle_filled(c, 3.4, tono);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let d = vec2(a.cos(), a.sin());
        p.line_segment([c + d * 5.8, c + d * 8.2], Stroke::new(1.6f32, tono));
    }
}

/// Un control vertical. Devuelve el valor nuevo si se ha movido, y si se ha pulsado el icono.
fn vertical(ui: &Ui, r: Rect, clave: &str, v: f32, icono: impl FnOnce(&Painter, Pos2)) -> (Option<f32>, bool) {
    let pista = Rect::from_center_size(pos2(r.center().x, r.top() + 104.0), vec2(28.0, 132.0));
    let resp = ui.interact(pista.expand2(vec2(12.0, 8.0)), Id::new(("lateral", clave)), Sense::click_and_drag());
    let boton = Rect::from_center_size(pos2(r.center().x, r.bottom() - 32.0), vec2(38.0, 34.0));
    let mudo = ui.interact(boton, Id::new(("lateral-icono", clave)), Sense::click());
    let mut nuevo = None;
    if resp.is_pointer_button_down_on() || resp.dragged() {
        nuevo = resp.interact_pointer_pos().map(|p| ((pista.bottom() - p.y) / pista.height()).clamp(0.0, 1.0));
    }
    let giro = ui.input(|i| if i.pointer.hover_pos().is_some_and(|p| r.contains(p)) { i.raw_scroll_delta.y } else { 0.0 });
    if giro != 0.0 {
        nuevo = Some((v + 0.04f32.copysign(giro)).clamp(0.0, 1.0));
    }
    let v = nuevo.unwrap_or(v).clamp(0.0, 1.0);
    let p = ui.painter();
    p.text(pos2(r.center().x, r.top() + 21.0), Align2::CENTER_CENTER, format!("{}", (v * 100.0).round() as i32), FontId::proportional(14.0), tinta());
    p.rect_filled(pista, CornerRadius::same(14), blanco(24));
    if v > 0.0 {
        // Con poco nivel se recorta la misma forma, para que no se deforme.
        let lleno = Rect::from_min_max(pos2(pista.left(), pista.bottom() - pista.height() * v), pista.max);
        p.with_clip_rect(lleno.intersect(p.clip_rect())).rect_filled(pista, CornerRadius::same(14), acento());
    }
    if mudo.hovered() {
        p.rect_filled(boton, CornerRadius::same(11), blanco(22));
    }
    icono(p, boton.center());
    (nuevo, mudo.clicked())
}

impl Lateral {
    pub fn poner(&mut self, modo: Modo, borde: Borde) {
        self.modo = modo;
        MIRAR.store(if modo != Modo::Borde { 0 } else if borde == Borde::Derecha { 2 } else { 1 }, Relaxed);
    }

    fn cerrar(&mut self) {
        *self = Self { modo: self.modo, visto: self.visto, ..Default::default() };
    }

    /// Qué hay que enseñar, con lo que se acaba de saber.
    fn mirar(&mut self, n: Niveles, estorba: bool) {
        let (vol, bri) = self.visto.replace(n).map_or((false, false), |a| distinto(a, n));
        let pedido = PEDIDO.swap(false, Relaxed);
        if self.modo == Modo::No || estorba {
            return self.cerrar();
        }
        if vol || bri || pedido {
            self.que = (self.que.0 || vol || pedido, self.que.1 || bri || (pedido && n.brillo.is_some()));
            self.desde.get_or_insert_with(Instant::now);
            self.hasta = Some(Instant::now() + DURA);
        }
    }
}

impl Barra {
    pub fn lateral_ui(&mut self, ctx: &Context) {
        let n = Niveles { volumen: self.sistema.volumen, mudo: self.sistema.silencio, brillo: self.sistema.brillo };
        // En los ajustes rápidos ya se ven los dos.
        let estorba = self.tapada.is_some() || self.panel == Some(Panel::Rapido) || ambiente::pantalla_completa();
        self.lateral.mirar(n, estorba);
        let (Some(desde), Some(hasta)) = (self.lateral.desde, self.lateral.hasta) else { return };
        let queda = hasta.saturating_duration_since(Instant::now());
        if queda.is_zero() {
            return self.lateral.cerrar();
        }
        let ppp = ctx.pixels_per_point();
        let mon = mi_pantalla() / ppp;
        let cuantos = self.lateral.que.0 as u8 + self.lateral.que.1 as u8;
        let tam = vec2(ANCHO, (ALTO - 12.0) * cuantos as f32 + 12.0);
        let x = if self.borde == Borde::Derecha { mon.left() + 12.0 } else { mon.right() - 12.0 - ANCHO };
        let pos = pos2(x, mon.center().y - tam.y / 2.0);
        let caja = Rect::from_min_size((pos * ppp).round(), (tam * ppp).round());
        let colocar = |v: isize| unsafe {
            let (x, y, w, al) = (caja.min.x as i32, caja.min.y as i32, caja.width() as i32, caja.height() as i32);
            let _ = SetWindowPos(hwnd(v), Some(HWND_TOPMOST), x, y, w, al, SWP_NOACTIVATE);
            recortar_panel(hwnd(v), w, al, (ESQUINA * ppp).round() as i32, true);
        };
        if self.lateral.sitio.replace(caja) != Some(caja) && self.lateral.ventana != 0 {
            colocar(self.lateral.ventana);
        }
        let opaco = (desde.elapsed().as_secs_f32() / FUNDE).min(queda.as_secs_f32() / FUNDE).clamp(0.05, 1.0);
        let (mut volumen, mut mudo, mut brillo, mut encima) = (None, false, None, false);
        let que = self.lateral.que;
        let ventana = &mut self.lateral.ventana;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("lateral"),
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
                if *ventana == 0 {
                    *ventana = crate::otras::ventana_mia(TITULO).map_or(0, |h| h.0 as isize);
                    if *ventana != 0 {
                        let _ = unsafe { SetWindowSubclass(hwnd(*ventana), Some(sin_marco), 1, 0) };
                        colocar(*ventana);
                    }
                }
                encima = ctx.input(|i| i.pointer.has_pointer());
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    ui.set_opacity(opaco);
                    let r = ui.max_rect();
                    vidrio_con(ui.painter(), r, ESQUINA as u8);
                    let mut trozo = Rect::from_min_size(r.min, vec2(r.width(), ALTO));
                    if que.0 {
                        (volumen, mudo) = vertical(ui, trozo, "volumen", n.volumen, |p, c| icono_volumen(p, c, n.volumen, n.mudo, tinta()));
                        trozo = trozo.translate(vec2(0.0, ALTO - 12.0));
                    }
                    if let (true, Some(b)) = (que.1, n.brillo) {
                        brillo = vertical(ui, trozo, "brillo", b as f32 / 100.0, |p, c| icono_brillo(p, c, tinta_suave())).0;
                    }
                });
            },
        );
        if let Some(v) = volumen {
            sistema::fijar_volumen(v);
            (self.sistema.volumen, self.sistema.silencio) = (v, false);
        }
        if mudo {
            sistema::alternar_silencio();
            self.vigia.ya();
        }
        if let Some(b) = brillo.map(|b| (b * 100.0).round() as u8) {
            // Nunca del todo a oscuras.
            let b = b.max(1);
            if sistema::pantalla_brillo(Some(b)).is_some() {
                self.sistema.brillo = Some(b);
            }
        }
        if encima || volumen.is_some() || brillo.is_some() {
            self.lateral.hasta = Some(Instant::now() + DURA);
        }
        let queda = self.lateral.hasta.map_or(Duration::ZERO, |h| h.saturating_duration_since(Instant::now())).as_secs_f32();
        if opaco < 1.0 || queda <= FUNDE {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_secs_f32(queda - FUNDE));
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const N: Niveles = Niveles { volumen: 0.5, mudo: false, brillo: Some(80) };

    #[test]
    fn sale_solo_cuando_cambia_algo() {
        let mut l = Lateral::default();
        l.mirar(N, false);
        l.mirar(N, false);
        assert!(l.hasta.is_none());
        l.mirar(Niveles { volumen: 0.54, ..N }, false);
        assert!(l.hasta.is_some() && l.que == (true, false));
        // El segundo se añade al que ya se veía.
        l.mirar(Niveles { volumen: 0.54, brillo: Some(70), ..N }, false);
        assert_eq!(l.que, (true, true));
        // Con los ajustes rápidos abiertos se quita, y lo que cambie entonces no lo saca después.
        l.mirar(N, true);
        l.mirar(N, false);
        assert!(l.hasta.is_none() && l.que == (false, false));
        l.modo = Modo::No;
        l.mirar(Niveles { mudo: true, ..N }, false);
        assert!(l.hasta.is_none());
    }

    #[test]
    fn el_sensor_de_luz_no_lo_saca() {
        assert_eq!(distinto(N, Niveles { brillo: Some(78), ..N }), (false, false));
        assert_eq!(distinto(N, Niveles { brillo: Some(90), ..N }), (false, true));
        assert_eq!(distinto(N, Niveles { brillo: None, ..N }), (false, false));
    }

    #[test]
    fn el_borde_es_el_ultimo_pixel_y_el_centro() {
        let m = (0, 0, 1920, 1080);
        assert!(toca((1919, 540), m, false) && toca((0, 540), m, true));
        assert!(!toca((1918, 540), m, false) && !toca((1919, 100), m, false) && !toca((1919, 1000), m, false) && !toca((0, 540), m, false));
    }
}
