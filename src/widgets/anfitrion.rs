//! El hilo de los widgets: sus ventanas, el ratón, el teclado y cuándo toca dibujar cada uno.
//! Sin widgets puestos es un hilo dormido, sin letras ni memoria de dibujo.

mod editor;

use crate::gasto;
use super::dibujo::{self, Datos};
use super::giro::Postura;
use super::{apartar, con_aire, hueco, iman, pisa, vidrio, Caja, Clase, Fondo, Letra, Lista, Orden, Que, Widget, CLASE_ANFITRION};
use crate::figura::Figura;
use crate::fondos::Puesto;
use crate::paisajes::Silueta;
use crate::{fondos, menu, pantallas, Accion, Borde};
use eframe::egui::{self, pos2, vec2, CursorIcon, Event, Modifiers, PointerButton, RawInput};
use eframe::{Lamina, Portapapeles, Taller};
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASE: PCWSTR = w!("PersonalizadorWidget");
/// Si falla este hilo, la barra sigue: por eso lleva nombre.
pub const HILO: &str = "widgets";
/// Entre dibujos seguidos de un mismo widget.
const RITMO: Duration = Duration::from_millis(16);
/// Han cambiado las ventanas de delante. No es un mensaje de Windows: solo se usa aquí.
const FRENTE: u32 = 0;

struct Suceso {
    h: isize,
    m: u32,
    w: usize,
    l: isize,
}

thread_local! {
    static SUCESOS: RefCell<Vec<Suceso>> = const { RefCell::new(vec![]) };
    static CURSOR: Cell<PCWSTR> = const { Cell::new(IDC_ARROW) };
    /// Se está cambiando el orden a propósito.
    static ORDENANDO: Cell<bool> = const { Cell::new(false) };
}

/// Un widget pide que la barra abra el pronóstico.
static PRONOSTICO: AtomicBool = AtomicBool::new(false);

pub fn pronostico_pedido() -> bool {
    PRONOSTICO.swap(false, Ordering::Relaxed)
}

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

fn apuntar(h: HWND, m: u32, w: usize, l: isize) {
    SUCESOS.with(|s| s.borrow_mut().push(Suceso { h: h.0 as isize, m, w, l }));
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // Nadie los sube: siempre detrás de las demás ventanas, también al pulsarlos.
        WM_WINDOWPOSCHANGING if !ORDENANDO.get() => {
            (*(l.0 as *mut WINDOWPOS)).flags |= SWP_NOZORDER;
            return LRESULT(0);
        }
        // Solo las notas cogen el teclado; pulsar los otros no quita el foco a nadie.
        WM_MOUSEACTIVATE => {
            let escribe = GetWindowLongPtrW(h, GWLP_USERDATA) == 1;
            return LRESULT(if escribe { MA_ACTIVATE } else { MA_NOACTIVATE } as isize);
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(None, CURSOR.get()).ok());
            return LRESULT(1);
        }
        WM_CLOSE => return LRESULT(0),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetCapture(h);
            apuntar(h, WM_LBUTTONDOWN, w.0, l.0);
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            apuntar(h, m, w.0, l.0);
            let _ = ReleaseCapture();
            return LRESULT(0);
        }
        // En las pruebas los clics son fingidos: el ratón de verdad, si cae encima, los convertiría en arrastres.
        #[cfg(test)]
        WM_MOUSEMOVE if es_el_de_verdad(h, l.0) => return LRESULT(0),
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
            apuntar(h, m, w.0, l.0);
            return LRESULT(0);
        }
        WM_RBUTTONUP | WM_MOUSELEAVE | WM_MOUSEWHEEL | WM_CHAR | WM_KEYDOWN | WM_KEYUP | WM_SETFOCUS | WM_KILLFOCUS | WM_CAPTURECHANGED => {
            apuntar(h, m, w.0, l.0);
            return LRESULT(0);
        }
        WM_SETTINGCHANGE if w.0 == SPI_SETDESKWALLPAPER.0 as usize => {
            apuntar(h, WM_APP, Que::Fondo as usize, 0);
            return LRESULT(0);
        }
        WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_DPICHANGED => {
            apuntar(h, WM_DISPLAYCHANGE, 0, 0);
            return LRESULT(0);
        }
        WM_APP => {
            apuntar(h, m, w.0, l.0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}

/// Ese aviso de movimiento dice justo dónde está el ratón.
#[cfg(test)]
unsafe fn es_el_de_verdad(h: HWND, l: isize) -> bool {
    let (mut c, mut r) = (POINT::default(), Default::default());
    GetCursorPos(&mut c).is_ok() && GetWindowRect(h, &mut r).is_ok() && (c.x - r.left, c.y - r.top) == ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32)
}

unsafe extern "system" fn al_cambiar_el_frente(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    apuntar(HWND::default(), FRENTE, 0, 0);
}

type Dibujos = Vec<Puesto>;

/// Lo último que se ha mirado, y cuántas veces se ha pedido.
static DIBUJOS: Mutex<(u32, Dibujos)> = Mutex::new((0, vec![]));

