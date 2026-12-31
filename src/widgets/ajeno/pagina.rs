//! Lo de los complementos de otras personas en la página «Complementos»: verlos antes de añadirlos, y quitarlos.

use super::{pintar, Complemento, Cual, EXTENSION};
use crate::archivos::{self, Que};
use crate::configuracion::{boton, fila, fila_en};
use crate::tono::{acento, capa, vivo};
use crate::widgets::{avisar, cambiar, Clase, Orden, Que as Aviso};
use crate::{tinta, tinta_suave};
use eframe::egui::{self, vec2, Align2, Color32, CornerRadius, FontId, Rect, Sense};
use std::sync::{Arc, Mutex};

const GUIA: &str = "https://github.com/jArt352/barra-personalizador/blob/main/docs/complementos.md";
const ERROR: Color32 = Color32::from_rgb(255, 150, 140);
const ANCHO: f32 = 552.0;

#[derive(Default)]
struct Llega {
    ocupado: bool,
    complemento: Option<Result<Complemento, String>>,
}

#[derive(Default)]
pub struct Pagina {
    llega: Arc<Mutex<Llega>>,
    /// El que se está viendo, antes de añadirlo.
    propuesto: Option<Arc<Complemento>>,
    enlace: String,
    /// Lo último que ha pasado, y si ha ido mal.
    dice: Option<(String, bool)>,
    /// El que se va a quitar con otro clic.
    borrar: Option<Cual>,
}

fn cada_cuanto(s: u64) -> String {
    match s {
        s if s >= 7200 => crate::frase!("cada {} horas", s / 3600),
        s if s >= 3600 => crate::di("cada hora").into(),
        s if s >= 120 => crate::frase!("cada {} minutos", s / 60),
        _ => crate::di("cada minuto").into(),
    }
}

/// Lo que hace, contado antes de añadirlo.
fn hechos(c: &Complemento) -> Vec<(char, String)> {
    let mut v = vec![];
    match c.sitio() {
        Some(s) => {
            v.push(('\u{e774}', crate::frase!("Consulta {} {}", s, cada_cuanto(c.red.as_ref().map_or(0, |r| r.1)))));
            if let Some(p) = c.pide.as_ref().filter(|_| c.manda()) {
                v.push(('\u{e724}', crate::frase!("Le envía lo que escribas en «{}»", p.nombre)));
            }
        }
        None => v.push(('\u{e774}', crate::di("No usa internet").into())),
    }
    let u = c.usa;
    let lee: Vec<&str> = [(u.musica, crate::di("la música")), (u.tiempo, crate::di("el tiempo de tu ciudad")), (u.equipo, crate::di("el uso del equipo")), (u.bateria, crate::di("la batería"))].into_iter().filter(|x| x.0).map(|x| x.1).collect();
    if !lee.is_empty() {
        v.push(('\u{e7b3}', crate::frase!("Enseña {}", lee.join(", "))));
    }
    if c.piezas.iter().any(|p| p.hace.is_some()) {
        v.push(('\u{e768}', crate::di("Con un clic, pausa o cambia la canción").into()));
    }
    if c.abre.is_some() || c.piezas.iter().any(|p| p.abre.is_some()) {
        v.push(('\u{e8a7}', crate::di("Con un clic, abre una página web").into()));
    }
    v.push(('\u{ea18}', crate::di("No lleva ningún programa dentro").into()));
    v
}

fn de_quien(c: &Complemento) -> String {
    let quien = if c.autor.is_empty() { crate::di("Sin autor").to_string() } else { crate::frase!("De {}", c.autor) };
    if c.version.is_empty() { quien } else { format!("{quien} · {}", c.version) }
}

impl Pagina {
    fn mandar(&mut self, ctx: &egui::Context, f: impl FnOnce() -> Option<Result<Complemento, String>> + Send + 'static) {
        let mut l = self.llega.lock().unwrap_or_else(|e| e.into_inner());
        if std::mem::replace(&mut l.ocupado, true) {
            return;
        }
        self.dice = None;
        let (llega, ctx) = (self.llega.clone(), ctx.clone());
        std::thread::spawn(move || {
            crate::win::iniciar_com_libre();
            let r = f();
            *llega.lock().unwrap_or_else(|e| e.into_inner()) = Llega { ocupado: false, complemento: r };
            ctx.request_repaint();
        });
    }

