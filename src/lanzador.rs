//! El lanzador: se escribe y se abre. Sale con el botón de los cuatro cuadros o con su atajo.

use crate::buscador::{self, Hallado, Orden, Uso, ORDENES};
use crate::tono::{acento, oscuro};
use crate::{blanco, datos, iconos, tiene_foco, velo, vestir_panel, vidrio_con, Entrada, TENUE, TEXTO};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, CornerRadius, FontFamily, FontId, Key, Modifiers, Rect, Sense, TextureHandle};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const TITULO: &str = "Lanzador del Personalizador";
const ANCHO: f32 = 640.0;
const ALTO: f32 = 488.0; // caben siete filas justas
const FILA: f32 = 54.0;
/// Lo menos que hay que esperar entre las dos veces, en milisegundos.
const SEGURO: u128 = 600;
const AVISO: Color32 = Color32::from_rgb(255, 176, 92);

// ---------------------------------------------------------------- atajo de teclado

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Atajo {
    #[default]
    WinAltEspacio,
    AltEspacio,
    Ninguno,
}

impl Atajo {
    pub const TODOS: [Atajo; 3] = [Atajo::WinAltEspacio, Atajo::AltEspacio, Atajo::Ninguno];

    pub fn nombre(self) -> &'static str {
        match self {
            Atajo::WinAltEspacio => "Windows + Alt + Espacio",
            Atajo::AltEspacio => "Alt + Espacio",
            Atajo::Ninguno => "Ninguno",
        }
    }
}

static PEDIDO: AtomicBool = AtomicBool::new(false);
static QUERIDO: AtomicU8 = AtomicU8::new(0);
/// Otro programa se quedó antes con el atajo.
static OCUPADO: AtomicBool = AtomicBool::new(false);
static HILO: AtomicU32 = AtomicU32::new(0);

pub fn atajo_ocupado() -> bool {
    OCUPADO.load(Ordering::Relaxed)
}

/// Las dos cosas en un número: el atajo y si la tecla Windows también lo abre.
fn junto(a: Atajo, windows: bool) -> u8 {
    a as u8 | (windows as u8) << 4
}

/// Escucha el atajo y la tecla Windows en su propio hilo. `avisar` despierta a la barra.
pub fn escuchar(atajo: Atajo, windows: bool, avisar: impl Fn() + Send + 'static) {
    use ::windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
    use ::windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT, MOD_WIN, VK_SPACE};
    use ::windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, KillTimer, PeekMessageW, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, MSG, PM_NOREMOVE, WH_KEYBOARD_LL,
        WM_HOTKEY, WM_TIMER, WM_USER,
    };
    QUERIDO.store(junto(atajo, windows), Ordering::Relaxed);
    std::thread::spawn(move || unsafe {
        let mut m = MSG::default();
        // Crea la cola de mensajes antes de decir a qué hilo hay que avisar.
        let _ = PeekMessageW(&mut m, None, WM_USER, WM_USER, PM_NOREMOVE);
        HILO.store(GetCurrentThreadId(), Ordering::Release);
        // Cada tecla pasa por aquí antes de llegar a su programa: que no espere aunque el equipo esté ocupado.
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        loop {
            let puesto = QUERIDO.load(Ordering::Acquire);
            let teclas = match Atajo::TODOS.get((puesto & 15) as usize) {
                Some(Atajo::WinAltEspacio) => Some(MOD_WIN | MOD_ALT),
                Some(Atajo::AltEspacio) => Some(MOD_ALT),
                _ => None,
            };
            let bien = teclas.map(|t| RegisterHotKey(None, 1, t | MOD_NOREPEAT, VK_SPACE.0 as u32).is_ok());
            OCUPADO.store(bien == Some(false), Ordering::Relaxed);
            // La tecla Windows sola no se puede registrar: al soltarla se envía esta otra, que no existe en ningún teclado.
            let propia = puesto >> 4 != 0 && RegisterHotKey(None, 2, MOD_WIN | MOD_NOREPEAT, NADIE as u32).is_ok();
            let poner = || if propia { SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho), None, 0).ok() } else { None };
            let mut puesta = poner();
            // Windows quita estas escuchas sin decirlo si alguna vez tardan: se renueva cada cinco minutos.
            let reloj = if propia { SetTimer(None, 0, 300_000, None) } else { 0 };
            while QUERIDO.load(Ordering::Acquire) == puesto {
                if GetMessageW(&mut m, None, 0, 0).0 <= 0 {
                    return;
                }
                if m.message == WM_HOTKEY {
                    PEDIDO.store(true, Ordering::Release);
                    avisar();
                } else if m.message == WM_TIMER {
                    if let Some(h) = puesta.take() {
                        let _ = UnhookWindowsHookEx(h);
                    }
                    puesta = poner();
                }
            }
            if reloj != 0 {
                let _ = KillTimer(None, reloj);
            }
            if let Some(h) = puesta {
                let _ = UnhookWindowsHookEx(h);
            }
            if propia {
                let _ = UnregisterHotKey(None, 2);
            }
            if bien == Some(true) {
                let _ = UnregisterHotKey(None, 1);
            }
        }
    });
}

