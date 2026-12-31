//! El lanzador: se escribe y se abre. Sale con el botón de los cuatro cuadros o con su atajo.

use crate::fondos::Fondos;
use crate::buscador::{self, Hallado, Orden, Uso, ORDENES};
use crate::cajon::{Movimiento, Sitio};
use crate::categorias::Categoria;
use crate::tono::{acento, capa, sobre_suave, suave};
use crate::{atajos, datos, fuerte, iconos, numeros, tiene_foco, vestir_panel, tinta, tinta_suave, Entrada};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, CornerRadius, FontFamily, FontId, Key, Modifiers, Rect, Sense, TextureHandle};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const TITULO: &str = "Lanzador del Personalizador";
const ANCHO: f32 = 620.0;
const ALTO: f32 = 560.0; // caben siete filas justas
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
            Atajo::WinAltEspacio => crate::di("Windows + Alt + Espacio"),
            Atajo::AltEspacio => crate::di("Alt + Espacio"),
            Atajo::Ninguno => crate::di("Ninguno"),
        }
    }
}

static PEDIDO: AtomicBool = AtomicBool::new(false);
static QUERIDO: AtomicU32 = AtomicU32::new(0);
/// Otro programa se quedó antes con el atajo.
static OCUPADO: AtomicBool = AtomicBool::new(false);
static HILO: AtomicU32 = AtomicU32::new(0);

pub fn atajo_ocupado() -> bool {
    OCUPADO.load(Ordering::Relaxed)
}

/// Todo en un número: el atajo, si la tecla Windows también lo abre, si se atiende a Windows + número y por qué vuelta
/// van los de cada uno.
fn junto(a: Atajo, windows: bool, numeros: bool) -> u32 {
    a as u32 | (windows as u32) << 4 | (numeros as u32) << 5 | atajos::vuelta() << 8
}

/// Escucha el atajo y la tecla Windows en su propio hilo. `avisar` despierta a la barra.
pub fn escuchar(atajo: Atajo, windows: bool, numeros: bool, avisar: impl Fn() + Send + 'static) {
    use ::windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
    use ::windows::Win32::UI::Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_SPACE};
    use ::windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, KillTimer, PeekMessageW, SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, MSG, PM_NOREMOVE, WH_KEYBOARD_LL,
        WM_HOTKEY, WM_TIMER, WM_USER,
    };
    QUERIDO.store(junto(atajo, windows, numeros), Ordering::Relaxed);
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
            let propia = puesto & 16 != 0 && RegisterHotKey(None, 2, MOD_WIN | MOD_NOREPEAT, NADIE as u32).is_ok();
            // Con los números, igual: recibir una tecla registrada es lo que da permiso para traer una ventana delante.
            let numeros = puesto & 32 != 0 && RegisterHotKey(None, 3, MOD_WIN | MOD_NOREPEAT, OTRA as u32).is_ok();
            let con_mayus = numeros && RegisterHotKey(None, 4, MOD_WIN | MOD_SHIFT | MOD_NOREPEAT, OTRA as u32).is_ok();
            let suyos = atajos::pedir();
            if !suyos.is_empty() || atajos::hay_ocupados() {
                avisar();
            }
            ATIENDE.store(propia as u8 | (numeros as u8) << 1, Ordering::Relaxed);
            let poner = || if propia || numeros { SetWindowsHookExW(WH_KEYBOARD_LL, Some(gancho), None, 0).ok() } else { None };
            let mut puesta = poner();
            // Windows quita estas escuchas sin decirlo si alguna vez tardan: se renueva cada cinco minutos.
            let reloj = if propia || numeros { SetTimer(None, 0, 300_000, None) } else { 0 };
            while QUERIDO.load(Ordering::Acquire) == puesto {
                if GetMessageW(&mut m, None, 0, 0).0 <= 0 {
                    return;
                }
                if m.message == WM_HOTKEY {
                    if m.wParam.0 as i32 >= atajos::PRIMERO {
                        atajos::llega(m.wParam.0 as i32);
                    } else if m.wParam.0 < 3 {
                        PEDIDO.store(true, Ordering::Release);
                    }
                    avisar();
                } else if m.message == WM_USER {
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
            for (id, _) in [(2, propia), (3, numeros), (4, con_mayus)].into_iter().chain(suyos.into_iter().map(|i| (i, true))).filter(|t| t.1) {
                let _ = UnregisterHotKey(None, id);
            }
            if bien == Some(true) {
                let _ = UnregisterHotKey(None, 1);
            }
        }
    });
}