/// Mira qué fondo hay en cada pantalla y avisa con `Que::Figuras`. Aparte: contesta el Explorador, que al arrancar tarda.
/// `para`: si hacen falta la figura y la vista.
fn mirar_el_fondo(para: (bool, bool)) {
    let Ok(n) = DIBUJOS.lock().map(|mut d| {
        d.0 += 1;
        d.0
    }) else {
        return;
    };
    std::thread::spawn(move || {
        crate::win::iniciar_com();
        for espera in [0, 1, 3, 8, 20] {
            std::thread::sleep(Duration::from_secs(espera));
            let hay = fondos::lo_puesto();
            // Si se ha vuelto a pedir, contesta el otro.
            let contar = |hay: Dibujos| {
                let Ok(mut d) = DIBUJOS.lock() else { return false };
                if d.0 == n {
                    d.1 = hay;
                    super::avisar(Que::Figuras);
                }
                d.0 == n
            };
            let Some(hay) = hay else {
                if DIBUJOS.lock().is_ok_and(|d| d.0 == n) {
                    continue;
                }
                return;
            };
            // Las imágenes que no se han mirado nunca tardan un par de segundos: primero se cuenta lo que ya se sabe.
            if !contar(hay.clone()) {
                return;
            }
            if para.1 && hay.iter().any(|f| !f.vista.lista()) {
                hay.iter().for_each(|f| f.vista.preparar());
                if !contar(hay.clone()) {
                    return;
                }
            }
            if para.0 && hay.iter().any(|f| f.figura.as_ref().is_some_and(|f| !f.lista())) {
                hay.iter().filter_map(|f| f.figura.as_ref()).for_each(Figura::buscar);
                contar(hay);
            }
            return;
        }
    });
}

/// Lo que ha hecho el ratón y el teclado en una ventana desde que se dibujó.
#[derive(Default)]
struct Toques {
    entrada: Vec<Event>,
    foco: bool,
    /// La primera mitad de un emoji.
    mitad: Option<u16>,
}

impl Toques {
    /// `pos`: el ratón, contado en lo que se dibuja. Dice si hay que volver a dibujar.
    fn tomar(&mut self, s: &Suceso, pos: egui::Pos2, copia: &mut Portapapeles) -> bool {
        let modifiers = teclas();
        match s.m {
            WM_MOUSEMOVE => self.entrada.push(Event::PointerMoved(pos)),
            WM_LBUTTONDOWN => {
                self.entrada.push(Event::PointerMoved(pos));
                self.entrada.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers });
            }
            WM_LBUTTONUP => self.entrada.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers }),
            WM_MOUSELEAVE => self.entrada.push(Event::PointerGone),
            WM_MOUSEWHEEL => {
                let y = (s.w >> 16) as u16 as i16 as f32 / 120.0;
                self.entrada.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: vec2(0.0, y), modifiers });
            }
            WM_SETFOCUS | WM_KILLFOCUS => {
                self.foco = s.m == WM_SETFOCUS;
                self.entrada.push(Event::WindowFocused(self.foco));
            }
            WM_CHAR => {
                let c = s.w as u16;
                let t = match (self.mitad.take(), c) {
                    (_, 0xD800..=0xDBFF) => {
                        self.mitad = Some(c);
                        return false;
                    }
                    (Some(a), 0xDC00..=0xDFFF) => String::from_utf16(&[a, c]).unwrap_or_default(),
                    _ => String::from_utf16(&[c]).unwrap_or_default(),
                };
                if t.is_empty() || t.chars().any(char::is_control) {
                    return false;
                }
                self.entrada.push(Event::Text(t));
            }
            WM_KEYDOWN | WM_KEYUP => {
                let pressed = s.m == WM_KEYDOWN;
                let Some(key) = tecla(s.w as u16) else { return false };
                match key {
                    egui::Key::C if pressed && modifiers.command => self.entrada.push(Event::Copy),
                    egui::Key::X if pressed && modifiers.command => self.entrada.push(Event::Cut),
                    egui::Key::V if pressed && modifiers.command => self.entrada.extend(copia.leer().map(Event::Paste)),
                    _ => self.entrada.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }),
                }
            }
            // Se cuenta como que algo ha pasado, sin más.
            WM_CAPTURECHANGED => {}
            _ => return false,
        }
        true
    }
}

/// Un widget puesto en pantalla.
struct Placa {
    w: Widget,
    h: isize,
    lamina: Lamina,
    /// En píxeles del escritorio entero.
    sitio: (i32, i32),
    tam: (i32, i32),
    /// Lo que se dibuja, y cómo se ve si está inclinado. De frente, mide lo mismo que la ventana.
    dentro: (i32, i32),
    postura: Option<Postura>,
    k: f32,
    toques: Toques,
    proxima: Option<Instant>,
    pintada: Instant,
    /// Se está arrastrando: por dónde se ha cogido.
    agarre: Option<(i32, i32)>,
    /// Con qué sitio, medida y opción se miró lo que le tapa la figura del fondo.
    tapa_de: Option<((i32, i32), (i32, i32), bool)>,
    /// Si lleva debajo el cristal líquido, y cómo va el texto encima; y con qué sitio y medida se hizo.
    vidrio: Option<bool>,
    vidrio_de: Option<((i32, i32), (i32, i32), bool)>,
}

impl Drop for Placa {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(hwnd(self.h));
        }
    }
}

impl Placa {
    fn caja(&self) -> Caja {
        (self.sitio.0, self.sitio.1, self.sitio.0 + self.tam.0, self.sitio.1 + self.tam.1)
    }

