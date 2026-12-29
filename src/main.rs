#![windows_subsystem = "windows"]
#![allow(dead_code)]
//! Barra del Personalizador: una barra de tareas alternativa, elegante y funcional.
//!
//! - Lanzador con buscador: apps, cuentas, órdenes e internet.
//! - Botón de Inicio, apps ancladas y apps abiertas (con un punto cuando están abiertas).
//! - Clic en una app: la abre, la trae al frente o la minimiza.
//! - Los iconos crecen suavemente al pasar el cursor.
//! - Reloj y fecha; clic para abrir el calendario de Windows.
//! - Reserva su borde de pantalla, así que las ventanas maximizadas no la tapan.
//!
//! La de Windows solo se oculta: desde «Configuración de la barra de tareas» se vuelve a ella.

mod ambiente;
mod buscador;
mod complementos;
mod configuracion;
mod escritorio;
mod iconos;
mod instalar;
mod lanzador;
mod menu;
mod miniaturas;
mod modo;
mod novedades;
mod nueva;
mod pantallas;
mod programas;
mod sistema;
mod tareas;
mod tono;
mod vigia;
mod win;

/// `win.rs` espera un módulo `idioma`; la barra solo habla español por ahora.
mod idioma {
    pub fn t(es: &'static str, _en: &'static str) -> &'static str {
        es
    }
}

use tono::{acento, oscuro};
use eframe::egui::{
    self, pos2, vec2, Color32, Context, CornerRadius, FontFamily, FontId, Id, Painter, Rect, Sense,
    Stroke, StrokeKind, TextureHandle,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{BOOL, HSTRING, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_CLOAKED};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::{
    OpenProcess, TerminateProcess, PROCESS_TERMINATE, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ShellExecuteW, ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_NEW, ABM_QUERYPOS,
    ABM_REMOVE, ABM_SETPOS, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::*;

// ---------------------------------------------------------------- medidas (puntos lógicos)

const BASE: f32 = 46.0; // tamaño de un icono en reposo
const HUECO: f32 = 6.0; // espacio entre iconos
const MARGEN: f32 = 11.0; // relleno del panel
const PAD: f32 = 14.0; // margen transparente alrededor (para la sombra)
const ESCALA_MAX: f32 = 1.55; // cuánto crece el icono bajo el cursor
const ALCANCE: f32 = 92.0; // a qué distancia sigue creciendo el vecino
const SEPARACION: f32 = 8.0; // distancia entre el panel y el borde de la pantalla
const ARRIBA_LIBRE: f32 = 54.0; // sitio para la etiqueta y el saltito
const MENU_LIBRE: f32 = 190.0;
const LADO_LIBRE: f32 = 300.0; // sitio a un lado para la etiqueta del icono // sitio extra cuando hay un menú abierto
const RELOJ: f32 = 64.0; // largo que ocupa el reloj
const BANDEJA: f32 = 100.0; // largo de la bandeja (idioma, wifi, volumen, batería)
const NOTA: f32 = 25.0; // el botón de cada programa flotante, si está puesto

/// Qué programas flotantes están puestos: la bandeja lleva sus botones.
static PUESTOS: [std::sync::atomic::AtomicBool; 2] = [const { std::sync::atomic::AtomicBool::new(false) }; 2];

fn puesto(i: usize) -> bool {
    PUESTOS[i].load(std::sync::atomic::Ordering::Relaxed)
}

fn bandeja() -> f32 {
    BANDEJA + NOTA * (puesto(0) as u8 + puesto(1) as u8) as f32
}

/// Todo lo que va tras los iconos.
fn cola() -> f32 {
    4.0 * SEPARACION + 2.0 + bandeja() + RELOJ
}
const RADIO: u8 = 20; // esquinas del panel
const GRIP: f32 = 15.0; // franja con el asa de puntitos
const ZOOM_MIN: f32 = 0.8;
const ZOOM_MAX: f32 = 1.3;

// ---------------------------------------------------------------- colores

/// Cristal sobre desenfoque real (los efectos de transparencia de Windows están activados).
const PANEL_DESENFOCADO: Color32 = Color32::from_rgba_premultiplied(5, 6, 9, 70);
/// Cristal sin desenfoque: más opaco, para que el fondo no estorbe a los iconos.
const PANEL_TRANSLUCIDO: Color32 = Color32::from_rgba_premultiplied(10, 12, 17, 196);
/// Etiquetas y menús: casi opacos.
const PANEL_ETIQUETA: Color32 = Color32::from_rgba_premultiplied(19, 21, 27, 250);

static DESENFOQUE_REAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn desenfoque_real() -> bool {
    DESENFOQUE_REAL.load(std::sync::atomic::Ordering::Relaxed)
}

/// ¿Tiene Windows activados los «Efectos de transparencia»? Sin ellos no hay desenfoque.
fn transparencia_del_sistema() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    winreg::RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("EnableTransparency"))
        .map(|v| v != 0)
        .unwrap_or(true)
}
const CRISTAL: Color32 = Color32::from_rgb(20, 22, 28);
const LINEA: Color32 = Color32::from_rgba_premultiplied(26, 26, 26, 26);
const TEXTO: Color32 = Color32::from_rgb(236, 239, 246);
const TENUE: Color32 = Color32::from_rgb(150, 157, 174);

/// Velo blanco de opacidad exacta (`blanco` sale más claro por la corrección gamma).
fn velo(a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(a, a, a, a)
}

fn blanco(a: u8) -> Color32 {
    Color32::from_white_alpha(a)
}

// ---------------------------------------------------------------- estilo

fn entero(r: Rect) -> Rect {
    Rect::from_min_max(
        pos2(r.min.x.round(), r.min.y.round()),
        pos2(r.max.x.round(), r.max.y.round()),
    )
}

/// Panel de «vidrio» oscuro con sombra suave, borde fino y un brillo arriba.
fn vidrio(p: &Painter, r: Rect, radio: u8) {
    vidrio_con(p, r, radio, true);
}

fn vidrio_con(p: &Painter, r: Rect, radio: u8, sombra: bool) {
    if sombra {
        sombra_suave(p, r, radio as f32);
        cristal_barra(p, r, radio);
        return;
    }
    p.rect_filled(r, CornerRadius::same(radio), oscuro(PANEL_ETIQUETA));
    p.rect_stroke(r, CornerRadius::same(radio), Stroke::new(1.0f32, blanco(30)), StrokeKind::Inside);
    p.rect_stroke(
        r.shrink(1.0),
        CornerRadius::same(radio.saturating_sub(1)),
        Stroke::new(1.0f32, Color32::from_white_alpha(6)),
        StrokeKind::Inside,
    );
}

/// Los puntos del contorno de un rectángulo redondeado: siempre los mismos, para poder unir uno con otro.
fn contorno(r: Rect, radio: f32) -> impl Iterator<Item = egui::Pos2> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let esquinas = [
        (pos2(r.left() + radio, r.top() + radio), PI),
        (pos2(r.right() - radio, r.top() + radio), PI + FRAC_PI_2),
        (pos2(r.right() - radio, r.bottom() - radio), 0.0),
        (pos2(r.left() + radio, r.bottom() - radio), FRAC_PI_2),
    ];
    esquinas.into_iter().flat_map(move |(c, desde)| {
        (0..=PASOS).map(move |i| {
            let g = desde + FRAC_PI_2 * i as f32 / PASOS as f32;
            c + vec2(g.cos(), g.sin()) * radio
        })
    })
}

/// Puntos por esquina de `contorno`, menos uno.
const PASOS: u32 = 10;

/// Sombra que se apaga hacia fuera. Es como poner siete capas negras muy finas, cada una un poco mayor, pero en una
/// sola malla: lo de debajo del panel se pinta una vez y no siete.
fn sombra_suave(p: &Painter, r: Rect, radio: f32) {
    const CAPAS: f32 = 7.0;
    let negro = |capas: f32| Color32::from_black_alpha(((1.0 - (1.0 - 11.0f32 / 255.0).powf(capas)) * 255.0).round() as u8);
    let mut m = egui::Mesh::default();
    let n = 4 * (PASOS + 1);
    m.colored_vertex(r.center(), negro(CAPAS));
    // No pasa de SEPARACION: si cruzara el límite, se vería una línea sobre la ventana de al lado.
    let anillos = [(0.4, CAPAS)].into_iter().chain((1..=7).map(|k| (k as f32, CAPAS + 0.5 - k as f32))).chain([(7.6, 0.0)]);
    for (v, (k, capas)) in anillos.enumerate() {
        let e = k * 0.8;
        for q in contorno(r.expand(e).translate(vec2(0.0, k * 0.2)), radio + e) {
            m.colored_vertex(q, negro(capas));
        }
        let v = v as u32 * n + 1;
        for i in 0..n {
            let s = (i + 1) % n;
            if v == 1 {
                m.add_triangle(0, 1 + i, 1 + s);
            } else {
                m.add_triangle(v + i, v + s, v + i - n);
                m.add_triangle(v + s, v + i - n, v + s - n);
            }
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Rectángulo redondeado con un degradado de `a` (arriba a la izquierda) a `b` (abajo a la derecha).
fn degradado(p: &Painter, r: Rect, radio: f32, a: Color32, b: Color32) {
    let mut m = egui::Mesh::default();
    let color = |q: egui::Pos2| {
        let t = ((q.x - r.left()) + (q.y - r.top())) / (r.width() + r.height()).max(1.0);
        let k = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgba_premultiplied(k(a.r(), b.r()), k(a.g(), b.g()), k(a.b(), b.b()), k(a.a(), b.a()))
    };
    m.colored_vertex(r.center(), color(r.center()));
    for q in contorno(r, radio) {
        m.colored_vertex(q, color(q));
    }
    let n = 4 * (PASOS + 1);
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(m));
}

/// El vidrio de la barra: deja ver el color de detrás, con un reflejo en diagonal y canto brillante.
/// Cuanto más claro es lo que hay detrás, más oscuro el vidrio, para que el texto se lea siempre.
fn cristal_barra(p: &Painter, r: Rect, radio: u8) {
    let hay = ambiente::presencia();
    let luz = ambiente::luz();
    let sin_ventana = if desenfoque_real() { 0.30 } else { 0.70 };
    let con_ventana = 0.34 + 0.40 * (luz * 1.6).min(1.0);
    let a = sin_ventana + (con_ventana - sin_ventana) * hay;
    let tinte = oscuro(Color32::from_rgb(12, 14, 20));
    let tono = |k: f32| {
        Color32::from_rgba_unmultiplied(tinte.r(), tinte.g(), tinte.b(), ((a * k).clamp(0.0, 1.0) * 255.0) as u8)
    };
    let rad = radio as f32;
    let dentro = r.shrink(0.5);
    degradado(p, dentro, rad, tono(0.92), tono(1.10));
    degradado(p, dentro, rad, velo(54), velo(8));
    p.rect_stroke(r, CornerRadius::same(radio), Stroke::new(1.0f32, blanco(46)), StrokeKind::Inside);
    p.rect_stroke(
        r.shrink(1.0),
        CornerRadius::same(radio.saturating_sub(1)),
        Stroke::new(1.0f32, blanco(12)),
        StrokeKind::Inside,
    );
}

unsafe extern "system" fn proc_cristal(
    h: HWND,
    m: u32,
    w: WPARAM,
    l: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    DefWindowProcW(h, m, w, l)
}

/// Ventana auxiliar con acrílico (desenfoque real del fondo) que va justo debajo del panel.
fn crear_cristal() -> Option<isize> {
    use windows::core::w;
    use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    unsafe {
        let instancia = GetModuleHandleW(None).ok()?;
        let clase = WNDCLASSW {
            lpfnWndProc: Some(proc_cristal),
            hInstance: instancia.into(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: w!("PersonalizadorCristal"),
            ..Default::default()
        };
        RegisterClassW(&clase);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT,
            w!("PersonalizadorCristal"),
            w!(""),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            None,
            None,
        )
        .ok()?;
        // El negro del fondo pasa a ser cristal: así se ve el acrílico y no un rectángulo.
        let m = windows::Win32::UI::Controls::MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = windows::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea(h, &m);
        acrilico(h);
        Some(h.0 as isize)
    }
}

fn acrilico(h: HWND) {
    use windows::core::{s, w};
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    #[repr(C)]
    struct Accent {
        estado: u32,
        flags: u32,
        color: u32,
        anim: u32,
    }
    #[repr(C)]
    struct Datos {
        atributo: u32,
        datos: *mut std::ffi::c_void,
        tam: usize,
    }
    type Fun = unsafe extern "system" fn(HWND, *mut Datos) -> BOOL;
    unsafe {
        let Ok(lib) = GetModuleHandleW(w!("user32.dll")) else { return };
        let Some(f) = GetProcAddress(lib, s!("SetWindowCompositionAttribute")) else { return };
        let f: Fun = std::mem::transmute(f);
        // Color (ABGR): azul grisáceo oscuro con poca opacidad; el resto lo pone el desenfoque.
        let mut a = Accent { estado: 4, flags: 2, color: 0x5A_22_18_14, anim: 0 };
        let mut d = Datos { atributo: 19, datos: &mut a as *mut _ as *mut _, tam: std::mem::size_of::<Accent>() };
        let _ = f(h, &mut d);
    }
}

/// Coloca el cristal bajo el panel (`r` en píxeles de pantalla) y le da esquinas redondeadas.
fn mover_cristal(cristal: isize, encima: HWND, r: (i32, i32, i32, i32), radio: i32) {
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    unsafe {
        let h = hwnd(cristal);
        let (w, al) = (r.2 - r.0, r.3 - r.1);
        let _ = SetWindowPos(h, Some(encima), r.0, r.1, w, al, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        // un píxel menos por cada lado: el borde del panel tapa el filo dentado
        let rgn = CreateRoundRectRgn(1, 1, w, al, radio * 2, radio * 2);
        let _ = SetWindowRgn(h, Some(rgn), true);
    }
}

/// La lista de iconos del escritorio de Explorer.
fn lista_de_iconos() -> Option<HWND> {
    use windows::core::{w, PCWSTR};
    unsafe {
        let mut vista: Option<HWND> = None;
        if let Ok(p) = FindWindowW(w!("Progman"), PCWSTR::null()) {
            if let Ok(v) = FindWindowExW(Some(p), None, w!("SHELLDLL_DefView"), PCWSTR::null()) {
                vista = Some(v);
            }
        }
        if vista.is_none() {
            let mut previo: Option<HWND> = None;
            while let Ok(h) = FindWindowExW(None, previo, w!("WorkerW"), PCWSTR::null()) {
                if let Ok(v) = FindWindowExW(Some(h), None, w!("SHELLDLL_DefView"), PCWSTR::null()) {
                    vista = Some(v);
                    break;
                }
                previo = Some(h);
            }
        }
        FindWindowExW(Some(vista?), None, w!("SysListView32"), PCWSTR::null()).ok()
    }
}

/// Deja visibles los iconos del escritorio (por si algo se cerró a mitad de un cambio).
fn iconos_escritorio(mostrar: bool) {
    if let Some(l) = lista_de_iconos() {
        unsafe {
            let _ = ShowWindow(l, if mostrar { SW_SHOWNA } else { SW_HIDE });
        }
    }
    if mostrar {
        congelar_iconos(false);
    }
}

/// ¿Hay un botón del ratón pulsado sobre los iconos del escritorio?
fn pulsando_iconos() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    unsafe {
        let mut p = windows::Win32::Foundation::POINT::default();
        GetAsyncKeyState(1) < 0 && GetCursorPos(&mut p).is_ok() && Some(WindowFromPoint(p)) == lista_de_iconos()
    }
}

/// Congela el dibujo de los iconos: mientras Explorer los recoloca se sigue viendo lo de antes.
fn congelar_iconos(si: bool) {
    use windows::Win32::Graphics::Gdi::{RedrawWindow, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE};
    if let Some(l) = lista_de_iconos() {
        unsafe {
            let _ = SendMessageTimeoutW(l, WM_SETREDRAW, WPARAM(!si as usize), LPARAM(0), SMTO_ABORTIFHUNG, 300, None);
            if !si {
                let _ = RedrawWindow(Some(l), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
            }
        }
    }
}

/// Hasta cuándo (ms del reloj del sistema) se vigila de cerca la barra de Windows.
static VIGILAR_HASTA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Pide vigilar la barra de Windows cada pocos milisegundos durante un rato: Explorer la
/// vuelve a enseñar al cambiar el espacio reservado y así se oculta antes de que se vea.
fn vigilar_barra_de_windows(ms: u64) {
    use std::sync::atomic::Ordering;
    use std::sync::OnceLock;
    use windows::Win32::System::SystemInformation::GetTickCount64;
    static HILO: OnceLock<std::thread::Thread> = OnceLock::new();
    unsafe {
        VIGILAR_HASTA.store(GetTickCount64() + ms, Ordering::Relaxed);
    }
    let hilo = HILO.get_or_init(|| {
        let h = std::thread::spawn(|| loop {
            let ahora = unsafe { GetTickCount64() };
            if ahora < VIGILAR_HASTA.load(Ordering::Relaxed) {
                barra_de_windows(false);
                std::thread::sleep(Duration::from_millis(2));
            } else {
                std::thread::park(); // hasta que se vuelva a pedir
            }
        });
        h.thread().clone()
    });
    hilo.unpark();
}

/// La barra se está cerrando: la de Windows ya no se vuelve a ocultar.
static SUELTA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn soltar() {
    SUELTA.store(true, std::sync::atomic::Ordering::Relaxed);
    barra_de_windows(true);
}

/// La nuestra se está preparando y aún no se ve: mientras tanto se queda la de Windows.
static PREPARANDO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Con `si`, Windows da la ventana por abierta pero no la enseña. Dice si lo ha aceptado.
fn tapar(h: HWND, si: bool) -> bool {
    let v = BOOL::from(si);
    unsafe { DwmSetWindowAttribute(h, DWMWA_CLOAK, &v as *const _ as *const _, 4) }.is_ok()
}

/// ¿Se ve ya nuestra barra?
fn a_la_vista() -> bool {
    let Some(h) = mi_ventana() else { return false };
    let mut oculta = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut oculta as *mut _ as *mut _, 4);
        IsWindowVisible(h).as_bool() && oculta == 0
    }
}

fn suelta() -> bool {
    SUELTA.load(std::sync::atomic::Ordering::Relaxed)
}

/// Oculta (o devuelve) la barra de tareas de Windows. Con la nuestra puesta, la de Windows
/// no debe asomar ni cuando el cursor toca el borde de la pantalla.
fn barra_de_windows(mostrar: bool) {
    use windows::core::{w, PCWSTR};
    if !mostrar && (suelta() || PREPARANDO.load(std::sync::atomic::Ordering::Relaxed)) {
        return;
    }
    unsafe {
        for clase in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            // Con varias pantallas hay una secundaria en cada una.
            let mut antes = None;
            while let Ok(h) = FindWindowExW(None, antes, clase, PCWSTR::null()) {
                antes = Some(h);
                let visible = IsWindowVisible(h).as_bool();
                if mostrar && !visible {
                    let _ = ShowWindow(h, SW_SHOWNA);
                } else if !mostrar && visible {
                    let _ = ShowWindow(h, SW_HIDE);
                }
            }
        }
    }
}

/// Un rectángulo en píxeles: izquierda, arriba, derecha y abajo.
type Trozo = (i32, i32, i32, i32);

/// Limita lo que se ve (y lo que recibe el ratón) de la ventana a estos trozos.
fn aplicar_region(h: HWND, trozos: impl IntoIterator<Item = Trozo>) {
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_OR};
    unsafe {
        let rgn = CreateRectRgn(0, 0, 0, 0);
        for b in trozos {
            let r2 = CreateRectRgn(b.0, b.1, b.2, b.3);
            let _ = CombineRgn(Some(rgn), Some(rgn), Some(r2), RGN_OR);
            let _ = DeleteObject(r2.into());
        }
        let _ = SetWindowRgn(h, Some(rgn), false);
    }
}

