//! La página de los atajos de teclado: los que hay, y uno nuevo pulsando la combinación.

use crate::atajos::{self, Atajo, Combo, Funcion, Que};
use crate::configuracion::{boton, opcion};
use crate::iconos::Ayudante;
use crate::tono::{acento, capa, sobre_suave, suave};
use crate::{archivos, boton_cerrar, fuerte, glifo, tinta, tinta_suave, Entrada};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Painter, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::Duration;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::UI::WindowsAndMessaging::{GetPropW, RemovePropW, SetPropW};

const ANCHO: f32 = 552.0;

/// Se tiene que leer sobre claro y sobre oscuro.
fn aviso() -> Color32 {
    if crate::tema::claro() { Color32::from_rgb(168, 84, 0) } else { Color32::from_rgb(255, 176, 92) }
}

#[derive(Clone, Copy, PartialEq)]
enum Clase {
    Programa,
    Barra,
    Sitio,
    Web,
}

/// El que se está haciendo o cambiando.
struct Hoja {
    /// Su sitio en la lista, si ya estaba.
    cual: Option<usize>,
    combo: Option<Combo>,
    /// Por qué no vale esa combinación.
    pega: Option<String>,
    escucha: bool,
    clase: Clase,
    que: Option<Que>,
    busca: String,
    web: String,
}

#[derive(Default)]
pub struct Pagina {
    lista: Vec<Atajo>,
    hoja: Option<Hoja>,
    apps: Vec<Entrada>,
    llegan: Option<Receiver<Vec<Entrada>>>,
    elegido: Option<Receiver<Option<PathBuf>>>,
    ayudante: Option<Ayudante>,
    tex: HashMap<String, Option<TextureHandle>>,
    error: Option<String>,
}

/// Cada tecla en su cuadro, acabando en `hasta`. Devuelve dónde empiezan.
fn teclas(p: &Painter, hasta: egui::Pos2, partes: &[String], viva: bool) -> f32 {
    let mut x = hasta.x;
    for t in partes.iter().rev() {
        let g = p.layout_no_wrap(t.clone(), fuerte(12.0), if viva { sobre_suave() } else { tinta() });
        let r = Rect::from_min_max(pos2(x - (g.size().x + 18.0).max(28.0), hasta.y - 14.0), pos2(x, hasta.y + 14.0));
        p.rect_filled(r, CornerRadius::same(8), if viva { suave() } else { capa(3) });
        p.galley(r.center() - g.size() / 2.0, g, tinta());
        x = r.left() - 5.0;
    }
    x
}

/// Lo que quepa, con puntos suspensivos.
fn recortado(p: &Painter, t: &str, letra: FontId, ancho: f32) -> String {
    let cabe = |t: &str| p.layout_no_wrap(t.into(), letra.clone(), Color32::WHITE).size().x <= ancho;
    if cabe(t) {
        return t.into();
    }
    let mut v: Vec<char> = t.chars().take(200).collect();
    while v.pop().is_some() {
        let c = v.iter().collect::<String>().trim_end().to_string() + "…";
        if cabe(&c) {
            return c;
        }
    }
    String::new()
}

fn campo(ui: &mut Ui, id: &str, t: &mut String, pista: &str) -> egui::Response {
    let (r, _) = ui.allocate_exact_size(vec2(ANCHO, 38.0), Sense::hover());
    let id = egui::Id::new(id);
    ui.painter().rect_filled(r, CornerRadius::same(19), capa(1));
    if ui.memory(|m| m.has_focus(id)) {
        ui.painter().rect_stroke(r, CornerRadius::same(19), Stroke::new(1.5f32, acento()), StrokeKind::Inside);
    }
    let dentro = Rect::from_min_max(r.min + vec2(16.0, 10.0), r.max - vec2(16.0, 8.0));
    let e = egui::TextEdit::singleline(t).id(id).frame(false).margin(egui::Margin::ZERO).font(FontId::proportional(13.5)).text_color(tinta());
    let mut hijo = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(dentro));
    hijo.put(dentro, e.hint_text(egui::RichText::new(pista).color(tinta_suave())).char_limit(300).desired_width(dentro.width()))
}