/// Una tecla sin dueño: no hace nada en ningún programa.
const NADIE: u8 = 0xE8;
/// Otra, para los números.
const OTRA: u8 = 0x97;
/// Lo que mira la escucha: la tecla Windows sola (1) y con un número (2).
static ATIENDE: AtomicU8 = AtomicU8::new(0);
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
    use ::windows::Win32::UI::WindowsAndMessaging::{CallNextHookEx, PostThreadMessageW, KBDLLHOOKSTRUCT, WM_KEYDOWN, WM_SYSKEYDOWN, WM_USER};
    static SOLA: std::sync::Mutex<Sola> = std::sync::Mutex::new(Sola(false));
    if n == 0 {
        let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
        if k.dwExtraInfo != MIA {
            let pulsada = |v: i32| GetAsyncKeyState(v) < 0;
            let baja = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let windows = matches!(k.vkCode, 0x5B | 0x5C);
            let atiende = ATIENDE.load(Ordering::Relaxed);
            // Mayús, Ctrl, Alt y los botones del ratón. Solo hace falta mirarlo con la tecla Windows.
            let otras = windows && [0x10, 0x11, 0x12, 1, 2].into_iter().any(pulsada);
            let suelta = SOLA.lock().is_ok_and(|mut s| s.paso(k.vkCode, baja, windows && pulsada(k.vkCode as i32), otras));
            if atiende & 2 != 0 {
                let e = numeros::tecla(k.vkCode, baja);
                if e.pedido {
                    keybd_event(OTRA, 0, Default::default(), MIA);
                    keybd_event(OTRA, 0, KEYEVENTF_KEYUP, MIA);
                }
                if e.avisar {
                    let _ = PostThreadMessageW(HILO.load(Ordering::Relaxed), WM_USER, Default::default(), Default::default());
                }
                if e.quitar {
                    return ::windows::Win32::Foundation::LRESULT(1);
                }
            }
            if suelta && atiende & 1 != 0 {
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

pub fn cambiar_atajo(a: Atajo, windows: bool, numeros: bool) {
    use ::windows::Win32::Foundation::{LPARAM, WPARAM};
    use ::windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_APP};
    let v = junto(a, windows, numeros);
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
    /// De qué tipo es cada una, y el que se está viendo.
    tipos: Vec<Categoria>,
    tipo: Option<Categoria>,
    /// Cuántas había en la lista al copiarla.
    cuantas: usize,
    ancladas: Vec<Entrada>,
    hallados: Vec<Hallado>,
    /// Con qué texto se buscó la última vez.
    buscado: Option<String>,
    marcado: usize,
    /// Hay que llevar la lista hasta lo marcado.
    seguir: bool,
    mov: Movimiento,
    /// Orden seria a la espera de un segundo sí, y desde cuándo.
    seguro: Option<(usize, Instant)>,
    uso: Uso,
    /// Mientras se eligen fondos de pantalla.
    fondos: Option<Fondos>,
    /// Se ha escrito algo por la persona: el cursor va detrás.
    al_final: bool,
}

fn archivo_uso() -> std::path::PathBuf {
    datos().join("lanzador-uso.json")
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Las apps en cuadrícula.
const COLUMNAS: usize = 6;
const CASILLA: f32 = 90.0;

/// Los fondos, en su propia cuadrícula.
const POR_FILA: usize = 3;

/// De derecha a izquierda. Sin orden: se escribe su nombre, y se confirma como si se hubiera buscado.
const BOTONES: [(char, &str, Option<Orden>); 4] = [
    ('\u{E7E8}', "Apagar", None),
    ('\u{E708}', "Suspender", Some(Orden::Suspender)),
    ('\u{E72E}', "Bloquear", Some(Orden::Bloquear)),
    ('\u{E713}', "Configuración de la barra", Some(Orden::ConfigurarBarra)),
];

type Texturas = HashMap<String, Option<TextureHandle>>;

fn pedir_icono(a: &Entrada, tex: &mut Texturas, ayudante: &mut Option<iconos::Ayudante>) {
    if !tex.contains_key(&a.ruta) {
        tex.insert(a.ruta.clone(), None);
        if let Some(y) = ayudante {
            y.pedir(&a.ruta);
        }
    }
}

/// Su icono; mientras llega, o si no tiene, su inicial.
fn app_ui(p: &egui::Painter, a: &Entrada, tex: &Texturas, en: Rect) {
    if let Some(Some(t)) = tex.get(&a.ruta) {
        p.image(t.id(), en, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        return;
    }
    p.rect_filled(en, CornerRadius::same(12), suave());
    let i: String = a.nombre.chars().next().into_iter().flat_map(char::to_uppercase).collect();
    p.text(en.center(), Align2::CENTER_CENTER, i, fuerte(en.height() * 0.42), sobre_suave());
}

impl Lanzador {
    /// Junto a la barra si sale de ella; suelto, hacia el centro de la pantalla.
    pub fn sitio(borde: crate::Borde, f: Rect, mon: Rect) -> Sitio {
        let tam = vec2(ANCHO, ALTO);
        if crate::tema::una_pieza() {
            return Sitio::del_marco(crate::Borde::Abajo, f, mon, tam);
        }
        let mut s = Sitio::nuevo(borde, f, mon, f32::MIN, tam);
        if s.recorte() > 0.0 {
            s.pos = mon.min + vec2((mon.width() - ANCHO) / 2.0, (mon.height() - ALTO) * 0.36);
        }
        s
    }

    pub fn nuevo() -> Self {
        Lanzador {
            abierto: false,
            listo: false,
            foco: false,
            intento: (Instant::now(), 0),
            cierre: None,
            escrito: String::new(),
            apps: vec![],
            tipos: vec![],
            tipo: None,
            cuantas: 0,
            ancladas: vec![],
            hallados: vec![],
            buscado: None,
            marcado: 0,
            seguir: false,
            mov: Movimiento::nuevo(),
            seguro: None,
            uso: Uso::default(),
            fondos: None,
            al_final: false,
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
            self.tipos = self.apps.iter().map(Categoria::de).collect();
            self.buscado = None;
        }
    }

    /// Los tipos de los que hay algo. En el diseño original no salen: es la lista de siempre.
    fn hay_tipos(&self) -> Vec<Categoria> {
        let v: Vec<_> = Categoria::TODAS.into_iter().filter(|c| self.tipos.contains(c)).collect();
        if crate::tema::bloques() && v.len() > 1 { v } else { vec![] }
    }

    /// La fila de los tipos. Dice cuál se ha pulsado.
    fn tipos_ui(&self, ui: &egui::Ui, en: Rect, hay: &[Categoria]) -> Option<Option<Categoria>> {
        let v: Vec<_> = std::iter::once(None).chain(hay.iter().copied().map(Some)).map(|c| (c, ui.painter().layout_no_wrap(c.map_or(crate::di("Todas"), Categoria::nombre).into(), fuerte(12.5), tinta()))).collect();
        let (hueco, suyo) = (4.0, v.iter().map(|q| q.1.size().x).sum::<f32>());
        let aire = ((en.width() - suyo - hueco * (v.len() - 1) as f32) / (2 * v.len()) as f32).clamp(4.0, 13.0);
        let (mut x, mut elegido) = (en.left(), None);
        for (c, g) in v {
            let r = Rect::from_min_size(pos2(x, en.top()), vec2(g.size().x + 2.0 * aire, en.height()));
            x = r.right() + hueco;
            let (resp, puesta) = (ui.interact(r, egui::Id::new(("lanzador-tipo", c.map(|c| c as u8))), Sense::click()), self.tipo == c);
            let (fondo, tono) = if puesta { (acento(), crate::tono::sobre_acento()) } else { (capa(if resp.hovered() { 2 } else { 1 }), if resp.hovered() { tinta() } else { tinta_suave() }) };
            ui.painter().rect_filled(r, CornerRadius::same((en.height() / 2.0) as u8), fondo);
            ui.painter().galley_with_override_text_color(r.center() - g.size() / 2.0, g, tono);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                elegido = Some(c);
            }
        }
        elegido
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
            Hallado::Orden(i) if ORDENES[i].orden == Orden::Fondos => {
                (self.escrito, self.al_final) = ("fondos ".into(), true);
                return None;
            }
            Hallado::Orden(i) => Some(Elegido::Orden(ORDENES[i].orden)),
            Hallado::Cuenta(c) => {
                ctx.copy_text(c);
                None
            }
            Hallado::Pagina(p) => Some(Elegido::Web(p)),
            Hallado::Internet(t) => Some(Elegido::Web(buscador::en_internet(&t))),
            Hallado::En(i, t) => Some(Elegido::Web(buscador::buscar_en(i, &t))),
        };
        self.cerrar();
        r
    }

    /// Lo dibuja, si está abierto. `sitio` es donde va, en puntos.
    pub fn ui(
        &mut self,
        ctx: &Context,
        sitio: &Sitio,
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
                .with_inner_size(sitio.tam)
                .with_position(sitio.pos)
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_taskbar(false)
                .with_resizable(false),
            |ctx, _clase| {
                if !self.listo {
                    self.listo = vestir_panel(TITULO, sitio.tam.x * ppp, sitio.tam.y * ppp, sitio.recorte() * ppp);
                } else if tiene_foco(TITULO) {
                    self.foco = true;
                } else if self.foco || self.intento.1 > 8 {
                    cerrar = true;
                } else if self.intento.0.elapsed().as_millis() > 120 {
                    // Windows no siempre lo da a la primera. Si no hay manera, se cierra: sin él no se podría escribir.
                    self.intento = (Instant::now(), self.intento.1 + 1);
                    vestir_panel(TITULO, sitio.tam.x * ppp, sitio.tam.y * ppp, sitio.recorte() * ppp);
                }
                cerrar |= ctx.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape));
                elegido = self.dentro(ctx, sitio, atajo, windows, tex, ayudante);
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
        sitio: &Sitio,
        atajo: Atajo,
        windows: bool,
        tex: &mut HashMap<String, Option<TextureHandle>>,
        ayudante: &mut Option<iconos::Ayudante>,
    ) -> Option<Elegido> {
        // Las teclas de moverse se toman antes de que las vea la caja de texto.
        let (mut paso, mut intro) = (0i32, false);
        let tipos = if self.escrito.trim().is_empty() { self.hay_tipos() } else { vec![] };
        // Sin nada escrito, las apps van en cuadrícula.
        let mut de_fondos = buscador::pide_fondos(&self.escrito);
        let columnas = if de_fondos.is_some() { POR_FILA } else if self.escrito.trim().is_empty() { COLUMNAS } else { 1 };
        ctx.input_mut(|i| {
            let n = Modifiers::NONE;
            // Con Control y el tabulador se pasa de un tipo a otro.
            let salto = i.count_and_consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Tab) * tipos.len() + i.count_and_consume_key(Modifiers::COMMAND, Key::Tab);
            if salto > 0 && !tipos.is_empty() {
                let ahora = self.tipo.and_then(|c| tipos.iter().position(|x| *x == c)).map_or(0, |i| i + 1);
                self.tipo = ((ahora + salto) % (tipos.len() + 1)).checked_sub(1).map(|i| tipos[i]);
                self.buscado = None;
            }
            paso += columnas as i32 * i.count_and_consume_key(n, Key::ArrowDown) as i32 + i.count_and_consume_key(n, Key::Tab) as i32;
            paso -= columnas as i32 * i.count_and_consume_key(n, Key::ArrowUp) as i32 + i.count_and_consume_key(Modifiers::SHIFT, Key::Tab) as i32;
            if columnas > 1 {
                paso += i.count_and_consume_key(n, Key::ArrowRight) as i32 - i.count_and_consume_key(n, Key::ArrowLeft) as i32;
            }
            paso += 6 * (i.count_and_consume_key(n, Key::PageDown) as i32 - i.count_and_consume_key(n, Key::PageUp) as i32);
            // Dejar pulsado Intro no cuenta: apagaría sin haberlo confirmado.
            intro = i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, repeat: false, .. }));
            i.consume_key(n, Key::Enter);
        });
        let (mut elegido, mut orden_directa) = (None, None);
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
            ui.set_opacity(self.mov.opacidad(sitio));
            sitio.pintar(ui.painter());
            let r = sitio.dentro;
            let dibujo = |c: char| (c, FontFamily::Name("iconos".into()));

            // ---- donde se escribe
            let alto_caja = 70.0;
            let campo = Rect::from_min_max(r.min + vec2(16.0, 16.0), pos2(r.right() - 16.0, r.top() + 62.0));
            ui.painter().rect_filled(campo, CornerRadius::same(23), capa(1));
            let (lupa, letra) = dibujo('\u{E721}');
            ui.painter().text(pos2(campo.left() + 24.0, campo.center().y), Align2::CENTER_CENTER, lupa, FontId::new(16.0, letra), acento());
            let caja = Rect::from_min_max(campo.min + vec2(46.0, 7.0), campo.max - vec2(18.0, 5.0));
            let resp = ui.put(
                caja,
                egui::TextEdit::singleline(&mut self.escrito)
                    .hint_text(egui::RichText::new(crate::di("Busca una app, haz una cuenta o escribe «apagar»…")).color(tinta_suave()))
                    .frame(false)
                    .margin(vec2(0.0, 4.0))
                    .char_limit(200)
                    .font(FontId::proportional(17.0)),
            );
            if !resp.has_focus() {
                resp.request_focus();
            }
            if std::mem::take(&mut self.al_final) {
                if let Some(mut e) = egui::TextEdit::load_state(ctx, resp.id) {
                    e.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(self.escrito.chars().count()))));
                    e.store(ctx, resp.id);
                }
            }
            let mut arriba = r.top() + alto_caja + 6.0;
            if !tipos.is_empty() {
                let fila = Rect::from_min_size(pos2(r.left() + 16.0, r.top() + alto_caja + 2.0), vec2(r.width() - 32.0, 28.0));
                if let Some(c) = self.tipos_ui(ui, fila, &tipos) {
                    (self.tipo, self.buscado) = (c, None);
                }
                arriba = fila.bottom() + 8.0;
            }
            if self.buscado.as_deref() != Some(&self.escrito) {
                self.hallados = buscador::buscar(&self.escrito, &self.apps, &self.ancladas, &self.uso, ahora());
                if let Some(c) = self.tipo.filter(|_| self.escrito.trim().is_empty() && !self.hay_tipos().is_empty()) {
                    self.hallados.retain(|h| matches!(h, Hallado::App(i) if self.tipos.get(*i) == Some(&c)));
                }
                self.buscado = Some(self.escrito.clone());
                (self.marcado, self.seguir, self.seguro) = (0, true, None);
            }
            // Se acaba de escribir: puede que ya no sea lo mismo que al empezar el cuadro.
            de_fondos = buscador::pide_fondos(&self.escrito);
            let n = match &de_fondos {
                Some(b) => self.fondos.get_or_insert_with(|| Fondos::nuevo(ctx, &crate::otras::principal().carpeta)).galeria(ctx, b),
                None => {
                    self.fondos = None;
                    self.hallados.len()
                }
            };
            self.marcado = self.marcado.min(n.saturating_sub(1));
            if paso != 0 && n > 0 {
                // Con una sola flecha se da la vuelta; con saltos grandes, no.
                let a = self.marcado as i32 + paso;
                self.marcado = if paso.abs() == 1 { a.rem_euclid(n as i32) } else { a.clamp(0, n as i32 - 1) } as usize;
                (self.seguir, self.seguro) = (true, None);
            }

            // ---- lo que sale
            let pie = 52.0;
            // El alto de cada fila: una app por casilla, o un resultado por línea.
            let cuadros = self.escrito.trim().is_empty();
            let lista = Rect::from_min_max(pos2(r.left() + 16.0, arriba), pos2(r.right() - 8.0, r.bottom() - pie - 6.0));
            let ancho_fondo = (lista.width() - 8.0) / POR_FILA as f32;
            let (columnas, alto_fila) = if de_fondos.is_some() { (POR_FILA, ancho_fondo * 0.5625) } else if cuadros { (COLUMNAS, CASILLA) } else { (1, FILA) };
            let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(lista).layout(egui::Layout::top_down(egui::Align::Min)));
            hijo.spacing_mut().item_spacing.y = 0.0;
            let mut zona = egui::ScrollArea::vertical().auto_shrink([false, false]);
            if std::mem::take(&mut self.seguir) {
                // Solo se mueve si lo marcado se sale de la vista.
                let id = hijo.make_persistent_id(egui::Id::new("lanzador-lista"));
                let antes = egui::scroll_area::State::load(ctx, id).map_or(0.0, |s| s.offset.y);
                let f = (self.marcado / columnas) as f32;
                let (a, b) = (f * alto_fila, (f + 1.0) * alto_fila - lista.height());
                zona = zona.vertical_scroll_offset(antes.min(a).max(b).max(0.0));
            }
            let movido = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
            zona.id_salt("lanzador-lista").show_rows(&mut hijo, alto_fila, n.div_ceil(columnas), |ui, rango| {
                if let Some(q) = &mut self.fondos {
                    for f in rango {
                        let (fila, _) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, alto_fila), Sense::hover());
                        for k in f * POR_FILA..((f + 1) * POR_FILA).min(n) {
                            let caja = Rect::from_min_size(fila.min + vec2(ancho_fondo * (k % POR_FILA) as f32, 0.0), vec2(ancho_fondo, alto_fila)).shrink(4.0);
                            let resp = ui.interact(caja, egui::Id::new(("fondo", k)), Sense::click());
                            if resp.hovered() && movido {
                                self.marcado = k;
                            }
                            q.casilla(ui, caja, k, self.marcado == k);
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.marcado = k;
                                elegido = Some(());
                            }
                        }
                    }
                    return;
                }
                if cuadros {
                    for f in rango {
                        let (fila, _) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, CASILLA), Sense::hover());
                        let paso = fila.width() / COLUMNAS as f32;
                        for k in f * COLUMNAS..((f + 1) * COLUMNAS).min(n) {
                            let caja = Rect::from_min_size(fila.min + vec2(paso * (k % COLUMNAS) as f32, 0.0), vec2(paso, CASILLA)).shrink(3.0);
                            let resp = ui.interact(caja, egui::Id::new(("casilla", k)), Sense::click());
                            if resp.hovered() && movido && self.marcado != k {
                                self.marcado = k;
                            }
                            let Hallado::App(i) = &self.hallados[k] else { continue };
                            let a = &self.apps[*i];
                            let p = ui.painter();
                            if self.marcado == k {
                                p.rect_filled(caja, CornerRadius::same(16), capa(2));
                            }
                            pedir_icono(a, tex, ayudante);
                            app_ui(p, a, tex, Rect::from_center_size(caja.center_top() + vec2(0.0, 33.0), vec2(40.0, 40.0)));
                            let g = crate::tablero::recortado(ui, &a.nombre, 12.0, tinta(), caja.width() - 10.0);
                            p.galley(pos2(caja.center().x - g.size().x / 2.0, caja.bottom() - 25.0), g, tinta());
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                self.marcado = k;
                                elegido = Some(());
                            }
                        }
                    }
                    return;
                }
                for k in rango {
                    let (caja, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 8.0, FILA), Sense::click());
                    if resp.hovered() && movido && self.marcado != k {
                        (self.marcado, self.seguro) = (k, None);
                    }
                    let mia = self.marcado == k;
                    let fila = caja.shrink2(vec2(0.0, 2.0));
                    let p = ui.painter();
                    if mia {
                        p.rect_filled(fila, CornerRadius::same(16), capa(2));
                    }
                    let ico = Rect::from_center_size(pos2(fila.left() + 32.0, fila.center().y), vec2(32.0, 32.0));
                    let mut seria = false;
                    let (nombre, detalle, c) = match &self.hallados[k] {
                        Hallado::App(i) => {
                            let a = &self.apps[*i];
                            pedir_icono(a, tex, ayudante);
                            app_ui(p, a, tex, ico);
                            (a.nombre.clone(), String::new(), None)
                        }
                        Hallado::Orden(i) => {
                            let o = &ORDENES[*i];
                            seria = self.seguro.is_some_and(|s| s.0 == *i);
                            let t = if seria { crate::frase!("¿{} ahora?", crate::di(o.nombre)) } else { crate::di(o.nombre).to_string() };
                            let d = if seria { crate::di("Pulsa Intro otra vez. Guarda antes lo que tengas abierto.") } else { crate::di(o.detalle) };
                            (t, d.to_string(), Some(o.dibujo))
                        }
                        Hallado::Cuenta(c) => (c.clone(), crate::di("Intro copia el resultado").into(), Some('\u{E8EF}')),
                        Hallado::Pagina(d) => (d.clone(), crate::di("Abrir la página").into(), Some('\u{E774}')),
                        Hallado::Internet(t) => (crate::frase!("Buscar «{t}»"), crate::di("En internet · también yt, img, maps, w, gh o sp delante, y > para las órdenes").into(), Some('\u{E774}')),
                        Hallado::En(i, t) => (crate::frase!("Buscar «{t}»"), crate::frase!("En {}", crate::di(buscador::SITIOS[*i].1)), Some('\u{E721}')),
                    };
                    if let Some(c) = c {
                        let (c, letra) = dibujo(c);
                        let tono = if seria { crate::tono::vivo(AVISO) } else { acento() };
                        p.rect_filled(ico, CornerRadius::same(11), tono.gamma_multiply(0.18));
                        p.text(ico.center(), Align2::CENTER_CENTER, c, FontId::new(16.0, letra), tono);
                    }
                    let x = ico.right() + 14.0;
                    let ancho = fila.right() - x - if mia { 64.0 } else { 14.0 };
                    let linea = |t: String, tam: f32, tono: Color32| {
                        let mut j = egui::text::LayoutJob::single_section(t, egui::TextFormat::simple(if tam > 14.0 { fuerte(tam) } else { FontId::proportional(tam) }, tono));
                        j.wrap = egui::text::TextWrapping::truncate_at_width(ancho);
                        p.layout_job(j)
                    };
                    let g = linea(nombre, 14.5, if seria { crate::tono::vivo(AVISO) } else { tinta() });
                    if detalle.is_empty() {
                        p.galley(pos2(x, fila.center().y - g.size().y / 2.0), g, tinta());
                    } else {
                        let d = linea(detalle, 12.5, tinta_suave());
                        let y = fila.center().y - (g.size().y + d.size().y) / 2.0;
                        let alto = g.size().y;
                        p.galley(pos2(x, y), g, tinta());
                        p.galley(pos2(x, y + alto), d, tinta_suave());
                    }
                    if mia {
                        let t = Rect::from_center_size(pos2(fila.right() - 34.0, fila.center().y), vec2(44.0, 22.0));
                        p.rect_filled(t, CornerRadius::same(11), suave());
                        p.text(t.center(), Align2::CENTER_CENTER, crate::di("Intro"), fuerte(11.5), sobre_suave());
                    }
                    if resp.clicked() {
                        self.marcado = k;
                        elegido = Some(());
                    }
                }
            });

            // ---- abajo: la ayuda y unos cuantos botones
            let y = r.bottom() - 16.0 - 19.0;
            let mut x = r.right() - 16.0 - 19.0;
            for (c, nombre, orden) in BOTONES {
                let nombre = crate::di(nombre);
                let z = Rect::from_center_size(pos2(x, y), vec2(38.0, 38.0));
                let resp = ui.interact(z, egui::Id::new(("lanzador-boton", nombre)), Sense::click());
                let (c, letra) = dibujo(c);
                let p = ui.painter();
                p.circle_filled(z.center(), 19.0, capa(if resp.hovered() { 3 } else { 1 }));
                p.text(z.center(), Align2::CENTER_CENTER, c, FontId::new(15.0, letra), tinta());
                if resp.on_hover_text(nombre).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    match orden {
                        Some(o) => orden_directa = Some(o),
                        // Lo que cierra el equipo se confirma en la lista.
                        None => self.escrito = nombre.into(),
                    }
                }
                x -= 44.0;
            }
            let p = ui.painter();
            let t = match atajo {
                _ if self.fondos.is_some() => crate::di("Intro lo pone en todas las pantallas"),
                _ if windows => crate::di("Ábrelo con la tecla Windows"),
                Atajo::Ninguno => crate::di("Flechas para moverte, Intro para abrir"),
                _ if atajo_ocupado() => crate::di("Otro programa usa el atajo"),
                a => a.nombre(),
            };
            p.text(pos2(r.left() + 24.0, y), Align2::LEFT_CENTER, t, FontId::proportional(12.5), tinta_suave());
            self.mov.mover(ui.ctx(), ui.layer_id(), sitio);
        });
        if let Some(o) = orden_directa {
            self.cerrar();
            return Some(Elegido::Orden(o));
        }
        if let Some(q) = self.fondos.as_mut().filter(|_| intro || elegido.is_some()) {
            q.elegir(self.marcado);
            return None;
        }
        if intro || elegido.is_some() {
            return self.elegir(ctx);
        }
        None
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// La galería de fondos, en `DONDE`.
    #[test]
    #[ignore]
    fn los_fondos_en_fotos() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        let mut t = eframe::Taller::default();
        crate::poner_estilo(&t.ctx);
        crate::colores(&t.ctx);
        let mon = Rect::from_min_size(pos2(0.0, 0.0), vec2(1536.0, 864.0));
        let s = Lanzador::sitio(crate::Borde::Izquierda, Rect::from_min_size(pos2(0.0, 0.0), vec2(56.0, 864.0)), mon);
        let (mut l, mut h) = (Lanzador { abierto: true, escrito: "fondos".into(), ..Lanzador::nuevo() }, eframe::Lamina::nueva(0, 1).unwrap());
        for i in 0..45 {
            let baja = |k| egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
            let events = match i {
                20 => vec![baja(Key::ArrowDown)],
                22 => vec![baja(Key::ArrowRight)],
                _ => vec![],
            };
            t.dibujar(&mut h, (0, 0), (s.tam.x as i32, s.tam.y as i32), egui::RawInput { events, ..Default::default() }, |ctx| {
                l.dentro(ctx, &s, Atajo::Ninguno, true, &mut HashMap::new(), &mut None);
            });
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        assert_eq!(l.marcado, POR_FILA + 1);
        crate::foto(&h, "lanza-fondos");
        l.escrito = "fondos ci".into();
        t.dibujar(&mut h, (0, 0), (s.tam.x as i32, s.tam.y as i32), Default::default(), |ctx| {
            l.dentro(ctx, &s, Atajo::Ninguno, true, &mut HashMap::new(), &mut None);
        });
        crate::foto(&h, "lanza-ci");
    }

    /// Todas las órdenes, en `DONDE`.
    #[test]
    #[ignore]
    fn ordenes_en_fotos() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        let mon = Rect::from_min_size(pos2(0.0, 0.0), vec2(1536.0, 864.0));
        let s = Lanzador::sitio(crate::Borde::Izquierda, Rect::from_min_size(pos2(0.0, 0.0), vec2(56.0, 864.0)), mon);
        for (i, t) in ["", "2+2", "w perro", ">"].into_iter().chain(ORDENES.iter().map(|o| crate::di(o.nombre))).enumerate() {
            let mut taller = eframe::Taller::default();
            crate::poner_estilo(&taller.ctx);
            let (mut l, mut h) = (Lanzador { abierto: true, escrito: t.into(), ..Lanzador::nuevo() }, eframe::Lamina::nueva(0, 1).unwrap());
            for _ in 0..3 {
                taller.dibujar(&mut h, (0, 0), (s.tam.x as i32, s.tam.y as i32), Default::default(), |ctx| {
                    l.dentro(ctx, &s, Atajo::Ninguno, true, &mut HashMap::new(), &mut None);
                    crate::revisa(ctx, "lanzador");
                });
            }
            if i < 4 {
                crate::foto(&h, &format!("lanza-{i}"));
            }
        }
    }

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
        let e = |n: &str, r: &str| Entrada::nueva(n.into(), r.into());
        let mut l = Lanzador::nuevo();
        l.alternar(vec![e("Brave", "a.lnk"), e("Zoom", "z.lnk")], vec![e("Mío", "mio.exe"), e("Brave", "otro.lnk")]);
        assert_eq!(l.apps.iter().map(|a| a.nombre.as_str()).collect::<Vec<_>>(), ["Brave", "Zoom", "Mío"]);
        l.poner_apps(&[e("Brave", "a.lnk")]);
        assert_eq!(l.apps.len(), 2);
    }
}