fn arco(p: &Painter, c: egui::Pos2, radio: f32, desde: f32, hasta: f32, trazo: Stroke) {
    let pasos = 14;
    let pts: Vec<egui::Pos2> = (0..=pasos)
        .map(|i| {
            let a = desde + (hasta - desde) * i as f32 / pasos as f32;
            pos2(c.x + radio * a.sin(), c.y - radio * a.cos())
        })
        .collect();
    p.add(egui::Shape::line(pts, trazo));
}

const ROJO: Color32 = Color32::from_rgb(255, 120, 120);
const VERDE: Color32 = Color32::from_rgb(120, 224, 160);
const AMBAR: Color32 = Color32::from_rgb(255, 196, 94);

/// Los iconos de la bandeja se dibujan en un cuadro de ~24 px y se reducen con `K`.
const K: f32 = 0.66;

fn icono_nota(p: &Painter, c: egui::Pos2, tono: Color32) {
    let tz = Stroke::new(1.6f32, tono);
    let (a, b) = (c + vec2(-2.6, 4.6), c + vec2(4.8, 3.0));
    p.circle_filled(a - vec2(1.6, 0.0), 2.3, tono);
    p.circle_filled(b - vec2(1.6, 0.0), 2.3, tono);
    p.line_segment([a, pos2(a.x, c.y - 4.6)], tz);
    p.line_segment([b, pos2(b.x, c.y - 6.2)], tz);
    p.line_segment([pos2(a.x, c.y - 4.6), pos2(b.x, c.y - 6.2)], Stroke::new(2.6f32, tono));
}

/// Un medidor con la aguja a la derecha.
fn icono_uso(p: &Painter, c: egui::Pos2, tono: Color32) {
    use std::f32::consts::PI;
    let c = c + vec2(0.0, 2.2);
    arco(p, c, 7.0, -PI * 0.62, PI * 0.62, Stroke::new(1.7f32, tono));
    p.line_segment([c, c + vec2(3.2, -3.4)], Stroke::new(1.7f32, tono));
    p.circle_filled(c, 1.5, tono);
}

fn icono_wifi(p: &Painter, c: egui::Pos2, senal: Option<u8>, hay: bool, tono: Color32) {
    let nivel = match senal {
        Some(q) => 1 + (q >= 34) as u8 + (q >= 67) as u8,
        None => 0,
    };
    let punta = pos2(c.x, c.y + 7.5 * K);
    let apagado = blanco(46);
    let ang = 0.82f32;
    for (i, r) in [6.0f32, 11.0, 16.0].iter().enumerate() {
        let col = if (i as u8) < nivel { tono } else { apagado };
        arco(p, punta, *r * K, -ang, ang, Stroke::new(1.7f32, col));
    }
    p.circle_filled(punta, 1.8, if nivel > 0 { tono } else { apagado });
    if senal.is_none() && hay {
        p.line_segment([c + vec2(-9.0, -8.0) * K, c + vec2(9.0, 9.0) * K], Stroke::new(1.7f32, ROJO));
    }
}

fn icono_volumen(p: &Painter, c: egui::Pos2, vol: f32, mudo: bool, tono: Color32) {
    let o = c + vec2(-4.0, 0.0) * K;
    p.rect_filled(Rect::from_min_max(o + vec2(-6.0, -3.6) * K, o + vec2(-1.5, 3.6) * K), CornerRadius::same(1), tono);
    p.add(egui::Shape::convex_polygon(
        vec![o + vec2(-2.0, -3.6) * K, o + vec2(3.5, -8.0) * K, o + vec2(3.5, 8.0) * K, o + vec2(-2.0, 3.6) * K],
        tono,
        Stroke::NONE,
    ));
    let centro = o + vec2(3.0, 0.0) * K;
    if mudo {
        let x = c + vec2(8.0, 0.0) * K;
        p.line_segment([x + vec2(-4.0, -4.0) * K, x + vec2(4.0, 4.0) * K], Stroke::new(1.7f32, ROJO));
        p.line_segment([x + vec2(-4.0, 4.0) * K, x + vec2(4.0, -4.0) * K], Stroke::new(1.7f32, ROJO));
    } else {
        let apagado = blanco(46);
        for (r, umbral) in [(5.5f32, 0.02f32), (9.5, 0.36), (13.5, 0.7)] {
            let col = if vol >= umbral { tono } else { apagado };
            let pts: Vec<egui::Pos2> = (0..=12)
                .map(|k| {
                    let a = -0.85 + 1.7 * k as f32 / 12.0;
                    pos2(centro.x + r * K * a.cos(), centro.y + r * K * a.sin())
                })
                .collect();
            p.add(egui::Shape::line(pts, Stroke::new(1.7f32, col)));
        }
    }
}

fn icono_bateria(p: &Painter, c: egui::Pos2, carga: u8, cargando: bool, tono: Color32) {
    let cuerpo = Rect::from_center_size(c + vec2(-1.0, 0.0) * K, vec2(21.0, 11.5) * K);
    p.rect_stroke(cuerpo, CornerRadius::same(2), Stroke::new(1.4f32, tono), StrokeKind::Inside);
    p.rect_filled(
        Rect::from_center_size(pos2(cuerpo.right() + 1.8, c.y), vec2(2.0, 5.0) * K + vec2(0.0, 1.0)),
        CornerRadius::same(1),
        tono,
    );
    let col = if cargando {
        VERDE
    } else if carga <= 15 {
        ROJO
    } else if carga <= 30 {
        AMBAR
    } else {
        tono
    };
    let lleno = cuerpo.shrink(2.0);
    let ancho = (lleno.width() * carga as f32 / 100.0).max(1.5);
    p.rect_filled(
        Rect::from_min_size(lleno.min, vec2(ancho, lleno.height())),
        CornerRadius::same(1),
        col,
    );
    if cargando {
        let b = cuerpo.center();
        let pts = vec![
            b + vec2(1.6, -6.0) * K,
            b + vec2(-3.4, 0.8) * K,
            b + vec2(-0.2, 0.8) * K,
            b + vec2(-1.6, 6.0) * K,
            b + vec2(3.4, -0.8) * K,
            b + vec2(0.2, -0.8) * K,
        ];
        p.add(egui::Shape::convex_polygon(pts, Color32::from_rgb(20, 24, 30), Stroke::new(1.0f32, Color32::WHITE)));
    }
}

fn poner_estilo(ctx: &Context) {
    // Segoe UI: la letra del propio Windows, limpia y legible.
    let ruta = PathBuf::from(r"C:\Windows\Fonts\segoeui.ttf");
    if let Some(letra) = eframe::fuente(&ruta) {
        let mut f = egui::FontDefinitions::default();
        f.font_data
            .insert("segoe".into(), Arc::new(letra));
        if let Some(fam) = f.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, "segoe".into());
        }
        // Los dibujos de Windows: los de la 11 y, si no están, los de la 10.
        let dibujos = ["SegoeIcons.ttf", "segmdl2.ttf"].iter().find_map(|n| eframe::fuente(&Path::new(r"C:\Windows\Fonts").join(n)));
        let mut lista = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
        if let Some(d) = dibujos {
            f.font_data.insert("iconos".into(), Arc::new(d));
            lista.insert(0, "iconos".into());
        }
        f.families.insert(FontFamily::Name("iconos".into()), lista);
        ctx.set_fonts(f);
    }
    colores(ctx);
}

/// El color del kit, y al día si cambia el fondo de pantalla.
fn seguir_fondo(ctx: &Context) {
    let c = ctx.clone();
    tono::vigilar(move || {
        colores(&c);
        c.request_repaint();
    });
}

/// Los colores de los controles. Otra vez cuando cambia el fondo de pantalla.
fn colores(ctx: &Context) {
    let mut v = egui::Visuals::dark();
    v.window_fill = oscuro(CRISTAL);
    v.panel_fill = oscuro(CRISTAL);
    v.window_stroke = Stroke::new(1.0f32, blanco(28));
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(12);
    v.extreme_bg_color = oscuro(Color32::from_rgb(14, 15, 20));
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.noninteractive,
    ] {
        w.bg_fill = oscuro(Color32::from_rgb(30, 32, 40));
        w.weak_bg_fill = oscuro(Color32::from_rgb(30, 32, 40));
        w.corner_radius = CornerRadius::same(8);
    }
    v.widgets.hovered.bg_fill = oscuro(Color32::from_rgb(44, 48, 62));
    v.widgets.hovered.weak_bg_fill = oscuro(Color32::from_rgb(44, 48, 62));
    v.widgets.hovered.corner_radius = CornerRadius::same(8);
    v.widgets.active.bg_fill = oscuro(Color32::from_rgb(58, 66, 90));
    v.widgets.active.weak_bg_fill = oscuro(Color32::from_rgb(58, 66, 90));
    v.widgets.active.corner_radius = CornerRadius::same(8);
    v.selection.bg_fill = oscuro(Color32::from_rgb(52, 70, 112));
    v.selection.stroke = Stroke::new(1.0f32, acento());
    v.override_text_color = Some(TEXTO);
    ctx.set_visuals(v);
}

// ---------------------------------------------------------------- lista de apps ancladas

#[derive(Serialize, Deserialize, Clone)]
struct Entrada {
    nombre: String,
    ruta: String,
}

fn datos() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    let p = PathBuf::from(base).join("Personalizador");
    let _ = std::fs::create_dir_all(&p);
    p
}

fn archivo() -> PathBuf {
    datos().join("dock.json")
}

fn nombre_de(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Las apps ancladas a la barra de tareas de Windows, para empezar con algo útil.
fn anclados() -> Vec<Entrada> {
    let base = std::env::var("APPDATA").unwrap_or_default();
    let dir = PathBuf::from(base)
        .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut v: Vec<Entrada> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
                .map(|p| Entrada {
                    nombre: nombre_de(&p),
                    ruta: p.to_string_lossy().into_owned(),
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()));
    v
}

fn cargar_lista() -> Vec<Entrada> {
    if let Ok(t) = std::fs::read_to_string(archivo()) {
        if let Ok(v) = serde_json::from_str::<Vec<Entrada>>(&t) {
            return v;
        }
    }
    let v = anclados();
    guardar_lista(&v);
    v
}

fn guardar_lista(v: &[Entrada]) {
    if let Ok(t) = serde_json::to_string_pretty(v) {
        let _ = std::fs::write(archivo(), t);
    }
}

// ---------------------------------------------------------------- en qué borde está

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
enum Borde {
    Izquierda,
    Abajo,
    Derecha,
    Arriba,
}

fn zoom_inicial() -> f32 {
    1.0
}

#[derive(Serialize, Deserialize)]
struct Ajustes {
    borde: Borde,
    #[serde(default = "zoom_inicial")]
    zoom: f32,
    /// Fondo que continúa los colores de lo que haya al lado.
    #[serde(default = "si")]
    ambiente: bool,
    /// El programa se pone al día solo.
    #[serde(default = "si")]
    actualizar: bool,
    /// Lo que abren el botón de los cuatro cuadros y la tecla Windows: el lanzador o el menú Inicio de Windows.
    #[serde(default = "si")]
    boton_lanzador: bool,
    #[serde(default)]
    atajo: lanzador::Atajo,
    /// Dónde va cuando hay varias; vacío, la principal.
    #[serde(default)]
    pantalla: String,
}

fn si() -> bool {
    true
}

fn archivo_ajustes() -> PathBuf {
    datos().join("dock-ajustes.json")
}

fn cargar_ajustes() -> Ajustes {
    std::fs::read_to_string(archivo_ajustes())
        .ok()
        .and_then(|t| serde_json::from_str::<Ajustes>(&t).ok())
        .map(|a| Ajustes { zoom: a.zoom.clamp(ZOOM_MIN, ZOOM_MAX), ..a })
        .unwrap_or(Ajustes { borde: Borde::Izquierda, zoom: 1.0, ambiente: true, actualizar: true, boton_lanzador: true, atajo: Default::default(), pantalla: String::new() })
}

/// Hace un rato que nadie toca el ratón ni el teclado.
fn sin_nadie() -> bool {
    const QUIETO: u32 = 60_000;
    vigia::sin_tocar() > QUIETO
}

fn cargar_borde() -> Borde {
    cargar_ajustes().borde
}

/// Ventana translúcida que marca en qué borde quedará la barra al soltarla.
fn crear_guia() -> Option<isize> {
    use windows::core::w;
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::CreateSolidBrush;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    unsafe {
        let instancia = GetModuleHandleW(None).ok()?;
        let clase = WNDCLASSW {
            lpfnWndProc: Some(proc_cristal),
            hInstance: instancia.into(),
            hbrBackground: CreateSolidBrush(COLORREF(0x00F0_A060)),
            lpszClassName: w!("PersonalizadorGuia"),
            ..Default::default()
        };
        RegisterClassW(&clase);
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED,
            w!("PersonalizadorGuia"),
            w!(""),
            WS_POPUP,
            0,
            0,
            10,
            10,
            None,
            None,
            None,
            None,
        )
        .ok()?;
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 110, LWA_ALPHA);
        Some(h.0 as isize)
    }
}

/// Posición del cursor en píxeles de pantalla.
fn cursor_en_pantalla() -> (f32, f32) {
    let mut p = windows::Win32::Foundation::POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x as f32, p.y as f32)
}

/// La pantalla de la barra, en píxeles.
fn mi_pantalla() -> Rect {
    rect_de(pantallas::mia())
}

fn rect_de(m: pantallas::Marco) -> Rect {
    Rect::from_min_max(pos2(m.0 as f32, m.1 as f32), pos2(m.2 as f32, m.3 as f32))
}

fn guardar_ajustes(borde: Borde, zoom: f32) {
    guardar_todo(&Ajustes { borde, zoom, ..cargar_ajustes() });
}

fn guardar_todo(a: &Ajustes) {
    if let Ok(t) = serde_json::to_string_pretty(a) {
        let _ = std::fs::write(archivo_ajustes(), t);
    }
}

// ---------------------------------------------------------------- Windows: ventanas, teclas, reserva de pantalla

fn hwnd(v: isize) -> HWND {
    HWND(v as *mut std::ffi::c_void)
}

#[derive(Clone, Debug, Default)]
struct Ventana {
    id: isize,
    titulo: String,
    exe: String, // en minúsculas
    /// Identificador de la Tienda (`familia!app`) que declara la propia ventana, o vacío.
    app: String,
}

fn exe_del_proceso(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut b = vec![0u16; 1024];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        if r.is_ok() {
            String::from_utf16_lossy(&b[..n as usize])
        } else {
            String::new()
        }
    }
}

struct Hija {
    pid_marco: u32,
    pid: u32,
    exe: String,
}

unsafe extern "system" fn cada_hija(h: HWND, lp: LPARAM) -> BOOL {
    let b = &mut *(lp.0 as *mut Hija);
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid != 0 && pid != b.pid_marco {
        let e = exe_del_proceso(pid);
        if !e.is_empty() {
            b.exe = e;
            b.pid = pid;
            return BOOL(0);
        }
    }
    BOOL(1)
}

/// Las apps de la Tienda viven dentro de «ApplicationFrameHost»: la real es una ventana hija.
fn real_de_marco(h: HWND, pid_marco: u32) -> Hija {
    let mut b = Hija { pid_marco, pid: 0, exe: String::new() };
    unsafe {
        let _ = EnumChildWindows(Some(h), Some(cada_hija), LPARAM(&mut b as *mut Hija as isize));
    }
    b
}

/// Nombre «de verdad» de un programa (la descripción que trae el propio .exe).
fn descripcion_exe(ruta: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    unsafe {
        let r = HSTRING::from(ruta);
        let tam = GetFileVersionInfoSizeW(&r, None);
        if tam == 0 {
            return None;
        }
        let mut datos = vec![0u8; tam as usize];
        GetFileVersionInfoW(&r, None, tam, datos.as_mut_ptr() as *mut std::ffi::c_void).ok()?;
        let mut p: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut n = 0u32;
        let ok = VerQueryValueW(
            datos.as_ptr() as *const std::ffi::c_void,
            &HSTRING::from("\\VarFileInfo\\Translation"),
            &mut p,
            &mut n,
        );
        if !ok.as_bool() || n < 4 || p.is_null() {
            return None;
        }
        let idioma = *(p as *const u16);
        let pagina = *(p as *const u16).add(1);
        let sub = format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", idioma, pagina);
        let ok = VerQueryValueW(
            datos.as_ptr() as *const std::ffi::c_void,
            &HSTRING::from(sub),
            &mut p,
            &mut n,
        );
        if !ok.as_bool() || n == 0 || p.is_null() {
            return None;
        }
        let s = std::slice::from_raw_parts(p as *const u16, n as usize);
        let t = String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string();
        if t.is_empty() {
            None
        } else {
            Some(t)
        }
    }
}

unsafe extern "system" fn cada_ventana(h: HWND, lp: LPARAM) -> BOOL {
    let v = &mut *(lp.0 as *mut Vec<Ventana>);
    if !IsWindowVisible(h).as_bool() {
        return BOOL(1);
    }
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    let herramienta = ex & WS_EX_TOOLWINDOW.0 != 0;
    let de_app = ex & WS_EX_APPWINDOW.0 != 0;
    let con_dueno = GetWindow(h, GW_OWNER)
        .map(|o| !o.0.is_null())
        .unwrap_or(false);
    if (herramienta && !de_app) || (con_dueno && !de_app) {
        return BOOL(1);
    }
    let mut oculta = 0u32;
    let _ = DwmGetWindowAttribute(
        h,
        DWMWA_CLOAKED,
        &mut oculta as *mut u32 as *mut std::ffi::c_void,
        4,
    );
    if oculta != 0 {
        return BOOL(1);
    }
    let mut t = vec![0u16; 512];
    let n = GetWindowTextW(h, &mut t);
    if n <= 0 {
        return BOOL(1);
    }
    let titulo = String::from_utf16_lossy(&t[..n as usize]);
    let mut c = vec![0u16; 128];
    let nc = GetClassNameW(h, &mut c);
    let clase = String::from_utf16_lossy(&c[..nc.max(0) as usize]);
    if matches!(clase.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
        || titulo == "Program Manager"
    {
        return BOOL(1);
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == std::process::id() {
        return BOOL(1);
    }
    let mut exe = exe_del_proceso(pid).to_lowercase();
    if exe.ends_with("applicationframehost.exe") {
        // Minimizada, una app de la Store deja de decir quién es: se recuerda.
        static VISTAS: std::sync::Mutex<Vec<(isize, String)>> = std::sync::Mutex::new(Vec::new());
        let real = real_de_marco(h, pid).exe.to_lowercase();
        if let Ok(mut m) = VISTAS.lock() {
            let id = h.0 as isize;
            if !real.is_empty() && !real.ends_with("applicationframehost.exe") {
                m.retain(|(i, _)| *i != id && IsWindow(Some(hwnd(*i))).as_bool());
                m.push((id, real.clone()));
                exe = real;
            } else if let Some((_, r)) = m.iter().find(|(i, _)| *i == id) {
                exe = r.clone();
            }
        }
    }
    // Configuración y otras apps de Windows no viven en «WindowsApps»: su `.exe` no dice qué app son.
    let app = win::app_de_ventana(h).filter(|a| a.contains('!')).unwrap_or_default();
    v.push(Ventana {
        id: h.0 as isize,
        titulo,
        exe,
        app,
    });
    BOOL(1)
}

fn ventanas_abiertas() -> Vec<Ventana> {
    let mut v: Vec<Ventana> = vec![];
    unsafe {
        let _ = EnumWindows(Some(cada_ventana), LPARAM(&mut v as *mut Vec<Ventana> as isize));
    }
    v
}

/// Trae la ventana al frente; si ya está al frente, la minimiza.
fn activar(id: isize) {
    unsafe {
        let h = hwnd(id);
        if GetForegroundWindow() == h && !IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_MINIMIZE);
            return;
        }
    }
    traer(id);
}