fn clase_de(q: &Que) -> Clase {
    match q {
        Que::Programa { .. } => Clase::Programa,
        Que::Hacer(_) => Clase::Barra,
        Que::Sitio(_) => Clase::Sitio,
        Que::Web(_) => Clase::Web,
    }
}

fn dice(q: &Que) -> String {
    match q {
        Que::Programa { .. } => crate::di("Abre o trae el programa").into(),
        Que::Hacer(_) => crate::di("Acción").into(),
        Que::Sitio(r) => r.clone(),
        Que::Web(_) => crate::di("Página web").into(),
    }
}

/// Mientras se espera una combinación, la barra no hace lo que ya tenga esa: dice cuál es.
fn esperar(ventana: isize, si: bool) {
    if ventana == 0 {
        return;
    }
    let v = crate::hwnd(ventana);
    unsafe {
        if !si {
            let _ = RemovePropW(v, atajos::ESPERA);
        } else if GetPropW(v, atajos::ESPERA).is_invalid() {
            let _ = SetPropW(v, atajos::ESPERA, Some(HANDLE(1 as *mut _)));
        }
    }
}

fn la_que_llego(ventana: isize) -> Option<Combo> {
    let n = unsafe { GetPropW(crate::hwnd(ventana), atajos::ESPERA) };
    Combo::separado(n.0 as usize)
}

impl Pagina {
    pub fn nueva() -> Self {
        Pagina { lista: atajos::cargar(), ..Default::default() }
    }