    fn anadir(&mut self, c: &Complemento) {
        let nuevo = super::de(c.cual).is_none();
        self.dice = Some(match super::instalar(c) {
            Ok(()) => {
                if nuevo {
                    cambiar(Orden::Poner(Clase::Ajeno(c.cual)));
                } else {
                    avisar(Aviso::Lista);
                }
                self.propuesto = None;
                (if nuevo { crate::frase!("«{}» ya está en el escritorio", c.nombre) } else { crate::frase!("«{}» está al día", c.nombre) }, false)
            }
            Err(e) => (e, true),
        });
    }

    /// Antes de añadirlo: cómo queda, de quién es y qué hace.
    fn ficha(&mut self, ui: &mut egui::Ui, c: &Arc<Complemento>) {
        egui::Frame::NONE.fill(capa(1)).corner_radius(CornerRadius::same(16)).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
            ui.set_width(ANCHO - 28.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            let k = ((ANCHO - 60.0) / c.tam.0).min(220.0 / c.tam.1).min(1.0);
            let (r, _) = ui.allocate_exact_size(vec2(ANCHO - 28.0, c.tam.1 * k + 28.0), Sense::hover());
            ui.painter().rect_filled(r, CornerRadius::same(14), if crate::tema::claro() { Color32::from_rgb(176, 188, 208) } else { Color32::from_rgb(38, 42, 56) });
            pintar::muestra(ui, Rect::from_center_size(r.center(), vec2(c.tam.0, c.tam.1) * k), c);
            ui.label(egui::RichText::new(crate::di("Vista con datos de ejemplo")).size(11.0).color(tinta_suave()));
            ui.label(egui::RichText::new(&c.nombre).font(crate::fuerte(16.0)).color(tinta()));
            ui.label(egui::RichText::new(de_quien(c)).size(12.0).color(tinta_suave()));
            if !c.detalle.is_empty() {
                ui.label(egui::RichText::new(&c.detalle).size(13.0).color(tinta()));
            }
            ui.add_space(2.0);
            for (g, t) in hechos(c) {
                let (r, _) = ui.allocate_exact_size(vec2(ANCHO - 28.0, 20.0), Sense::hover());
                crate::glifo(ui.painter(), r.left_center() + vec2(9.0, 0.0), g, 14.0, acento());
                let t = crate::tablero::recortado(ui, &t, 12.5, tinta(), r.width() - 30.0);
                ui.painter().galley(r.left_center() + vec2(26.0, -t.size().y / 2.0), t, tinta());
            }
            let antes = super::de(c.cual);
            if let Some(a) = &antes {
                let v = if a.version.is_empty() { a.nombre.clone() } else { format!("{} {}", a.nombre, a.version) };
                ui.label(egui::RichText::new(crate::frase!("Ya tienes «{v}»: se cambia por este")).size(12.0).color(tinta_suave()));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if boton(ui, if antes.is_some() { crate::di("Cambiar") } else { crate::di("Añadir") }, true) {
                    self.anadir(c);
                }
                if boton(ui, crate::di("Cancelar"), false) {
                    self.propuesto = None;
                }
                if let Some(w) = &c.web {
                    if boton(ui, crate::di("Su página"), false) {
                        let _ = crate::win::abrir_enlace(w);
                    }
                }
            });
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let (ocupado, llega) = {
            let mut l = self.llega.lock().unwrap_or_else(|e| e.into_inner());
            (l.ocupado, l.complemento.take())
        };
        match llega {
            Some(Ok(c)) => {
                self.enlace.clear();
                self.propuesto = Some(Arc::new(c));
            }
            Some(Err(e)) => self.dice = Some((e, true)),
            None => {}
        }
        let ctx = ui.ctx().clone();
        if let Some(c) = self.propuesto.clone() {
            self.ficha(ui, &c);
        }
        if let Some((t, mal)) = &self.dice {
            ui.label(egui::RichText::new(t).size(13.0).color(if *mal { vivo(ERROR) } else { tinta() }));
        }
        fila(ui, crate::di("Añadir desde un archivo"), &crate::frase!("Los complementos acaban en .{EXTENSION}"), |ui| {
            if ocupado {
                ui.label(egui::RichText::new(crate::di("Un momento…")).size(13.0).color(tinta_suave()));
            } else if boton(ui, crate::di("Elegir archivo"), true) {
                let v = crate::configuracion::la_ventana().map_or(0, |h| h.0 as isize);
                self.mandar(&ctx, move || archivos::elegir(Que::Complemento, v).map(|f| super::abrir(&f)));
            }
        });
        fila(ui, crate::di("Añadir desde un enlace"), crate::di("El del archivo, también en GitHub"), |ui| {
            // De derecha a izquierda.
            let ya = boton(ui, crate::di("Ver"), false);
            let campo = egui::TextEdit::singleline(&mut self.enlace).desired_width(210.0).char_limit(500).hint_text(egui::RichText::new("https://").color(tinta_suave())).background_color(capa(2)).text_color(tinta()).margin(egui::Margin::symmetric(10, 7));
            let r = ui.add_enabled(!ocupado, campo);
            if (ya || r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) && !self.enlace.trim().is_empty() && !ocupado {
                let t = self.enlace.clone();
                self.mandar(&ctx, move || Some(super::traer(&t)));
            }
        });
        let hay = super::todos();
        for c in &hay {
            let red = c.sitio().map_or_else(|| crate::di("No usa internet").to_string(), |s| crate::frase!("Consulta {}", s));
            let r = fila_en(ui, 28.0, &c.nombre, &format!("{} · {red}", de_quien(c)), tinta_suave(), |ui| {
                let seguro = self.borrar == Some(c.cual);
                if boton(ui, if seguro { crate::di("¿Quitar?") } else { crate::di("Quitar") }, false) {
                    self.borrar = if seguro { None } else { Some(c.cual) };
                    if seguro {
                        super::quitar(c.cual);
                        self.dice = Some((crate::frase!("«{}» ya no está", c.nombre), false));
                    }
                }
                if boton(ui, crate::di("Poner"), false) {
                    cambiar(Orden::Poner(Clase::Ajeno(c.cual)));
                    self.dice = Some((crate::frase!("«{}» ya está en el escritorio", c.nombre), false));
                }
            });
            crate::glifo(ui.painter(), Rect::from_min_size(r.min, vec2(50.0, r.height())).center(), c.icono, 20.0, acento());
        }
        let libres: Vec<_> = MUESTRAS.with(|m| m.borrow_mut().las_de(crate::idioma::codigo())).into_iter().filter(|m| hay.iter().all(|c| c.cual != m.cual)).collect();
        if !libres.is_empty() {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(crate::di("Para empezar")).font(crate::fuerte(13.5)).color(tinta()));
        }
        for f in libres.chunks(3) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for c in f {
                    if tarjeta(ui, c) {
                        self.propuesto = Some(c.clone());
                        self.dice = None;
                    }
                }
            });
        }
        fila(ui, crate::di("Crear uno"), crate::di("Es un archivo de texto: la guía explica cada pieza"), |ui| {
            if boton(ui, crate::di("Guía"), false) {
                let _ = crate::win::abrir_enlace(GUIA);
            }
            if boton(ui, crate::di("Guardar un ejemplo"), false) {
                let v = crate::configuracion::la_ventana().map_or(0, |h| h.0 as isize);
                self.mandar(&ctx, move || {
                    let f = archivos::elegir(Que::Guardar(format!("{}.{EXTENSION}", crate::di("ejemplo"))), v)?;
                    std::fs::write(f, super::MUESTRAS[0]).err().map(|e| Err(crate::frase!("No se ha podido guardar: {e}")))
                });
            }
        });
    }
}