/// Una tecla sin dueño: no hace nada en ningún programa.
const NADIE: u8 = 0xE8;
/// Marca de las teclas que envía la barra, para no escucharse a sí misma.
pub const MIA: usize = 0x0BA9_9A0E;

/// ¿Se ha pulsado la tecla Windows y nada más? No recuerda ninguna otra tecla.
struct Sola(bool);

impl Sola {
    /// Una tecla baja o sube. `ya` es si esa misma ya estaba pulsada, y `otras`, si hay alguna de control pulsada.
    /// Dice si acaba de soltarse la tecla Windows sin haber pulsado nada entre medias.
    fn paso(&mut self, tecla: u32, baja: bool, ya: bool, otras: bool) -> bool {
        let windows = matches!(tecla, 0x5B | 0x5C);
        if baja {
            // Mantenida se repite: sigue siendo la misma pulsación.
            self.0 = windows && if ya { self.0 } else { !otras };
            return false;
        }
        windows && std::mem::take(&mut self.0)
    }
}

unsafe extern "system" fn gancho(n: i32, w: ::windows::Win32::Foundation::WPARAM, l: ::windows::Win32::Foundation::LPARAM) -> ::windows::Win32::Foundation::LRESULT {
    use ::windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, GetAsyncKeyState, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP};
    use ::windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, KBDLLHOOKSTRUCT, WM_KEYDOWN, WM_SYSKEYDOWN};
    static SOLA: std::sync::Mutex<Sola> = std::sync::Mutex::new(Sola(false));
    if n == 0 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo != MIA {
            let pulsada = |v: i32| GetAsyncKeyState(v) < 0;
            let baja = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let windows = matches!(k.vkCode, 0x5B | 0x5C);
            // Mayús, Ctrl, Alt y los botones del ratón. Solo hace falta mirarlo con la tecla Windows.
            let otras = windows && [0x10, 0x11, 0x12, 1, 2].into_iter().any(pulsada);
            let suelta = SOLA.lock().is_ok_and(|mut s| s.paso(k.vkCode, baja, windows && pulsada(k.vkCode as i32), otras));
            if suelta {
                // Con otra tecla de por medio, Windows ya no abre su menú. Luego se suelta la de verdad.
                keybd_event(NADIE, 0, Default::default(), MIA);
                keybd_event(NADIE, 0, KEYEVENTF_KEYUP, MIA);
                keybd_event(k.vkCode as u8, 0, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY, MIA);
                return ::windows::Win32::Foundation::LRESULT(1);
            }
        }
    }
    CallNextHookEx(None, n, w, l)
}

