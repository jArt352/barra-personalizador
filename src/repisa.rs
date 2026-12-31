//! La repisa: archivos y carpetas que se dejan en la barra para tenerlos a mano y arrastrarlos después a otro sitio.
//!
//! Solo se apunta dónde está cada uno: los originales no se mueven, no se copian y no se borran nunca desde aquí. Las
//! miniaturas las hace el ayudante, que vive lo que el panel, así que con él cerrado no se gasta nada.

use crate::tono::{acento, capa};
use crate::{datos, glifo, iconos, pildora, tablero, textura, tinta, tinta_suave, titular};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;
use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{BHID_DataObject, ILCreateFromPathW, ILFree, SHCreateShellItemArrayFromIDLists, SHDoDragDrop};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, SendMessageTimeoutW, SMTO_ABORTIFHUNG, WM_LBUTTONUP};

const TOPE: usize = 60;
const COLUMNAS: usize = 4;
const FILAS: usize = 3;
const CELDA: egui::Vec2 = egui::vec2(84.0, 90.0);
const PIE: f32 = 18.0;

const DE_VIAJE: u8 = 0;
const VUELVE: u8 = 1;
const SOLTADO: u8 = 2;

/// Lo que se está arrastrando fuera.
struct Viaje {
    rutas: Vec<String>,
    fin: Arc<AtomicU8>,
    /// Se ha soltado en la propia barra: no ha ido a ninguna parte.
    en_casa: bool,
}

/// Lo que se ha pulsado.
pub enum Pide {
    Abrir(String),
    Menu(String),
}

#[derive(Default)]
pub struct Repisa {
    lista: Vec<String>,
    /// De cuándo es lo leído: las barras de las otras pantallas enseñan la misma.
    de: Option<SystemTime>,
    tex: HashMap<String, TextureHandle>,
    ayudante: Option<iconos::Ayudante>,
    faltan: Arc<Mutex<HashSet<String>>>,
    viaje: Option<Viaje>,
    abierta: bool,
}

fn archivo() -> PathBuf {
    datos().join("repisa.json")
}

fn fecha() -> Option<SystemTime> {
    std::fs::metadata(archivo()).and_then(|m| m.modified()).ok()
}

pub fn nombre(ruta: &str) -> String {
    Path::new(ruta).file_name().map_or_else(|| ruta.to_string(), |n| n.to_string_lossy().into_owned())
}

/// Los nuevos, delante y sin repetir.
fn juntar(lista: &mut Vec<String>, nuevos: &[String]) {
    for r in nuevos.iter().rev() {
        lista.retain(|v| !v.eq_ignore_ascii_case(r));
        lista.insert(0, r.clone());
    }
    lista.truncate(TOPE);
}

impl Repisa {
    pub fn cuantos(&self) -> usize {
        self.lista.len()
    }