fn traer(id: isize) {
    unsafe {
        let h = hwnd(id);
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}

/// El Explorador es también el escritorio: terminarlo dejaría a Windows sin él. Lo mismo el marco que
/// comparten las apps de la Tienda.
fn se_puede_finalizar(exe: &str) -> bool {
    let n = exe.rsplit('\\').next().unwrap_or_default().to_lowercase();
    !n.is_empty() && !matches!(n.as_str(), "explorer.exe" | "applicationframehost.exe")
}

/// Como «Finalizar tarea» de Windows: termina los programas de esas ventanas aunque no respondan.
fn finalizar(ids: &[isize]) {
    let mut pids: HashSet<u32> = HashSet::new();
    for &i in ids {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd(i), Some(&mut pid)) };
        let mut exe = exe_del_proceso(pid);
        if exe.to_lowercase().ends_with("\\applicationframehost.exe") {
            let b = real_de_marco(hwnd(i), pid);
            (pid, exe) = (b.pid, b.exe);
        }
        if pid != 0 && pid != std::process::id() && se_puede_finalizar(&exe) {
            pids.insert(pid);
        }
    }
    for pid in pids {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(h, 1);
                let _ = CloseHandle(h);
            }
        }
    }
}

/// Un texto que quepa en un menú.
fn corto(t: &str, max: usize) -> String {
    let t = t.replace(['\t', '\n', '\r'], " ");
    if t.chars().count() > max { t.chars().take(max - 1).collect::<String>().trim_end().to_string() + "…" } else { t }
}

fn cerrar_ventanas(ids: &[isize]) {
    for &i in ids {
        unsafe {
            let _ = PostMessageW(Some(hwnd(i)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Pulsa una tecla con la tecla Windows (None = solo la tecla Windows).
fn tecla_windows(con: Option<u8>) {
    const LWIN: u8 = 0x5B;
    unsafe {
        keybd_event(LWIN, 0, Default::default(), lanzador::MIA);
        if let Some(t) = con {
            keybd_event(t, 0, Default::default(), lanzador::MIA);
            keybd_event(t, 0, KEYEVENTF_KEYUP, lanzador::MIA);
        }
        keybd_event(LWIN, 0, KEYEVENTF_KEYUP, lanzador::MIA);
    }
}

fn abrir(ruta: &str) {
    unsafe {
        let _ = ShellExecuteW(
            None,
            &HSTRING::from("open"),
            &HSTRING::from(ruta),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

fn una_sola_vez() -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        let m = CreateMutexW(None, true, &HSTRING::from("Local\\PersonalizadorDockUnico"));
        !(m.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS)
    }
}

/// Zona de la pantalla que deja libre la barra de tareas, en puntos lógicos.
fn area_trabajo(ppp: f32) -> Rect {
    rect_de(pantallas::libre().unwrap_or_else(pantallas::mia)) / ppp
}

fn bandeja_de_windows() -> isize {
    use windows::core::{w, PCWSTR};
    unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()).map(|h| h.0 as isize).unwrap_or(0) }
}

/// ¿Sigue Windows respetando nuestra franja? (Explorer la olvida si se reinicia.)
fn reserva_vigente(borde: Borde, grosor: i32) -> bool {
    let (Some(r), m) = (pantallas::libre(), pantallas::mia()) else { return true };
    let libre = match borde {
        Borde::Izquierda => r.0 - m.0,
        Borde::Arriba => r.1 - m.1,
        Borde::Derecha => m.2 - r.2,
        Borde::Abajo => m.3 - r.3,
    };
    libre >= grosor - 2
}

/// Parte del sistema, no un programa: sin foco, sin Alt+Tab y sin botón de tarea.
fn estilo_de_sistema(h: HWND, sin_foco: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let mut n = (ex | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0;
        if sin_foco {
            n |= WS_EX_NOACTIVATE.0;
        }
        if n != ex {
            SetWindowLongPtrW(h, GWL_EXSTYLE, n as isize);
        }
    }
}

/// Recorta un panel con esquinas redondeadas, lo saca de Alt+Tab y le da el foco (la barra no
/// lo toma nunca): así se cierra al pulsar fuera o con Escape.
fn vestir_panel(titulo: &str, ancho: f32, alto: f32, radio: f32) -> bool {
    unsafe {
        let Ok(h) = FindWindowW(windows::core::PCWSTR::null(), &HSTRING::from(titulo)) else { return false };
        recortar_panel(h, ancho.round() as i32, alto.round() as i32, radio.round() as i32, false);
        let _ = windows::Win32::UI::Shell::SetWindowSubclass(h, Some(miniaturas::sin_titulo), 2, 0);
        let _ = SetForegroundWindow(h);
        true
    }
}

fn recortar_panel(h: HWND, ancho: i32, alto: i32, radio: i32, sin_foco: bool) {
    use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
    unsafe {
        let rgn = CreateRoundRectRgn(0, 0, ancho + 1, alto + 1, radio * 2, radio * 2);
        let _ = SetWindowRgn(h, Some(rgn), true);
        estilo_de_sistema(h, sin_foco);
        // Con la ventana recortada, Windows pinta a veces una barra de título antigua por encima: sin título, no.
        let e = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let n = e & !(WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0;
        if n != e {
            SetWindowLongPtrW(h, GWL_STYLE, n as isize);
        }
    }
}

fn tiene_foco(titulo: &str) -> bool {
    unsafe {
        FindWindowW(windows::core::PCWSTR::null(), &HSTRING::from(titulo))
            .is_ok_and(|h| GetForegroundWindow() == h)
    }
}

fn menu_mover(actual: Borde) -> menu::Nodo {
    let v = [
        (Borde::Izquierda, "Izquierda"),
        (Borde::Abajo, "Abajo"),
        (Borde::Arriba, "Arriba"),
        (Borde::Derecha, "Derecha"),
    ]
    .map(|(b, t)| {
        let a = Accion::Borde(b);
        if b == actual { menu::Nodo::Marcada(t.into(), a) } else { menu::orden(t, a) }
    });
    let mut v = Vec::from(v);
    let hay = pantallas::todas();
    if hay.len() > 1 {
        v.push(menu::Nodo::Raya);
        for (p, n) in hay.iter().zip(pantallas::nombres(&hay)) {
            let (t, a) = (format!("Pantalla {}", n.to_lowercase()), Accion::Sitio(actual, p.clave.clone()));
            v.push(if p.marco == pantallas::mia() { menu::Nodo::Marcada(t, a) } else { menu::orden(&t, a) });
        }
    }
    menu::Nodo::Grupo("Posición de la barra".into(), v)
}

/// Menú del botón de los cuatro cuadros.
fn menu_inicio(boton: bool, atajo: lanzador::Atajo) -> Vec<menu::Nodo> {
    let marca = |t: &str, si: bool, a: Accion| if si { menu::Nodo::Marcada(t.into(), a) } else { menu::orden(t, a) };
    let ocupado = if lanzador::atajo_ocupado() { " (lo usa otro programa)" } else { "" };
    let atajos = lanzador::Atajo::TODOS.map(|a| marca(&format!("{}{}", a.nombre(), if a == atajo { ocupado } else { "" }), a == atajo, Accion::Atajo(a)));
    vec![
        menu::orden("Abrir el lanzador", Accion::Lanzador),
        menu::orden("Menú Inicio de Windows", Accion::Inicio),
        menu::orden("Herramientas del sistema", Accion::MenuInicio),
        menu::Nodo::Raya,
        menu::Nodo::Grupo(
            "Este botón y la tecla Windows abren".into(),
            vec![marca("El lanzador", boton, Accion::BotonLanzador(true)), marca("El menú Inicio de Windows", !boton, Accion::BotonLanzador(false))],
        ),
        menu::Nodo::Grupo("Atajo del lanzador".into(), atajos.into()),
    ]
}

/// Los programas flotantes que estén instalados.
fn menu_programas() -> Vec<menu::Nodo> {
    let v = programas::TODOS.iter().filter(|p| p.instalado());
    v.map(|p| if p.activo() { menu::Nodo::Marcada(p.que.into(), Accion::Programa(p)) } else { menu::orden(p.que, Accion::Programa(p)) }).collect()
}

fn mi_ventana() -> Option<HWND> {
    unsafe { FindWindowW(None, &HSTRING::from("Personalizador Dock")).ok() }
}

/// La franja que ocupa la barra en ese borde, en píxeles físicos.
fn franja_de(borde: Borde, grosor: i32, (left, top, right, bottom): pantallas::Marco) -> RECT {
    let toda = RECT { left, top, right, bottom };
    match borde {
        Borde::Izquierda => RECT { right: left + grosor, ..toda },
        Borde::Derecha => RECT { left: right - grosor, ..toda },
        Borde::Abajo => RECT { top: bottom - grosor, ..toda },
        Borde::Arriba => RECT { bottom: top + grosor, ..toda },
    }
}

/// Le dice a Windows que este borde es nuestro: las ventanas maximizadas no lo pisan.
/// Devuelve la franja reservada, en píxeles físicos.
fn reservar(h: HWND, nueva: bool, borde: Borde, grosor: i32, pantalla: pantallas::Marco) -> Option<RECT> {
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: h,
            ..Default::default()
        };
        if nueva {
            // Si Explorer aún no está listo (al encender) no responde: se reintenta luego.
            if SHAppBarMessage(ABM_NEW, &mut abd) == 0 {
                SHAppBarMessage(ABM_REMOVE, &mut abd);
                if SHAppBarMessage(ABM_NEW, &mut abd) == 0 {
                    return None;
                }
            }
        }
        abd.uEdge = match borde {
            Borde::Izquierda => ABE_LEFT,
            Borde::Abajo => ABE_BOTTOM,
            Borde::Derecha => ABE_RIGHT,
            Borde::Arriba => ABE_TOP,
        };
        abd.rc = franja_de(borde, grosor, pantalla);
        SHAppBarMessage(ABM_QUERYPOS, &mut abd);
        match borde {
            Borde::Izquierda => abd.rc.right = abd.rc.left + grosor,
            Borde::Derecha => abd.rc.left = abd.rc.right - grosor,
            Borde::Abajo => abd.rc.top = abd.rc.bottom - grosor,
            Borde::Arriba => abd.rc.bottom = abd.rc.top + grosor,
        }
        SHAppBarMessage(ABM_SETPOS, &mut abd);
        Some(abd.rc)
    }
}

fn liberar_reserva(h: HWND) {
    unsafe {
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: h,
            ..Default::default()
        };
        SHAppBarMessage(ABM_REMOVE, &mut abd);
    }
}

// ---------------------------------------------------------------- apps instaladas (para el selector)

fn buscar_accesos(dir: &Path, v: &mut Vec<Entrada>, nivel: u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if nivel < 3 {
                buscar_accesos(&p, v, nivel + 1);
            }
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            let nombre = nombre_de(&p);
            let bajo = nombre.to_lowercase();
            if bajo.contains("uninstall") || bajo.contains("desinstal") {
                continue;
            }
            v.push(Entrada {
                nombre,
                ruta: p.to_string_lossy().into_owned(),
            });
        }
    }
}

/// Apps instaladas, buscadas en segundo plano para no congelar la barra al abrir el selector.
static APPS: std::sync::Mutex<Vec<Entrada>> = std::sync::Mutex::new(Vec::new());

fn buscar_apps(espera: u64) {
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(espera));
        win::iniciar_com();
        let v = apps_instaladas();
        if let Ok(mut g) = APPS.lock() {
            *g = v;
        }
    });
}

fn apps_instaladas() -> Vec<Entrada> {
    let mut v = vec![];
    let programdata = std::env::var("ProgramData").unwrap_or_default();
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    for base in [programdata, appdata] {
        if base.is_empty() {
            continue;
        }
        buscar_accesos(
            &PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"),
            &mut v,
            0,
        );
    }
    for (nombre, id) in win::apps_tienda() {
        v.push(Entrada {
            nombre,
            ruta: format!("shell:AppsFolder\\{id}"),
        });
    }
    v.sort_by(|a, b| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()));
    v.dedup_by(|a, b| a.nombre.eq_ignore_ascii_case(&b.nombre));
    v
}

fn textura(ctx: &Context, ruta: &str, lado: i32, img: &image::RgbaImage) -> TextureHandle {
    let (w, h) = img.dimensions();
    let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    ctx.load_texture(format!("{lado}-{ruta}"), ci, egui::TextureOptions::LINEAR)
}