    /// Con la escala de esa pantalla. Dice el aire que se deja alrededor.
    fn escalar(&mut self, marco: Caja) -> i32 {
        let escala = pantallas::escala(marco).unwrap_or(1.0);
        self.k = escala * self.w.tam;
        self.medir();
        (12.0 * escala).round() as i32
    }

    fn medir(&mut self) {
        let (dentro, postura) = self.w.medidas(self.k);
        if postura != self.postura {
            // Aunque mida lo mismo, lo de detrás cae en otro sitio.
            (self.tapa_de, self.vidrio_de) = (None, None);
            self.lamina.inclinar(postura.as_ref().map(Postura::para_la_lamina));
        }
        self.tam = postura.as_ref().map_or(dentro, |p| p.tam);
        (self.dentro, self.postura) = (dentro, postura);
    }

    /// Se ve algo de él: ninguna ventana lo tapa del todo.
    fn a_la_vista(&self) -> bool {
        #[cfg(test)]
        if std::env::var_os("A_LA_VISTA").is_some() {
            return true;
        }
        let (x, y, w, h) = (self.sitio.0, self.sitio.1, self.tam.0, self.tam.1);
        [(2, 2), (1, 1), (3, 1), (1, 3), (3, 3)].iter().any(|(a, b)| unsafe {
            let q = GetAncestor(WindowFromPoint(POINT { x: x + w * a / 4, y: y + h * b / 4 }), GA_ROOT);
            q.0 as isize == self.h || es_escritorio(q)
        })
    }
}

pub fn es_escritorio(h: HWND) -> bool {
    let mut c = [0u16; 16];
    let n = unsafe { GetClassNameW(h, &mut c) } as usize;
    matches!(String::from_utf16_lossy(&c[..n]).as_str(), "Progman" | "WorkerW")
}

struct Mundo {
    anfitrion: isize,
    lista: Lista,
    placas: Vec<Placa>,
    /// Se crean con el primer widget y se sueltan con el último.
    taller: Option<Taller>,
    datos: Datos,
    /// Las que hay cargadas además de las de siempre.
    letras: Vec<Letra>,
    menu: Option<(u32, menu::Abierto)>,
    /// El widget que se está cambiando ahí mismo.
    editor: Option<editor::Editor>,
    copia: Portapapeles,
    /// Cuándo se ha escrito algo aún sin guardar.
    sin_guardar: Option<Instant>,
    /// Están encima del escritorio que Windows ha traído delante.
    subidos: bool,
    /// Los iconos de Windows están ocultos porque se ha pedido.
    sin_iconos: bool,
    repasos: Vec<Instant>,
    /// El dibujo nuestro de cada pantalla. Nada: no se ha mirado.
    fondos: Option<Dibujos>,
    /// Hay que mirar qué fondo está puesto.
    mirar: bool,
    /// Para qué se miró la última vez: la figura y la vista.
    mirado: (bool, bool),
    /// La última silueta usada; mientras no se arrastre nada, se suelta.
    silueta: Option<(String, Option<Silueta>)>,
    aviso: Option<HWINEVENTHOOK>,
    /// Despierta a la barra.
    barra: Box<dyn Fn()>,
}

/// Arranca el hilo. `barra` se llama cuando un widget pide algo de ella.
pub fn abrir(barra: impl Fn() + Send + 'static) {
    let hilo = std::thread::Builder::new().name(HILO.into());
    let _ = hilo.spawn(move || unsafe {
        let Ok(i) = GetModuleHandleW(None) else { return };
        for (clase, estilo) in [(CLASE, CS_DBLCLKS), (CLASE_ANFITRION, WNDCLASS_STYLES(0))] {
            RegisterClassW(&WNDCLASSW { style: estilo, lpfnWndProc: Some(proc), hInstance: i.into(), lpszClassName: clase, ..Default::default() });
        }
        let h = CreateWindowExW(Default::default(), CLASE_ANFITRION, w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None);
        let Ok(h) = h else { return };
        let mut m = Mundo {
            anfitrion: h.0 as isize,
            lista: Lista::default(),
            placas: vec![],
            taller: None,
            datos: Datos::default(),
            letras: vec![],
            menu: None,
            editor: None,
            copia: Portapapeles::default(),
            sin_guardar: None,
            subidos: false,
            sin_iconos: false,
            repasos: vec![],
            fondos: None,
            mirar: false,
            mirado: (false, false),
            silueta: None,
            aviso: None,
            barra: Box::new(barra),
        };
        m.leer_lista();
        m.bucle();
    });
}