    /// Vuelve a leer la lista si otra barra la ha cambiado.
    pub fn mirar(&mut self) {
        let de = fecha();
        if de != self.de {
            self.de = de;
            self.lista = std::fs::read_to_string(archivo()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        }
    }

    fn cambiar(&mut self, f: impl FnOnce(&mut Vec<String>)) {
        self.mirar();
        f(&mut self.lista);
        let hecho = if self.lista.is_empty() {
            std::fs::remove_file(archivo())
        } else {
            std::fs::write(archivo(), serde_json::to_string_pretty(&self.lista).unwrap_or_default())
        };
        if hecho.is_ok() {
            self.de = fecha();
        }
    }

    pub fn dejar(&mut self, nuevos: &[PathBuf]) {
        if let Some(v) = &mut self.viaje {
            // Lo que sale de la repisa y vuelve a ella se queda como estaba.
            v.en_casa = true;
            return;
        }
        let nuevos: Vec<String> = nuevos.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        self.cambiar(|l| juntar(l, &nuevos));
        if self.abierta {
            self.pedir();
        }
    }

    /// Se ha soltado algo de la repisa en otra parte de la barra.
    pub fn en_casa(&mut self) {
        if let Some(v) = &mut self.viaje {
            v.en_casa = true;
        }
    }

    pub fn quitar(&mut self, ruta: &str) {
        self.cambiar(|l| l.retain(|r| r != ruta));
        self.tex.remove(ruta);
    }

    pub fn vaciar(&mut self) {
        self.cambiar(Vec::clear);
        self.tex.clear();
    }

    pub fn abrir(&mut self, ctx: &egui::Context) {
        self.mirar();
        self.abierta = true;
        if !self.lista.is_empty() {
            let c = ctx.clone();
            self.ayudante = iconos::Ayudante::nuevo(move || c.request_repaint());
        }
        // Un disco de red apagado tarda en contestar: se mira aparte.
        let (lista, faltan, ctx) = (self.lista.clone(), self.faltan.clone(), ctx.clone());
        std::thread::spawn(move || {
            let v = lista.into_iter().filter(|r| !Path::new(r).exists()).collect();
            *faltan.lock().unwrap_or_else(|e| e.into_inner()) = v;
            ctx.request_repaint();
        });
        self.pedir();
    }

    pub fn cerrar(&mut self) {
        if self.abierta {
            (self.abierta, self.ayudante) = (false, None);
            self.tex = HashMap::new();
        }
    }

    fn pedir(&mut self) {
        if let Some(a) = &mut self.ayudante {
            self.lista.iter().filter(|r| !self.tex.contains_key(*r)).for_each(|r| a.pedir(&format!("{}{r}", iconos::MINIATURA)));
        }
    }

    /// Lo que mide el panel por dentro, con sus márgenes.
    pub fn medida(&self) -> (f32, f32) {
        let filas = self.lista.len().div_ceil(COLUMNAS).clamp(1, FILAS);
        (CELDA.x * COLUMNAS as f32 + 36.0, 36.0 + 30.0 + 10.0 + CELDA.y * filas as f32 + 10.0 + PIE)
    }

    /// Cuando acaba un viaje; con `quitar`, lo que ha llegado a otro sitio deja la repisa.
    pub fn volver(&mut self, quitar: bool) {
        let Some(v) = &self.viaje else { return };
        let como = v.fin.load(Ordering::Acquire);
        if como == DE_VIAJE {
            return;
        }
        let v = self.viaje.take().unwrap();
        if como == SOLTADO && quitar && !v.en_casa {
            self.cambiar(|l| l.retain(|r| !v.rutas.contains(r)));
        }
    }

    fn salir(&mut self, ctx: &egui::Context, rutas: Vec<String>, ventana: Option<HWND>) {
        let Some(ventana) = ventana.filter(|_| self.viaje.is_none()).map(|v| v.0 as isize) else { return };
        let fin = Arc::new(AtomicU8::new(DE_VIAJE));
        let (r, f, c) = (rutas.clone(), fin.clone(), ctx.clone());
        // En su propio hilo: Windows no vuelve hasta que se suelta, y la barra tiene que seguir viva.
        std::thread::spawn(move || {
            let bien = arrastrar(&r, HWND(ventana as _)).unwrap_or(false);
            f.store(if bien { SOLTADO } else { VUELVE }, Ordering::Release);
            c.request_repaint();
        });
        self.viaje = Some(Viaje { rutas, fin, en_casa: false });
    }

    /// Dice si hay que cerrar el panel y qué se ha pulsado. `ventana` es la del panel.
    pub fn ui(&mut self, ui: &mut Ui, ventana: Option<HWND>) -> (bool, Option<Pide>) {
        if let Some(a) = &self.ayudante {
            for (r, i) in a.listos() {
                if let Some(r) = r.strip_prefix(iconos::MINIATURA) {
                    self.tex.insert(r.to_string(), textura(ui.ctx(), r, iconos::LADO_MINIATURA, &i));
                }
            }
        }
        let faltan = self.faltan.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let todo = ui.max_rect();
        let (mut cerrar, mut pide, mut fuera, mut llevar) = (false, None, None, None);
        let encima = ui.input(|i| !i.raw.hovered_files.is_empty());
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.label(egui::RichText::new(crate::di("Repisa")).font(titular(17.0)).color(tinta()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !self.lista.is_empty() && pildora(ui, crate::di("Vaciar"), None).on_hover_text(crate::di("Los archivos no se borran")).clicked() {
                    self.vaciar();
                    cerrar = true;
                }
                if self.lista.len() > 1 {
                    let r = pildora(ui, crate::di("Llevar todos"), None).interact(Sense::click_and_drag()).on_hover_cursor(CursorIcon::Grab);
                    if r.drag_started() {
                        llevar = Some(self.lista.iter().filter(|r| !faltan.contains(*r)).cloned().collect());
                    }
                    r.on_hover_text(crate::di("Arrastra este botón a donde los quieras"));
                }
            });
        });
        let mut dice = crate::di("Arrástralos a donde los necesites").to_string();
        let zona = Rect::from_min_max(pos2(todo.left(), todo.top() + 40.0), pos2(todo.right(), todo.bottom() - PIE - 10.0));
        if self.lista.is_empty() {
            let p = ui.painter();
            p.rect_filled(zona, CornerRadius::same(16), capa(1));
            glifo(p, zona.center() - vec2(0.0, 13.0), '\u{E7B8}', 24.0, acento());
            p.text(zona.center() + vec2(0.0, 17.0), Align2::CENTER_CENTER, crate::di("Suelta archivos o carpetas en la barra"), FontId::proportional(13.0), tinta());
            dice = crate::di("Se quedan aquí hasta que los quites").into();
        } else {
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(zona));
            egui::ScrollArea::vertical().drag_to_scroll(false).auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut ui, |ui| {
                let filas = self.lista.len().div_ceil(COLUMNAS);
                let (todas, _) = ui.allocate_exact_size(vec2(zona.width(), CELDA.y * filas as f32), Sense::hover());
                for (i, r) in self.lista.iter().enumerate() {
                    let q = Rect::from_min_size(todas.min + vec2((i % COLUMNAS) as f32 * CELDA.x, (i / COLUMNAS) as f32 * CELDA.y), CELDA);
                    if !ui.is_rect_visible(q) {
                        continue;
                    }
                    let falta = faltan.contains(r);
                    let resp = ui.interact(q.shrink(2.0), egui::Id::new(("repisa", r)), Sense::click_and_drag());
                    let quita = Rect::from_center_size(q.right_top() + vec2(-14.0, 14.0), vec2(20.0, 20.0));
                    let sobre = resp.contains_pointer();
                    let rq = sobre.then(|| ui.interact(quita, egui::Id::new(("repisa-quitar", r)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand));
                    let p = ui.painter();
                    if sobre || resp.dragged() {
                        p.rect_filled(q.shrink(2.0), CornerRadius::same(14), capa(2));
                        dice = if falta { crate::di("Ya no está en su sitio").into() } else { nombre(r) };
                    }
                    let c = pos2(q.center().x, q.top() + 36.0);
                    match self.tex.get(r) {
                        Some(t) => {
                            let k = 48.0 / t.size_vec2().max_elem();
                            let caja = Rect::from_center_size(c, t.size_vec2() * k);
                            let tono = if falta { Color32::from_white_alpha(80) } else { Color32::WHITE };
                            p.image(t.id(), caja, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tono);
                        }
                        None => glifo(p, c, '\u{E8A5}', 30.0, tinta_suave().gamma_multiply(if falta { 0.5 } else { 1.0 })),
                    }
                    let tono = if falta { tinta_suave() } else { tinta() };
                    let g = tablero::recortado(ui, &nombre(r), 11.0, tono, CELDA.x - 10.0);
                    p.galley(pos2(q.center().x - g.size().x / 2.0, q.top() + 67.0), g, tono);
                    if let Some(rq) = rq {
                        p.circle_filled(quita.center(), 9.0, capa(3));
                        glifo(p, quita.center(), '\u{E711}', 8.5, if rq.hovered() { tinta() } else { tinta_suave() });
                        if rq.hovered() {
                            dice = crate::di("Quitar de la repisa").into();
                        }
                        if rq.clicked() {
                            fuera = Some(r.clone());
                            continue;
                        }
                    }
                    if resp.drag_started() && !falta {
                        llevar = Some(vec![r.clone()]);
                    } else if resp.clicked() && !falta {
                        pide = Some(Pide::Abrir(r.clone()));
                    } else if resp.secondary_clicked() {
                        pide = Some(Pide::Menu(r.clone()));
                    }
                    if !falta {
                        resp.on_hover_cursor(CursorIcon::Grab);
                    }
                }
            });
        }
        if encima {
            ui.painter().rect_stroke(zona, CornerRadius::same(16), Stroke::new(2.0f32, acento()), StrokeKind::Inside);
            dice = crate::di("Suelta para dejarlo aquí").into();
        }
        let g = tablero::recortado(ui, &dice, 12.0, tinta_suave(), todo.width());
        ui.painter().galley(pos2(todo.center().x - g.size().x / 2.0, todo.bottom() - PIE + 2.0), g, tinta_suave());
        if let Some(r) = fuera {
            self.quitar(&r);
        }
        if let Some(v) = llevar.filter(|v: &Vec<String>| !v.is_empty()) {
            self.salir(ui.ctx(), v, ventana);
        }
        (cerrar, pide)
    }
}