fn solo_letras(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

// ---------------------------------------------------------------- huecos de la barra

#[derive(Clone, PartialEq)]
enum Tipo {
    Inicio,
    App,
    Mas,
}

#[derive(Clone)]
struct Hueco {
    clave: String,
    nombre: String,
    ruta: String,
    tipo: Tipo,
    anclado: bool,
    ventanas: Vec<isize>,
    activa: bool,
}

enum Accion {
    Inicio,
    Lanzador,
    Orden(buscador::Orden),
    /// Qué abre el botón de inicio.
    BotonLanzador(bool),
    Atajo(lanzador::Atajo),
    Mas,
    Abrir(usize),
    AbrirRuta(String),
    Activar(usize),
    Quitar(String),
    Anclar(String, String),
    CerrarVentanas(Vec<isize>),
    /// Terminar el programa de esas ventanas sin esperar a que responda.
    Finalizar(Vec<isize>),
    Tarea(tareas::Tarea),
    ComoAdministrador(String),
    MostrarEnCarpeta(String),
    Propiedades(String),
    Borde(Borde),
    /// Ese borde en esa pantalla.
    Sitio(Borde, String),
    Zoom(f32),
    Reloj,
    Rapidos,
    Idioma,
    Silencio,
    MenuInicio,
    Escritorio,
    Tareas,
    Ajustes(&'static str),
    Configurar,
    Notificaciones,
    /// Poner o quitar un programa flotante.
    Programa(&'static programas::Programa),
    /// Enseñarlo o esconderlo.
    VerPrograma(&'static programas::Programa),
    Salir,
}

// ---------------------------------------------------------------- la barra

#[derive(Clone, Copy, PartialEq, Debug)]
enum Panel {
    Rapido,
    Calendario,
}

struct Barra {
    apps: Vec<Entrada>,
    tex: HashMap<String, Option<TextureHandle>>,
    cargador: iconos::Cargador,
    nueva: nueva::Nueva,
    vigia: vigia::Vigia,
    /// Algún icono está creciendo o encogiendo.
    anima: bool,
    /// Iconos por volver a pedir: Windows a veces los da a medias mientras la app arranca.
    repaso: Vec<(std::time::Instant, String)>,
    /// Última vez que se miró si cambiaron los iconos puestos con el Personalizador.
    iconos_vistos: (std::time::Instant, Option<std::time::SystemTime>),
    destinos: HashMap<String, String>,
    escala: HashMap<String, f32>,
    /// Segundos desde el clic (el icono salta).
    rebote: HashMap<String, f32>,
    ventanas: Vec<Ventana>,
    ultimo_escaneo: Instant,
    ventana: egui::Vec2,
    posicion: egui::Pos2,
    /// Franja que Windows nos reserva, en puntos lógicos.
    franja: Option<Rect>,
    reservado: Option<(Borde, i32)>,
    hwnd: Option<isize>,
    borde: Borde,
    // selector de apps
    /// Carga los iconos del lanzador y del selector mientras están abiertos.
    ayudante: Option<iconos::Ayudante>,
    lanzador: lanzador::Lanzador,
    boton_lanzador: bool,
    atajo: lanzador::Atajo,
    selector: bool,
    candidatas: Vec<Entrada>,
    cand_tex: HashMap<String, Option<TextureHandle>>,
    busca: String,
    sistema: sistema::Estado,
    ultimo_sistema: Instant,
    desenfoque: Option<(i32, i32, i32, i32)>,
    cristal: Option<isize>,
    transparencia: bool,
    region: Option<(Trozo, Option<Trozo>)>,
    /// Aún se ve también la zona anterior, y con qué tamaño de ventana se recortó.
    region_doble: bool,
    region_de: (i32, i32),
    /// Desde cuándo está tapada, al arrancar. Se destapa entera y en su sitio.
    tapada: Option<Instant>,
    /// Cuándo se reservó el borde por primera vez.
    asentada: Option<Instant>,
    zoom: f32,
    zoom_aplicado: bool,
    asa: bool,
    mover: bool,
    panel: Option<Panel>,
    panel_foco: bool,
    panel_recortado: bool,
    selector_listo: bool,
    /// Sitio de cada app en la barra, y de cada ventana dentro de su app.
    orden: Vec<String>,
    vistas: Vec<isize>,
    /// App que se está arrastrando: clave, dónde se agarró y dónde va su centro.
    arrastre: Option<(String, f32, f32)>,
    /// Lo que le falta a cada icono para llegar a su sitio (para que se deslicen).
    desvio: HashMap<String, f32>,
    centros: HashMap<String, f32>,
    selector_foco: bool,
    ambiente: bool,
    luz_vista: (f32, f32),
    /// Barra de Windows que conocemos (cambia si Explorer se reinicia) y desde cuándo.
    tray: isize,
    tray_desde: Instant,
    reserva_vista: Instant,
    ajustes_de: Option<std::time::SystemTime>,
    saliendo: bool,
    menu_abierto: Option<menu::Abierto>,
    miniaturas: miniaturas::Miniaturas,
    novedades: novedades::Novedades,
    panel_cierre: Option<(Panel, Instant)>,
    mes: (i32, u32),
    ancla_reloj: egui::Pos2,
    ancla_bandeja: egui::Pos2,
    brillo: Arc<std::sync::Mutex<Option<f32>>>,
    brillo_ui: Option<f32>,
    destino: Borde,
    /// En qué pantalla se soltaría.
    destino_en: pantallas::Pantalla,
    /// Donde se dibujó la última vez.
    pantalla: Option<pantallas::Marco>,
    guia: Option<isize>,
    guia_en: Option<(Borde, pantallas::Marco)>,
    opacidad: f32,
    redim: Option<(f32, f32)>,
    nombres: HashMap<String, String>,
}

impl Barra {
    /// Borde que quedará tras soltar: el nuevo si se acaba de pedir, si no el actual.
    fn destino_o(&self, actual: Borde, accion: &Option<Accion>) -> Borde {
        match accion {
            Some(Accion::Borde(b) | Accion::Sitio(b, _)) => *b,
            _ => actual,
        }
    }

    fn nueva(ctx: &Context) -> Self {
        let (ctx, c2, c3) = (ctx.clone(), ctx.clone(), ctx.clone());
        pantallas::elegir(&cargar_ajustes().pantalla);
        Barra {
            apps: cargar_lista(),
            tex: HashMap::new(),
            nueva: {
                let ctx = ctx.clone();
                nueva::Nueva::vigilar(cargar_ajustes().actualizar, move || ctx.request_repaint())
            },
            cargador: iconos::Cargador::nuevo(move || ctx.request_repaint()),
            vigia: {
                let ctx = c2;
                vigia::Vigia::nuevo(move || ctx.request_repaint())
            },
            anima: false,
            repaso: vec![],
            iconos_vistos: {
                iconos::recargar();
                (std::time::Instant::now(), iconos::marca())
            },
            destinos: HashMap::new(),
            escala: HashMap::new(),
            rebote: HashMap::new(),
            ventanas: vec![],
            ultimo_escaneo: Instant::now() - Duration::from_secs(10),
            ventana: vec2(0.0, 0.0),
            posicion: pos2(-1.0, -1.0),
            franja: None,
            reservado: None,
            hwnd: None,
            borde: cargar_borde(),
            ayudante: None,
            lanzador: lanzador::Lanzador::nuevo(),
            boton_lanzador: cargar_ajustes().boton_lanzador,
            atajo: {
                let (a, ctx) = (cargar_ajustes(), c3);
                lanzador::escuchar(a.atajo, a.boton_lanzador, move || ctx.request_repaint());
                a.atajo
            },
            selector: false,
            candidatas: vec![],
            cand_tex: HashMap::new(),
            busca: String::new(),
            sistema: sistema::Estado::default(),
            ultimo_sistema: Instant::now() - Duration::from_secs(10),
            desenfoque: None,
            cristal: None,
            transparencia: false,
            region: None,
            region_doble: false,
            region_de: (0, 0),
            tapada: None,
            asentada: None,
            zoom: cargar_ajustes().zoom,
            zoom_aplicado: false,
            asa: false,
            mover: false,
            panel: None,
            panel_foco: false,
            panel_recortado: false,
            selector_listo: false,
            orden: vec![],
            vistas: vec![],
            arrastre: None,
            desvio: HashMap::new(),
            centros: HashMap::new(),
            selector_foco: false,
            ambiente: cargar_ajustes().ambiente,
            luz_vista: (0.0, 0.0),
            tray: 0,
            tray_desde: Instant::now(),
            reserva_vista: Instant::now(),
            ajustes_de: None,
            saliendo: false,
            menu_abierto: None,
            miniaturas: Default::default(),
            novedades: Default::default(),
            panel_cierre: None,
            mes: (2026, 1),
            ancla_reloj: pos2(0.0, 0.0),
            ancla_bandeja: pos2(0.0, 0.0),
            brillo: Arc::new(std::sync::Mutex::new(None)),
            brillo_ui: None,
            destino: Borde::Izquierda,
            destino_en: Default::default(),
            pantalla: None,
            guia: None,
            guia_en: None,
            opacidad: 1.0,
            redim: None,
            nombres: HashMap::new(),
        }
    }

    fn destino(&mut self, ruta: &str) -> String {
        if let Some(d) = self.destinos.get(ruta) {
            return d.clone();
        }
        let d = if ruta.to_lowercase().ends_with(".lnk") {
            win::leer_acceso(Path::new(ruta))
                .map(|i| i.destino.to_lowercase())
                .ok()
                .filter(|d| !d.is_empty())
                // Los accesos a apps de la Tienda no llevan a un archivo, sino a su identificador.
                .or_else(|| win::destino_acceso(ruta).filter(|d| d.contains('!')).map(|d| d.to_lowercase()))
                .unwrap_or_default()
        } else if ruta.to_lowercase().ends_with(".exe") {
            ruta.to_lowercase()
        } else {
            String::new()
        };
        self.destinos.insert(ruta.to_string(), d.clone());
        d
    }

    /// El menú de un programa: lo mismo que ofrece la barra de Windows.
    fn menu_app(&mut self, h: &Hueco) -> Vec<menu::Nodo> {
        let mut v = vec![];
        let suya = h.ventanas.first().and_then(|id| self.ventanas.iter().find(|w| w.id == *id)).map(|w| w.exe.clone());
        let destino = self.destino(&h.ruta);
        let exe = suya.unwrap_or_else(|| destino.clone());
        let id = tareas::identificador(h.ventanas.first().map(|i| hwnd(*i)), &h.ruta, &destino, &exe);
        v.push(menu::Nodo::DelPrograma(id, exe.clone()));
        if !h.ruta.is_empty() {
            v.push(menu::orden(&h.nombre, Accion::AbrirRuta(h.ruta.clone())));
        }
        let es = |n: &str| h.nombre.to_lowercase().contains(n) || h.ruta.to_lowercase().contains(n);
        let suyo = if es("spotify") {
            Some(&programas::LETRAS)
        } else if es("claude") || es("chatgpt") {
            Some(&programas::USO)
        } else {
            None
        };
        if let Some(p) = suyo.filter(|p| p.instalado()) {
            v.push(menu::orden(&format!("{} {}", if p.visible() { "Ocultar" } else { "Mostrar" }, p.corto), Accion::VerPrograma(p)));
        }
        // Los archivos de las apps de la Tienda no se pueden abrir por su cuenta.
        if exe.ends_with(".exe") && !exe.contains("\\windowsapps\\") && !exe.ends_with("\\applicationframehost.exe") {
            v.push(menu::Nodo::Grupo(
                "Más opciones".into(),
                vec![
                    menu::orden("Ejecutar como administrador", Accion::ComoAdministrador(exe.clone())),
                    menu::orden("Abrir ubicación del archivo", Accion::MostrarEnCarpeta(exe.clone())),
                    menu::orden("Propiedades", Accion::Propiedades(exe.clone())),
                ],
            ));
        }
        if h.anclado {
            v.push(menu::orden("Desanclar de la barra", Accion::Quitar(h.ruta.clone())));
        } else if !h.ruta.is_empty() {
            v.push(menu::orden("Anclar a la barra", Accion::Anclar(h.nombre.clone(), h.ruta.clone())));
        }
        if !h.ventanas.is_empty() {
            v.push(menu::Nodo::Raya);
            if se_puede_finalizar(&exe) {
                v.push(menu::orden("Finalizar tarea", Accion::Finalizar(h.ventanas.clone())));
            }
            let t = if h.ventanas.len() == 1 { "Cerrar ventana" } else { "Cerrar todas las ventanas" };
            v.push(menu::orden(t, Accion::CerrarVentanas(h.ventanas.clone())));
        }
        v
    }

    /// Arma la lista de huecos: Inicio, ancladas, abiertas sin anclar y «+».
    fn huecos(&mut self) -> Vec<Hueco> {
        // Windows las da según cuál está encima; aquí, siempre en el orden en que aparecieron.
        let mut ventanas = self.ventanas.clone();
        self.vistas.retain(|i| ventanas.iter().any(|w| w.id == *i));
        for w in &ventanas {
            if !self.vistas.contains(&w.id) {
                self.vistas.push(w.id);
            }
        }
        ventanas.sort_by_key(|w| self.vistas.iter().position(|i| *i == w.id));
        let frente = unsafe { GetForegroundWindow().0 as isize };
        let mut usadas: HashSet<isize> = HashSet::new();
        let mut v = vec![Hueco {
            clave: "inicio".into(),
            nombre: if self.boton_lanzador { "Buscar y abrir" } else { "Inicio" }.into(),
            ruta: String::new(),
            tipo: Tipo::Inicio,
            anclado: true,
            ventanas: vec![],
            activa: false,
        }];
        let apps = self.apps.clone();
        for a in &apps {
            let dest = self.destino(&a.ruta);
            let norm = solo_letras(&a.nombre);
            let mut mias = vec![];
            for w in &ventanas {
                if usadas.contains(&w.id) {
                    continue;
                }
                let stem = solo_letras(&nombre_de(Path::new(&w.exe)));
                let coincide = (!dest.is_empty() && dest == w.exe)
                    || iconos::misma_app(&a.ruta, &w.exe)
                    || iconos::es_app(&a.ruta, &dest, &w.app)
                    || ((dest.is_empty() || dest.contains('!'))
                        && norm.len() >= 4
                        && (stem.contains(&norm)
                            || (stem.len() >= 4 && norm.contains(&stem))
                            // El título solo cuenta si no se sabe el programa: una pestaña del
                            // navegador llamada «Spotify» no es Spotify.
                            || ((w.exe.is_empty() || w.exe.ends_with("applicationframehost.exe"))
                                && solo_letras(&w.titulo).contains(&norm))));
                if coincide {
                    mias.push(w.id);
                }
            }
            for i in &mias {
                usadas.insert(*i);
            }
            v.push(Hueco {
                clave: a.ruta.clone(),
                nombre: a.nombre.clone(),
                ruta: a.ruta.clone(),
                tipo: Tipo::App,
                anclado: true,
                activa: mias.contains(&frente),
                ventanas: mias,
            });
        }
        // Apps abiertas que no están ancladas, agrupadas por programa.
        let mut extras: Vec<Hueco> = vec![];
        for w in &ventanas {
            if usadas.contains(&w.id) {
                continue;
            }
            // Las de Windows, por su identificador: es el mismo que se guarda al anclarlas.
            let de_windows = !w.app.is_empty() && !w.exe.contains("\\windowsapps\\");
            let clave = if de_windows {
                format!("shell:AppsFolder\\{}", w.app)
            } else if w.exe.is_empty() || w.exe.ends_with("applicationframehost.exe") {
                format!("ventana-{}", w.id)
            } else {
                w.exe.clone()
            };
            if let Some(h) = extras.iter_mut().find(|h| h.clave == clave) {
                h.ventanas.push(w.id);
                h.activa |= w.id == frente;
                continue;
            }
            let nombre = if let Some(n) = Some(&w.app).filter(|_| de_windows).and_then(|a| iconos::nombre_tienda(a)) {
                n
            } else if w.exe.is_empty() || w.exe.ends_with("applicationframehost.exe") {
                w.titulo.clone()
            } else if let Some(n) = self.nombres.get(&w.exe) {
                n.clone()
            } else {
                let n = descripcion_exe(&w.exe).unwrap_or_else(|| {
                    let mut n = nombre_de(Path::new(&w.exe));
                    if let Some(c) = n.get(0..1) {
                        n = c.to_uppercase() + &n[1..];
                    }
                    n
                });
                self.nombres.insert(w.exe.clone(), n.clone());
                n
            };
            extras.push(Hueco {
                ruta: if de_windows { clave.clone() } else { w.exe.clone() },
                clave,
                nombre,
                tipo: Tipo::App,
                anclado: false,
                ventanas: vec![w.id],
                activa: w.id == frente,
            });
        }
        v.extend(extras);
        self.ordenar(&mut v[1..]);
        v.push(Hueco {
            clave: "mas".into(),
            nombre: "Añadir app".into(),
            ruta: String::new(),
            tipo: Tipo::Mas,
            anclado: true,
            ventanas: vec![],
            activa: false,
        });
        v
    }

    /// Cada app conserva su sitio; las nuevas van al final. Al anclar una que ya estaba abierta,
    /// se queda donde estaba.
    fn ordenar(&mut self, apps: &mut [Hueco]) {
        for h in apps.iter() {
            if self.orden.contains(&h.clave) {
                continue;
            }
            let abierta = self
                .destinos
                .get(&h.clave)
                .filter(|d| h.anclado && !d.is_empty())
                .and_then(|d| self.orden.iter().position(|c| c == d))
                .or_else(|| self.orden.iter().position(|c| h.anclado && iconos::misma_app(&h.clave, c)));
            match abierta {
                Some(i) => self.orden[i] = h.clave.clone(),
                None => self.orden.push(h.clave.clone()),
            }
        }
        apps.sort_by_key(|h| self.orden.iter().position(|c| *c == h.clave));
    }

    /// Lleva una app al sitio de otra.
    fn recolocar(&mut self, clave: &str, otra: &str, despues: bool) {
        self.orden.retain(|c| c != clave);
        let i = self.orden.iter().position(|c| c == otra).map_or(self.orden.len(), |i| i + despues as usize);
        self.orden.insert(i, clave.to_string());
    }

    /// Guarda las ancladas en el orden en que se ven.
    fn guardar_orden(&mut self) {
        let previo: Vec<String> = self.apps.iter().map(|a| a.ruta.clone()).collect();
        let orden = &self.orden;
        self.apps.sort_by_key(|a| orden.iter().position(|c| *c == a.ruta).unwrap_or(usize::MAX));
        if self.apps.iter().map(|a| &a.ruta).ne(previo.iter()) {
            guardar_lista(&self.apps);
        }
    }

    fn anadir_entrada(&mut self, nombre: String, ruta: String) {
        if self.apps.iter().any(|a| a.ruta.eq_ignore_ascii_case(&ruta)) {
            return;
        }
        self.apps.push(Entrada { nombre, ruta });
        guardar_lista(&self.apps);
        self.huecos();
        self.guardar_orden();
    }

    fn anadir(&mut self, ruta: PathBuf) {
        let ext = ruta
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if ext != "lnk" && ext != "exe" {
            return;
        }
        self.anadir_entrada(nombre_de(&ruta), ruta.to_string_lossy().into_owned());
    }

    fn abrir_selector(&mut self) {
        self.selector = true;
        self.selector_listo = false;
        self.selector_foco = false;
        self.busca.clear();
        self.candidatas = APPS.lock().map(|g| g.clone()).unwrap_or_default();
        buscar_apps(0); // por si se instaló algo desde la última vez
    }

    fn alternar_lanzador(&mut self) {
        self.selector = false;
        let apps = APPS.lock().map(|g| g.clone()).unwrap_or_default();
        self.lanzador.alternar(apps, self.apps.clone());
        if self.lanzador.abierto() {
            buscar_apps(0); // por si se instaló algo desde la última vez
        }
    }

    /// Lo que se pide desde el lanzador.
    fn cumplir(&mut self, o: buscador::Orden) {
        use buscador::Orden;
        match o {
            Orden::Apagar => sistema::apagar("/s"),
            Orden::Reiniciar => sistema::apagar("/r"),
            Orden::CerrarSesion => sistema::apagar("/l"),
            Orden::Suspender => sistema::suspender(),
            Orden::Bloquear => sistema::bloquear(),
            Orden::Escritorio => tecla_windows(Some(0x44)), // Win+D
            Orden::Silencio => {
                sistema::alternar_silencio();
                self.vigia.ya();
            }
            Orden::ConfigurarBarra => modo::abrir_configuracion(),
            Orden::Abrir(que) => abrir(que),
        }
    }

    /// Ventana flotante con las apps instaladas: buscar y pulsar para añadir.
    fn selector_ui(&mut self, ctx: &Context) {
        const ANCHO: f32 = 372.0;
        const ALTO: f32 = 532.0;
        const TITULO: &str = "Añadir a la barra";
        let ppp_sel = ctx.pixels_per_point();
        let f = self
            .franja
            .map(|r| Rect::from_min_max(r.min / ppp_sel, r.max / ppp_sel))
            .unwrap_or(Rect::from_min_size(pos2(60.0, 0.0), vec2(96.0, 1080.0)));
        let pos = match self.borde {
            Borde::Izquierda => pos2(f.right() + 6.0, f.center().y - ALTO / 2.0),
            Borde::Derecha => pos2(f.left() - 6.0 - ANCHO, f.center().y - ALTO / 2.0),
            Borde::Abajo => pos2(f.center().x - ANCHO / 2.0, f.top() - 6.0 - ALTO),
            Borde::Arriba => pos2(f.center().x - ANCHO / 2.0, f.bottom() + 6.0),
        };
        if let Ok(g) = APPS.lock() {
            if g.len() != self.candidatas.len() {
                self.candidatas = g.clone();
            }
        }
        let mut cerrar = false;
        let mut elegida: Option<Entrada> = None;
        let en_dock: Vec<String> = self.apps.iter().map(|a| a.ruta.to_lowercase()).collect();

        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("selector-dock"),
            egui::ViewportBuilder::default()
                .with_title(TITULO)
                .with_inner_size([ANCHO, ALTO])
                .with_position(pos)
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_taskbar(false)
                .with_resizable(false),
            |ctx, _clase| {
                if !self.selector_listo {
                    self.selector_listo = vestir_panel(TITULO, ANCHO * ppp_sel, ALTO * ppp_sel, 20.0 * ppp_sel);
                } else if tiene_foco(TITULO) {
                    self.selector_foco = true;
                } else if self.selector_foco {
                    cerrar = true;
                }
                if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
                    cerrar = true;
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        let r = ui.max_rect();
                        vidrio_con(ui.painter(), r, 20, false);
                        let dentro = r.shrink(18.0);
                        let mut ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(dentro)
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        let ui = &mut ui;

                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Añadir a la barra")
                                    .font(FontId::proportional(20.0))
                                    .color(TEXTO),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if boton_cerrar(ui)
                                {
                                    cerrar = true;
                                }
                            });
                        });
                        ui.add_space(8.0);
                        let caja = ui.add(
                            egui::TextEdit::singleline(&mut self.busca)
                                .hint_text("Buscar una app…")
                                .desired_width(f32::INFINITY)
                                .margin(vec2(10.0, 8.0))
                                .font(FontId::proportional(16.0)),
                        );
                        if ui.memory(|m| m.focused().is_none()) {
                            caja.request_focus();
                        }
                        ui.add_space(10.0);

                        let filtro = self.busca.to_lowercase();
                        let idx: Vec<usize> = (0..self.candidatas.len())
                            .filter(|&i| {
                                filtro.is_empty()
                                    || self.candidatas[i].nombre.to_lowercase().contains(&filtro)
                            })
                            .collect();
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show_rows(ui, 48.0, idx.len(), |ui, rango| {
                                for k in rango {
                                    let c = &self.candidatas[idx[k]];
                                    let ya = en_dock.contains(&c.ruta.to_lowercase());
                                    let (fila, resp) = ui.allocate_exact_size(
                                        vec2(ui.available_width(), 44.0),
                                        Sense::click(),
                                    );
                                    let p = ui.painter();
                                    if resp.hovered() && !ya {
                                        p.rect_filled(fila, CornerRadius::same(10), blanco(16));
                                    }
                                    if !self.cand_tex.contains_key(&c.ruta) {
                                        self.cand_tex.insert(c.ruta.clone(), None);
                                        if let Some(a) = &mut self.ayudante {
                                            a.pedir(&c.ruta);
                                        }
                                    }
                                    let ico = Rect::from_min_size(
                                        fila.min + vec2(8.0, 6.0),
                                        vec2(32.0, 32.0),
                                    );
                                    if let Some(Some(t)) = self.cand_tex.get(&c.ruta) {
                                        p.image(
                                            t.id(),
                                            ico,
                                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                            if ya { Color32::from_white_alpha(90) } else { Color32::WHITE },
                                        );
                                    } else {
                                        p.rect_filled(ico, CornerRadius::same(8), blanco(14));
                                    }
                                    p.text(
                                        pos2(ico.right() + 12.0, fila.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        &c.nombre,
                                        FontId::proportional(16.0),
                                        if ya { TENUE } else { TEXTO },
                                    );
                                    if ya {
                                        p.text(
                                            pos2(fila.right() - 10.0, fila.center().y),
                                            egui::Align2::RIGHT_CENTER,
                                            "añadida",
                                            FontId::proportional(13.0),
                                            acento(),
                                        );
                                    } else if resp.clicked() {
                                        elegida = Some(c.clone());
                                    }
                                }
                            });
                    });
            },
        );

        if let Some(e) = elegida {
            self.anadir_entrada(e.nombre, e.ruta);
        }
        if cerrar {
            self.selector = false;
        }
    }
}

const MESES_LARGO: [&str; 12] = [
    "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre",
    "noviembre", "diciembre",
];
const DIAS_LARGO: [&str; 7] = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
const DIAS_CORTO: [&str; 7] = ["DO", "LU", "MA", "MI", "JU", "VI", "SA"];

/// Día de la semana (0 = domingo).
fn dia_semana(a: i32, m: u32, d: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let a = if m < 3 { a - 1 } else { a };
    ((a + a / 4 - a / 100 + a / 400 + T[(m - 1) as usize] + d as i32).rem_euclid(7)) as u32
}

fn dias_del_mes(a: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if (a % 4 == 0 && a % 100 != 0) || a % 400 == 0 {
                29
            } else {
                28
            }
        }
    }
}

/// Botón redondeado con texto, para los paneles.
fn pildora(ui: &mut egui::Ui, texto: &str, ancho: Option<f32>) -> egui::Response {
    let g = ui.painter().layout_no_wrap(texto.to_string(), FontId::proportional(13.0), TEXTO);
    let tam = vec2(ancho.unwrap_or(g.size().x + 26.0), 30.0);
    let (rc, resp) = ui.allocate_exact_size(tam, Sense::click());
    let p = ui.painter();
    p.rect_filled(rc, CornerRadius::same(10), blanco(if resp.hovered() { 26 } else { 14 }));
    p.rect_stroke(rc, CornerRadius::same(10), Stroke::new(1.0f32, blanco(20)), StrokeKind::Inside);
    p.galley(rc.center() - g.size() / 2.0, g, TEXTO);
    resp
}

fn boton_cerrar(ui: &mut egui::Ui) -> bool {
    let (rc, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rc, CornerRadius::same(9), blanco(22));
    }
    let c = rc.center();
    let tono = if resp.hovered() { Color32::WHITE } else { TENUE };
    p.line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], Stroke::new(1.6f32, tono));
    p.line_segment([c + vec2(-4.5, 4.5), c + vec2(4.5, -4.5)], Stroke::new(1.6f32, tono));
    resp.clicked()
}