/// Las de muestra, leídas una vez en cada idioma.
#[derive(Default)]
struct Muestras(&'static str, Vec<Arc<Complemento>>);

impl Muestras {
    fn las_de(&mut self, idioma: &'static str) -> Vec<Arc<Complemento>> {
        if self.0 != idioma {
            *self = Muestras(idioma, super::muestras());
        }
        self.1.clone()
    }
}

thread_local!(static MUESTRAS: std::cell::RefCell<Muestras> = std::cell::RefCell::default());

fn tarjeta(ui: &mut egui::Ui, c: &Complemento) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(178.6, 128.0), Sense::click());
    ui.painter().rect_filled(r, CornerRadius::same(16), capa(if resp.hovered() { 2 } else { 1 }));
    let m = Rect::from_min_max(r.min + vec2(10.0, 10.0), r.max - vec2(10.0, 38.0));
    pintar::muestra(ui, m, c);
    let t = crate::tablero::recortado_en(ui, &c.nombre, crate::fuerte(12.5), tinta(), r.width() - 24.0);
    ui.painter().galley(r.left_bottom() + vec2(12.0, -27.0), t, tinta());
    ui.painter().text(r.right_top() + vec2(-14.0, 12.0), Align2::CENTER_CENTER, "+", FontId::proportional(16.0), if resp.hovered() { tinta() } else { tinta_suave() });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

#[cfg(test)]
impl Pagina {
    pub fn con(c: Arc<Complemento>) -> Self {
        Pagina { propuesto: Some(c), ..Default::default() }
    }
}