    fn icono(&mut self, ui: &Ui, r: Rect, ruta: &str) {
        if !self.tex.contains_key(ruta) {
            self.tex.insert(ruta.into(), None);
            let ctx = ui.ctx().clone();
            if self.ayudante.is_none() {
                self.ayudante = Ayudante::nuevo(move || ctx.request_repaint());
            }
            if let Some(a) = &mut self.ayudante {
                a.pedir(ruta);
            }
        }
        match self.tex.get(ruta) {
            Some(Some(t)) => {
                ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            _ => {
                ui.painter().rect_filled(r, CornerRadius::same(8), capa(2));
            }
        }
    }

    fn dibujo(&mut self, ui: &Ui, r: Rect, q: &Que) {
        let g = match q {
            Que::Programa { ruta, .. } => return self.icono(ui, r, ruta),
            Que::Hacer(f) => f.ficha().0,
            Que::Sitio(_) => '\u{E8B7}',
            Que::Web(_) => '\u{E774}',
        };
        glifo(ui.painter(), r.center(), g, 18.0, acento());
    }

    fn guardar(&mut self) {
        self.error = atajos::guardar(&self.lista).err();
    }

    fn abrir(&mut self, ui: &Ui, cual: Option<usize>) {
        let a = cual.and_then(|i| self.lista.get(i)).cloned();
        self.hoja = Some(Hoja {
            cual,
            combo: a.as_ref().map(|a| a.combo),
            pega: None,
            escucha: a.is_none(),
            clase: a.as_ref().map_or(Clase::Programa, |a| clase_de(&a.que)),
            web: a.as_ref().map_or(String::new(), |a| if let Que::Web(d) = &a.que { d.clone() } else { String::new() }),
            que: a.map(|a| a.que),
            busca: String::new(),
        });
        if self.apps.is_empty() && self.llegan.is_none() {
            let (da, llegan) = channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                crate::win::iniciar_com();
                let _ = da.send(crate::apps_instaladas());
                ctx.request_repaint();
            });
            self.llegan = Some(llegan);
        }
    }

    /// `ventana`: la de configuración, para lo que se pulse.
    pub fn ui(&mut self, ui: &mut Ui, ventana: isize) {
        if let Some(v) = self.llegan.as_ref().and_then(|l| l.try_recv().ok()) {
            (self.apps, self.llegan) = (v, None);
        }
        for (ruta, i) in self.ayudante.iter().flat_map(|a| a.listos()).collect::<Vec<_>>() {
            let t = crate::textura(ui.ctx(), &ruta, i.width() as i32, &i);
            self.tex.insert(ruta, Some(t));
        }
        if let Some(e) = &self.error {
            ui.label(egui::RichText::new(e).size(12.5).color(aviso()));
        }
        match self.hoja.take() {
            Some(h) => {
                self.hoja = self.hoja_ui(ui, h, ventana);
                esperar(ventana, self.hoja.as_ref().is_some_and(|h| h.escucha));
            }
            None => self.lista_ui(ui),
        }
    }

    /// Se está haciendo uno.
    pub fn a_medias(&self) -> bool {
        self.hoja.is_some()
    }

    /// Al salir de la página.
    pub fn dejar(&self, ventana: isize) {
        esperar(ventana, false);
    }

    fn lista_ui(&mut self, ui: &mut Ui) {
        let (mut quitar, mut abrir) = (None, None);
        for (i, a) in self.lista.clone().iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(vec2(ANCHO, 58.0), Sense::click());
            ui.painter().rect_filled(r, CornerRadius::same(16), capa(if resp.hovered() { 2 } else { 1 }));
            self.dibujo(ui, Rect::from_center_size(r.left_center() + vec2(32.0, 0.0), vec2(30.0, 30.0)), &a.que);
            let x = teclas(ui.painter(), r.right_center() - vec2(50.0, 0.0), &a.combo.partes(), false);
            let (p, ancho) = (ui.painter(), x - r.left() - 70.0);
            p.text(r.left_center() + vec2(60.0, -9.0), Align2::LEFT_CENTER, recortado(p, &a.que.nombre(), fuerte(13.5), ancho), fuerte(13.5), tinta());
            let (t, l) = (dice(&a.que), FontId::proportional(12.0));
            p.text(r.left_center() + vec2(60.0, 11.0), Align2::LEFT_CENTER, recortado(p, &t, l.clone(), ancho), l, tinta_suave());
            let en = Rect::from_center_size(r.right_center() - vec2(24.0, 0.0), vec2(28.0, 28.0));
            let mut hijo = ui.new_child(egui::UiBuilder::new().id_salt(("quitar", i)).max_rect(en));
            if boton_cerrar(&mut hijo) {
                quitar = Some(i);
            } else if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                abrir = Some(i);
            }
        }
        if let Some(i) = quitar {
            self.lista.remove(i);
            self.guardar();
        } else if abrir.is_some() {
            self.abrir(ui, abrir);
        }
        if self.lista.len() < atajos::TOPE {
            let (r, resp) = ui.allocate_exact_size(vec2(ANCHO, 46.0), Sense::click());
            let p = ui.painter();
            p.rect_stroke(r, CornerRadius::same(16), Stroke::new(1.5f32, if resp.hovered() { acento() } else { capa(3) }), StrokeKind::Inside);
            let t = p.text(r.center() + vec2(10.0, 0.0), Align2::CENTER_CENTER, crate::di("Añadir un atajo"), fuerte(13.5), tinta());
            glifo(p, pos2(t.left() - 16.0, r.center().y), '\u{E710}', 13.0, acento());
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.abrir(ui, None);
            }
        }
    }

    /// Lee lo que se pulsa y dice si vale.
    fn escuchar(&self, h: &mut Hoja, ventana: isize) -> Combo {
        let ya = Combo::pulsado();
        let de_la_barra = la_que_llego(ventana);
        let Some(c) = de_la_barra.or(Some(ya).filter(|c| c.tecla != 0)) else { return ya };
        h.pega = match self.lista.iter().enumerate().find(|(i, a)| a.combo == c && Some(*i) != h.cual) {
            Some((_, a)) => Some(crate::frase!("Ya la usas para «{}».", a.que.nombre())),
            None => match (c.vale(), c.escribe()) {
                (Err(e), _) => Some(e.into()),
                (_, Some(l)) => Some(crate::frase!("Con esa se escribe «{l}» en tu teclado.")),
                _ if de_la_barra.is_none() && !c.libre() => Some(crate::di("Ya la usa Windows u otro programa.").into()),
                _ => None,
            },
        };
        (h.combo, h.escucha) = (Some(c), false);
        c
    }

    fn hoja_ui(&mut self, ui: &mut Ui, mut h: Hoja, ventana: isize) -> Option<Hoja> {
        // ---- la combinación
        let (r, resp) = ui.allocate_exact_size(vec2(ANCHO, 74.0), Sense::click());
        let mut puesta = h.combo;
        if h.escucha {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                h.escucha = false;
            } else if ui.input(|i| i.focused) {
                puesta = Some(self.escuchar(&mut h, ventana));
            }
            ui.ctx().request_repaint_after(Duration::from_millis(30));
        } else if resp.clicked() {
            (h.escucha, h.pega) = (true, None);
            ui.memory_mut(|m| m.stop_text_input());
        }
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::same(16), capa(if resp.hovered() { 2 } else { 1 }));
        if h.escucha {
            p.rect_stroke(r, CornerRadius::same(16), Stroke::new(2.0f32, acento()), StrokeKind::Inside);
        }
        let sub = match (&h.pega, h.escucha, h.combo) {
            (Some(e), _, _) => e.as_str(),
            (_, true, _) => crate::di("Pulsa la combinación. Escape para dejarlo"),
            (_, _, Some(c)) if h.cual.and_then(|i| self.lista.get(i)).is_some_and(|a| a.combo == c) => crate::di("Haz clic para cambiarla"),
            (_, _, Some(_)) => crate::di("Está libre. Haz clic para cambiarla"),
            _ => crate::di("Haz clic y pulsa la combinación"),
        };
        p.text(r.left_center() + vec2(18.0, -10.0), Align2::LEFT_CENTER, crate::di("Combinación"), fuerte(13.5), tinta());
        p.text(r.left_center() + vec2(18.0, 12.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.0), if h.pega.is_some() { aviso() } else { tinta_suave() });
        teclas(p, r.right_center() - vec2(18.0, 0.0), &puesta.map(|c| c.partes()).unwrap_or_default(), h.pega.is_none());
        resp.on_hover_cursor(egui::CursorIcon::PointingHand);

        // ---- qué hace
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for (c, t) in [(Clase::Programa, crate::di("Programa")), (Clase::Barra, crate::di("Acción")), (Clase::Sitio, crate::di("Archivo o carpeta")), (Clase::Web, crate::di("Página web"))] {
                if opcion(ui, t, 132.0, h.clase == c) {
                    (h.clase, h.que) = (c, None);
                    if c == Clase::Web {
                        h.que = atajos::direccion(&h.web).map(Que::Web);
                    }
                }
            }
        });
        ui.add_space(2.0);
        match h.clase {
            Clase::Programa => self.programas_ui(ui, &mut h),
            Clase::Barra => {
                ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
                for par in Funcion::TODAS.chunks(2) {
                    ui.horizontal(|ui| {
                        for (f, g, t) in par {
                            let puesta = h.que == Some(Que::Hacer(*f));
                            let (r, resp) = ui.allocate_exact_size(vec2((ANCHO - 8.0) / 2.0, 34.0), Sense::click());
                            let p = ui.painter();
                            p.rect_filled(r, CornerRadius::same(12), if puesta { suave() } else { capa(if resp.hovered() { 2 } else { 1 }) });
                            glifo(p, r.left_center() + vec2(22.0, 0.0), *g, 14.0, acento());
                            p.text(r.left_center() + vec2(42.0, 0.0), Align2::LEFT_CENTER, crate::di(t), fuerte(12.5), if puesta { sobre_suave() } else { tinta() });
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                h.que = Some(Que::Hacer(*f));
                            }
                        }
                    });
                }
            }
            Clase::Sitio => {
                if let Some(e) = self.elegido.as_ref().and_then(|e| e.try_recv().ok()) {
                    self.elegido = None;
                    h.que = e.map(|r| Que::Sitio(r.to_string_lossy().into_owned())).or(h.que);
                }
                let (nombre, sub) = match &h.que {
                    Some(q) => (q.nombre(), dice(q)),
                    None => (crate::di("Sin elegir").into(), crate::di("Se abre con su programa de siempre").into()),
                };
                let l = FontId::proportional(12.0);
                let (nombre, sub) = (recortado(ui.painter(), &nombre, fuerte(13.5), 320.0), recortado(ui.painter(), &sub, l, 320.0));
                let libre = self.elegido.is_none();
                crate::configuracion::fila(ui, &nombre, &sub, |ui| {
                    ui.add_enabled_ui(libre, |ui| {
                        for (t, carpeta) in [(crate::di("Carpeta"), true), (crate::di("Archivo"), false)] {
                            if boton(ui, t, false) {
                                let (da, llega) = channel();
                                let ctx = ui.ctx().clone();
                                self.elegido = Some(llega);
                                std::thread::spawn(move || {
                                    let q = if carpeta { archivos::Que::Carpeta(PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())) } else { archivos::Que::Cualquiera };
                                    let _ = da.send(archivos::elegir(q, ventana));
                                    ctx.request_repaint();
                                });
                            }
                        }
                    });
                });
            }
            Clase::Web => {
                if campo(ui, "atajo-web", &mut h.web, crate::di("Dirección de la página, por ejemplo github.com")).changed() {
                    h.que = atajos::direccion(&h.web).map(Que::Web);
                }
                if h.que.is_none() && !h.web.trim().is_empty() {
                    ui.label(egui::RichText::new(crate::di("Escribe la dirección completa de una página web.")).size(12.5).color(tinta_suave()));
                }
            }
        }

        // ---- guardar
        ui.add_space(6.0);
        let listo = Some(&h).filter(|h| h.pega.is_none() && !h.escucha).and_then(|h| Some(Atajo { combo: h.combo?, que: h.que.clone()? }));
        let (mut guarda, mut deja) = (false, false);
        ui.horizontal(|ui| {
            ui.add_enabled_ui(listo.is_some(), |ui| {
                if listo.is_none() {
                    ui.set_opacity(0.45);
                }
                guarda = boton(ui, crate::di("Guardar"), true);
            });
            deja = boton(ui, crate::di("Cancelar"), false);
            if listo.is_none() {
                let falta = if h.pega.is_some() || h.combo.is_none() { crate::di("Falta una combinación que se pueda usar") } else { crate::di("Falta elegir qué hace") };
                ui.label(egui::RichText::new(falta).size(12.5).color(tinta_suave()));
            }
        });
        if let Some(a) = listo.filter(|_| guarda) {
            match h.cual.and_then(|i| self.lista.get_mut(i)) {
                Some(s) => *s = a,
                None => self.lista.push(a),
            }
            self.guardar();
            return None;
        }
        (!deja).then_some(h)
    }

    fn programas_ui(&mut self, ui: &mut Ui, h: &mut Hoja) {
        campo(ui, "atajo-programa", &mut h.busca, crate::di("Buscar un programa"));
        let llano = crate::configuracion::llano;
        let busca = llano(h.busca.trim());
        let v: Vec<Entrada> = self.apps.iter().filter(|a| llano(&a.nombre).contains(&busca)).cloned().collect();
        if v.is_empty() {
            let t = if self.llegan.is_some() { crate::di("Buscando tus programas…") } else { crate::di("No hay ninguno con ese nombre.") };
            ui.label(egui::RichText::new(t).size(12.5).color(tinta_suave()));
            return;
        }
        egui::ScrollArea::vertical().id_salt("atajo-programas").max_height(270.0).auto_shrink([false, true]).show_rows(ui, 40.0, v.len(), |ui, cuales| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for a in &v[cuales] {
                let puesta = matches!(&h.que, Some(Que::Programa { ruta, .. }) if *ruta == a.ruta);
                let (r, resp) = ui.allocate_exact_size(vec2(ANCHO, 40.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(12), if puesta { suave() } else { capa(if resp.hovered() { 2 } else { 1 }) });
                self.icono(ui, Rect::from_center_size(r.left_center() + vec2(26.0, 0.0), vec2(26.0, 26.0)), &a.ruta);
                let t = recortado(ui.painter(), &a.nombre, fuerte(13.0), ANCHO - 70.0);
                ui.painter().text(r.left_center() + vec2(50.0, 0.0), Align2::LEFT_CENTER, t, fuerte(13.0), if puesta { sobre_suave() } else { tinta() });
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    h.que = Some(Que::Programa { nombre: a.nombre.clone(), ruta: a.ruta.clone() });
                }
            }
        });
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// La lista y cada forma de elegir, en `DONDE`.
    #[test]
    #[ignore]
    fn en_foto() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        let c = |control, alt, windows, tecla| Combo { control, alt, mayus: !control, windows, tecla };
        let app = |n: &str| Entrada { nombre: n.into(), ruta: format!("c:\\{n}.lnk"), dentro: vec![] };
        let apps: Vec<Entrada> = ["Bloc de notas", "Calculadora", "Paint", "Un programa con un nombre larguísimo que no cabe de ninguna manera en una sola fila de la lista", "Zoom"].map(app).to_vec();
        let lista = vec![
            Atajo { combo: c(true, true, false, 0x4B), que: Que::Programa { nombre: apps[0].nombre.clone(), ruta: apps[0].ruta.clone() } },
            Atajo { combo: c(false, true, false, 0x70), que: Que::Hacer(Funcion::Recorte) },
            Atajo { combo: Combo { mayus: true, ..c(true, true, true, 0x22) }, que: Que::Sitio("C:\\Documentos\\Una carpeta con un nombre muy largo\\Otra carpeta dentro de la primera\\Facturas del año".into()) },
            Atajo { combo: c(false, false, true, 0x47), que: Que::Web("https://github.com/".into()) },
        ];
        for claro in [false, true] {
            crate::tema::usar(crate::tema::Aspecto { luz: if claro { crate::tema::Luz::Claro } else { crate::tema::Luz::Oscuro }, ..Default::default() });
            for (n, cual) in [("lista", None), ("programa", Some(0)), ("accion", Some(1)), ("sitio", Some(2)), ("web", Some(3)), ("nuevo", Some(9)), ("pega", Some(8))] {
                let mut taller = eframe::Taller::default();
                crate::poner_estilo(&taller.ctx);
                crate::colores(&taller.ctx);
                let mut l = eframe::Lamina::nueva(0, 1).unwrap();
                let mut p = Pagina { lista: lista.clone(), apps: apps.clone(), tex: apps.iter().map(|a| (a.ruta.clone(), None)).collect(), ..Default::default() };
                for _ in 0..2 {
                    taller.dibujar(&mut l, (0, 0), (600, 540), Default::default(), |ctx| {
                        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(capa(0)).inner_margin(24)).show(ctx, |ui| {
                            ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                            if let Some(i) = cual.filter(|_| p.hoja.is_none()) {
                                p.abrir(ui, Some(i));
                                if i == 8 {
                                    let h = p.hoja.as_mut().unwrap();
                                    (h.escucha, h.combo, h.pega) = (false, Some(c(true, true, false, 0x45)), Some("Con esa se escribe «€» en tu teclado.".into()));
                                }
                            }
                            p.ui(ui, 0);
                        });
                        crate::revisa(ctx, &format!("atajos-{n}"));
                    });
                }
                crate::foto(&l, &format!("atajos-{n}{}", if claro { "-claro" } else { "" }));
            }
        }
    }
}