impl Mundo {
    fn bucle(&mut self) {
        loop {
            let ya = Instant::now();
            let citas = self.placas.iter().filter_map(|p| p.proxima).chain(self.repasos.iter().copied()).chain(self.sin_guardar.map(|t| t + Duration::from_millis(900))).chain(self.cita_del_editor());
            let espera = citas.min().map_or(u32::MAX, |t| t.saturating_duration_since(ya).as_millis().min(3_600_000) as u32 + (t > ya) as u32);
            unsafe {
                if espera > 0 {
                    MsgWaitForMultipleObjectsEx(None, espera, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                }
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        return;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            let v = SUCESOS.with(|s| std::mem::take(&mut *s.borrow_mut()));
            v.into_iter().for_each(|s| self.suceso(s));
            if let Some(a) = self.menu.as_mut().and_then(|m| m.1.elegida()) {
                self.menu = None;
                match a {
                    Some(Accion::Widget(o)) => self.cumplir(o),
                    Some(Accion::ConfigurarWidgets) => crate::modo::abrir_widgets(),
                    Some(Accion::AbrirRuta(r)) => crate::abrir(&r),
                    Some(Accion::AbrirWeb(u)) => drop(crate::win::abrir_enlace(&u)),
                    Some(Accion::MostrarEnCarpeta(r)) => crate::win::mostrar_en_carpeta(&r),
                    _ => {}
                }
            }
            let ya = Instant::now();
            if self.repasos.iter().any(|t| *t <= ya) {
                self.repasos.retain(|t| *t > ya);
                self.ordenar();
            }
            if self.sin_guardar.is_some_and(|t| t.elapsed().as_millis() >= 900) {
                self.guardar();
            }
            let para = (self.placas.iter().any(|p| p.w.por_detras()), self.placas.iter().any(|p| p.w.fondo == Fondo::Liquido));
            if self.mirar && para != (false, false) || para.0 && !self.mirado.0 || para.1 && !self.mirado.1 {
                self.mirar = false;
                self.mirado = para;
                mirar_el_fondo(para);
            }
            self.dibujar_los_que_toca();
            self.llevar_editor();
        }
    }

    fn guardar(&mut self) {
        self.sin_guardar = None;
        for p in &self.placas {
            if let Some(w) = self.lista.puestos.iter_mut().find(|w| w.id == p.w.id) {
                *w = p.w.clone();
            }
        }
        self.lista.guardar();
    }

    fn cumplir(&mut self, o: Orden) {
        if let Orden::Editar(id) = o {
            return self.editar(id);
        }
        self.guardar();
        self.lista.cumplir(o);
        self.lista.guardar();
        self.poner_al_dia();
    }

    fn leer_lista(&mut self) {
        // Lo escrito y aún sin guardar no se pierde porque se cambie otra cosa desde la configuración.
        let notas: Vec<(u32, String)> = if self.sin_guardar.take().is_some() { self.placas.iter().map(|p| (p.w.id, p.w.texto.clone())).collect() } else { vec![] };
        self.lista = Lista::cargar();
        for (id, t) in notas {
            if let Some(w) = self.lista.puestos.iter_mut().find(|w| w.id == id) {
                w.texto = t;
                self.sin_guardar = Some(Instant::now());
            }
        }
        self.poner_al_dia();
    }

    /// Deja en pantalla justo lo que dice la lista.
    fn poner_al_dia(&mut self) {
        let lista = self.lista.puestos.clone();
        self.placas.retain(|p| lista.iter().any(|w| w.id == p.w.id && w.clase == p.w.clase));
        for w in &lista {
            match self.placas.iter_mut().find(|p| p.w.id == w.id) {
                Some(p) => p.w = w.clone(),
                None => self.placas.extend(self.crear(w)),
            }
        }
        let sin = self.lista.sin_iconos && self.lista.hay(Clase::Caja);
        if sin != std::mem::replace(&mut self.sin_iconos, sin) {
            crate::iconos_escritorio(!sin);
        }
        if self.placas.is_empty() {
            self.taller = None;
            self.letras.clear();
            self.datos = Datos::default();
            if let Some(a) = self.aviso.take() {
                unsafe {
                    let _ = UnhookWinEvent(a);
                }
            }
            return;
        }
        if self.taller.is_none() {
            let t = Taller::default();
            crate::poner_estilo(&t.ctx);
            t.ctx.style_mut(|s| s.interaction.selectable_labels = false);
            // Lo pide otro hilo (ha llegado la canción, o el tiempo): se dibujan todos los que lo enseñen.
            let (h, mio) = (self.anfitrion, unsafe { GetCurrentThreadId() });
            let avisar = move || unsafe {
                if GetCurrentThreadId() != mio {
                    let _ = PostMessageW(Some(hwnd(h)), WM_APP, WPARAM(Que::Dibujar as usize), LPARAM(0));
                }
            };
            t.ctx.data_mut(|d| d.insert_temp(egui::Id::NULL, crate::Despierta(std::sync::Arc::new(avisar))));
            self.taller = Some(t);
        }
        let mut usadas: Vec<Letra> = vec![];
        for l in self.placas.iter().filter_map(|p| p.w.letra) {
            if !usadas.contains(&l) {
                usadas.push(l);
            }
        }
        if usadas != self.letras {
            if let Some(t) = &self.taller {
                crate::poner_letras(&t.ctx, usadas.iter().filter_map(|l| l.abrir()).collect());
            }
            self.letras = usadas;
        }
        if self.aviso.is_none() {
            let a = unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(al_cambiar_el_frente), 0, 0, WINEVENT_OUTOFCONTEXT) };
            self.aviso = (!a.is_invalid()).then_some(a);
        }
        if let Some(t) = &self.taller {
            let hay = self.placas.iter().any(|p| matches!(p.w.clase, Clase::Musica | Clase::Cancion) || matches!(p.w.clase, Clase::Ajeno(c) if c.usa().musica));
            self.datos.tablero.solo_musica(&t.ctx, hay, 320);
        }
        self.colocar();
    }