/// Deslizador de 0 a 1. Devuelve (ha cambiado, se ha soltado).
fn deslizador(ui: &mut egui::Ui, v: &mut f32, ancho: f32) -> (bool, bool) {
    let (rc, resp) = ui.allocate_exact_size(vec2(ancho, 28.0), Sense::click_and_drag());
    let pista = Rect::from_center_size(rc.center(), vec2(rc.width() - 16.0, 6.0));
    let mut cambio = false;
    if resp.is_pointer_button_down_on() || resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            *v = ((p.x - pista.left()) / pista.width()).clamp(0.0, 1.0);
            cambio = true;
        }
    }
    let x = pista.left() + pista.width() * v.clamp(0.0, 1.0);
    let p = ui.painter();
    p.rect_filled(pista, CornerRadius::same(3), blanco(30));
    p.rect_filled(
        Rect::from_min_max(pista.min, pos2(x, pista.max.y)),
        CornerRadius::same(3),
        acento(),
    );
    let sobre = resp.hovered() || resp.dragged();
    p.circle_filled(pos2(x, pista.center().y), if sobre { 9.0 } else { 8.0 }, Color32::from_rgb(244, 247, 255));
    p.circle_stroke(pos2(x, pista.center().y), if sobre { 9.0 } else { 8.0 }, Stroke::new(1.0f32, blanco(60)));
    (cambio, resp.drag_stopped() || resp.clicked())
}

/// Ficha de ajuste rápido: título, subtítulo y, a la derecha, un dibujo opcional.
fn ficha(ui: &mut egui::Ui, ancho: f32, titulo: &str, sub: &str, activa: bool) -> (egui::Response, Rect) {
    let (rc, resp) = ui.allocate_exact_size(vec2(ancho, 58.0), Sense::click());
    let p = ui.painter();
    let fondo = if activa {
        acento().gamma_multiply(if resp.hovered() { 0.40 } else { 0.30 })
    } else {
        blanco(if resp.hovered() { 22 } else { 12 })
    };
    p.rect_filled(rc, CornerRadius::same(14), fondo);
    p.rect_stroke(
        rc,
        CornerRadius::same(14),
        Stroke::new(1.0f32, if activa { acento().gamma_multiply(0.55) } else { blanco(18) }),
        StrokeKind::Inside,
    );
    p.text(rc.left_center() + vec2(14.0, -9.0), egui::Align2::LEFT_CENTER, titulo, FontId::proportional(14.5), TEXTO);
    p.text(rc.left_center() + vec2(14.0, 10.0), egui::Align2::LEFT_CENTER, sub, FontId::proportional(12.0), TENUE);
    (resp, rc)
}

impl Barra {
    fn alternar_panel(&mut self, p: Panel) {
        if self.panel == Some(p) {
            self.panel = None;
            return;
        }
        // Si acaba de cerrarse porque se hizo clic en la barra, ese mismo clic no lo reabre.
        if let Some((q, t)) = self.panel_cierre {
            if q == p && t.elapsed().as_millis() < 350 {
                self.panel_cierre = None;
                return;
            }
        }
        self.panel = Some(p);
        self.panel_foco = false;
        self.panel_recortado = false;
        match p {
            Panel::Calendario => {
                let t = unsafe { GetLocalTime() };
                self.mes = (t.wYear as i32, t.wMonth as u32);
            }
            Panel::Rapido => {
                self.brillo_ui = None;
                if let Ok(mut g) = self.brillo.lock() {
                    *g = None;
                }
                let b = self.brillo.clone();
                std::thread::spawn(move || {
                    let v = sistema::brillo_leer().map(|x| x as f32 / 100.0);
                    if let Ok(mut g) = b.lock() {
                        *g = v;
                    }
                });
            }
        }
    }

    /// Panel flotante propio (ajustes rápidos o calendario), junto a la barra.
    fn panel_ui(&mut self, ctx: &Context) {
        let Some(panel) = self.panel else { return };
        let ppp = ctx.pixels_per_point();
        let (vis_w, vis_h) = match panel {
            Panel::Rapido => (372.0f32, 460.0f32),
            Panel::Calendario => (344.0, 470.0),
        };
        let (ix, iy) = (vis_w, vis_h);
        let mon = mi_pantalla() / ppp;
        let f = self
            .franja
            .map(|r| Rect::from_min_max(r.min / ppp, r.max / ppp))
            .unwrap_or(Rect::from_min_size(pos2(60.0, 0.0), vec2(96.0, 1080.0)));
        let ancla = match panel {
            Panel::Rapido => self.ancla_bandeja,
            Panel::Calendario => self.ancla_reloj,
        };
        let margen = 12.0;
        let y_vis = (ancla.y + 36.0 - vis_h).min(mon.bottom() - vis_h - margen).max(mon.top() + margen);
        let x_vis = (ancla.x + 40.0 - vis_w).min(mon.right() - vis_w - margen).max(mon.left() + margen);
        let pos = match self.borde {
            Borde::Izquierda => pos2(f.right() + 6.0, y_vis),
            Borde::Derecha => pos2(f.left() - 6.0 - ix, y_vis),
            Borde::Abajo => pos2(x_vis, f.top() - 6.0 - iy),
            Borde::Arriba => pos2(x_vis, f.bottom() + 6.0),
        };
        if self.brillo_ui.is_none() && panel == Panel::Rapido {
            self.brillo_ui = self.brillo.lock().ok().and_then(|g| *g);
        }

        let mut cerrar = false;
        let id = match panel {
            Panel::Rapido => "panel-rapido",
            Panel::Calendario => "panel-calendario",
        };
        let titulo = format!("PersonalizadorBarra {id}");
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of(id),
            egui::ViewportBuilder::default()
                .with_title(titulo.clone())
                .with_inner_size([ix, iy])
                .with_position(pos)
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_taskbar(false)
                .with_resizable(false),
            |ctx, _clase| {
                match tiene_foco(&titulo) {
                    true => self.panel_foco = true,
                    false if self.panel_foco => cerrar = true,
                    _ => {}
                }
                if ctx.input(|i| i.viewport().close_requested() || i.key_pressed(egui::Key::Escape)) {
                    cerrar = true;
                }
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    let r = ui.max_rect();
                    vidrio_con(ui.painter(), r, 20, false);
                    let dentro = r.shrink(18.0);
                    let mut ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(dentro)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    let ui = &mut ui;
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    match panel {
                        Panel::Rapido => self.contenido_rapido(ui, &mut cerrar),
                        Panel::Calendario => self.contenido_calendario(ui, &mut cerrar),
                    }
                });
                // La ventana es rectangular: se recorta con esquinas redondeadas.
                if !self.panel_recortado {
                    self.panel_recortado = vestir_panel(&titulo, ix * ppp, iy * ppp, 20.0 * ppp);
                }
                ctx.request_repaint_after(Duration::from_millis(500));
            },
        );
        if cerrar {
            self.panel_cierre = Some((panel, Instant::now()));
            self.panel = None;
        }
    }

    fn contenido_rapido(&mut self, ui: &mut egui::Ui, cerrar: &mut bool) {
        let st = self.sistema.clone();
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Ajustes rápidos").font(FontId::proportional(19.0)).color(TEXTO));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if boton_cerrar(ui) {
                    *cerrar = true;
                }
            });
        });
        let ancho = (ui.available_width() - 10.0) / 2.0;
        let mut abrir: Option<&str> = None;
        ui.horizontal(|ui| {
            let (r, rc) = ficha(
                ui,
                ancho,
                "Wi-Fi",
                &match (&st.ssid, st.wifi) {
                    (Some(n), _) => n.clone(),
                    (None, Some(_)) => "Conectado".to_string(),
                    _ => "Sin conexión".to_string(),
                },
                st.wifi.is_some(),
            );
            let tono = if st.wifi.is_some() { acento() } else { TENUE };
            icono_wifi(ui.painter(), pos2(rc.right() - 26.0, rc.center().y), st.wifi, st.hay_wifi, tono);
            if r.clicked() {
                abrir = Some("ms-settings:network-wifi");
            }
            let (r, _) = ficha(ui, ancho, "Bluetooth", "Abrir ajustes", false);
            if r.clicked() {
                abrir = Some("ms-settings:bluetooth");
            }
        });
        ui.horizontal(|ui| {
            let (r, _) = ficha(ui, ancho, "Modo avión", "Abrir ajustes", false);
            if r.clicked() {
                abrir = Some("ms-settings:network-airplanemode");
            }
            let (r, _) = ficha(ui, ancho, "Luz nocturna", "Abrir ajustes", false);
            if r.clicked() {
                abrir = Some("ms-settings:nightlight");
            }
        });
        ui.horizontal(|ui| {
            let (r, _) = ficha(ui, ancho, "Accesibilidad", "Abrir ajustes", false);
            if r.clicked() {
                abrir = Some("ms-settings:easeofaccess");
            }
            let (r, _) = ficha(ui, ancho, "Pantalla", "Abrir ajustes", false);
            if r.clicked() {
                abrir = Some("ms-settings:display");
            }
        });
        ui.add_space(6.0);

        // Brillo
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Brillo").font(FontId::proportional(13.0)).color(TENUE));
            if let Some(b) = self.brillo_ui {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} %", (b * 100.0).round() as i32))
                            .font(FontId::proportional(13.0))
                            .color(TENUE),
                    );
                });
            }
        });
        match self.brillo_ui {
            Some(mut b) => {
                let (cambio, suelto) = deslizador(ui, &mut b, ui.available_width());
                if cambio {
                    self.brillo_ui = Some(b);
                }
                if suelto {
                    let porcentaje = (b * 100.0).round() as u8;
                    std::thread::spawn(move || sistema::brillo_fijar(porcentaje));
                }
            }
            None => {
                ui.label(
                    egui::RichText::new("No disponible en esta pantalla")
                        .font(FontId::proportional(12.5))
                        .color(blanco(70)),
                );
            }
        }

        // Volumen
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Volumen").font(FontId::proportional(13.0)).color(TENUE));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{} %", (st.volumen * 100.0).round() as i32))
                        .font(FontId::proportional(13.0))
                        .color(TENUE),
                );
            });
        });
        ui.horizontal(|ui| {
            let (rc, resp) = ui.allocate_exact_size(vec2(34.0, 28.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rc, CornerRadius::same(9), blanco(20));
            }
            icono_volumen(ui.painter(), rc.center(), st.volumen, st.silencio, TEXTO);
            if resp.clicked() {
                sistema::alternar_silencio();
                self.vigia.ya();
            }
            let mut v = st.volumen;
            let (cambio, _) = deslizador(ui, &mut v, ui.available_width());
            if cambio {
                sistema::fijar_volumen(v);
                self.sistema.volumen = v;
                self.sistema.silencio = false;
            }
        });

        // Pie: batería y ajustes
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if let Some(b) = st.bateria {
                let (rc, _) = ui.allocate_exact_size(vec2(34.0, 28.0), Sense::hover());
                icono_bateria(ui.painter(), rc.center(), b, st.cargando, TEXTO);
                ui.label(
                    egui::RichText::new(format!("{} %{}", b, if st.cargando { " · cargando" } else { "" }))
                        .font(FontId::proportional(13.5))
                        .color(TEXTO),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pildora(ui, "Ajustes de Windows", None).clicked() {
                    abrir = Some("ms-settings:");
                }
            });
        });
        if let Some(uri) = abrir {
            sistema::abrir_ajustes(uri);
            *cerrar = true;
        }
    }

    fn contenido_calendario(&mut self, ui: &mut egui::Ui, cerrar: &mut bool) {
        let t = unsafe { GetLocalTime() };
        let hoy = (t.wYear as i32, t.wMonth as u32, t.wDay as u32);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                ui.label(
                    egui::RichText::new(format!("{:02}:{:02}", t.wHour, t.wMinute))
                        .font(FontId::proportional(34.0))
                        .color(TEXTO),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "{}, {} de {}",
                        DIAS_LARGO[(t.wDayOfWeek as usize).min(6)],
                        t.wDay,
                        MESES_LARGO[(t.wMonth.max(1) as usize - 1).min(11)]
                    ))
                    .font(FontId::proportional(14.0))
                    .color(TENUE),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                if boton_cerrar(ui) {
                    *cerrar = true;
                }
            });
        });
        ui.add_space(4.0);

        // Mes y navegación
        let (a, m) = self.mes;
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(format!("{} de {}", MESES_LARGO[(m - 1) as usize], a))
                    .font(FontId::proportional(15.5))
                    .color(TEXTO),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let flecha = |ui: &mut egui::Ui, abajo: bool| -> bool {
                    let (rc, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rc, CornerRadius::same(9), blanco(22));
                    }
                    let c = rc.center();
                    let d = if abajo { 1.0 } else { -1.0 };
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![c + vec2(-4.5, -2.5 * d), c + vec2(4.5, -2.5 * d), c + vec2(0.0, 3.0 * d)],
                        TEXTO,
                        Stroke::NONE,
                    ));
                    resp.clicked()
                };
                if flecha(ui, true) {
                    self.mes = if m == 12 { (a + 1, 1) } else { (a, m + 1) };
                }
                if flecha(ui, false) {
                    self.mes = if m == 1 { (a - 1, 12) } else { (a, m - 1) };
                }
                if pildora(ui, "Hoy", None).clicked() {
                    self.mes = (hoy.0, hoy.1);
                }
            });
        });

        // Cuadrícula
        let ancho_col = ui.available_width() / 7.0;
        let (rc, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        for (k, d) in DIAS_CORTO.iter().enumerate() {
            ui.painter().text(
                pos2(rc.left() + ancho_col * (k as f32 + 0.5), rc.center().y),
                egui::Align2::CENTER_CENTER,
                d,
                FontId::proportional(11.5),
                TENUE,
            );
        }
        let (a, m) = self.mes;
        let primero = dia_semana(a, m, 1) as i32;
        let dm = dias_del_mes(a, m) as i32;
        let (ap, mp) = if m == 1 { (a - 1, 12) } else { (a, m - 1) };
        let dp = dias_del_mes(ap, mp) as i32;
        ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
        let mut ir_a: Option<(i32, u32)> = None;
        for fila in 0..6 {
            let (rc, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
            for col in 0..7 {
                let k = fila * 7 + col;
                let d = k - primero + 1;
                let (num, otro, destino) = if d < 1 {
                    (dp + d, true, (ap, mp))
                } else if d > dm {
                    (d - dm, true, if m == 12 { (a + 1, 1) } else { (a, m + 1) })
                } else {
                    (d, false, (a, m))
                };
                let celda = Rect::from_center_size(
                    pos2(rc.left() + ancho_col * (col as f32 + 0.5), rc.center().y),
                    vec2(ancho_col, 38.0),
                );
                let resp = ui.interact(celda, Id::new(("dia", fila, col)), Sense::click());
                let es_hoy = !otro && (a, m, num as u32) == hoy;
                let c = celda.center();
                let p = ui.painter();
                if es_hoy {
                    p.circle_filled(c, 16.0, acento());
                } else if resp.hovered() {
                    p.circle_filled(c, 16.0, blanco(20));
                }
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    num.to_string(),
                    FontId::proportional(14.5),
                    if es_hoy {
                        Color32::from_rgb(10, 14, 24)
                    } else if otro {
                        blanco(70)
                    } else {
                        TEXTO
                    },
                );
                if resp.clicked() && otro {
                    ir_a = Some(destino);
                }
            }
        }
        if let Some((a2, m2)) = ir_a {
            self.mes = (a2, m2);
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pildora(ui, "Notificaciones de Windows", None).clicked() {
                    tecla_windows(Some(0x4E)); // Win+N
                    *cerrar = true;
                }
            });
        });
    }
}

impl Drop for Barra {
    fn drop(&mut self) {
        escritorio::salir();
        barra_de_windows(true);
        iconos_escritorio(true);
        if let Some(c) = self.cristal.take() {
            unsafe {
                let _ = DestroyWindow(hwnd(c));
            }
        }
        if let Some(h) = self.hwnd {
            liberar_reserva(hwnd(h));
        }
    }
}

fn largo_reposo(huecos: usize) -> f32 {
    let n = huecos.max(1) as f32;
    n * BASE + (n - 1.0) * HUECO + 2.0 * MARGEN + GRIP + cola() + 2.0 * PAD
}

const MESES: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

fn hora_y_fecha() -> (String, String) {
    let t = unsafe { GetLocalTime() };
    (
        format!("{:02}:{:02}", t.wHour, t.wMinute),
        format!("{} {}", t.wDay, MESES[(t.wMonth.max(1) as usize - 1).min(11)]),
    )
}

/// Distancia del cursor al panel, hacia fuera de su borde, y a lo largo desde el centro de la barra.
fn desde_el_borde(borde: Borde, r: Rect, p: egui::Pos2) -> (f32, f32) {
    match borde {
        Borde::Abajo => (r.bottom() - PAD - p.y, p.x - r.center().x),
        Borde::Izquierda => (p.x - r.left() - PAD, p.y - r.center().y),
        Borde::Derecha => (r.right() - PAD - p.x, p.y - r.center().y),
        Borde::Arriba => (p.y - r.top() - PAD, p.x - r.center().x),
    }
}