/// Lleva los archivos con el ratón, como desde el Explorador, y dice si se han soltado en algún sitio que los quiera.
/// Solo ofrece una copia o un acceso directo: así ningún programa puede llevarse el original.
fn arrastrar(rutas: &[String], ventana: HWND) -> windows::core::Result<bool> {
    struct Ole;
    impl Drop for Ole {
        fn drop(&mut self) {
            unsafe { OleUninitialize() };
        }
    }
    struct Junto(u32, u32);
    impl Drop for Junto {
        fn drop(&mut self) {
            unsafe {
                let _ = AttachThreadInput(self.0, self.1, false);
            }
        }
    }
    unsafe {
        OleInitialize(None)?;
        let _ole = Ole;
        let datos = datos_de(rutas)?;
        // El botón se pulsó en la ventana del panel: hay que compartir el ratón con ella y decirle que ya no lo tiene.
        let junto = Junto(GetCurrentThreadId(), GetWindowThreadProcessId(ventana, None));
        let _ = AttachThreadInput(junto.0, junto.1, true);
        SendMessageTimeoutW(ventana, WM_LBUTTONUP, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 500, None);
        if GetAsyncKeyState(VK_LBUTTON.0 as i32) >= 0 && GetAsyncKeyState(VK_RBUTTON.0 as i32) >= 0 {
            return Ok(false);
        }
        Ok(SHDoDragDrop(None, &datos, None, DROPEFFECT_COPY | DROPEFFECT_LINK)? != DROPEFFECT_NONE)
    }
}