    fn crear(&self, w: &Widget) -> Option<Placa> {
        let titulo = windows::core::HSTRING::from(format!("Widget · {}", w.clase.nombre()));
        let h = unsafe {
            CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW, CLASE, &titulo, WS_POPUP, 0, 0, 10, 10, None, None, None, None).ok()?
        };
        if w.clase.escribe() {
            unsafe { SetWindowLongPtrW(h, GWLP_USERDATA, 1) };
        }
        let Some(lamina) = Lamina::nueva(h.0 as isize, w.id as u64) else {
            unsafe {
                let _ = DestroyWindow(h);
            }
            return None;
        };
        Some(Placa {
            w: w.clone(),
            h: h.0 as isize,
            lamina,
            sitio: (0, 0),
            tam: (0, 0),
            dentro: (0, 0),
            postura: None,
            k: 0.0,
            toques: Toques::default(),
            proxima: None,
            pintada: Instant::now() - RITMO,
            agarre: None,
            tapa_de: None,
            vidrio: None,
            vidrio_de: None,
        })
    }

    /// Cada uno en su pantalla, sin encimarse. A los nuevos les busca un hueco.
    fn colocar(&mut self) {
        let hay = pantallas::con_libre();
        let Some(primera) = hay.first().cloned() else { return };
        let mut cambios = false;
        // Primero los que ya tienen sitio.
        let mut orden: Vec<usize> = (0..self.placas.len()).collect();
        orden.sort_by_key(|i| self.placas[*i].w.sitio.is_none());
        // Donde están y donde se dejaron: con una pantalla más pequeña o una barra más ancha no coinciden.
        let (mut puestas, mut dejadas): (Vec<Caja>, Vec<Caja>) = (vec![], vec![]);
        let iconos = if self.sin_iconos { vec![] } else { crate::escritorio::ocupado() };
        for i in orden {
            let p = &mut self.placas[i];
            // Si su pantalla no está conectada, se enseña en la principal hasta que vuelva.
            let suya = hay.iter().find(|x| x.0 == p.w.pantalla || p.w.pantalla.is_empty()).cloned();
            let (_, marco, libre) = suya.clone().unwrap_or(primera.clone());
            let aire = p.escalar(marco);
            match p.w.sitio {
                Some((x, y)) => {
                    let s = (marco.0 + x, marco.1 + y);
                    let en = con_aire(s, p.tam, libre, aire);
                    p.sitio = apartar(en, p.tam, &puestas, libre, aire).unwrap_or(en);
                    // Encimados también donde se dejaron: el sitio nuevo se queda.
                    let c = (s.0, s.1, s.0 + p.tam.0, s.1 + p.tam.1);
                    if suya.is_some() && dejadas.iter().any(|d| pisa(c, *d, 0)) {
                        p.w.sitio = Some((p.sitio.0 - marco.0, p.sitio.1 - marco.1));
                        cambios = true;
                    }
                    dejadas.push(c);
                }
                None => {
                    // En la principal, sin tapar los iconos; si no, en otra; y si está todo lleno, más pequeño.
                    let con_iconos: Vec<Caja> = puestas.iter().chain(&iconos).copied().collect();
                    let mut donde = None;
                    let suyo = p.w.tam;
                    for tam in [suyo, 0.8, 0.6].into_iter().filter(|t| *t <= suyo) {
                        p.w.tam = tam;
                        donde = [&con_iconos, &puestas].into_iter().find_map(|v| {
                            hay.iter().find_map(|x| {
                                let aire = p.escalar(x.1);
                                hueco(v, p.tam, x.2, aire).map(|s| (x.clone(), s))
                            })
                        });
                        if donde.is_some() {
                            break;
                        }
                    }
                    let (x, s) = donde.unwrap_or_else(|| (primera.clone(), con_aire((primera.2 .0, primera.2 .1), p.tam, primera.2, aire)));
                    p.escalar(x.1);
                    p.sitio = s;
                    p.w.sitio = Some((s.0 - x.1 .0, s.1 - x.1 .1));
                    p.w.pantalla = x.0;
                    cambios = true;
                    dejadas.push(p.caja());
                }
            }
            puestas.push(p.caja());
            p.proxima = Some(Instant::now());
        }
        if cambios {
            self.guardar();
        }
    }

    fn todos(&mut self, cuales: impl Fn(Clase) -> bool) {
        let ya = Instant::now();
        self.placas.iter_mut().filter(|p| cuales(p.w.clase)).for_each(|p| p.proxima = Some(ya));
    }

    fn suceso(&mut self, s: Suceso) {
        match s.m {
            FRENTE => {
                // Si Explorer se ha reiniciado, los suyos han vuelto.
                if self.sin_iconos {
                    crate::iconos_escritorio(false);
                }
                self.frente_del_editor();
                self.ordenar();
                // Al enseñar el escritorio, Windows aún mueve ventanas un momento después de avisar.
                let ya = Instant::now();
                self.repasos = vec![ya + Duration::from_millis(150), ya + Duration::from_millis(600)];
                return;
            }
            WM_DISPLAYCHANGE => {
                self.mirar = true;
                return self.colocar();
            }
            WM_APP => {
                return match s.w {
                    // Llega una vez por cada widget: solo se apunta.
                    q if q == Que::Fondo as usize => self.mirar = true,
                    q if q == Que::Figuras as usize => {
                        self.fondos = DIBUJOS.lock().ok().map(|d| d.1.clone());
                        let ya = Instant::now();
                        for p in self.placas.iter_mut().filter(|p| p.w.por_detras() || p.w.fondo == Fondo::Liquido) {
                            (p.proxima, p.tapa_de, p.vidrio_de) = (Some(ya), None, None);
                        }
                        self.silueta = None;
                        self.llevar_los_que_esperan();
                    }
                    q if q == Que::Editar as usize => self.editar(s.l as u32),
                    q if q == Que::Lista as usize => {
                        super::ajeno::olvidar();
                        self.leer_lista();
                        self.llevar_los_que_esperan()
                    }
                    q if q == Que::Tiempo as usize => {
                        self.datos.tablero.leer_guardado(true);
                        self.todos(|c| matches!(c, Clase::Tiempo | Clase::Ajeno(_)))
                    }
                    q if q == Que::Color as usize => {
                        if let Some(t) = &self.taller {
                            crate::colores(&t.ctx);
                        }
                        self.placas.iter_mut().for_each(|p| p.vidrio_de = None);
                        self.todos(|_| true)
                    }
                    _ => self.todos(|c| matches!(c, Clase::Musica | Clase::Cancion | Clase::Tiempo | Clase::Caja | Clase::Ajeno(_))),
                }
            }
            _ => {}
        }
        if self.suceso_del_editor(&s) {
            return;
        }
        let Some(i) = self.placas.iter().position(|p| p.h == s.h) else { return };
        let p = &mut self.placas[i];
        let pos = pos2((s.l & 0xffff) as i16 as f32, (s.l >> 16 & 0xffff) as i16 as f32);
        let pos = p.postura.as_ref().map_or(pos, |g| g.adentro(pos));
        match s.m {
            WM_MOUSEMOVE if p.agarre.is_some() => return self.arrastrar(i),
            WM_RBUTTONUP => {
                let nodos = super::menu_de(&p.w, &self.lista, self.datos.escritorio.sobre.clone().filter(|s| s.0 == p.w.id).map(|s| s.1));
                let mut c = POINT::default();
                let _ = unsafe { GetCursorPos(&mut c) };
                if let Some(t) = &self.taller {
                    self.menu = Some((p.w.id, menu::abrir(nodos, Borde::Arriba, (c.x, c.y, c.x, c.y), t.ctx.clone())));
                }
                return;
            }
            _ => {}
        }
        if !p.toques.tomar(&s, pos, &mut self.copia) {
            return;
        }
        if matches!(s.m, WM_LBUTTONUP | WM_CAPTURECHANGED) && p.agarre.take().is_some() {
            return self.soltar(i);
        }
        let p = &mut self.placas[i];
        p.proxima = Some(p.pintada + RITMO);
    }

    fn arrastrar(&mut self, i: usize) {
        let mut c = POINT::default();
        let _ = unsafe { GetCursorPos(&mut c) };
        let otras: Vec<Caja> = self.placas.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, p)| p.caja()).collect();
        let p = &mut self.placas[i];
        let Some(a) = p.agarre else { return };
        let q = pantallas::en(c.x, c.y);
        let libre = pantallas::con_libre().into_iter().find(|x| x.1 == q.marco).map_or(q.marco, |x| x.2);
        let e = p.k / p.w.tam;
        p.sitio = iman((c.x - a.0, c.y - a.1), p.tam, &otras, libre, (12.0 * e).round() as i32, (9.0 * e).round() as i32);
        if p.w.por_detras() || p.vidrio.is_some() {
            // Se mueve al dibujarlo: lo que tapa la figura, o lo que se ve a través, cambia con el sitio.
            p.proxima = Some(Instant::now());
            return;
        }
        unsafe {
            let _ = SetWindowPos(hwnd(p.h), None, p.sitio.0, p.sitio.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    /// Los que esperaban a que se encontrara la figura para ponerse detrás.
    fn llevar_los_que_esperan(&mut self) {
        let listos: Vec<u32> = self.placas.iter().filter(|p| p.w.a_la_figura && self.figura_en(p).is_some_and(|f| f.lista())).map(|p| p.w.id).collect();
        listos.into_iter().for_each(|id| self.cumplir(Orden::ALaFigura(id)));
    }

    /// De dónde sale la figura de la pantalla en la que está.
    fn figura_en(&self, p: &Placa) -> Option<&Figura> {
        let q = pantallas::en(p.sitio.0 + p.tam.0 / 2, p.sitio.1 + p.tam.1 / 2);
        self.fondos.as_ref()?.iter().find(|f| f.clave == q.clave)?.figura.as_ref()
    }

    /// El cristal líquido de ese widget, donde está ahora.
    fn vidrio(&self, i: usize) -> Option<vidrio::Placa> {
        let p = &self.placas[i];
        if p.w.fondo != Fondo::Liquido {
            return None;
        }
        let q = pantallas::en(p.sitio.0 + p.tam.0 / 2, p.sitio.1 + p.tam.1 / 2);
        let v = &self.fondos.as_ref()?.iter().find(|f| f.clave == q.clave)?.vista;
        let m = vidrio::margen(p.k);
        if v.tam != (q.marco.2 - q.marco.0, q.marco.3 - q.marco.1) {
            return None;
        }
        // Inclinado, el margen se abre: hace falta más.
        let mas = if p.postura.is_some() { 2 * m } else { m };
        let mut t = v.trozo((p.sitio.0 - q.marco.0 - mas, p.sitio.1 - q.marco.1 - mas), (p.tam.0 + 2 * mas, p.tam.1 + 2 * mas))?;
        if let Some(g) = &p.postura {
            t = g.lo_de_detras(&t, p.dentro, m);
        }
        let c = crate::tono::con(p.w.color.map_or(0, |c| c.valor()), || crate::tema::a_oscuras(true, || crate::tono::capa(0)));
        vidrio::hacer(&t, p.dentro, p.k, 24.0 * p.k, [c.r(), c.g(), c.b()], p.vidrio)
    }

    /// Lo que la figura del fondo tapa de ese widget, donde está ahora.
    fn tapado(&mut self, i: usize) -> Option<Vec<u8>> {
        let p = &self.placas[i];
        if !p.w.por_detras() {
            return None;
        }
        let q = pantallas::en(p.sitio.0 + p.tam.0 / 2, p.sitio.1 + p.tam.1 / 2);
        let d = self.figura_en(p)?;
        let clave = d.clave();
        if self.silueta.as_ref().is_none_or(|s| s.0 != clave) {
            self.silueta = Some((clave, d.silueta()));
        }
        let m = q.marco;
        self.silueta.as_ref()?.1.as_ref()?.trozo((m.2 - m.0, m.3 - m.1), (p.sitio.0 - m.0, p.sitio.1 - m.1), p.tam)
    }

    fn soltar(&mut self, i: usize) {
        CURSOR.set(IDC_ARROW);
        let otras: Vec<Caja> = self.placas.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, p)| p.caja()).collect();
        let p = &mut self.placas[i];
        let q = pantallas::en(p.sitio.0 + p.tam.0 / 2, p.sitio.1 + p.tam.1 / 2);
        let libre = pantallas::con_libre().into_iter().find(|x| x.1 == q.marco).map_or(q.marco, |x| x.2);
        let aire = p.escalar(q.marco);
        // Encima de otro no se queda: al hueco más cercano.
        p.sitio = con_aire(p.sitio, p.tam, libre, aire);
        p.sitio = apartar(p.sitio, p.tam, &otras, libre, aire).unwrap_or(p.sitio);
        p.w.sitio = Some((p.sitio.0 - q.marco.0, p.sitio.1 - q.marco.1));
        p.w.pantalla = q.clave;
        self.guardar();
        self.colocar();
    }

    /// Detrás de todo, salvo cuando Windows trae delante el escritorio: entonces, justo encima de él.
    fn ordenar(&mut self) {
        unsafe {
            let f = GetForegroundWindow();
            let debajo_del_escritorio = es_escritorio(f) && self.placas.iter().any(|p| esta_encima(f, hwnd(p.h)));
            if !debajo_del_escritorio && (!self.subidos || es_escritorio(f) || self.placas.iter().any(|p| p.h == f.0 as isize) || self.editor.as_ref().is_some_and(|e| e.es_suya(f.0 as isize))) {
                return;
            }
            ORDENANDO.set(true);
            let tras = if debajo_del_escritorio { GetWindow(f, GW_HWNDPREV).unwrap_or(HWND_TOP) } else { HWND_BOTTOM };
            for p in &self.placas {
                let _ = SetWindowPos(hwnd(p.h), Some(tras), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
            ORDENANDO.set(false);
            self.subidos = debajo_del_escritorio;
        }
    }

    fn dibujar_los_que_toca(&mut self) {
        let ya = Instant::now();
        let mut nuevos = false;
        for i in 0..self.placas.len() {
            let p = &self.placas[i];
            // El reloj se dibuja cada poco en el mismo sitio: solo se mira si ha cambiado algo.
            let como = (p.sitio, p.tam, p.w.por_detras());
            if p.proxima.is_some_and(|t| t <= ya) && p.tapa_de != Some(como) {
                let m = self.tapado(i);
                let p = &mut self.placas[i];
                p.lamina.tapar(m, p.w.tope_tapado());
                p.tapa_de = Some(como);
            }
        }
        for i in 0..self.placas.len() {
            let p = &self.placas[i];
            let como = (p.sitio, p.tam, p.w.fondo == Fondo::Liquido);
            if p.proxima.is_some_and(|t| t <= ya) && p.vidrio_de != Some(como) {
                let v = self.vidrio(i);
                let p = &mut self.placas[i];
                p.vidrio = v.as_ref().map(|v| v.claro);
                p.lamina.debajo(v.map(|v| v.px));
                p.vidrio_de = Some(como);
            }
        }
        if self.placas.iter().all(|p| p.agarre.is_none()) {
            self.silueta = None;
        }
        let Some(taller) = &mut self.taller else { return };
        let fijos = self.lista.fijos;
        let mut agarrada = None;
        let mut medido = false;
        for (i, p) in self.placas.iter_mut().enumerate() {
            if p.proxima.is_none_or(|t| t > ya) {
                continue;
            }
            p.proxima = None;
            let visible = unsafe { IsWindowVisible(hwnd(p.h)).as_bool() };
            // Los que cambian solos no gastan nada mientras una ventana los tapa.
            if visible && p.toques.entrada.is_empty() && matches!(p.w.clase, Clase::Musica | Clase::Cancion | Clase::Visualizador | Clase::Equipo | Clase::Caja | Clase::Ajeno(_)) && !(p.w.clase == Clase::Caja && self.datos.escritorio.cargando()) && !p.a_la_vista() {
                p.proxima = Some(ya + Duration::from_secs(2));
                continue;
            }
            if (p.w.clase == Clase::Equipo || matches!(p.w.clase, Clase::Ajeno(c) if c.usa().equipo)) && !std::mem::replace(&mut medido, true) {
                self.datos.equipo = self.datos.medidor.medir();
            }
            let e = RawInput { events: std::mem::take(&mut p.toques.entrada), focused: p.toques.foco, modifiers: teclas(), ..Default::default() };
            let suelta = !p.toques.foco && p.w.clase.escribe();
            let mut hecho = dibujo::Hecho::default();
            self.datos.vidrio = p.vidrio;
            let (w, datos, k) = (&mut p.w, &mut self.datos, p.k);
            let medida = w.clase.medida(w.estilo);
            let s = taller.dibujar(&mut p.lamina, p.sitio, p.dentro, e, |ctx| {
                if suelta {
                    ctx.memory_mut(|m| m.surrender_focus(egui::Id::new("nota")));
                }
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let h = dibujo::pintar(ui, w, datos, k, medida);
                    hecho.arrastra |= h.arrastra;
                    hecho.pronostico |= h.pronostico;
                    hecho.escrito |= h.escrito;
                    hecho.luego = h.luego;
                    hecho.abre = h.abre.or(hecho.abre.take());
                    hecho.web = h.web.or(hecho.web.take());
                });
            });
            p.pintada = Instant::now();
            let luego = hecho.luego.map(|d| gasto::ritmo(gasto::ahora(), p.w.clase, d));
            p.proxima = [luego, s.otra_vez].into_iter().flatten().min().map(|d| p.pintada + d.max(RITMO));
            if let Some(t) = s.copiado {
                self.copia.poner(t);
            }
            CURSOR.set(match s.cursor {
                CursorIcon::PointingHand => IDC_HAND,
                CursorIcon::Text => IDC_IBEAM,
                _ => IDC_ARROW,
            });
            if hecho.escrito {
                self.sin_guardar = Some(Instant::now());
            }
            if let Some(u) = hecho.web {
                let _ = crate::win::abrir_enlace(&u);
            }
            if let Some(r) = hecho.abre {
                crate::abrir(&r);
            }
            if hecho.pronostico {
                PRONOSTICO.store(true, Ordering::Relaxed);
                (self.barra)();
            }
            if hecho.arrastra && (!fijos || self.editor.as_ref().is_some_and(|e| e.id == p.w.id)) {
                agarrada = Some(i);
            }
            if !visible {
                unsafe {
                    ORDENANDO.set(true);
                    let _ = SetWindowPos(hwnd(p.h), Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
                    ORDENANDO.set(false);
                }
                nuevos = true;
            }
        }
        if nuevos {
            // Si Windows tiene delante el escritorio, han quedado detrás de él y nadie avisará de que hay que subirlos.
            let ya = Instant::now();
            self.repasos.extend([0, 150, 600].map(|t| ya + Duration::from_millis(t)));
        }
        if let Some(i) = agarrada {
            let mut c = POINT::default();
            let _ = unsafe { GetCursorPos(&mut c) };
            let p = &mut self.placas[i];
            p.agarre = Some((c.x - p.sitio.0, c.y - p.sitio.1));
            CURSOR.set(IDC_SIZEALL);
        }
    }
}