impl eframe::App for Barra {
    fn clear_color(&self, _v: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &Context, _f: &mut eframe::Frame) {
        // Alt+F4 y similares no cierran la barra: no es un programa más.
        if ctx.input(|i| i.viewport().close_requested()) && !self.saliendo {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        // El zoom se aplica cuando ya se conoce la escala real de la pantalla.
        if !self.zoom_aplicado && ctx.input(|i| i.viewport().native_pixels_per_point.is_some()) {
            ctx.set_zoom_factor(self.zoom);
            self.zoom_aplicado = true;
            // Al volver de aquí la ventana se enseña, y aún le faltan el tamaño, el sitio y el recorte.
            self.tapada = mi_ventana().is_some_and(|h| tapar(h, true)).then(Instant::now);
            PREPARANDO.store(self.tapada.is_some(), std::sync::atomic::Ordering::Relaxed);
            ctx.request_repaint();
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        // Explorer vuelve a enseñar su barra al cambiar el espacio reservado: se oculta al instante.
        barra_de_windows(false);
        // La barra se atenúa mientras se arrastra y aparece con suavidad al colocarse.
        let obj_op = if self.mover { 0.4 } else { 1.0 };
        self.opacidad += (obj_op - self.opacidad) * (1.0 - (-dt * 14.0).exp());
        if (self.opacidad - obj_op).abs() < 0.01 {
            self.opacidad = obj_op;
        } else {
            ctx.request_repaint();
        }
        let ppp = ctx.pixels_per_point();
        // Dónde está de verdad su pantalla, en puntos (egui lo informa con un cuadro de retraso).
        let pantalla = pantallas::mia();
        let monitor = rect_de(pantalla) / ppp;
        if self.pantalla != Some(pantalla) {
            // Ha pasado a otra: se tapa hasta que tenga allí su tamaño y su sitio, como al arrancar.
            if self.pantalla.replace(pantalla).is_some() && self.tapada.is_none() {
                self.tapada = self.hwnd.is_some_and(|h| tapar(hwnd(h), true)).then(Instant::now);
                (self.region, self.asentada, self.desenfoque, self.reservado) = (None, None, None, None);
                if let Some(c) = self.cristal {
                    unsafe {
                        let _ = ShowWindow(hwnd(c), SW_HIDE);
                    }
                }
            }
        }

        // Qué hay abierto, wifi, volumen, batería e idioma: lo mira el vigía.
        if let Some((v, e)) = self.vigia.tomar() {
            self.ventanas = v;
            self.sistema = e;
        }
        if self.ultimo_escaneo.elapsed().as_millis() > 400 {
            self.ultimo_escaneo = Instant::now();
            pantallas::actualizar();
            // Cambios hechos desde la ventana de configuración.
            let de = std::fs::metadata(archivo_ajustes()).and_then(|m| m.modified()).ok();
            if de != self.ajustes_de && !self.asa && self.redim.is_none() {
                self.ajustes_de = de;
                let a = cargar_ajustes();
                pantallas::elegir(&a.pantalla);
                self.borde = a.borde;
                self.zoom = a.zoom;
                self.ambiente = a.ambiente;
                self.boton_lanzador = a.boton_lanzador;
                self.atajo = a.atajo;
                lanzador::cambiar_atajo(a.atajo, a.boton_lanzador);
                self.nueva.permitir(a.actualizar);
            }
            // Al actualizarse la barra se cierra un momento: se espera a que nadie use el equipo.
            if self.nueva.hay() && sin_nadie() && !ambiente::pantalla_completa() && self.menu_abierto.is_none() && self.panel.is_none() && self.ayudante.is_none() {
                self.nueva.poner();
            }
        }

        if self.ultimo_sistema.elapsed().as_millis() > 1200 {
            self.ultimo_sistema = Instant::now();
            let t = transparencia_del_sistema();
            if t != self.transparencia {
                self.transparencia = t;
                DESENFOQUE_REAL.store(t, std::sync::atomic::Ordering::Relaxed);
                self.desenfoque = None;
                if !t {
                    if let Some(c) = self.cristal {
                        unsafe {
                            let _ = ShowWindow(hwnd(c), SW_HIDE);
                        }
                    }
                }
            }
        }

        // Archivos soltados encima: se añaden.
        let soltados: Vec<PathBuf> = ctx.input(|i| {
            i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect()
        });
        for p in soltados {
            self.anadir(p);
        }

        let huecos = self.huecos();
        let n = huecos.len();
        let borde = self.borde;
        let vertical = matches!(borde, Borde::Izquierda | Borde::Derecha);
        let puntero = ctx.input(|i| i.pointer.hover_pos());
        let menu = ctx.memory(|m| m.any_popup_open()) || self.asa;

        // Que la barra nunca se salga de la pantalla: si no cabe (zoom alto, borde lateral o
        // muchas apps), se reduce el zoom que se usa, sin tocar el que el usuario eligió.
        let nativo = ppp / ctx.zoom_factor();
        let zoom_ef;
        {
            let m = mi_pantalla();
            let eje = if vertical { m.height() } else { m.width() };
            let largo_pt = largo_reposo(n) - 2.0 * PAD;
            let cabe = eje * 0.95 / (largo_pt * nativo);
            let z = self.zoom.min(cabe).clamp(0.35, ZOOM_MAX);
            zoom_ef = z;
            if (ctx.zoom_factor() - z).abs() > 0.004 {
                ctx.set_zoom_factor(z);
            }
        }

        // Iconos que faltan: al momento la copia de la última vez, y Windows da el bueno aparte.
        for h in &huecos {
            if h.tipo == Tipo::App && !h.ruta.is_empty() && !self.tex.contains_key(&h.ruta) {
                let t = iconos::copia(&h.ruta).map(|i| textura(ctx, &h.ruta, iconos::LADO, &i));
                self.tex.insert(h.ruta.clone(), t);
                self.cargador.pedir(&h.ruta, iconos::LADO);
                let ya = std::time::Instant::now();
                for ms in [500, 3000, 15000] {
                    self.repaso.push((ya + Duration::from_millis(ms), h.ruta.clone()));
                }
            }
        }
        for (ruta, lado, i) in self.cargador.listos() {
            let t = Some(textura(ctx, &ruta, lado, &i));
            self.tex.insert(ruta, t);
        }
        for (ruta, i) in self.ayudante.iter().flat_map(|a| a.listos()) {
            let t = Some(textura(ctx, &ruta, i.width() as i32, &i));
            self.cand_tex.insert(ruta, t);
        }
        // Al cambiar un icono en el Personalizador, la barra lo sigue sin reiniciarse.
        if self.iconos_vistos.0.elapsed().as_secs() >= 2 {
            let m = iconos::marca();
            if m != self.iconos_vistos.1 {
                iconos::recargar();
                self.cand_tex.clear();
                let ya = std::time::Instant::now();
                self.repaso.extend(self.tex.keys().map(|r| (ya, r.clone())));
            }
            self.iconos_vistos = (std::time::Instant::now(), m);
        }
        if let Some(i) = self.repaso.iter().position(|r| r.0 <= std::time::Instant::now()) {
            let (_, ruta) = self.repaso.swap_remove(i);
            self.cargador.pedir(&ruta, iconos::LADO);
        }

        // ---- tamaño y sitio de la ventana: justa en reposo, mayor mientras se usa
        let moviendo = huecos.iter().any(|h| {
            self.escala.get(&h.clave).is_some_and(|s| *s > 1.01)
        });
        let reposo = largo_reposo(n);
        let panel = BASE + 2.0 * MARGEN;
        // Solo cuenta el ratón sobre lo que se ve. El sitio de la etiqueta y del saltito también es de la ventana: si
        // contara, al salir despacio la barra seguiría grande y taparía los clics de lo que tiene al lado.
        let max_esc = huecos.iter().filter_map(|h| self.escala.get(&h.clave)).fold(1.0f32, |a, b| a.max(*b));
        let alcance_icono = panel.max(MARGEN + BASE * max_esc) + 1.0;
        let (encima, asomado) = puntero.map_or((false, false), |p| {
            let (cruz, desvio) = desde_el_borde(borde, ctx.screen_rect(), p);
            let a_lo_largo = desvio.abs() <= reposo / 2.0;
            ((a_lo_largo && cruz <= panel) || ctx.input(|i| i.pointer.any_down()), a_lo_largo && cruz <= alcance_icono)
        });
        let saltando = huecos.iter().any(|h| self.rebote.contains_key(&h.clave));
        let holgada = encima || menu || saltando || self.arrastre.is_some();
        let grande = holgada || asomado || moviendo;
        let quieta = panel + 2.0 * PAD;
        let (largo, grosor) = if holgada {
            (
                reposo + BASE * (ESCALA_MAX - 1.0) * 3.0 + if menu { MENU_LIBRE } else { 0.0 },
                BASE * ESCALA_MAX + 2.0 * MARGEN + 2.0 * PAD + ARRIBA_LIBRE + if menu { MENU_LIBRE } else { 0.0 },
            )
        } else if grande {
            // Lo justo para el icono ampliado.
            (reposo, quieta.max(PAD + MARGEN + BASE * ESCALA_MAX + 4.0))
        } else {
            (reposo, quieta)
        };
        // La ventana tiene siempre el tamaño máximo y recorre todo el borde: así no se mueve ni parpadea, tampoco
        // cuando se abre un programa y la barra crece. Lo que se ve y se puede pulsar lo limita una región.
        let libre = if vertical { LADO_LIBRE } else { ARRIBA_LIBRE };
        let grosor_max = BASE * ESCALA_MAX + 2.0 * MARGEN + 2.0 * PAD + libre + MENU_LIBRE;
        // Siempre del tamaño que tendría con el zoom máximo, en píxeles: al cambiar el zoom la
        // ventana no se redimensiona (eso era lo que hacía parpadear).
        let grosor_max = grosor_max * (ZOOM_MAX / ctx.zoom_factor());
        let nueva = if vertical { vec2(grosor_max, monitor.height()) } else { vec2(monitor.width(), grosor_max) };

        // Reservar el borde (cuando la ventana ya existe).
        if self.hwnd.is_none() {
            self.hwnd = mi_ventana().map(|h| h.0 as isize);
        }
        if let Some(h) = self.hwnd {
            estilo_de_sistema(hwnd(h), true);
            self.vigia.barra(h);
        }
        // Explorer acaba de aparecer (al encender) o se ha reiniciado: hay que volver a reservar.
        // Reservar el borde tarda y mueve las ventanas: al arrancar, primero se enseña la barra.
        let tray = if self.tapada.is_some() { 0 } else { bandeja_de_windows() };
        if tray != self.tray {
            self.tray = tray;
            self.tray_desde = Instant::now();
            self.reservado = None;
            if tray != 0 {
                vigilar_barra_de_windows(15_000);
                modo::autoocultar(true);
            }
        }
        if self.reserva_vista.elapsed().as_secs() >= 4 {
            self.reserva_vista = Instant::now();
            if let Some((b, g)) = self.reservado {
                if self.redim.is_none() && !self.asa && !reserva_vigente(b, g) {
                    self.reservado = None;
                }
            }
        }
        let grosor_reserva = ((panel + 2.0 * SEPARACION) * nativo * zoom_ef).round() as i32;
        let en_pixeles = |r: RECT| {
            Rect::from_min_max(pos2(r.left as f32, r.top as f32), pos2(r.right as f32, r.bottom as f32))
        };
        if self.tapada.is_some() {
            self.franja = Some(en_pixeles(franja_de(borde, grosor_reserva, pantalla)));
        }
        if let Some(h) = self.hwnd {
            if self.tray != 0 && self.reservado != Some((borde, grosor_reserva)) && self.redim.is_none() {
                let nueva_reserva = self.reservado.is_none();
                if !nueva_reserva {
                    vigilar_barra_de_windows(1500);
                }
                // Windows recoloca los iconos del escritorio: se repone el orden que tenían.
                escritorio::antes();
                if let Some(rc) = reservar(hwnd(h), nueva_reserva, borde, grosor_reserva, pantalla) {
                    self.franja = Some(en_pixeles(rc));
                    self.asentada.get_or_insert_with(Instant::now);
                    self.reservado = Some((borde, grosor_reserva));
                    escritorio::despues(nueva_reserva);
                }
            }
        }
        let f = self.franja.map(|r| Rect::from_min_max(r.min / ppp, r.max / ppp)).unwrap_or_else(|| {
            let a = area_trabajo(ppp);
            match borde {
                Borde::Izquierda => Rect::from_min_size(a.min, vec2(panel + 2.0 * SEPARACION, a.height())),
                Borde::Derecha => Rect::from_min_max(pos2(a.right() - panel - 2.0 * SEPARACION, a.top()), a.max),
                Borde::Abajo => Rect::from_min_max(pos2(a.left(), a.bottom() - panel - 2.0 * SEPARACION), a.max),
                Borde::Arriba => Rect::from_min_size(a.min, vec2(a.width(), panel + 2.0 * SEPARACION)),
            }
        });
        let pos = match borde {
            Borde::Abajo => pos2(f.center().x - nueva.x / 2.0, f.bottom() - SEPARACION - panel - PAD),
            Borde::Izquierda => pos2(f.left() + SEPARACION - PAD, f.center().y - nueva.y / 2.0),
            Borde::Derecha => pos2(f.right() - SEPARACION - panel - PAD, f.center().y - nueva.y / 2.0),
            Borde::Arriba => pos2(f.center().x - nueva.x / 2.0, f.top() + SEPARACION - PAD),
        };
        // Abajo: la ventana crece hacia arriba, así que se ancla por su borde inferior.
        let pos = if borde == Borde::Abajo {
            pos2(pos.x, f.bottom() - SEPARACION + PAD - nueva.y)
        } else if borde == Borde::Derecha {
            pos2(f.right() - SEPARACION + PAD - nueva.x, pos.y)
        } else {
            pos
        };
        if (nueva - self.ventana).abs().max_elem() > 0.5 || (pos - self.posicion).abs().max_elem() > 0.5 {
            self.ventana = nueva;
            self.posicion = pos;
            match self.hwnd {
                Some(h) => unsafe {
                    // Directo a Windows: así nada la recoloca dentro del área de trabajo.
                    let _ = SetWindowPos(
                        hwnd(h),
                        None,
                        (pos.x * ppp).round() as i32,
                        (pos.y * ppp).round() as i32,
                        (nueva.x * ppp).round() as i32,
                        (nueva.y * ppp).round() as i32,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                },
                None => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(nueva));
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                }
            }
        }

        // Si Windows (o winit) la dejó en otro sitio, se vuelve a colocar donde toca.
        if let Some(h) = self.hwnd {
            unsafe {
                use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
                let mut r = RECT::default();
                if GetWindowRect(hwnd(h), &mut r).is_ok() {
                    let (px, py) = ((pos.x * ppp).round() as i32, (pos.y * ppp).round() as i32);
                    let (pw, ph) = ((nueva.x * ppp).round() as i32, (nueva.y * ppp).round() as i32);
                    if (r.left - px).abs() > 1
                        || (r.top - py).abs() > 1
                        || (r.right - r.left - pw).abs() > 1
                        || (r.bottom - r.top - ph).abs() > 1
                    {
                        let _ = SetWindowPos(hwnd(h), None, px, py, pw, ph, SWP_NOZORDER | SWP_NOACTIVATE);
                    }
                }
            }
        }

        // Fondo adaptable, detrás de la barra.
        if let (Some(h), Some(fr), None) = (self.hwnd, self.franja, self.tapada) {
            let medio = (reposo - 2.0 * PAD) * ppp / 2.0;
            let c = if vertical { fr.height() / 2.0 } else { fr.width() / 2.0 };
            ambiente::poner(ambiente::Escena {
                franja: (fr.left() as i32, fr.top() as i32, fr.right() as i32, fr.bottom() as i32),
                borde,
                barra: h,
                tramo: ((c - medio) as i32, (c + medio) as i32),
                activo: self.ambiente,
            });
            let ahora = (ambiente::luz(), ambiente::presencia());
            if (ahora.0 - self.luz_vista.0).abs() + (ahora.1 - self.luz_vista.1).abs() > 0.01 {
                self.luz_vista = ahora;
                ctx.request_repaint();
            }
        }

        let mut accion: Option<Accion> = None;
        let mut menu_nuevo: Option<Vec<menu::Nodo>> = None;
        let mut panel_vista: Option<Rect> = None;
        let mut region_vista: Option<(Rect, Option<Rect>)> = None;
        let mut icono_sobre: Option<(usize, Rect)> = None;
        let mut pulsado: Option<(usize, Rect)> = None;
        let (hora, fecha) = hora_y_fecha();

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                ui.set_opacity(self.opacidad);
                let r = ui.max_rect();
                // `a` = posición a lo largo de la barra; `c` = distancia hacia fuera desde el panel.
                let punto = |a: f32, c: f32| -> egui::Pos2 {
                    match borde {
                        Borde::Abajo => pos2(a, r.bottom() - PAD - c),
                        Borde::Izquierda => pos2(r.left() + PAD + c, a),
                        Borde::Derecha => pos2(r.right() - PAD - c, a),
                        Borde::Arriba => pos2(a, r.top() + PAD + c),
                    }
                };
                let caja = |a0: f32, c0: f32, a1: f32, c1: f32| {
                    Rect::from_two_pos(punto(a0, c0), punto(a1, c1))
                };
                let cx = if vertical { r.center().y } else { r.center().x };
                let a_lo_largo = |p: egui::Pos2| if vertical { p.y } else { p.x };

                // Centros en reposo de los iconos: el cursor se compara con estos.
                let cola = cola(); // divisor + bandeja + divisor + reloj
                let total_reposo = n as f32 * BASE + (n as f32 - 1.0) * HUECO + cola;
                let inicio = cx - total_reposo / 2.0 + GRIP / 2.0;
                let centro = |i: usize| inicio + i as f32 * (BASE + HUECO) + BASE / 2.0;

                // Distancia del cursor hacia fuera desde el borde del panel: solo se amplía
                // cuando está sobre la barra, no sobre un menú o una etiqueta.
                let sobre_barra = puntero.filter(|p| {
                    let cruz = desde_el_borde(borde, r, *p).0;
                    let largo = a_lo_largo(*p);
                    !self.asa
                        && self.arrastre.is_none()
                        && cruz >= -2.0
                        && cruz <= alcance_icono
                        && largo >= inicio - MARGEN - GRIP
                        && largo <= inicio + total_reposo + MARGEN
                });
                self.anima = false;
                for (i, h) in huecos.iter().enumerate() {
                    let objetivo = match sobre_barra {
                        Some(p) => {
                            let d = (a_lo_largo(p) - centro(i)).abs();
                            1.0 + (ESCALA_MAX - 1.0) * (-(d / ALCANCE).powi(2)).exp()
                        }
                        None if self.asa => 1.0,
                        None if menu => *self.escala.get(&h.clave).unwrap_or(&1.0),
                        None => 1.0,
                    };
                    let e = self.escala.entry(h.clave.clone()).or_insert(1.0);
                    *e += (objetivo - *e) * (1.0 - (-dt * 18.0).exp());
                    if (*e - 1.0).abs() < 0.004 && objetivo == 1.0 {
                        *e = 1.0;
                    }
                    self.anima |= (objetivo - *e).abs() > 0.002;
                    if let Some(t) = self.rebote.get_mut(&h.clave) {
                        *t += dt;
                        if *t > 0.7 {
                            self.rebote.remove(&h.clave);
                        }
                    }
                }

                let escalas: Vec<f32> =
                    huecos.iter().map(|h| *self.escala.get(&h.clave).unwrap_or(&1.0)).collect();
                // Al ampliarse los iconos, los huecos se aprietan: la barra no crece y sus
                // extremos (con el asa) se quedan quietos.
                let extra_n: f32 = escalas.iter().map(|s| BASE * (s - 1.0)).sum();
                let hueco_v = if n > 1 { (HUECO - extra_n / (n as f32 - 1.0)).max(1.0) } else { HUECO };
                let ancho_iconos: f32 =
                    escalas.iter().map(|s| BASE * s).sum::<f32>() + (n as f32 - 1.0) * hueco_v;
                let ancho_total = ancho_iconos + cola;
                let x0 = cx - ancho_total / 2.0 + GRIP / 2.0;

                // ---- panel de vidrio
                let panel_rect = caja(x0 - MARGEN - GRIP, 0.0, x0 + ancho_total + MARGEN, panel);
                vidrio(ui.painter(), panel_rect, RADIO);
                // Clic derecho en un hueco de la barra: como el de la barra de Windows.
                let resp_fondo = ui.interact(panel_rect, Id::new("fondo"), Sense::click());
                if resp_fondo.secondary_clicked() {
                    let mut v = vec![
                        menu::orden("Administrador de tareas", Accion::Tareas),
                        menu::orden("Mostrar el escritorio", Accion::Escritorio),
                        menu::Nodo::Raya,
                        menu::orden("Añadir una app…", Accion::Mas),
                        menu_mover(borde),
                        menu::orden("Configuración de la barra de tareas", Accion::Configurar),
                    ];
                    v.splice(4..4, menu_programas());
                    menu_nuevo = Some(v);
                }
                panel_vista = Some(panel_rect);

                // ---- asa de puntitos (centro del extremo): arrastrar para llevar la barra a otro borde
                let zona_asa = caja(x0 - MARGEN - GRIP, 0.0, x0 - 2.0, panel);
                let resp_asa = ui.interact(zona_asa, Id::new("asa"), Sense::click_and_drag());
                // ---- borde del otro extremo: arrastrar para agrandar o achicar toda la barra
                let extremo = x0 + ancho_total + MARGEN;
                let zona_redim = caja(extremo - 16.0, 0.0, extremo, panel);
                let resp_redim = ui.interact(zona_redim, Id::new("redim"), Sense::click_and_drag());
                {
                    let activa = resp_asa.hovered() || self.mover;
                    if activa {
                        ui.painter().rect_filled(
                            zona_asa.shrink2(vec2(if vertical { 4.0 } else { 3.0 }, if vertical { 3.0 } else { 4.0 })),
                            CornerRadius::same(8),
                            blanco(13),
                        );
                    }
                    let tono = if activa { blanco(205) } else { blanco(84) };
                    let a_c = x0 - (MARGEN + GRIP + 2.0) / 2.0;
                    for k in 0..3 {
                        let c = punto(a_c, panel / 2.0 + (k as f32 - 1.0) * 6.5);
                        ui.painter().circle_filled(c, 1.6, tono);
                    }
                    if self.mover {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    } else if resp_asa.hovered() && self.redim.is_none() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                    let activa = (resp_redim.hovered() && !self.mover) || self.redim.is_some();
                    if activa {
                        ui.painter().line_segment(
                            [punto(extremo - 5.0, panel / 2.0 - 11.0), punto(extremo - 5.0, panel / 2.0 + 11.0)],
                            Stroke::new(2.6f32, blanco(170)),
                        );
                        ui.ctx().set_cursor_icon(if vertical {
                            egui::CursorIcon::ResizeVertical
                        } else {
                            egui::CursorIcon::ResizeHorizontal
                        });
                    }
                }
                if resp_asa.drag_started() {
                    self.mover = true;
                    self.destino = borde;
                    self.destino_en = pantallas::Pantalla { marco: pantalla, ..Default::default() };
                    self.asa = true;
                }
                if resp_redim.drag_started() && !self.mover {
                    let (px, py) = cursor_en_pantalla();
                    let m = rect_de(pantalla).center();
                    let (eje, centro) = if vertical { (py, m.y) } else { (px, m.x) };
                    self.redim = Some((self.zoom, (eje - centro).abs().max(60.0)));
                    self.asa = true;
                }
                if self.asa {
                    // Windows dice si el botón sigue pulsado: así se detecta el final aunque la
                    // ventana ya no reciba el ratón.
                    let pulsado = unsafe {
                        (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(
                            windows::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON.0 as i32,
                        ) as u16)
                            & 0x8000
                            != 0
                    };
                    let (px, py) = cursor_en_pantalla();
                    if !pulsado {
                        if self.mover && self.destino_en.marco != pantalla {
                            accion = Some(Accion::Sitio(self.destino, self.destino_en.clave.clone()));
                        } else if self.mover && self.destino != borde {
                            accion = Some(Accion::Borde(self.destino));
                        }
                        if let Some(g) = self.guia {
                            unsafe {
                                let _ = ShowWindow(hwnd(g), SW_HIDE);
                            }
                        }
                        self.guia_en = None;
                        self.mover = false;
                        self.redim = None;
                        self.asa = false;
                        guardar_ajustes(self.destino_o(borde, &accion), self.zoom);
                    } else {
                        ui.ctx().request_repaint();
                        if self.mover {
                            self.destino_en = pantallas::en(px as i32, py as i32);
                            let en = self.destino_en.marco;
                            let m = rect_de(en);
                            let d = |b: Borde| match b {
                                Borde::Izquierda => px - m.left(),
                                Borde::Derecha => m.right() - px,
                                Borde::Arriba => py - m.top(),
                                Borde::Abajo => m.bottom() - py,
                            };
                            self.destino = [Borde::Izquierda, Borde::Derecha, Borde::Arriba, Borde::Abajo]
                                .into_iter()
                                .min_by(|a, b| d(*a).partial_cmp(&d(*b)).unwrap_or(std::cmp::Ordering::Equal))
                                .unwrap_or(borde);
                            // Guía translúcida en el borde de destino (la barra no se mueve hasta soltar).
                            if self.destino != borde || en != pantalla {
                                if self.guia.is_none() {
                                    self.guia = crear_guia();
                                }
                                if let (Some(g), true) = (self.guia, self.guia_en != Some((self.destino, en))) {
                                    // La otra pantalla puede tener otra escala.
                                    let ppp = pantallas::escala(en).map_or(ppp, |k| k * zoom_ef);
                                    let (w, h) = (m.width(), m.height());
                                    let largo = ((reposo - 2.0 * PAD) * ppp).min(
                                        0.95 * if matches!(self.destino, Borde::Izquierda | Borde::Derecha) { h } else { w },
                                    );
                                    let grueso = panel * ppp;
                                    let sep = SEPARACION * ppp;
                                    let (x0g, y0g) = match self.destino {
                                        Borde::Izquierda => (sep, h / 2.0 - largo / 2.0),
                                        Borde::Derecha => (w - sep - grueso, h / 2.0 - largo / 2.0),
                                        Borde::Arriba => (w / 2.0 - largo / 2.0, sep),
                                        Borde::Abajo => (w / 2.0 - largo / 2.0, h - sep - grueso),
                                    };
                                    let (x0g, y0g) = (x0g + m.left(), y0g + m.top());
                                    let (gw, gh) = if matches!(self.destino, Borde::Izquierda | Borde::Derecha) {
                                        (grueso, largo)
                                    } else {
                                        (largo, grueso)
                                    };
                                    mover_cristal(
                                        g,
                                        HWND_TOPMOST,
                                        (x0g as i32, y0g as i32, (x0g + gw) as i32, (y0g + gh) as i32),
                                        (RADIO as f32 * ppp) as i32,
                                    );
                                    self.guia_en = Some((self.destino, en));
                                }
                            } else if let Some(g) = self.guia {
                                if self.guia_en.is_some() {
                                    unsafe {
                                        let _ = ShowWindow(hwnd(g), SW_HIDE);
                                    }
                                    self.guia_en = None;
                                }
                            }
                        }
                        if let Some((z0, d0)) = self.redim {
                            let m = rect_de(pantalla).center();
                            let (eje, centro) = if vertical { (py, m.y) } else { (px, m.x) };
                            let z = ((z0 * (eje - centro).abs() / d0).clamp(ZOOM_MIN, ZOOM_MAX) * 100.0).round() / 100.0;
                            if (z - self.zoom).abs() > 0.004 {
                                self.zoom = z;
                            }
                        }
                    }
                }

                // ---- arrastrar un icono: los demás le hacen sitio
                if let Some((clave, agarre, donde)) = self.arrastre.clone() {
                    let i = huecos.iter().position(|h| h.clave == clave);
                    let sigue = ui.ctx().input(|i| i.pointer.primary_down());
                    match i {
                        Some(i) if sigue => {
                            let p = ui.ctx().input(|i| i.pointer.latest_pos()).map_or(donde, |p| a_lo_largo(p) - agarre);
                            let p = p.clamp(centro(1), centro(n - 2).max(centro(1)));
                            self.arrastre = Some((clave.clone(), agarre, p));
                            let j = (1..n - 1)
                                .min_by(|a, b| (centro(*a) - p).abs().total_cmp(&(centro(*b) - p).abs()))
                                .unwrap_or(i);
                            if j != i {
                                self.recolocar(&clave, &huecos[j].clave, j > i);
                            }
                        }
                        _ => {
                            if let Some(i) = i {
                                self.desvio.insert(clave, donde - centro(i));
                            }
                            self.arrastre = None;
                            self.guardar_orden();
                        }
                    }
                    ui.ctx().request_repaint();
                }
                // Si cambia el orden (no el número de iconos), cada uno se desliza a su nuevo sitio.
                let mismos = self.centros.len() == n;
                for (i, h) in huecos.iter().enumerate() {
                    let c = centro(i) - cx;
                    if let Some(previo) = self.centros.get(&h.clave).filter(|p| mismos && (**p - c).abs() > 1.0) {
                        *self.desvio.entry(h.clave.clone()).or_insert(0.0) += previo - c;
                    }
                }
                self.centros = huecos.iter().enumerate().map(|(i, h)| (h.clave.clone(), centro(i) - cx)).collect();
                self.desvio.retain(|_, d| {
                    *d *= (-dt * 16.0).exp();
                    d.abs() > 0.4
                });
                if !self.desvio.is_empty() {
                    ui.ctx().request_repaint();
                }

                // ---- iconos
                let mut x = x0;
                let mut etiqueta: Option<(usize, Rect)> = None;
                for (i, h) in huecos.iter().enumerate() {
                    let lado = BASE * escalas[i];
                    let salto = self
                        .rebote
                        .get(&h.clave)
                        .map(|t| (t * std::f32::consts::PI * 2.0 / 0.7).sin().max(0.0) * 14.0)
                        .unwrap_or(0.0);
                    let llevada = self.arrastre.as_ref().filter(|a| a.0 == h.clave).map(|a| a.2);
                    let salto = if llevada.is_some() { 6.0 } else { salto };
                    let x_dibujo = match llevada {
                        Some(c) => c - lado / 2.0,
                        None => x + self.desvio.get(&h.clave).copied().unwrap_or(0.0),
                    };
                    let rect = entero(caja(x_dibujo, MARGEN + salto, x_dibujo + lado, MARGEN + salto + lado));
                    let zona = caja(x_dibujo, 0.0, x_dibujo + lado, MARGEN + salto + lado);
                    let sentido = if h.tipo == Tipo::App { Sense::click_and_drag() } else { Sense::click() };
                    let resp = ui.interact(zona, Id::new(("hueco", &h.clave)), sentido);
                    if resp.drag_started_by(egui::PointerButton::Primary) {
                        if let Some(q) = ui.ctx().input(|i| i.pointer.press_origin()) {
                            let c = x_dibujo + lado / 2.0;
                            self.arrastre = Some((h.clave.clone(), a_lo_largo(q) - c, c));
                        }
                    }
                    // La que se arrastra se dibuja por encima de las demás.
                    let mut pintor = ui.painter().clone();
                    if llevada.is_some() {
                        pintor.set_layer_id(egui::LayerId::new(egui::Order::Foreground, Id::new("llevada")));
                    }
                    let p = &pintor;

                    if resp.hovered() {
                        p.rect_filled(rect.expand(lado * 0.1), CornerRadius::same(15), velo(46));
                    } else if h.activa {
                        p.rect_filled(rect.expand(lado * 0.07), CornerRadius::same(14), velo(28));
                    }
                    match h.tipo {
                        Tipo::Inicio => {
                            // Logotipo de cuatro cuadros, en el azul de acento.
                            let c = rect.center();
                            let m = lado * 0.17;
                            let g = lado * 0.035;
                            for (dx, dy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                                let q = Rect::from_center_size(
                                    c + vec2(dx * (m + g) / 2.0 * 1.0, dy * (m + g) / 2.0) * 1.0
                                        + vec2(dx * m / 2.0, dy * m / 2.0),
                                    vec2(m * 1.55, m * 1.55),
                                );
                                p.rect_filled(q, CornerRadius::same(2), acento());
                            }
                        }
                        Tipo::Mas => {
                            let c = rect.center();
                            let l = lado * 0.2;
                            let g = (lado * 0.05).max(2.0);
                            p.rect_filled(Rect::from_center_size(c, vec2(l * 2.0, g)), CornerRadius::same(1), TEXTO);
                            p.rect_filled(Rect::from_center_size(c, vec2(g, l * 2.0)), CornerRadius::same(1), TEXTO);
                        }
                        Tipo::App => match self.tex.get(&h.ruta).and_then(|t| t.as_ref()) {
                            Some(t) => {
                                p.image(
                                    t.id(),
                                    rect.translate(vec2(0.0, 2.0)),
                                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                    Color32::from_black_alpha(55),
                                );
                                p.image(
                                    t.id(),
                                    rect,
                                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            None => {
                                p.rect_filled(rect.shrink(lado * 0.08), CornerRadius::same(10), blanco(26));
                                p.text(
                                    rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    h.nombre.chars().next().unwrap_or('?').to_string(),
                                    FontId::proportional(lado * 0.45),
                                    TEXTO,
                                );
                            }
                        },
                    }

                    // Indicador de «abierta»: un punto, o una barrita si es la que está al frente.
                    if !h.ventanas.is_empty() {
                        let (a_c, largo_i) = ((x_dibujo + lado / 2.0), if h.activa { 14.0 } else { 5.0 });
                        let ind = caja(a_c - largo_i / 2.0, 4.5, a_c + largo_i / 2.0, 7.5);
                        ui.painter().rect_filled(
                            ind,
                            CornerRadius::same(2),
                            if h.activa { acento() } else { blanco(150) },
                        );
                    }

                    if resp.hovered() && self.arrastre.is_none() {
                        etiqueta = Some((i, rect));
                    }
                    if resp.clicked() {
                        pulsado = Some((i, rect));
                    }
                    // Con varias abiertas se elige cuál en las miniaturas.
                    if resp.clicked() && h.ventanas.len() < 2 {
                        accion = Some(match h.tipo {
                            Tipo::Inicio if self.boton_lanzador => Accion::Lanzador,
                            Tipo::Inicio => Accion::Inicio,
                            Tipo::Mas => Accion::Mas,
                            Tipo::App if !h.ventanas.is_empty() => Accion::Activar(i),
                            Tipo::App => Accion::Abrir(i),
                        });
                    }
                    if h.tipo == Tipo::Inicio {
                        if resp.secondary_clicked() {
                            menu_nuevo = Some(menu_inicio(self.boton_lanzador, self.atajo));
                        }
                    } else if resp.secondary_clicked() {
                        let mut v = vec![];
                        if h.tipo == Tipo::App {
                            v = self.menu_app(h);
                        } else {
                            v.push(menu::orden("Añadir una app…", Accion::Mas));
                            v.push(menu_mover(borde));
                            v.push(menu::orden("Configuración de la barra de tareas", Accion::Configurar));
                        }
                        menu_nuevo = Some(v);
                    }
                    x += lado + hueco_v;
                }

                // ---- divisor + bandeja + divisor + reloj
                let x_div = x - hueco_v + SEPARACION;
                ui.painter().line_segment(
                    [punto(x_div, MARGEN + 6.0), punto(x_div, panel - MARGEN - 6.0)],
                    Stroke::new(1.0f32, blanco(34)),
                );
                let x_ban = x_div + 1.0 + SEPARACION;
                let mut etiqueta_bandeja: Option<(String, Rect)> = None;
                {
                    let st = self.sistema.clone();
                    let medio = panel / 2.0;
                    // Cuatro huecos a lo largo: idioma, wifi, volumen, batería.
                    // Delante, los de los programas flotantes que estén puestos (4 y 5).
                    let mut largos = vec![(0usize, 27.0f32), (1, 23.0), (2, 23.0), (3, 27.0)];
                    for i in (0..2).rev().filter(|i| puesto(*i)) {
                        largos.insert(0, (4 + i, NOTA));
                    }
                    let mut a = x_ban;
                    for (k, largo_k) in largos.iter() {
                        let k = *k;
                        let zona = caja(a, 0.0, a + largo_k, panel);
                        let c = punto(a + largo_k / 2.0, medio);
                        if k == 2 {
                            self.ancla_bandeja = self.posicion + c.to_vec2();
                        }
                        let resp = ui.interact(zona, Id::new(("bandeja", k)), Sense::click());
                        let p = ui.painter();
                        let sobre = resp.hovered();
                        if sobre {
                            let caja_h = if vertical {
                                Rect::from_center_size(c, vec2(panel - 2.0 * MARGEN, *largo_k + 1.0))
                            } else {
                                Rect::from_center_size(c, vec2(*largo_k + 1.0, panel - 2.0 * MARGEN))
                            };
                            p.rect_filled(caja_h, CornerRadius::same(11), velo(40));
                        }
                        let tono = if sobre { Color32::WHITE } else { TEXTO };
                        match k {
                            0 => {
                                let g = p.layout_no_wrap(st.idioma.clone(), FontId::proportional(10.0), tono);
                                let chip = Rect::from_center_size(c, g.size() + vec2(8.0, 3.0));
                                p.rect_filled(chip, CornerRadius::same(7), blanco(if sobre { 30 } else { 16 }));
                                p.rect_stroke(chip, CornerRadius::same(7), Stroke::new(1.0f32, blanco(26)), StrokeKind::Inside);
                                p.galley(c - g.size() / 2.0, g, tono);
                            }
                            1 => icono_wifi(p, c, st.wifi, st.hay_wifi, tono),
                            2 => icono_volumen(p, c, st.volumen, st.silencio, tono),
                            4 | 5 => {
                                let t = if sobre { tono } else if programas::TODOS[k - 4].visible() { acento() } else { TEXTO };
                                if k == 4 { icono_nota(p, c, t) } else { icono_uso(p, c, t) }
                            }
                            _ => {
                                if let Some(b) = st.bateria {
                                    icono_bateria(p, c, b, st.cargando, tono)
                                }
                            }
                        }
                        let suma = match k {
                            1 => Some(Accion::Rapidos),
                            2 => Some(Accion::Rapidos),
                            3 => Some(Accion::Rapidos),
                            4 | 5 => Some(Accion::VerPrograma(programas::TODOS[k - 4])),
                            _ => Some(Accion::Idioma),
                        };
                        if resp.clicked() {
                            accion = suma;
                        }
                        if resp.secondary_clicked() {
                            let items: &[(&str, &'static str)] = match k {
                                4 | 5 => &[],
                                0 => &[("Preferencias de idioma", "ms-settings:regionlanguage")],
                                1 => &[
                                    ("Configuración de red e Internet", "ms-settings:network"),
                                    ("Wi-Fi", "ms-settings:network-wifi"),
                                ],
                                2 => &[
                                    ("Configuración de sonido", "ms-settings:sound"),
                                    ("Mezclador de volumen", "ms-settings:apps-volume"),
                                ],
                                _ => &[
                                    ("Configuración de energía", "ms-settings:powersleep"),
                                    ("Ahorro de batería", "ms-settings:batterysaver"),
                                ],
                            };
                            let mut v = vec![];
                            if k >= 4 {
                                let p = programas::TODOS[k - 4];
                                v.push(menu::orden("Mostrar u ocultar", Accion::VerPrograma(p)));
                                v.push(menu::orden(&format!("Desactivar {}", p.corto), Accion::Programa(p)));
                            }
                            if k == 2 {
                                v.push(menu::orden(
                                    if st.silencio { "Activar el sonido" } else { "Silenciar" },
                                    Accion::Silencio,
                                ));
                                v.push(menu::Nodo::Raya);
                            }
                            v.extend(items.iter().map(|(t, u)| menu::orden(t, Accion::Ajustes(u))));
                            menu_nuevo = Some(v);
                        }
                        if k == 2 {
                            if sobre {
                                let rueda = ui.ctx().input(|i| i.raw_scroll_delta.y);
                                if rueda != 0.0 {
                                    sistema::cambiar_volumen(if rueda > 0.0 { 0.04 } else { -0.04 });
                                    self.vigia.ya();
                                }
                            }
                        }
                        let texto = match k {
                            0 => "Idioma del teclado (clic: cambiar)".to_string(),
                            4 | 5 => format!("{} {}", if programas::TODOS[k - 4].visible() { "Ocultar" } else { "Mostrar" }, programas::TODOS[k - 4].corto),
                            1 => match st.wifi {
                                Some(q) => format!("Wi-Fi conectado · señal {} %", q),
                                None if st.hay_wifi => "Wi-Fi sin conexión".to_string(),
                                None => "Sin adaptador Wi-Fi".to_string(),
                            },
                            2 => format!(
                                "Volumen {} % · rueda: ajustar",
                                (st.volumen * 100.0).round() as i32
                            ),
                            _ => match st.bateria {
                                Some(b) => format!("Batería {} %{}", b, if st.cargando { " · cargando" } else { "" }),
                                None => String::new(),
                            },
                        };
                        if sobre && !texto.is_empty() && !menu && self.panel.is_none() {
                            etiqueta_bandeja = Some((texto, zona));
                        }
                        a += largo_k;
                    }
                }
                let x_div2 = x_ban + bandeja() + SEPARACION;
                ui.painter().line_segment(
                    [punto(x_div2, MARGEN + 6.0), punto(x_div2, panel - MARGEN - 6.0)],
                    Stroke::new(1.0f32, blanco(34)),
                );
                let x_rel = x_div2 + 1.0 + SEPARACION;
                let zona_reloj = caja(x_rel, 0.0, x_rel + RELOJ, panel);
                let resp = ui.interact(zona_reloj, Id::new("reloj"), Sense::click());
                let p = ui.painter();
                if resp.hovered() {
                    p.rect_filled(zona_reloj.shrink2(vec2(0.0, 5.0)), CornerRadius::same(12), velo(36));
                }
                let c = zona_reloj.center();
                self.ancla_reloj = self.posicion + c.to_vec2();
                p.text(
                    c - vec2(0.0, 8.0),
                    egui::Align2::CENTER_CENTER,
                    &hora,
                    FontId::proportional(17.0),
                    TEXTO,
                );
                p.text(
                    c + vec2(0.0, 10.0),
                    egui::Align2::CENTER_CENTER,
                    &fecha,
                    FontId::proportional(12.0),
                    Color32::from_rgb(196, 203, 218),
                );
                if resp.clicked() {
                    accion = Some(Accion::Reloj);
                }
                if resp.secondary_clicked() {
                    menu_nuevo = Some(vec![
                        menu::orden("Ajustar fecha y hora", Accion::Ajustes("ms-settings:dateandtime")),
                        menu::orden("Ajustes rápidos", Accion::Rapidos),
                        menu::orden("Notificaciones de Windows", Accion::Notificaciones),
                        menu::Nodo::Raya,
                        menu::orden("Mostrar el escritorio", Accion::Escritorio),
                        menu::orden("Configuración de la barra de tareas", Accion::Configurar),
                    ]);
                }

                // ---- etiqueta: nombre y, si lo hay, el título de la ventana debajo
                // Ella misma dice cuánto sitio ocupa, y ese sitio se añade a la zona que se ve.
                let mut etiqueta_caja: Option<Rect> = None;
                icono_sobre = etiqueta;
                // Con las miniaturas a la vista, el nombre sobra.
                let etiqueta = etiqueta.filter(|(i, _)| !self.miniaturas.de(&huecos[*i].clave)).map(|(i, rect)| {
                    let h = &huecos[i];
                    let mut titulo: Option<String> = None;
                    if let Some(w) = h.ventanas.first().and_then(|id| self.ventanas.iter().find(|w| w.id == *id)) {
                        if !w.titulo.is_empty() && h.ventanas.len() == 1 && !w.titulo.eq_ignore_ascii_case(&h.nombre) {
                            let t: String = w.titulo.chars().take(48).collect();
                            titulo = Some(if w.titulo.chars().count() > 48 { format!("{}…", t) } else { t });
                        }
                    } else if h.ventanas.len() > 1 {
                        titulo = Some(format!("{} ventanas abiertas", h.ventanas.len()));
                    }
                    (h.nombre.clone(), titulo, rect)
                });
                // Las de la bandeja llevan el detalle debajo: «Wi-Fi conectado · señal 80 %».
                let etiqueta = etiqueta.or(etiqueta_bandeja.map(|(t, zona)| match t.split_once(" · ") {
                    Some((nombre, detalle)) => (nombre.to_string(), Some(detalle.to_string()), zona),
                    None => (t, None, zona),
                }));
                if let Some((nombre, titulo, rect)) = etiqueta {
                    let g1 = ui.painter().layout_no_wrap(nombre, FontId::proportional(14.5), TEXTO);
                    let g2 = titulo.map(|t| ui.painter().layout_no_wrap(t, FontId::proportional(12.0), TENUE));
                    let ancho = g1.size().x.max(g2.as_ref().map(|g| g.size().x).unwrap_or(0.0));
                    let alto = g1.size().y + g2.as_ref().map(|g| g.size().y + 2.0).unwrap_or(0.0);
                    let (tw, th) = (ancho + 28.0, alto + 18.0);
                    let (izq, top) = match borde {
                        Borde::Abajo => (rect.center().x - tw / 2.0, rect.top() - th - 14.0),
                        Borde::Izquierda => (rect.right() + 16.0, rect.center().y - th / 2.0),
                        Borde::Derecha => (rect.left() - tw - 16.0, rect.center().y - th / 2.0),
                        Borde::Arriba => (rect.center().x - tw / 2.0, rect.bottom() + 14.0),
                    };
                    let izq = izq.clamp(r.left() + 2.0, (r.right() - tw - 2.0).max(r.left() + 2.0));
                    let top = top.clamp(r.top() + 2.0, (r.bottom() - th - 2.0).max(r.top() + 2.0));
                    let cajita = Rect::from_min_size(pos2(izq, top), vec2(tw, th));
                    vidrio_con(ui.painter(), cajita, 13, false);
                    let mut y = cajita.min.y + 9.0;
                    let alto1 = g1.size().y;
                    ui.painter().galley(pos2(cajita.min.x + 14.0, y), g1, TEXTO);
                    y += alto1 + 2.0;
                    if let Some(g) = g2 {
                        ui.painter().galley(pos2(cajita.min.x + 14.0, y), g, TENUE);
                    }
                    etiqueta_caja = Some(cajita.expand(2.0));
                }

                // ---- zona que se ve y se puede pulsar (el resto de la ventana deja pasar el ratón)
                let reg = match borde {
                    Borde::Izquierda => Rect::from_min_max(
                        pos2(r.left(), r.center().y - largo / 2.0),
                        pos2(r.left() + grosor, r.center().y + largo / 2.0),
                    ),
                    Borde::Derecha => Rect::from_min_max(
                        pos2(r.right() - grosor, r.center().y - largo / 2.0),
                        pos2(r.right(), r.center().y + largo / 2.0),
                    ),
                    Borde::Abajo => Rect::from_min_max(
                        pos2(r.center().x - largo / 2.0, r.bottom() - grosor),
                        pos2(r.center().x + largo / 2.0, r.bottom()),
                    ),
                    Borde::Arriba => Rect::from_min_max(
                        pos2(r.center().x - largo / 2.0, r.top()),
                        pos2(r.center().x + largo / 2.0, r.top() + grosor),
                    ),
                };
                region_vista = Some((reg.translate(-r.min.to_vec2()), etiqueta_caja.map(|c| c.translate(-r.min.to_vec2()))));
            });

        if let (Some(h), Some((reg, et))) = (self.hwnd, region_vista) {
            let px = |r: Rect| {
                (
                    (r.min.x * ppp).round() as i32,
                    (r.min.y * ppp).round() as i32,
                    (r.max.x * ppp).round() as i32,
                    (r.max.y * ppp).round() as i32,
                )
            };
            // Con un vídeo o un juego a pantalla completa la barra se aparta, como la de Windows.
            // Recién reservado el borde, las ventanas maximizadas aún ocupan la pantalla entera: eso no cuenta.
            let asentada = self.asentada.is_some_and(|t| t.elapsed().as_millis() > 1500);
            if !asentada && ambiente::pantalla_completa() {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            let k = if asentada && ambiente::pantalla_completa() { ((0, 0, 0, 0), None) } else { (px(reg), et.map(px)) };
            let toda = px(Rect::from_min_size(egui::Pos2::ZERO, ctx.screen_rect().size()));
            let otro_tam = self.region_de != (toda.2, toda.3);
            if self.region != Some(k) || otro_tam {
                // Windows no repinta lo que queda fuera de la zona: si se recortara ya, asomarían restos de la barra.
                // La anterior se deja un dibujo más, para que se limpie; con otro tamaño, la ventana entera.
                let antes = self.region.replace(k);
                self.region_de = (toda.2, toda.3);
                self.region_doble = true;
                let vieja = [antes.map(|a| a.0), antes.and_then(|a| a.1), otro_tam.then_some(toda)];
                aplicar_region(hwnd(h), [Some(k.0), k.1].into_iter().chain(vieja).flatten());
                ctx.request_repaint();
            } else if self.region_doble {
                self.region_doble = false;
                aplicar_region(hwnd(h), [Some(k.0), k.1].into_iter().flatten());
            }
        }

        // ---- al arrancar se destapa cuando el dibujo anterior ya era el definitivo
        if let Some(desde) = self.tapada {
            let medida = (ctx.screen_rect().size() - nueva).abs().max_elem() < 1.5;
            let recortada = self.region.is_some() && !self.region_doble;
            // Al cambiar de pantalla, la escala nueva llega un poco después que el sitio.
            let recortada = recortada && pantallas::escala(pantalla).is_none_or(|k| (k - nativo).abs() < 0.01);
            // Si algo tarda, mejor a medias que sin barra.
            if (medida && recortada) || desde.elapsed().as_millis() > 1500 {
                if let Some(h) = self.hwnd.map(hwnd).or_else(mi_ventana) {
                    tapar(h, false);
                }
                self.tapada = None;
                PREPARANDO.store(false, std::sync::atomic::Ordering::Relaxed);
                barra_de_windows(false);
            }
            ctx.request_repaint();
        }

        // ---- desenfoque real del fondo, en una ventana auxiliar justo bajo el panel
        if let (Some(h), Some(pr), true) = (self.hwnd, panel_vista, self.transparencia && self.tapada.is_none()) {
            if self.cristal.is_none() {
                self.cristal = crear_cristal();
            }
            if let Some(c) = self.cristal {
                let mut rc = RECT::default();
                if unsafe { GetWindowRect(hwnd(h), &mut rc) }.is_ok() {
                    let k = (
                        rc.left + (pr.min.x * ppp).round() as i32,
                        rc.top + (pr.min.y * ppp).round() as i32,
                        rc.left + (pr.max.x * ppp).round() as i32,
                        rc.top + (pr.max.y * ppp).round() as i32,
                    );
                    if self.desenfoque != Some(k) {
                        mover_cristal(c, hwnd(h), k, (RADIO as f32 * ppp).round() as i32);
                        self.desenfoque = Some(k);
                    }
                }
            }
        }

        // ---- acciones
        if let Some(v) = menu_nuevo {
            let fr = self.franja.unwrap_or(Rect::NOTHING);
            let k = (SEPARACION * 0.25 * ppp) as i32;
            let z = (fr.left() as i32 + k, fr.top() as i32 + k, fr.right() as i32 - k, fr.bottom() as i32 - k);
            self.menu_abierto = Some(menu::abrir(v, borde, z, ctx.clone()));
        }
        if let Some(r) = self.menu_abierto.as_mut().and_then(|m| m.elegida()) {
            self.menu_abierto = None;
            if r.is_some() {
                accion = r;
            }
        }
        if modo::SALIR.load(std::sync::atomic::Ordering::Relaxed) && !self.saliendo {
            accion = Some(Accion::Salir);
        }
        if lanzador::pedido() {
            accion = Some(Accion::Lanzador);
        }
        match accion {
            Some(Accion::Lanzador) => self.alternar_lanzador(),
            Some(Accion::Orden(o)) => self.cumplir(o),
            Some(Accion::BotonLanzador(si)) => {
                self.boton_lanzador = si;
                lanzador::cambiar_atajo(self.atajo, si);
                guardar_todo(&Ajustes { boton_lanzador: si, ..cargar_ajustes() });
            }
            Some(Accion::Atajo(a)) => {
                self.atajo = a;
                lanzador::cambiar_atajo(a, self.boton_lanzador);
                guardar_todo(&Ajustes { atajo: a, ..cargar_ajustes() });
            }
            Some(Accion::Configurar) => modo::abrir_configuracion(),
            Some(Accion::Programa(p)) => {
                std::thread::spawn(|| p.poner(!p.activo()));
            }
            Some(Accion::VerPrograma(p)) => p.alternar(),
            Some(Accion::Notificaciones) => tecla_windows(Some(0x4E)), // Win+N
            Some(Accion::Inicio) => tecla_windows(None),
            Some(Accion::MenuInicio) => tecla_windows(Some(0x58)), // Win+X
            Some(Accion::Escritorio) => tecla_windows(Some(0x44)), // Win+D
            Some(Accion::Tareas) => abrir("taskmgr"),
            Some(Accion::Ajustes(u)) => sistema::abrir_ajustes(u),
            Some(Accion::Reloj) => self.alternar_panel(Panel::Calendario),
            Some(Accion::Rapidos) => self.alternar_panel(Panel::Rapido),
            Some(Accion::Idioma) => tecla_windows(Some(0x20)), // Win+Espacio
            Some(Accion::Silencio) => {
                sistema::alternar_silencio();
                self.vigia.ya();
            }
            Some(Accion::Mas) => {
                if !self.selector {
                    self.abrir_selector();
                }
            }
            Some(Accion::AbrirRuta(r)) => abrir(&r),
            Some(Accion::Abrir(i)) => {
                abrir(&huecos[i].ruta);
                self.rebote.insert(huecos[i].clave.clone(), 0.0);
            }
            Some(Accion::Activar(i)) => activar(huecos[i].ventanas[0]),
            Some(Accion::Finalizar(ids)) => finalizar(&ids),
            Some(Accion::Tarea(t)) => tareas::ejecutar(&t, windows::core::PCWSTR::null()),
            Some(Accion::ComoAdministrador(ruta)) => tareas::ejecutar(
                &tareas::Tarea { ruta, ..Default::default() },
                windows::core::w!("runas"),
            ),
            Some(Accion::MostrarEnCarpeta(r)) => win::mostrar_en_carpeta(&r),
            Some(Accion::Propiedades(r)) => win::propiedades(&r),
            Some(Accion::Quitar(ruta)) => {
                // Si sigue abierta, se queda en el mismo sitio aunque ya no esté anclada.
                let d = self.destino(&ruta);
                if let Some(i) = self.orden.iter().position(|c| *c == ruta) {
                    if d.is_empty() || self.orden.contains(&d) {
                        if d != ruta {
                            self.orden.remove(i);
                        }
                    } else {
                        self.orden[i] = d;
                    }
                }
                self.apps.retain(|a| a.ruta != ruta);
                guardar_lista(&self.apps);
            }
            Some(Accion::Anclar(nombre, ruta)) => self.anadir_entrada(nombre, iconos::ruta_estable(&ruta)),
            Some(Accion::CerrarVentanas(ids)) => cerrar_ventanas(&ids),
            Some(Accion::Borde(b)) => {
                self.borde = b;
                guardar_ajustes(b, self.zoom);
            }
            Some(Accion::Sitio(b, pantalla)) => {
                self.borde = b;
                pantallas::elegir(&pantalla);
                guardar_todo(&Ajustes { borde: b, zoom: self.zoom, pantalla, ..cargar_ajustes() });
                ctx.request_repaint();
            }
            Some(Accion::Zoom(z)) => {
                self.zoom = z.clamp(ZOOM_MIN, ZOOM_MAX);
                ctx.set_zoom_factor(self.zoom);
                guardar_ajustes(self.borde, self.zoom);
            }
            Some(Accion::Salir) => {
                self.saliendo = true;
                soltar();
                if let Some(c) = self.cristal.take() {
                    unsafe {
                        let _ = DestroyWindow(hwnd(c));
                    }
                }
                if let Some(h) = self.hwnd {
                    liberar_reserva(hwnd(h));
                    self.hwnd = None;
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            None => {}
        }
        if self.ayudante.is_none() && (self.lanzador.abierto() || self.selector) {
            let ctx = ctx.clone();
            self.ayudante = iconos::Ayudante::nuevo(move || ctx.request_repaint());
        }
        if self.selector {
            self.selector_ui(ctx);
        }
        self.panel_ui(ctx);
        let libre = self.menu_abierto.is_none()
            && self.arrastre.is_none()
            && self.panel.is_none()
            && !self.asa
            && !self.selector
            && !self.lanzador.abierto()
            && self.tapada.is_none()
            && !ambiente::pantalla_completa();
        self.miniaturas_ui(ctx, &huecos, icono_sobre, pulsado, libre);
        let libre = libre && !self.miniaturas.a_la_vista();
        self.novedades_ui(ctx, libre);
        if self.lanzador.abierto() {
            if let Ok(g) = APPS.lock() {
                self.lanzador.poner_apps(&g);
            }
            match self.lanzador.ui(ctx, monitor, self.atajo, self.boton_lanzador, &mut self.cand_tex, &mut self.ayudante) {
                Some(lanzador::Elegido::App(r)) | Some(lanzador::Elegido::Web(r)) => abrir(&r),
                Some(lanzador::Elegido::Orden(o)) => self.cumplir(o),
                None => {}
            }
            if !self.lanzador.abierto() {
                ctx.request_repaint();
            }
        }
        if !self.lanzador.abierto() && !self.selector && self.ayudante.take().is_some() {
            // Los iconos de toda la lista ocupan: se guardan si son pocos, y los que no llegaron se pedirán otra vez.
            self.cand_tex.retain(|_, t| t.is_some());
            if self.cand_tex.len() > 40 {
                self.cand_tex.clear();
            }
        }

        // Con el ratón quieto encima ya no hay nada que animar; al moverlo, egui se despierta solo.
        let posado = grande && !menu && !self.anima && self.rebote.is_empty() && self.arrastre.is_none() && self.panel.is_none();
        if self.selector || (grande && !posado) {
            ctx.request_repaint();
        } else {
            // En reposo la despierta el vigía. Lo de aquí es para repasar su sitio y los iconos.
            let ya = Instant::now();
            let repaso = self.repaso.iter().map(|r| r.0.saturating_duration_since(ya)).min();
            let tope = Duration::from_millis(if posado || self.panel.is_some() || self.lanzador.abierto() { 120 } else { 2000 });
            ctx.request_repaint_after(repaso.map_or(tope, |r| r.max(Duration::from_millis(100)).min(tope)));
        }
    }
}

fn main() -> eframe::Result {
    let orden = std::env::args().nth(1).unwrap_or_default();
    match orden.as_str() {
        "--barra" => return barra(),
        "--guardian" => modo::guardian(),
        "--iconos" => iconos::ayudar(),
        "--tono" => tono::mirar(),
        // Al iniciar sesión: solo si es la barra elegida.
        "--inicio" => {
            if modo::actual() == modo::Modo::Propia {
                modo::lanzar_guardian();
            }
        }
        "--configuracion" => return configuracion::abrir(),
        "--usar-windows" => modo::usar_windows(),
        "--cerrar" => modo::cerrar_barra(),
        "--registrar" => {
            let _ = std::fs::write(datos().join("barra-registro.txt"), modo::registrar().join("\n"));
        }
        "--quitar-registro" => modo::quitar_registro(),
        "--instalar" => {
            if let Err(e) = instalar::instalar() {
                let _ = std::fs::write(datos().join("dock-error.txt"), e);
                std::process::exit(1);
            }
        }
        "--desinstalar" => instalar::desinstalar(),
        _ => {
            if instalar::ofrecer() {
                modo::usar_barra();
            }
        }
    }
    Ok(())
}

fn barra() -> eframe::Result {
    if !una_sola_vez() {
        std::process::exit(modo::YA_ESTABA);
    }
    PREPARANDO.store(true, std::sync::atomic::Ordering::Relaxed);
    // Si algo falla: se apunta qué pasó y se devuelve la barra de Windows.
    std::panic::set_hook(Box::new(|info| {
        barra_de_windows(true);
        iconos_escritorio(true);
        if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
            let dir = PathBuf::from(dir).join("Personalizador");
            let _ = std::fs::create_dir_all(&dir);
            let t = unsafe { GetLocalTime() };
            let texto = format!(
                "{:02}/{:02} {:02}:{:02}:{:02}\n{}\n{}\n\n",
                t.wDay,
                t.wMonth,
                t.wHour,
                t.wMinute,
                t.wSecond,
                info,
                std::backtrace::Backtrace::force_capture()
            );
            let ruta = dir.join("dock-error.txt");
            let previo = std::fs::read_to_string(&ruta).unwrap_or_default();
            let _ = std::fs::write(&ruta, format!("{}{}", previo, texto));
        }
    }));
    iconos_escritorio(true); // por si una sesión anterior se cerró a mitad de un cambio
    win::iniciar_com();
    let n = cargar_lista().len() + 2;
    let borde = cargar_borde();
    let panel = BASE + 2.0 * MARGEN;
    let (largo, grosor) = (largo_reposo(n), panel + 2.0 * PAD);
    let inicial = if matches!(borde, Borde::Abajo | Borde::Arriba) { vec2(largo, grosor) } else { vec2(grosor, largo) };
    let inicio = match borde {
        Borde::Izquierda => pos2(70.0, 300.0),
        Borde::Derecha => pos2(1700.0, 300.0),
        Borde::Abajo => pos2(400.0, 900.0),
        Borde::Arriba => pos2(400.0, 20.0),
    };
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Personalizador Dock")
            .with_inner_size(inicial)
            .with_position(inicio)
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false)
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native(
        "Personalizador Dock",
        opciones,
        Box::new(|cc| {
            seguir_fondo(&cc.egui_ctx);
            poner_estilo(&cc.egui_ctx);
            modo::escuchar_salida(cc.egui_ctx.clone());
            buscar_apps(4);
            programas::TODOS.iter().for_each(|p| p.adelantar_inicio());
            let ctx = cc.egui_ctx.clone();
            ambiente::al_cambiar(move || ctx.request_repaint());
            Ok(Box::new(Barra::nueva(&cc.egui_ctx)))
        }),
    )
}