pub fn cambiar_atajo(a: Atajo, windows: bool) {
    use ::windows::Win32::Foundation::{LPARAM, WPARAM};
    use ::windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};
    let v = junto(a, windows);
    if QUERIDO.swap(v, Ordering::AcqRel) != v {
        // SAFETY: solo despierta a nuestro hilo para que mire el cambio.
        unsafe {
            let _ = PostThreadMessageW(HILO.load(Ordering::Acquire), WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}

/// Se ha pulsado el atajo.
pub fn pedido() -> bool {
    PEDIDO.swap(false, Ordering::AcqRel)
}

// ---------------------------------------------------------------- la ventana

/// Lo que se ha elegido.
pub enum Elegido {
    App(String),
    Orden(Orden),
    Web(String),
}

pub struct Lanzador {
    abierto: bool,
    /// Ya tiene su forma, y ya ha tenido el foco.
    listo: bool,
    foco: bool,
    /// Cuándo se abrió o se intentó por última vez que tuviera el foco, y cuántas van.
    intento: (Instant, u32),
    cierre: Option<Instant>,
    escrito: String,
    apps: Vec<Entrada>,
    /// Cuántas había en la lista al copiarla.
    cuantas: usize,
    ancladas: Vec<Entrada>,
    hallados: Vec<Hallado>,
    /// Con qué texto se buscó la última vez.
    buscado: Option<String>,
    marcado: usize,
    /// Hay que llevar la lista hasta lo marcado.
    seguir: bool,
    /// Orden seria a la espera de un segundo sí, y desde cuándo.
    seguro: Option<(usize, Instant)>,
    uso: Uso,
}

fn archivo_uso() -> std::path::PathBuf {
    datos().join("lanzador-uso.json")
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Lanzador {
    pub fn nuevo() -> Self {
        Lanzador {
            abierto: false,
            listo: false,
            foco: false,
            intento: (Instant::now(), 0),
            cierre: None,
            escrito: String::new(),
            apps: vec![],
            cuantas: 0,
            ancladas: vec![],
            hallados: vec![],
            buscado: None,
            marcado: 0,
            seguir: false,
            seguro: None,
            uso: Uso::default(),
        }
    }

    pub fn abierto(&self) -> bool {
        self.abierto
    }

    pub fn alternar(&mut self, apps: Vec<Entrada>, ancladas: Vec<Entrada>) {
        // Al pulsar su botón estando abierto se cierra solo, y ese mismo clic no debe volver a abrirlo.
        if self.abierto || self.cierre.is_some_and(|t| t.elapsed().as_millis() < 250) {
            self.cerrar();
            return;
        }
        let uso = std::fs::read_to_string(archivo_uso()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        *self = Lanzador { abierto: true, ancladas, uso, ..Lanzador::nuevo() };
        self.poner_apps(&apps);
    }

    pub fn cerrar(&mut self) {
        if self.abierto {
            *self = Lanzador { cierre: Some(Instant::now()), ..Lanzador::nuevo() };
        }
    }

    /// La lista de apps se busca aparte: puede llegar con el lanzador ya abierto.
    pub fn poner_apps(&mut self, apps: &[Entrada]) {
        if self.abierto && (apps.len() != self.cuantas || self.apps.is_empty()) {
            self.cuantas = apps.len();
            self.apps = apps.to_vec();
            // Lo anclado a mano puede no estar en el menú Inicio.
            for a in &self.ancladas {
                if !apps.iter().any(|x| x.ruta.eq_ignore_ascii_case(&a.ruta) || x.nombre.eq_ignore_ascii_case(&a.nombre)) {
                    self.apps.push(a.clone());
                }
            }
            self.buscado = None;
        }
    }

    fn elegir(&mut self, ctx: &Context) -> Option<Elegido> {
        let r = match self.hallados.get(self.marcado)?.clone() {
            Hallado::App(i) => {
                let ruta = self.apps.get(i)?.ruta.clone();
                self.uso.apuntar(&ruta, ahora());
                if let Ok(t) = serde_json::to_string(&self.uso) {
                    let _ = std::fs::write(archivo_uso(), t);
                }
                Some(Elegido::App(ruta))
            }
            Hallado::Orden(i) if ORDENES[i].orden.seria() => match self.seguro {
                // Un doble clic no cuenta como dos veces.
                Some((j, t)) if j == i && t.elapsed().as_millis() < SEGURO => return None,
                Some((j, _)) if j == i => Some(Elegido::Orden(ORDENES[i].orden)),
                _ => {
                    self.seguro = Some((i, Instant::now()));
                    return None;
                }
            },
            Hallado::Orden(i) => Some(Elegido::Orden(ORDENES[i].orden)),
            Hallado::Cuenta(c) => {
                ctx.copy_text(c);
                None
            }
            Hallado::Pagina(p) => Some(Elegido::Web(p)),
            Hallado::Internet(t) => Some(Elegido::Web(buscador::en_internet(&t))),
        };
        self.cerrar();
        r
    }

    /// Lo dibuja, si está abierto. `pantalla` es donde va, en puntos.
    pub fn ui(
        &mut self,
        ctx: &Context,
        pantalla: Rect,
        atajo: Atajo,
        windows: bool,
        tex: &mut HashMap<String, Option<TextureHandle>>,
        ayudante: &mut Option<iconos::Ayudante>,
    ) -> Option<Elegido> {
        if !self.abierto {
            return None;
        }
        let ppp = ctx.pixels_per_point();
        let mut elegido = None;
        let mut cerrar = false;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("lanzador"),
            egui::ViewportBuilder::default()
                .with_title(TITULO)
                .with_inner_size([ANCHO, ALTO])
                .with_position(pantalla.min + vec2((pantalla.width() - ANCHO) / 2.0, (pantalla.height() - ALTO) * 0.36))
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_taskbar(false)
                .with_resizable(false),
            |ctx, _clase| {
                if !self.listo {
                    self.listo = vestir_panel(TITULO, ANCHO * ppp, ALTO * ppp, 20.0 * ppp);
                } else if tiene_foco(TITULO) {
                    self.foco = true;
                } else if self.foco || self.intento.1 > 8 {
                    cerrar = true;
                } else if self.intento.0.elapsed().as_millis() > 120 {
                    // Windows no siempre lo da a la primera. Si no hay manera, se cierra: sin él no se podría escribir.
                    self.intento = (Instant::now(), self.intento.1 + 1);
                    vestir_panel(TITULO, ANCHO * ppp, ALTO * ppp, 20.0 * ppp);
                }
                cerrar |= ctx.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape));
                elegido = self.dentro(ctx, atajo, windows, tex, ayudante);
            },
        );
        if cerrar {
            self.cerrar();
        }
        elegido
    }

    fn dentro(
        &mut self,
        ctx: &Context,
        atajo: Atajo,
        windows: bool,
        tex: &mut HashMap<String, Option<TextureHandle>>,
        ayudante: &mut Option<iconos::Ayudante>,
    ) -> Option<Elegido> {
        // Las teclas de moverse se toman antes de que las vea la caja de texto.
        let (mut paso, mut intro) = (0i32, false);
        ctx.input_mut(|i| {
            let n = Modifiers::NONE;
            paso += i.count_and_consume_key(n, Key::ArrowDown) as i32 + i.count_and_consume_key(n, Key::Tab) as i32;
            paso -= i.count_and_consume_key(n, Key::ArrowUp) as i32 + i.count_and_consume_key(Modifiers::SHIFT, Key::Tab) as i32;
            paso += 6 * (i.count_and_consume_key(n, Key::PageDown) as i32 - i.count_and_consume_key(n, Key::PageUp) as i32);
            // Dejar pulsado Intro no cuenta: apagaría sin haberlo confirmado.
            intro = i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, repeat: false, .. }));
            i.consume_key(n, Key::Enter);
        });
        let mut elegido = None;
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
            let r = ui.max_rect();
            // Opaco: lo que haya detrás no debe estorbar al leer.
            ui.painter().rect_filled(r, CornerRadius::same(20), oscuro(Color32::from_rgb(19, 21, 27)));
            vidrio_con(ui.painter(), r, 20, false);
            let dibujo = |c: char| (c, FontFamily::Name("iconos".into()));

            // ---- donde se escribe
            let alto_caja = 62.0;
            let (lupa, letra) = dibujo('\u{E721}');
            ui.painter().text(pos2(r.left() + 32.0, r.top() + alto_caja / 2.0 + 1.0), Align2::CENTER_CENTER, lupa, FontId::new(18.0, letra), TENUE);
            let caja = Rect::from_min_max(pos2(r.left() + 56.0, r.top() + 15.0), pos2(r.right() - 22.0, r.top() + alto_caja - 11.0));
            let resp = ui.put(
                caja,
                egui::TextEdit::singleline(&mut self.escrito)
                    .hint_text(egui::RichText::new("Busca una app, haz una cuenta o escribe «apagar»…").color(TENUE))
                    .frame(false)
                    .margin(vec2(0.0, 4.0))
                    .char_limit(200)
                    .font(FontId::proportional(20.0)),
            );
            if !resp.has_focus() {
                resp.request_focus();
            }
            ui.painter().hline(r.left() + 1.0..=r.right() - 1.0, r.top() + alto_caja, egui::Stroke::new(1.0f32, blanco(18)));

            if self.buscado.as_deref() != Some(&self.escrito) {
                self.hallados = buscador::buscar(&self.escrito, &self.apps, &self.ancladas, &self.uso, ahora());
                self.buscado = Some(self.escrito.clone());
                (self.marcado, self.seguir, self.seguro) = (0, true, None);
            }
            let n = self.hallados.len();
            if paso != 0 && n > 0 {
                // Con una sola flecha se da la vuelta; con saltos grandes, no.
                let a = self.marcado as i32 + paso;
                self.marcado = if paso.abs() == 1 { a.rem_euclid(n as i32) } else { a.clamp(0, n as i32 - 1) } as usize;
                (self.seguir, self.seguro) = (true, None);
            }

            // ---- lo que sale
            let pie = 36.0;
            let lista = Rect::from_min_max(pos2(r.left() + 10.0, r.top() + alto_caja + 8.0), pos2(r.right() - 6.0, r.bottom() - pie - 4.0));
            let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(lista).layout(egui::Layout::top_down(egui::Align::Min)));
            hijo.spacing_mut().item_spacing.y = 0.0;
            let mut zona = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if std::mem::take(&mut self.seguir) {
                // Solo se mueve si lo marcado se sale de la vista.
                let id = hijo.make_persistent_id(egui::Id::new("lanzador-lista"));
                let antes = egui::scroll_area::State::load(ctx, id).map_or(0.0, |s| s.offset.y);
                let (a, b) = (self.marcado as f32 * FILA, (self.marcado + 1) as f32 * FILA - lista.height());
                zona = zona.vertical_scroll_offset(antes.min(a).max(b).max(0.0));
            }
            let movido = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
            zona.id_salt("lanzador-lista").show_rows(&mut hijo, FILA, n, |ui, rango| {
                for k in rango {
                    let (caja, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, FILA), Sense::click());
                    if resp.hovered() && movido && self.marcado != k {
                        (self.marcado, self.seguro) = (k, None);
                    }
                    let mia = self.marcado == k;
                    let fila = caja.shrink2(vec2(0.0, 2.0));
                    let p = ui.painter();
                    if mia {
                        p.rect_filled(fila, CornerRadius::same(11), velo(24));
                        p.rect_filled(Rect::from_center_size(pos2(fila.left() + 2.0, fila.center().y), vec2(3.0, 20.0)), CornerRadius::same(2), acento());
                    }
                    let ico = Rect::from_center_size(pos2(fila.left() + 32.0, fila.center().y), vec2(32.0, 32.0));
                    let mut seria = false;
                    let (nombre, detalle, c) = match &self.hallados[k] {
                        Hallado::App(i) => {
                            let a = &self.apps[*i];
                            if !tex.contains_key(&a.ruta) {
                                tex.insert(a.ruta.clone(), None);
                                if let Some(y) = ayudante {
                                    y.pedir(&a.ruta);
                                }
                            }
                            match tex.get(&a.ruta) {
                                Some(Some(t)) => {
                                    p.image(t.id(), ico, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                                }
                                _ => {
                                    // Mientras llega su icono, o si no tiene: su inicial.
                                    p.rect_filled(ico, CornerRadius::same(8), velo(20));
                                    let i: String = a.nombre.chars().next().into_iter().flat_map(char::to_uppercase).collect();
                                    p.text(ico.center(), Align2::CENTER_CENTER, i, FontId::proportional(15.0), TENUE);
                                }
                            }
                            (a.nombre.clone(), String::new(), None)
                        }
                        Hallado::Orden(i) => {
                            let o = &ORDENES[*i];
                            seria = self.seguro.is_some_and(|s| s.0 == *i);
                            let t = if seria { format!("¿{} ahora?", o.nombre) } else { o.nombre.to_string() };
                            let d = if seria { "Pulsa Intro otra vez. Guarda antes lo que tengas abierto." } else { o.detalle };
                            (t, d.to_string(), Some(o.dibujo))
                        }
                        Hallado::Cuenta(c) => (c.clone(), "Intro copia el resultado".into(), Some('\u{E8EF}')),
                        Hallado::Pagina(d) => (d.clone(), "Abrir la página".into(), Some('\u{E774}')),
                        Hallado::Internet(t) => (format!("Buscar «{t}»"), "En internet".into(), Some('\u{E774}')),
                    };
                    if let Some(c) = c {
                        let (c, letra) = dibujo(c);
                        let tono = if seria { AVISO } else { acento() };
                        p.rect_filled(ico, CornerRadius::same(9), tono.gamma_multiply(0.16));
                        p.text(ico.center(), Align2::CENTER_CENTER, c, FontId::new(16.0, letra), tono);
                    }
                    let x = ico.right() + 14.0;
                    let ancho = fila.right() - x - if mia { 64.0 } else { 14.0 };
                    let linea = |t: String, tam: f32, tono: Color32| {
                        let mut j = egui::text::LayoutJob::single_section(t, egui::TextFormat::simple(FontId::proportional(tam), tono));
                        j.wrap = egui::text::TextWrapping::truncate_at_width(ancho);
                        p.layout_job(j)
                    };
                    let g = linea(nombre, 16.0, if seria { AVISO } else { TEXTO });
                    if detalle.is_empty() {
                        p.galley(pos2(x, fila.center().y - g.size().y / 2.0), g, TEXTO);
                    } else {
                        let d = linea(detalle, 12.5, TENUE);
                        let y = fila.center().y - (g.size().y + d.size().y) / 2.0;
                        let alto = g.size().y;
                        p.galley(pos2(x, y), g, TEXTO);
                        p.galley(pos2(x, y + alto), d, TENUE);
                    }
                    if mia {
                        let t = Rect::from_center_size(pos2(fila.right() - 34.0, fila.center().y), vec2(44.0, 22.0));
                        p.rect_filled(t, CornerRadius::same(6), velo(26));
                        p.text(t.center(), Align2::CENTER_CENTER, "Intro", FontId::proportional(12.0), TEXTO);
                    }
                    if resp.clicked() {
                        self.marcado = k;
                        elegido = Some(());
                    }
                }
            });

            // ---- ayuda
            let p = ui.painter();
            p.hline(r.left() + 1.0..=r.right() - 1.0, r.bottom() - pie, egui::Stroke::new(1.0f32, blanco(14)));
            let y = r.bottom() - pie / 2.0 - 0.5;
            p.text(pos2(r.left() + 20.0, y), Align2::LEFT_CENTER, "Flechas para moverte  ·  Intro para abrir  ·  Esc para cerrar", FontId::proportional(12.5), TENUE);
            let t = match atajo {
                _ if windows => "Tecla Windows",
                Atajo::Ninguno => "",
                _ if atajo_ocupado() => "Otro programa usa el atajo",
                a => a.nombre(),
            };
            p.text(pos2(r.right() - 20.0, y), Align2::RIGHT_CENTER, t, FontId::proportional(12.5), TENUE);
        });
        if intro || elegido.is_some() {
            return self.elegir(ctx);
        }
        None
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn apagar_necesita_dos_veces_y_no_vale_un_doble_clic() {
        let ctx = Context::default();
        for (i, o) in ORDENES.iter().enumerate().filter(|o| o.1.orden.seria()) {
            let mut l = Lanzador { abierto: true, hallados: vec![Hallado::Orden(i)], ..Lanzador::nuevo() };
            assert!(l.elegir(&ctx).is_none() && l.abierto(), "{}", o.nombre);
            assert!(l.elegir(&ctx).is_none() && l.abierto(), "{}: doble clic", o.nombre);
            std::thread::sleep(std::time::Duration::from_millis(SEGURO as u64 + 50));
            assert!(matches!(l.elegir(&ctx), Some(Elegido::Orden(x)) if x == o.orden));
            assert!(!l.abierto());
        }
    }

    #[test]
    fn la_tecla_windows_solo_cuenta_sola() {
        const WIN: u32 = 0x5B;
        let pulsar = |v: &[(u32, bool, bool, bool)]| {
            let mut s = Sola(false);
            v.iter().map(|x| s.paso(x.0, x.1, x.2, x.3)).collect::<Vec<_>>()
        };
        let (baja, sube) = ((WIN, true, false, false), (WIN, false, true, false));
        assert_eq!(pulsar(&[baja, sube]), [false, true]);
        assert_eq!(pulsar(&[baja, (WIN, true, true, false), sube]), [false, false, true], "mantenida");
        // Windows + E: no, y tampoco si después se repite la tecla Windows por seguir pulsada.
        assert_eq!(pulsar(&[baja, (0x45, true, false, false), (0x45, false, true, false), sube]), [false; 4]);
        assert_eq!(pulsar(&[baja, (0x45, true, false, false), (WIN, true, true, false), sube]), [false; 4]);
        // Mayús + Windows, y soltarla sin haberla visto bajar.
        assert_eq!(pulsar(&[(WIN, true, false, true), sube]), [false; 2]);
        assert_eq!(pulsar(&[sube, (0x41, true, false, false), (0x41, false, true, false)]), [false; 3]);
        // Tras Windows + L no llega a verse que se suelta: la siguiente vez funciona.
        assert_eq!(pulsar(&[baja, (0x4C, true, false, false), baja, sube]), [false, false, false, true]);
    }

    #[test]
    fn el_mismo_clic_que_lo_cierra_no_lo_vuelve_a_abrir() {
        let mut l = Lanzador::nuevo();
        l.alternar(vec![], vec![]);
        assert!(l.abierto());
        l.cerrar();
        l.alternar(vec![], vec![]);
        assert!(!l.abierto());
    }

    #[test]
    fn lo_anclado_fuera_del_menu_inicio_tambien_sale() {
        let e = |n: &str, r: &str| Entrada { nombre: n.into(), ruta: r.into() };
        let mut l = Lanzador::nuevo();
        l.alternar(vec![e("Brave", "a.lnk"), e("Zoom", "z.lnk")], vec![e("Mío", "mio.exe"), e("Brave", "otro.lnk")]);
        assert_eq!(l.apps.iter().map(|a| a.nombre.as_str()).collect::<Vec<_>>(), ["Brave", "Zoom", "Mío"]);
        l.poner_apps(&[e("Brave", "a.lnk")]);
        assert_eq!(l.apps.len(), 2);
    }
}