fn datos_de(rutas: &[String]) -> windows::core::Result<IDataObject> {
    unsafe {
        let ids: Vec<*const ITEMIDLIST> = rutas.iter().map(|r| ILCreateFromPathW(&HSTRING::from(r)) as *const _).filter(|p: &*const ITEMIDLIST| !p.is_null()).collect();
        let v = SHCreateShellItemArrayFromIDLists(&ids).and_then(|a| a.BindToHandler(None, &BHID_DataObject));
        ids.iter().for_each(|i| ILFree(Some(*i)));
        v
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_nuevos_van_delante_y_sin_repetir() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let mut l = s(&["C:\\a.txt", "C:\\b.txt"]);
        juntar(&mut l, &s(&["C:\\c.txt", "c:\\A.TXT"]));
        assert_eq!(l, s(&["C:\\c.txt", "c:\\A.TXT", "C:\\b.txt"]));
        juntar(&mut l, &(0..100).map(|i| format!("C:\\{i}")).collect::<Vec<_>>());
        assert_eq!((l.len(), l[0].as_str()), (TOPE, "C:\\0"));
        assert_eq!((nombre("C:\\x\\ñu.pdf"), nombre("D:\\")), ("ñu.pdf".into(), "D:\\".into()));
    }

    /// El panel vacío, con archivos y con uno que falta, en `DONDE`.
    #[test]
    #[ignore]
    fn en_foto() {
        crate::win::iniciar_com();
        let web = "C:\\Windows\\Web\\Wallpaper\\";
        let todos: Vec<String> = [&format!("{web}ThemeB\\img24.jpg") as &str, "C:\\Windows\\Media", "C:\\Windows\\win.ini", &format!("{web}ThemeD\\img32.jpg"), "C:\\Windows\\Media\\Alarm01.wav", "C:\\Windows\\explorer.exe", "C:\\Presupuesto de la reforma 2027.xlsx"].map(String::from).to_vec();
        let mut taller = eframe::Taller::default();
        crate::poner_estilo(&taller.ctx);
        taller.escala = 1.25;
        for (n, lista) in [("vacia", vec![]), ("con", todos.clone()), ("muchos", (0..3).flat_map(|i| todos.iter().map(move |t| if i == 0 { t.clone() } else { format!("{t}{i}") })).collect())] {
            let mut r = Repisa { lista, ..Default::default() };
            for t in &todos {
                if let Some(i) = crate::win::miniatura(t, iconos::LADO_MINIATURA) {
                    r.tex.insert(t.clone(), textura(&taller.ctx, t, 96, &i));
                }
            }
            r.faltan = Arc::new(Mutex::new([todos[6].clone()].into()));
            let (w, h) = r.medida();
            let mut l = eframe::Lamina::nueva(0, 1).unwrap();
            let en = egui::RawInput { events: vec![egui::Event::PointerMoved(pos2(140.0, 100.0))], ..Default::default() };
            for _ in 0..3 {
                taller.dibujar(&mut l, (0, 0), ((w * 1.25) as i32, (h * 1.25) as i32), en.clone(), |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(capa(0)).inner_margin(18.0)).show(ctx, |ui| r.ui(ui, None));
                    crate::revisa(ctx, "repisa");
                });
            }
            crate::foto(&l, &format!("repisa-{n}"));
        }
    }

    /// Windows acepta archivos de carpetas distintas en un mismo viaje, y lo que falta no lo estropea.
    #[test]
    fn prepara_archivos_de_varias_carpetas() {
        use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
        use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
        let d = std::env::temp_dir().join(format!("repisa-{}", std::process::id()));
        std::fs::create_dir_all(d.join("otra ñ")).unwrap();
        let v = [d.join("uno.txt"), d.join("otra ñ").join("dos.txt"), d.join("no-esta.txt")];
        v[..2].iter().for_each(|p| std::fs::write(p, "x").unwrap());
        unsafe {
            OleInitialize(None).unwrap();
            let o = datos_de(&v.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>()).unwrap();
            let f = FORMATETC { cfFormat: 15, dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32, ..Default::default() };
            let m = o.GetData(&f).unwrap();
            assert_eq!(DragQueryFileW(HDROP(m.u.hGlobal.0), u32::MAX, None), 2);
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