/// `a` está por delante de `b`.
unsafe fn esta_encima(a: HWND, b: HWND) -> bool {
    let mut q = b;
    for _ in 0..2000 {
        match GetWindow(q, GW_HWNDPREV) {
            Ok(s) if s == a => return true,
            Ok(s) if !s.is_invalid() => q = s,
            _ => return false,
        }
    }
    false
}

fn teclas() -> Modifiers {
    let p = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    // Alt Gr llega como Control y Alt a la vez, y no es un atajo.
    let ctrl = p(VK_CONTROL) && !p(VK_RMENU);
    Modifiers { alt: p(VK_MENU), ctrl, shift: p(VK_SHIFT), mac_cmd: false, command: ctrl }
}

fn tecla(v: u16) -> Option<egui::Key> {
    use egui::Key;
    Some(match VIRTUAL_KEY(v) {
        VK_LEFT => Key::ArrowLeft,
        VK_RIGHT => Key::ArrowRight,
        VK_UP => Key::ArrowUp,
        VK_DOWN => Key::ArrowDown,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_RETURN => Key::Enter,
        VK_TAB => Key::Tab,
        VK_ESCAPE => Key::Escape,
        VK_A => Key::A,
        VK_C => Key::C,
        VK_V => Key::V,
        VK_X => Key::X,
        VK_Y => Key::Y,
        VK_Z => Key::Z,
        _ => return None,
    })
}
