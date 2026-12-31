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
mod archivos;
mod atajos;
mod animaciones;
mod avisos;
mod azul;
mod buscador;
mod cerca;
mod cima;
mod compartir;
mod complementos;
mod configuracion;
mod copia;
mod escena;
mod escritorio;
mod figura;
mod fondos;
mod grupos;
mod gasto;
mod historial;
mod iconos;
#[macro_use]
mod idioma;
mod instalar;
mod lanzador;
mod letra;
mod lienzo;
mod logo;
mod lateral;
mod cajon;
mod cantar;
mod categorias;
mod med;
mod original;
mod paisajes;
mod marco;
mod menu;
mod miniaturas;
mod modo;
mod mover;
mod novedades;
mod nueva;
mod numeros;
mod ocultos;
mod oido;
mod otras;
mod pantallas;
mod pincel;
mod pluma;
mod programas;
mod rapidos;
mod repisa;
mod sistema;
mod tablero;
mod tareas;
mod teclado;
mod tema;
mod tono;
mod turno;
mod vigia;
mod unison;
mod vista;
mod vivo;
mod vpn;
mod widgets;
mod win;

use idioma::di;
use tema::{Forma, Material};
use tono::{acento, capa, oscuro, segundo, sobre_acento, suave, vivo};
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

const ORILLA: f32 = 5.0; // de los grupos al canto del panel
const PAD: f32 = 14.0; // margen transparente alrededor (para la sombra)
const SEPARACION: f32 = 8.0; // distancia entre el panel y el borde de la pantalla
const ARRIBA_LIBRE: f32 = 54.0; // sitio para la etiqueta y el saltito
const MENU_LIBRE: f32 = 190.0;
const LADO_LIBRE: f32 = 300.0; // sitio a un lado para la etiqueta del icono // sitio extra cuando hay un menú abierto
const NOTA: f32 = 25.0; // el botón de cada programa flotante, si está puesto

/// Qué programas flotantes están puestos: la bandeja lleva sus botones.
static PUESTOS: [std::sync::atomic::AtomicBool; 2] = [const { std::sync::atomic::AtomicBool::new(false) }; 2];

fn puesto(i: usize) -> bool {
    PUESTOS[i].load(std::sync::atomic::Ordering::Relaxed)
}

/// Lo demás que puede llevar la bandeja: cuántos botones de escritorio, la temperatura y los programas ocultos.
static ESCRITORIOS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static TEMPERATURA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static OCULTOS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static AVISOS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static REPISA: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static MAYUS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static APAGAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// El título de la ventana de delante, si la barra tiene sitio.
static VER_TITULO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn ver_titulo() -> bool {
    VER_TITULO.load(std::sync::atomic::Ordering::Relaxed) && tema::bloques() && tema::actual().forma == Forma::Completa
}

/// Con más, se enseñan los de alrededor del actual.
const MAX_ESCRITORIOS: usize = 6;
const B_TEMPERATURA: usize = 6;
const B_OCULTOS: usize = 7;
const B_AVISOS: usize = 8;
const B_MAYUS: usize = 9;
const B_APAGAR: usize = 10;
const B_REPISA: usize = 11;
/// El del primer escritorio; los demás van detrás.
const B_ESCRITORIO: usize = 12;

/// Los botones de la bandeja y lo que ocupa cada uno, en el orden elegido: idioma, wifi, volumen y batería (0 a 3) y los
/// que estén puestos. Los programas flotantes son el 4 y el 5.
fn botones() -> Vec<(usize, f32)> {
    use med::Parte;
    use std::sync::atomic::Ordering::Relaxed;
    let bloques = tema::bloques();
    let mut v = vec![];
    for p in med::partes() {
        match p {
            Parte::Ocultos if OCULTOS.load(Relaxed) => v.push((B_OCULTOS, if bloques { 24.0 } else { 22.0 })),
            Parte::Escritorios => v.extend((0..ESCRITORIOS.load(Relaxed)).map(|i| (B_ESCRITORIO + i, 20.0))),
            Parte::Programas => v.extend((0..2).filter(|i| puesto(*i)).map(|i| (4 + i, NOTA))),
            Parte::Temperatura if TEMPERATURA.load(Relaxed) => v.push((B_TEMPERATURA, 38.0)),
            Parte::Avisos if AVISOS.load(Relaxed) => v.push((B_AVISOS, 25.0)),
            Parte::Repisa if REPISA.load(Relaxed) => v.push((B_REPISA, 25.0)),
            Parte::Mayus if MAYUS.load(Relaxed) => v.push((B_MAYUS, 25.0)),
            Parte::Idioma => v.push((0, if bloques { 25.0 } else { 27.0 })),
            Parte::Wifi => v.push((1, if bloques { 25.0 } else { 23.0 })),
            Parte::Volumen => v.push((2, if bloques { 25.0 } else { 23.0 })),
            Parte::Bateria => v.push((3, if bloques { 25.0 } else { 27.0 })),
            Parte::Apagado if APAGAR.load(Relaxed) => v.push((B_APAGAR, 25.0)),
            _ => {}
        }
    }
    v
}

/// El primero que se enseña de `hay` escritorios, estando en `en`.
fn primer_escritorio((en, hay): (usize, usize)) -> usize {
    en.saturating_sub(MAX_ESCRITORIOS / 2).min(hay.saturating_sub(MAX_ESCRITORIOS))
}

fn bandeja() -> f32 {
    botones().iter().map(|b| b.1).sum()
}

/// Hueco entre la barra y el borde de la pantalla.
fn aire() -> f32 {
    if matches!(tema::actual().forma, Forma::Flotante | Forma::Islas) { SEPARACION } else { 0.0 }
}

/// A cada lado de la raya que separa los grupos. Con islas, ahí acaba una y empieza otra.
fn paso_grupo() -> f32 {
    if tema::aya() { 14.0 } else if tema::actual().forma == Forma::Islas { 14.0 } else { SEPARACION }
}

/// Todo lo que va tras los iconos.
fn cola() -> f32 {
    4.0 * paso_grupo() + 2.0 + bandeja() + med::reloj() + if med::punta() > 0.0 { med::punta() * 0.56 } else { 0.0 }
}

/// Las esquinas del panel: las que tocan el borde de la pantalla no se redondean.
fn esquinas(borde: Borde) -> CornerRadius {
    let v = CornerRadius::same(med::radio());
    match tema::actual().forma {
        Forma::Flotante | Forma::Islas => v,
        Forma::Completa => CornerRadius::ZERO,
        Forma::Pegada => match borde {
            Borde::Izquierda => CornerRadius { nw: 0, sw: 0, ..v },
            Borde::Derecha => CornerRadius { ne: 0, se: 0, ..v },
            Borde::Arriba => CornerRadius { nw: 0, ne: 0, ..v },
            Borde::Abajo => CornerRadius { sw: 0, se: 0, ..v },
        },
    }
}
const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 1.3;

// ---------------------------------------------------------------- colores

/// Cristal sobre desenfoque real (los efectos de transparencia de Windows están activados).
const PANEL_DESENFOCADO: Color32 = Color32::from_rgba_premultiplied(5, 6, 9, 70);
/// Cristal sin desenfoque: más opaco, para que el fondo no estorbe a los iconos.
const PANEL_TRANSLUCIDO: Color32 = Color32::from_rgba_premultiplied(10, 12, 17, 196);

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

/// La ventana de delante está maximizada o acoplada en esa pantalla.
fn llena_la_pantalla(m: pantallas::Marco) -> bool {
    let (h, mut r, mut clase) = (unsafe { GetForegroundWindow() }, RECT::default(), [0u16; 16]);
    let n = unsafe { GetClassNameW(h, &mut clase) }.max(0) as usize;
    let escritorio = [&clase[..n]].iter().any(|c| String::from_utf16_lossy(c) == "Progman" || String::from_utf16_lossy(c) == "WorkerW");
    let en = |x: i32, y: i32| x >= m.0 && x < m.2 && y >= m.1 && y < m.3;
    !escritorio
        && unsafe { GetWindowRect(h, &mut r) }.is_ok()
        && en((r.left + r.right) / 2, (r.top + r.bottom) / 2)
        && (unsafe { IsZoomed(h) }.as_bool() || (r.bottom - r.top >= m.3 - m.1 - 2 && r.right - r.left > (m.2 - m.0) / 5))
}

/// El texto.
fn tinta() -> Color32 {
    if tema::claro() { Color32::from_rgb(28, 32, 42) } else { Color32::from_rgb(236, 239, 246) }
}

/// El texto que acompaña.
fn tinta_suave() -> Color32 {
    // A través del cristal se ve de todo: hace falta algo más de contraste.
    if tema::vidrio() {
        return if tema::claro() { Color32::from_rgb(62, 68, 84) } else { Color32::from_rgb(188, 194, 208) };
    }
    if tema::claro() { Color32::from_rgb(92, 99, 116) } else { Color32::from_rgb(150, 157, 174) }
}

/// Lo que está bajo el ratón.
fn tinta_viva() -> Color32 {
    if tema::claro() { Color32::BLACK } else { Color32::WHITE }
}

/// Velo de opacidad exacta: aclara lo oscuro, y al revés (`blanco` sale más intenso por la corrección gamma).
fn velo(a: u8) -> Color32 {
    let v = if tema::claro() { 0 } else { a };
    Color32::from_rgba_premultiplied(v, v, v, a)
}

/// Un velo. En «Bloques», con una pizca del color del kit.
fn blanco(a: u8) -> Color32 {
    if tema::claro() {
        return Color32::from_black_alpha(a);
    }
    if !tema::bloques() || !tono::tine() {
        return Color32::from_white_alpha(a);
    }
    let (v, t) = (Color32::from_white_alpha(a), acento());
    let k = |v: u8, t: u8| (v as u32 * (255 * 2 + t as u32) / (255 * 3)) as u8;
    Color32::from_rgba_premultiplied(k(v.r(), t.r()), k(v.g(), t.g()), k(v.b(), t.b()), v.a())
}

/// La letra de Vorz: la hora y los títulos.
fn titular(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("vorz".into()))
}

/// La de los nombres.
fn fuerte(tam: f32) -> FontId {
    FontId::new(tam, FontFamily::Name("fuerte".into()))
}

/// La raya que recorre el marco y los paneles de «Una pieza».
fn filo() -> Color32 {
    capa(0).lerp_to_gamma(if tema::claro() { Color32::BLACK } else { Color32::WHITE }, 0.17)
}

fn al_pixel(r: Rect, ppp: f32) -> Rect {
    Rect::from_min_max((r.min * ppp).round() / ppp, (r.max * ppp).round() / ppp)
}

/// Une el canto de la barra con el borde de la pantalla: un triángulo de lado curvo, desde la esquina `v` y a lo largo
/// de los dos ejes, `x` e `y`.
fn enlace(p: &Painter, v: egui::Pos2, x: egui::Vec2, y: egui::Vec2, color: Color32) {
    let mut m = egui::Mesh::default();
    let (c, radio) = (v + x + y, x.length());
    let suave = 0.5 / p.ctx().pixels_per_point();
    m.colored_vertex(v, color);
    for i in 0..=PASOS {
        let g = std::f32::consts::FRAC_PI_2 * i as f32 / PASOS as f32;
        let d = -(x * g.cos() + y * g.sin()) / radio;
        m.colored_vertex(c + d * (radio + suave), color);
        m.colored_vertex(c + d * (radio - suave), Color32::TRANSPARENT);
    }
    for i in 0..PASOS {
        let k = 1 + 2 * i;
        m.add_triangle(0, k, k + 2);
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 2, k + 3);
    }
    p.add(egui::Shape::mesh(m));
}

fn entero(r: Rect) -> Rect {
    Rect::from_min_max(
        pos2(r.min.x.round(), r.min.y.round()),
        pos2(r.max.x.round(), r.max.y.round()),
    )
}

/// El fondo de etiquetas y paneles.
fn vidrio_con(p: &Painter, r: Rect, radio: u8) {
    let e = pluma::hoja(radio);
    p.rect_filled(r, e, capa(0));
    p.rect_stroke(r, e, Stroke::new(1.0f32, blanco(if tema::aya() { 26 } else { 14 })), StrokeKind::Inside);
}

/// Los puntos del contorno de un rectángulo redondeado: siempre los mismos, para poder unir uno con otro.
fn contorno(r: Rect, e: CornerRadius, mas: f32) -> impl Iterator<Item = egui::Pos2> {
    use std::f32::consts::{FRAC_PI_2, PI};
    let (nw, ne, se, sw) = (e.nw as f32 + mas, e.ne as f32 + mas, e.se as f32 + mas, e.sw as f32 + mas);
    let esquinas = [
        (pos2(r.left() + nw, r.top() + nw), PI, nw),
        (pos2(r.right() - ne, r.top() + ne), PI + FRAC_PI_2, ne),
        (pos2(r.right() - se, r.bottom() - se), 0.0, se),
        (pos2(r.left() + sw, r.bottom() - sw), FRAC_PI_2, sw),
    ];
    esquinas.into_iter().flat_map(move |(c, desde, radio)| {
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
fn sombra_suave(p: &Painter, r: Rect, esq: CornerRadius) {
    const CAPAS: f32 = 7.0;
    let negro = |capas: f32| Color32::from_black_alpha(((1.0 - (1.0 - 11.0f32 / 255.0).powf(capas)) * 255.0).round() as u8);
    let mut m = egui::Mesh::default();
    let n = 4 * (PASOS + 1);
    m.colored_vertex(r.center(), negro(CAPAS));
    // No pasa de SEPARACION: si cruzara el límite, se vería una línea sobre la ventana de al lado.
    let anillos = [(0.4, CAPAS)].into_iter().chain((1..=7).map(|k| (k as f32, CAPAS + 0.5 - k as f32))).chain([(7.6, 0.0)]);
    for (v, (k, capas)) in anillos.enumerate() {
        let e = k * 0.8;
        for q in contorno(r.expand(e).translate(vec2(0.0, k * 0.2)), esq, e) {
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
fn degradado(p: &Painter, r: Rect, e: CornerRadius, a: Color32, b: Color32) {
    let mut m = egui::Mesh::default();
    let color = |q: egui::Pos2| {
        let t = ((q.x - r.left()) + (q.y - r.top())) / (r.width() + r.height()).max(1.0);
        let k = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Color32::from_rgba_premultiplied(k(a.r(), b.r()), k(a.g(), b.g()), k(a.b(), b.b()), k(a.a(), b.a()))
    };
    m.colored_vertex(r.center(), color(r.center()));
    for q in contorno(r, e, 0.0) {
        m.colored_vertex(q, color(q));
    }
    let n = 4 * (PASOS + 1);
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(m));
}

/// Una pieza de la barra. De vidrio: deja ver el color de detrás, con un reflejo en diagonal y canto brillante.
/// Cuanto más se parece al texto lo que hay detrás, más tapa el vidrio, para que se lea siempre.
fn pieza(p: &Painter, r: Rect, e: CornerRadius) {
    // En píxeles enteros: un canto a medio píxel se ve borroso, y junto a una ventana deja una rendija.
    let r = al_pixel(r, p.ctx().pixels_per_point());
    let (claro, material) = (tema::claro(), tema::actual().material);
    let (hay, luz) = (ambiente::presencia(), ambiente::luz());
    let estorba = ((if claro { 1.0 - luz } else { luz }) * 1.6).min(1.0);
    let (sin_ventana, con_ventana) = match material {
        Material::Solido => (1.0, 1.0),
        Material::Transparente => (if claro { 0.42 } else { 0.16 }, 0.12 + 0.50 * estorba),
        Material::Cristal if claro => (if desenfoque_real() { 0.62 } else { 0.84 }, 0.56 + 0.30 * estorba),
        Material::Cristal => (if desenfoque_real() { 0.30 } else { 0.70 }, 0.34 + 0.40 * estorba),
    };
    let a = sin_ventana + (con_ventana - sin_ventana) * hay;
    let a = if material == Material::Solido { a } else { (a * tema::actual().tapa()).min(1.0) };
    let tinte = if material == Material::Solido { capa(0) } else { oscuro(Color32::from_rgb(12, 14, 20)) };
    let tono = |k: f32| Color32::from_rgba_unmultiplied(tinte.r(), tinte.g(), tinte.b(), ((a * k).clamp(0.0, 1.0) * 255.0) as u8);
    // Junto al borde de la pantalla no hay sitio para la sombra: caería sobre la ventana de al lado.
    if material != Material::Transparente && aire() > 0.0 {
        sombra_suave(p, r, e);
    }
    let dentro = r.shrink(0.5);
    match material {
        Material::Cristal => {
            degradado(p, dentro, e, tono(0.92), tono(1.10));
            let reflejo = |a: u8| Color32::from_rgba_premultiplied(a, a, a, a);
            degradado(p, dentro, e, reflejo(54), reflejo(8));
            // Donde acaba el desenfoque, que no sabe suavizar sus esquinas, el vidrio es casi opaco.
            if desenfoque_real() {
                let filo = if claro { Color32::from_rgba_unmultiplied(246, 247, 250, 232) } else { tono(1.9) };
                p.rect_stroke(r, e, Stroke::new(2.2f32, filo), StrokeKind::Inside);
            }
        }
        Material::Solido => drop(p.rect_filled(r, e, tinte)),
        Material::Transparente => degradado(p, dentro, e, tono(1.0), tono(1.0)),
    }
    if !tema::bloques() {
        // El canto brillante, doble.
        if material == Material::Cristal || (material == Material::Solido && aire() > 0.0) {
            let menos = |v: u8| v.saturating_sub(1);
            let e1 = CornerRadius { nw: menos(e.nw), ne: menos(e.ne), sw: menos(e.sw), se: menos(e.se) };
            p.rect_stroke(r, e, Stroke::new(1.0f32, blanco(if claro { 26 } else { 46 })), StrokeKind::Inside);
            p.rect_stroke(r.shrink(1.0), e1, Stroke::new(1.0f32, blanco(if claro { 5 } else { 12 })), StrokeKind::Inside);
        }
        return;
    }
    // Pegada al borde es una sola superficie con el marco y los paneles: sin canto.
    if material == Material::Cristal || (material == Material::Solido && aire() > 0.0) {
        p.rect_stroke(r, e, Stroke::new(1.0f32, blanco(if claro { 22 } else { 30 })), StrokeKind::Inside);
    }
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
    let claro = tema::claro();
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
        // Color (ABGR): un gris con poca opacidad; el resto lo pone el desenfoque.
        let mut a = Accent { estado: 4, flags: 2, color: if claro { 0x5A_F8_F5_F2 } else { 0x5A_22_18_14 }, anim: 0 };
        let mut d = Datos { atributo: 19, datos: &mut a as *mut _ as *mut _, tam: std::mem::size_of::<Accent>() };
        let _ = f(h, &mut d);
    }
}

/// Una pieza en píxeles de pantalla y el radio de sus esquinas: noroeste, noreste, sureste y suroeste. Si no es un
/// rectángulo, también su contorno.
type Cristal = (Trozo, [i32; 4], Vec<windows::Win32::Foundation::POINT>);

/// Coloca el cristal bajo la barra, recortado a la forma de sus piezas.
fn mover_cristal(cristal: isize, encima: HWND, piezas: &[Cristal]) {
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreatePolygonRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, HRGN, RGN_OR, WINDING};
    let Some(&(mut c, ..)) = piezas.first() else { return };
    for (p, ..) in piezas {
        c = (c.0.min(p.0), c.1.min(p.1), c.2.max(p.2), c.3.max(p.3));
    }
    unsafe {
        let h = hwnd(cristal);
        let _ = SetWindowPos(h, Some(encima), c.0, c.1, c.2 - c.0, c.3 - c.1, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let toda = CreateRectRgn(0, 0, 0, 0);
        let sumar = |r: HRGN| {
            let _ = CombineRgn(Some(toda), Some(toda), Some(r), RGN_OR);
            let _ = DeleteObject(r.into());
        };
        for (p, e, puntos) in piezas {
            if !puntos.is_empty() {
                let v: Vec<_> = puntos.iter().map(|q| windows::Win32::Foundation::POINT { x: q.x - c.0, y: q.y - c.1 }).collect();
                sumar(CreatePolygonRgn(&v, WINDING));
                continue;
            }
            // Dos píxeles menos por cada lado: el borde del panel tapa el filo dentado. En los lados sin esquinas
            // redondeadas no hay filo que tapar.
            let recto = |a: usize, b: usize| if e[a] == 0 && e[b] == 0 { 0 } else { 2 };
            let (x0, y0) = (p.0 - c.0 + recto(0, 3), p.1 - c.1 + recto(0, 1));
            let (x1, y1) = (p.2 - c.0 + 1 - recto(1, 2), p.3 - c.1 + 1 - recto(2, 3));
            let radio = (*e.iter().max().unwrap_or(&0) - 1).max(0);
            sumar(CreateRoundRectRgn(x0, y0, x1, y1, radio * 2, radio * 2));
            // Las esquinas que no se redondean.
            for (i, (x, y)) in [(x0, y0), (x1 - radio, y0), (x1 - radio, y1 - radio), (x0, y1 - radio)].into_iter().enumerate() {
                if e[i] == 0 && radio > 0 {
                    sumar(CreateRectRgn(x, y, x + radio, y + radio));
                }
            }
        }
        let _ = SetWindowRgn(h, Some(toda), true);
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
    if otras::soy() {
        return;
    }
    // Quien los tiene quitados en Windows no quiere que vuelvan.
    let quitados = || {
        let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
        k.and_then(|k| k.get_value::<u32, _>("HideIcons")).is_ok_and(|v| v == 1)
    };
    if let Some(l) = lista_de_iconos().filter(|_| !mostrar || !quitados()) {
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
    if otras::soy() {
        return;
    }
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
    if !modo::relevo() {
        barra_de_windows(true);
    }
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

/// La de Windows, del todo transparente: Explorer la vuelve a sacar cuando quiere, y ocultarla después deja un
/// parpadeo. Así no se ve ni recibe el ratón aunque salga.
fn velar(h: HWND, si: bool) {
    use windows::Win32::Foundation::COLORREF;
    unsafe {
        let estilo = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let capa = WS_EX_LAYERED.0 as isize;
        let (mut alfa, mut que) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS(0));
        let con_alfa = estilo & capa != 0 && GetLayeredWindowAttributes(h, None, Some(&mut alfa), Some(&mut que)).is_ok() && que.contains(LWA_ALPHA);
        if si && !(con_alfa && alfa == 0) {
            SetWindowLongPtrW(h, GWL_EXSTYLE, estilo | capa);
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        } else if !si && con_alfa {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            SetWindowLongPtrW(h, GWL_EXSTYLE, estilo & !capa);
        }
    }
}

fn es_de_windows(h: HWND) -> bool {
    let mut c = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut c) } as usize;
    matches!(String::from_utf16_lossy(&c[..n]).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// Atiende a Explorer: en cuanto crea o enseña una barra (al conectar una pantalla, al reiniciarse), se tapa. Preguntar
/// cada poco llega tarde.
fn atender_a_windows() {
    use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
    unsafe extern "system" fn al_salir(_: HWINEVENTHOOK, _: u32, h: HWND, objeto: i32, _: i32, _: u32, _: u32) {
        if objeto == OBJID_WINDOW.0 && !h.is_invalid() && es_de_windows(h) {
            barra_de_windows(false);
        }
    }
    std::thread::spawn(|| unsafe {
        let (mut gancho, mut de): (Option<HWINEVENTHOOK>, u32) = (None, 0);
        loop {
            let h = bandeja_de_windows();
            let mut pid = 0;
            let hilo = if h != 0 { GetWindowThreadProcessId(hwnd(h), Some(&mut pid)) } else { 0 };
            if hilo != de {
                de = hilo;
                if let Some(g) = gancho.take() {
                    let _ = UnhookWinEvent(g);
                }
                if hilo != 0 {
                    barra_de_windows(false);
                    let g = SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_SHOW, None, Some(al_salir), pid, hilo, WINEVENT_OUTOFCONTEXT);
                    gancho = (!g.is_invalid()).then_some(g);
                }
            }
            // Sin Explorer, muy atento a que vuelva.
            let _ = MsgWaitForMultipleObjects(None, false, if hilo == 0 { 20 } else { 1000 }, QS_ALLINPUT);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
    });
}

/// Oculta (o devuelve) la barra de tareas de Windows. Con la nuestra puesta, la de Windows
/// no debe asomar ni cuando el cursor toca el borde de la pantalla.
fn barra_de_windows(mostrar: bool) {
    use windows::core::{w, PCWSTR};
    if otras::soy() {
        return; // La lleva la principal, en todas las pantallas.
    }
    if !mostrar && (suelta() || PREPARANDO.load(std::sync::atomic::Ordering::Relaxed)) {
        return;
    }
    unsafe {
        for clase in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
            // Con varias pantallas hay una secundaria en cada una.
            let mut antes = None;
            while let Ok(h) = FindWindowExW(None, antes, clase, PCWSTR::null()) {
                antes = Some(h);
                velar(h, !mostrar);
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

/// Una punta de flecha que señala hacia fuera de la barra.
/// La tecla de las mayúsculas, sobre una chapa encendida: está para que se vea.
fn icono_mayus(p: &Painter, c: egui::Pos2) {
    p.rect_filled(Rect::from_center_size(c, vec2(19.0, 19.0)), CornerRadius::same(7), acento());
    let t = Stroke::new(1.6f32, sobre_acento());
    let v = [(0.0, -5.6), (5.0, -0.4), (2.2, -0.4), (2.2, 2.6), (-2.2, 2.6), (-2.2, -0.4), (-5.0, -0.4)];
    p.add(egui::Shape::closed_line(v.map(|(x, y)| c + vec2(x, y)).to_vec(), t));
    p.line_segment([c + vec2(-2.2, 5.4), c + vec2(2.2, 5.4)], t);
}

fn icono_ocultos(p: &Painter, c: egui::Pos2, borde: Borde, tono: Color32) {
    let (d, l) = match borde {
        Borde::Izquierda => (vec2(1.0, 0.0), vec2(0.0, 1.0)),
        Borde::Derecha => (vec2(-1.0, 0.0), vec2(0.0, 1.0)),
        Borde::Arriba => (vec2(0.0, 1.0), vec2(1.0, 0.0)),
        Borde::Abajo => (vec2(0.0, -1.0), vec2(1.0, 0.0)),
    };
    let t = Stroke::new(1.8f32, tono);
    p.line_segment([c - d * 2.4 - l * 5.0, c + d * 2.4], t);
    p.line_segment([c + d * 2.4, c - d * 2.4 + l * 5.0], t);
}

/// Un medidor con la aguja a la derecha.
fn icono_uso(p: &Painter, c: egui::Pos2, tono: Color32) {
    use std::f32::consts::PI;
    let c = c + vec2(0.0, 2.2);
    arco(p, c, 7.0, -PI * 0.62, PI * 0.62, Stroke::new(1.7f32, tono));
    p.line_segment([c, c + vec2(3.2, -3.4)], Stroke::new(1.7f32, tono));
    p.circle_filled(c, 1.5, tono);
}

/// Un dibujo de la letra de iconos de Windows.
/// Cómo avisar a quien dibuja con este contexto, si no es una ventana corriente.
#[derive(Clone)]
struct Despierta(std::sync::Arc<dyn Fn() + Send + Sync>);

/// Ha llegado algo desde otro hilo: hay que volver a dibujar. `request_repaint` a secas no basta con los widgets: cada uno
/// es una ventana aparte, y egui solo pasa el primer aviso hasta que se dibuja la principal, que ahí no existe.
fn despertar(ctx: &Context) {
    match ctx.data(|d| d.get_temp::<Despierta>(egui::Id::NULL)) {
        Some(d) => (d.0)(),
        None => ctx.request_repaint(),
    }
}

fn glifo(p: &Painter, c: egui::Pos2, dibujo: char, tam: f32, tono: Color32) {
    p.text(c, egui::Align2::CENTER_CENTER, dibujo, FontId::new(tam, FontFamily::Name("iconos".into())), tono);
}

const GLIFO: f32 = 16.0;

/// Con el dibujo entero apagado detrás se ve cuánto falta.
fn icono_wifi(p: &Painter, c: egui::Pos2, senal: Option<u8>, hay: bool, tono: Color32) {
    glifo(p, c, '\u{E701}', GLIFO, blanco(50));
    match senal {
        Some(q) => glifo(p, c, ['\u{E872}', '\u{E873}', '\u{E874}', '\u{E701}'][(q as usize / 25).min(3)], GLIFO, tono),
        None if hay => drop(p.line_segment([c + vec2(-6.0, -6.0), c + vec2(6.0, 6.0)], Stroke::new(1.6f32, vivo(ROJO)))),
        None => {}
    }
}

/// Un candado pequeño junto al wifi cuando se sale por una VPN.
fn candado(p: &Painter, c: egui::Pos2, st: &sistema::Estado) {
    if st.vpn.is_some() {
        let c = c + vec2(7.0, 5.5);
        p.circle_filled(c, 5.6, acento());
        glifo(p, c, '\u{E72E}', 7.5, tono::sobre_acento());
    }
}

fn icono_volumen(p: &Painter, c: egui::Pos2, vol: f32, mudo: bool, tono: Color32) {
    if mudo {
        return glifo(p, c, '\u{E74F}', GLIFO, vivo(ROJO));
    }
    glifo(p, c, '\u{E995}', GLIFO, blanco(50));
    let n = [0.02, 0.34, 0.67].iter().filter(|u| vol >= **u).count();
    glifo(p, c, ['\u{E992}', '\u{E993}', '\u{E994}', '\u{E995}'][n], GLIFO, tono);
}

fn icono_bateria(p: &Painter, c: egui::Pos2, carga: u8, cargando: bool, tono: Color32) {
    let n = (carga as u32 + 5) / 10;
    let (dibujo, col) = match (cargando, n) {
        (true, 10..) => ('\u{EA93}', vivo(VERDE)),
        (true, n) => (char::from_u32(0xE85A + n.min(8)).unwrap_or('\u{E85A}'), vivo(VERDE)),
        (_, 10..) => ('\u{E83F}', tono),
        (_, n) => (char::from_u32(0xE850 + n).unwrap_or('\u{E850}'), if carga <= 15 { vivo(ROJO) } else if carga <= 30 { vivo(AMBAR) } else { tono }),
    };
    glifo(p, c, dibujo, GLIFO + 1.0, col);
}

fn poner_estilo(ctx: &Context) {
    #[cfg(test)]
    if std::env::var_os("TEMA").is_some() {
        tema::de_prueba();
    }
    poner_letras(ctx, vec![]);
}

/// Las de siempre y, además, estas.
fn poner_letras(ctx: &Context, mas: Vec<(String, egui::FontData)>) {
    #[cfg(test)]
    if std::env::var_os("VARIANTE").is_some() {
        tema::de_prueba();
    }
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
        // La de Vorz y la gruesa, con la normal detrás para lo que les falte.
        let normal = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
        f.font_data.insert("vorz".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/Vorz-Regular.ttf"))));
        let gruesa = eframe::fuente(Path::new(r"C:\Windows\Fonts\seguisb.ttf")).map(|d| f.font_data.insert("fuerte".into(), Arc::new(d)));
        for (n, hay) in [("vorz", true), ("fuerte", gruesa.is_some())] {
            let propia = hay.then(|| n.to_string());
            f.families.insert(FontFamily::Name(n.into()), propia.into_iter().chain(normal.iter().cloned()).collect());
        }
        for (n, d) in mas {
            f.font_data.insert(n.clone(), Arc::new(d));
            f.families.insert(FontFamily::Name(n.as_str().into()), std::iter::once(n).chain(normal.iter().cloned()).collect());
        }
        ctx.set_fonts(f);
    }
    colores(ctx);
}

/// El color del kit, y al día si cambia el fondo de pantalla.
fn seguir_fondo(ctx: &Context) {
    let c = ctx.clone();
    tono::vigilar(move || {
        colores(&c);
        if !otras::soy() {
            widgets::avisar(widgets::Que::Color);
        }
        c.request_repaint();
    });
}

/// Los colores de los controles. Otra vez cuando cambia el fondo de pantalla.
fn colores(ctx: &Context) {
    let mut v = if tema::claro() { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.window_fill = capa(0);
    v.panel_fill = capa(0);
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
    v.override_text_color = Some(tinta());
    ctx.set_visuals(v);
}

// ---------------------------------------------------------------- lista de apps ancladas

#[derive(Serialize, Deserialize, Clone, PartialEq)]
struct Entrada {
    nombre: String,
    ruta: String,
    /// Si es una carpeta de la barra, lo que lleva.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dentro: Vec<Entrada>,
}

fn datos() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    let p = PathBuf::from(base).join("Personalizador");
    // Una vez: se pregunta por ella muchas veces por segundo, y crearla cuesta cientos de veces más que saber dónde está.
    static HECHA: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
    let mut h = HECHA.lock().unwrap_or_else(|e| e.into_inner());
    if h.as_ref() != Some(&p) && std::fs::create_dir_all(&p).is_ok() {
        *h = Some(p.clone());
    }
    p
}

fn archivo() -> PathBuf {
    match otras::cual().filter(|_| cargar_ajustes().propios) {
        Some(c) => otras::anclados_de(&c),
        None => datos().join("dock.json"),
    }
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
                    ruta: p.to_string_lossy().into_owned(), dentro: vec![] })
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
    // Una barra con sus propios programas empieza con los de la principal.
    let de_la_principal = || serde_json::from_str(&std::fs::read_to_string(datos().join("dock.json")).ok()?).ok();
    let v = de_la_principal().unwrap_or_else(anclados);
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

#[derive(Serialize, Deserialize, Clone)]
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
    /// Lo que lleva la bandeja, si hay algo que enseñar.
    #[serde(default = "si")]
    escritorios: bool,
    #[serde(default = "si")]
    temperatura: bool,
    #[serde(default = "si")]
    ocultos: bool,
    /// De punta a punta, el título de la ventana que se está usando.
    #[serde(default = "si")]
    titulo: bool,
    #[serde(default)]
    lateral: lateral::Modo,
    #[serde(default)]
    raton: med::Raton,
    /// Las demás animaciones.
    #[serde(default = "si")]
    animar: bool,
    #[serde(default)]
    campana: avisos::Campana,
    /// Cuándo sale la repisa, y si lo que se arrastra fuera la deja.
    #[serde(default)]
    repisa: avisos::Campana,
    #[serde(default)]
    repisa_vacia: bool,
    /// La señal de Bloq Mayús.
    #[serde(default = "si")]
    mayus: bool,
    /// De dónde salen los fondos de pantalla, si se ha elegido una carpeta.
    #[serde(default)]
    carpeta: String,
    /// En la principal: las pantallas que tienen además su propia barra.
    #[serde(default)]
    otras: Vec<String>,
    /// En las otras: su aspecto. El de la principal está en el registro.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aspecto: Option<tema::Aspecto>,
    /// Solo las ventanas que están en su pantalla.
    #[serde(default)]
    solo_suyas: bool,
    /// En las otras: con sus propios programas anclados, y no los de la principal.
    #[serde(default)]
    propios: bool,
    /// Solo sale al llevar el ratón al borde, y no quita sitio a las ventanas.
    #[serde(default)]
    esconder: bool,
    /// Lo que miden los iconos respecto a lo de siempre, sin cambiar la barra.
    #[serde(default = "zoom_inicial")]
    iconos: f32,
    #[serde(default)]
    logo: med::Logo,
    /// Si el dibujo del botón se mueve: siempre, o solo con el ratón encima.
    #[serde(default = "si")]
    logo_siempre: bool,
    /// En el diseño «Ayaymama», el botón de inicio lleva el ave de Vorz, y no el dibujo de los demás.
    #[serde(default = "si")]
    ave: bool,
    #[serde(default)]
    reloj: med::Reloj,
    /// La rueda cambia de escritorio, el volumen y el brillo.
    #[serde(default = "si")]
    rueda: bool,
    /// Windows + 1 a 0 abren los programas de la barra, por su orden.
    #[serde(default = "si")]
    numeros: bool,
    /// Un botón para apagar, reiniciar, suspender o bloquear.
    #[serde(default)]
    apagado: bool,
    #[serde(default)]
    animaciones: animaciones::Animaciones,
    /// «es», «en»… Vacío, el de Windows. Vale el de la principal.
    #[serde(default)]
    idioma: String,
    /// Cuánto se mueve todo. Vale el de la principal.
    #[serde(default)]
    gasto: gasto::Gasto,
    /// Lo de la bandeja, si no va en el orden de siempre, y lo que se ha quitado.
    #[serde(default)]
    orden: Vec<med::Parte>,
    #[serde(default)]
    sin: Vec<med::Parte>,
}

fn si() -> bool {
    true
}

/// Los de la principal, o los de la barra de esa pantalla.
fn ruta_ajustes(de: Option<&str>) -> PathBuf {
    de.map_or_else(|| datos().join("dock-ajustes.json"), otras::ajustes_de)
}

fn archivo_ajustes() -> PathBuf {
    ruta_ajustes(otras::cual().as_deref())
}

fn cargar_ajustes() -> Ajustes {
    archivo_de(otras::cual().as_deref())
}

fn archivo_de(de: Option<&str>) -> Ajustes {
    std::fs::read_to_string(ruta_ajustes(de))
        .ok()
        .and_then(|t| serde_json::from_str::<Ajustes>(&t).ok())
        .map(|a| Ajustes { zoom: a.zoom.clamp(ZOOM_MIN, ZOOM_MAX), ..a })
        .unwrap_or(Ajustes { borde: Borde::Izquierda, zoom: 1.0, ambiente: true, actualizar: true, idioma: String::new(), boton_lanzador: true, atajo: Default::default(), pantalla: String::new(), escritorios: true, temperatura: true, ocultos: true, titulo: true, lateral: Default::default(), raton: Default::default(), animar: true, campana: Default::default(), repisa: Default::default(), repisa_vacia: false, mayus: true, carpeta: String::new(), otras: vec![], aspecto: None, solo_suyas: false, propios: false, esconder: false, iconos: 1.0, logo: Default::default(), logo_siempre: true, ave: true, reloj: Default::default(), rueda: true, numeros: true, apagado: false, animaciones: Default::default(), gasto: Default::default(), orden: vec![], sin: vec![] })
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
    guardar_en(otras::cual().as_deref(), a);
}

/// La imagen del botón de inicio, si se ha elegido una.
fn archivo_logo() -> PathBuf {
    datos().join("boton-inicio.png")
}

/// Entero o nada: otra barra puede estar leyéndolo.
fn guardar_en(de: Option<&str>, a: &Ajustes) {
    if let Ok(t) = serde_json::to_string_pretty(a) {
        let ruta = ruta_ajustes(de);
        let aparte = ruta.with_extension(format!("{}.tmp", std::process::id()));
        if std::fs::write(&aparte, &t).and_then(|_| std::fs::rename(&aparte, &ruta)).is_err() {
            let _ = std::fs::remove_file(&aparte);
            let _ = std::fs::write(&ruta, t);
        }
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
    /// En qué pantalla está, como la llama Windows. Minimizada, en la que estaba.
    monitor: isize,
}

impl Ventana {
    /// Si es del programa que abre `ruta`. `dest`: a dónde lleva; `norm`: su nombre, solo las letras.
    fn es_de(&self, ruta: &str, dest: &str, norm: &str) -> bool {
        let stem = solo_letras(&nombre_de(Path::new(&self.exe)));
        (!dest.is_empty() && dest == self.exe)
            || iconos::misma_app(ruta, &self.exe)
            || iconos::es_app(ruta, dest, &self.app)
            || ((dest.is_empty() || dest.contains('!'))
                && norm.len() >= 4
                && (stem.contains(norm)
                    || (stem.len() >= 4 && norm.contains(&stem))
                    // El título solo cuenta si no se sabe el programa: una pestaña del
                    // navegador llamada «Spotify» no es Spotify.
                    || ((self.exe.is_empty() || self.exe.ends_with("applicationframehost.exe")) && solo_letras(&self.titulo).contains(norm))))
    }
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
    let (exe, app) = de_quien(h, pid);
    v.push(Ventana {
        id: h.0 as isize,
        titulo,
        exe,
        app,
        monitor: pantallas::de_ventana(h),
    });
    BOOL(1)
}

/// De qué programa y de qué app es cada ventana, y cuándo se vio y se preguntó.
struct Dueno {
    vista: Instant,
    leida: Instant,
    exe: String,
    app: String,
}

static DUENOS: std::sync::Mutex<Option<HashMap<(isize, u32), Dueno>>> = std::sync::Mutex::new(None);

/// El programa y la app de una ventana. Preguntarlo es lo más caro de repasar las ventanas y no cambia: se recuerda. Recién
/// abierta puede no haber dicho aún qué app es, así que al principio se pregunta siempre, y después de vez en cuando.
unsafe fn de_quien(h: HWND, pid: u32) -> (String, String) {
    let (clave, ya) = ((h.0 as isize, pid), Instant::now());
    let mut vista = ya;
    if let Some(d) = DUENOS.lock().ok().as_ref().and_then(|g| g.as_ref()).and_then(|m| m.get(&clave)) {
        if sirve(ya - d.vista, ya - d.leida) {
            return (d.exe.clone(), d.app.clone());
        }
        vista = d.vista;
    }
    let (exe, app) = preguntar_de_quien(h, pid);
    if let (false, Ok(mut g)) = (exe.is_empty(), DUENOS.lock()) {
        g.get_or_insert_default().insert(clave, Dueno { vista, leida: ya, exe: exe.clone(), app: app.clone() });
    }
    (exe, app)
}

/// Lo recordado de una ventana que se conoce desde hace `vista` y por la que se preguntó hace `leida`.
fn sirve(vista: Duration, leida: Duration) -> bool {
    vista.as_secs() >= 5 && leida.as_secs() < 5
}

unsafe fn preguntar_de_quien(h: HWND, pid: u32) -> (String, String) {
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
    (exe, app)
}

fn ventanas_abiertas() -> Vec<Ventana> {
    // Para las fotos que se publican: sin lo que haya abierto en el equipo.
    #[cfg(test)]
    if std::env::var_os("SIN_VENTANAS").is_some() {
        return vec![];
    }
    let mut v: Vec<Ventana> = vec![];
    unsafe {
        let _ = EnumWindows(Some(cada_ventana), LPARAM(&mut v as *mut Vec<Ventana> as isize));
    }
    // Las cerradas se olvidan.
    if let Some(m) = DUENOS.lock().ok().as_mut().and_then(|g| g.as_mut()) {
        m.retain(|k, _| v.iter().any(|w| w.id == k.0));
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
    pids.into_iter().for_each(terminar_proceso);
}

fn terminar_proceso(pid: u32) {
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(h, 1);
            let _ = CloseHandle(h);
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

/// Pasa a otro escritorio virtual, de uno en uno: Windows no tiene otra forma de pedirlo.
fn ir_a_escritorio(de: usize, a: usize) {
    std::thread::spawn(move || {
        for _ in 0..de.abs_diff(a) {
            tecla_ctrl_windows(if a > de { 0x27 } else { 0x25 });
            std::thread::sleep(Duration::from_millis(60));
        }
    });
}

/// Ctrl + Windows + otra: lo de los escritorios virtuales.
fn tecla_ctrl_windows(t: u8) {
    const CTRL: u8 = 0x11;
    unsafe { keybd_event(CTRL, 0, Default::default(), lanzador::MIA) };
    tecla_windows(Some(t));
    unsafe { keybd_event(CTRL, 0, KEYEVENTF_KEYUP, lanzador::MIA) };
}

/// Lo que se puede anclar en la barra.
fn es_programa(ruta: &Path) -> bool {
    ruta.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk") || e.eq_ignore_ascii_case("exe"))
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

fn una_sola_vez(nombre: &str) -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        let m = CreateMutexW(None, true, &HSTRING::from(nombre));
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
        let Ok(h) = otras::ventana_mia(titulo) else { return false };
        recortar_panel(h, ancho.round() as i32, alto.round() as i32, radio.round() as i32, false);
        let _ = windows::Win32::UI::Shell::SetWindowSubclass(h, Some(miniaturas::sin_titulo), 2, 0);
        let _ = SetForegroundWindow(h);
        true
    }
}

fn recortar_panel(h: HWND, ancho: i32, alto: i32, radio: i32, sin_foco: bool) {
    use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR};
    unsafe {
        let rgn = CreateRoundRectRgn(0, 0, ancho + 1, alto + 1, radio * 2, radio * 2);
        // La esquina de arriba a la derecha, la de `pluma::hoja`.
        if tema::aya() && radio > 0 {
            let n = pluma::punta_de(radio.min(255) as u8) as i32 * 2;
            let otra = CreateRoundRectRgn((ancho - 2 * radio).max(0), 0, ancho + 1, (2 * radio).min(alto) + 1, n, n);
            CombineRgn(Some(rgn), Some(rgn), Some(otra), RGN_OR);
            let _ = DeleteObject(otra.into());
        }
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
        otras::ventana_mia(titulo)
            .is_ok_and(|h| GetForegroundWindow() == h)
    }
}

fn menu_mover(actual: Borde) -> menu::Nodo {
    let v = [
        (Borde::Izquierda, di("Izquierda")),
        (Borde::Abajo, di("Abajo")),
        (Borde::Arriba, di("Arriba")),
        (Borde::Derecha, di("Derecha")),
    ]
    .map(|(b, t)| {
        let a = Accion::Borde(b);
        if b == actual { menu::Nodo::Marcada(t.into(), a) } else { menu::orden(t, a) }
    });
    let mut v = Vec::from(v);
    let hay = pantallas::todas();
    if otras::soy() {
        v.push(menu::Nodo::Raya);
        v.push(menu::orden(di("Quitar la barra de esta pantalla"), Accion::QuitarOtra));
    } else if hay.len() > 1 {
        v.push(menu::Nodo::Raya);
        for (p, n) in hay.iter().zip(pantallas::nombres(&hay)) {
            let (t, a) = (frase!("Pantalla {}", n.to_lowercase()), Accion::Sitio(actual, p.clave.clone()));
            v.push(if p.marco == pantallas::mia() { menu::Nodo::Marcada(t, a) } else { menu::orden(&t, a) });
        }
        v.push(menu::Nodo::Raya);
        v.push(menu::orden(di("Una barra en cada pantalla…"), Accion::Configurar));
    }
    menu::Nodo::Grupo(di("Posición de la barra").into(), v)
}

/// Menú del botón de los cuatro cuadros.
fn menu_inicio(boton: bool, atajo: lanzador::Atajo) -> Vec<menu::Nodo> {
    let marca = |t: &str, si: bool, a: Accion| if si { menu::Nodo::Marcada(t.into(), a) } else { menu::orden(t, a) };
    let ocupado = if lanzador::atajo_ocupado() { di(" (lo usa otro programa)") } else { "" };
    let atajos = lanzador::Atajo::TODOS.map(|a| marca(&format!("{}{}", a.nombre(), if a == atajo { ocupado } else { "" }), a == atajo, Accion::Atajo(a)));
    vec![
        menu::orden(di("Abrir el lanzador"), Accion::Lanzador),
        menu::orden(di("Menú Inicio de Windows"), Accion::Inicio),
        menu::orden(di("Herramientas del sistema"), Accion::MenuInicio),
        menu::Nodo::Raya,
        menu::Nodo::Grupo(
            di("Este botón y la tecla Windows abren").into(),
            vec![marca(di("El lanzador"), boton, Accion::BotonLanzador(true)), marca(di("El menú Inicio de Windows"), !boton, Accion::BotonLanzador(false))],
        ),
        menu::Nodo::Grupo(di("Atajo del lanzador").into(), atajos.into()),
        menu::orden(di("Atajos de teclado…"), Accion::ConfigurarAtajos),
    ]
}

/// Los programas flotantes que estén instalados.
fn menu_programas() -> Vec<menu::Nodo> {
    let v = programas::TODOS.iter().filter(|p| p.instalado());
    v.map(|p| if p.activo() { menu::Nodo::Marcada(di(p.que).into(), Accion::Programa(p)) } else { menu::orden(di(p.que), Accion::Programa(p)) }).collect()
}

fn mi_ventana() -> Option<HWND> {
    unsafe { FindWindowW(None, &HSTRING::from(otras::titulo())).ok() }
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
                ruta: p.to_string_lossy().into_owned(), dentro: vec![] });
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
            ruta: format!("shell:AppsFolder\\{id}"), dentro: vec![] });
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
    Grupo,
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
    /// En una carpeta: sus apps y las ventanas de cada una.
    dentro: Vec<(Entrada, Vec<isize>)>,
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
    AbrirWeb(String),
    Activar(usize),
    Quitar(String),
    /// Abrir una carpeta de la barra, meter una app en ella (o en una nueva), sacarla y deshacerla.
    Grupo(usize),
    AGrupo(String, Option<String>),
    DelGrupo(String),
    SinGrupo(String),
    Anclar(String, String),
    CerrarVentanas(Vec<isize>),
    /// Pasar esas ventanas a la pantalla con esa clave.
    APantalla(Vec<isize>, String),
    /// Terminar el programa de esas ventanas sin esperar a que responda.
    Finalizar(Vec<isize>),
    Tarea(tareas::Tarea),
    ComoAdministrador(String),
    MostrarEnCarpeta(String),
    Propiedades(String),
    Borde(Borde),
    /// Ese borde en esa pantalla.
    Sitio(Borde, String),
    /// Esta barra, si no es la principal.
    QuitarOtra,
    Zoom(f32),
    Reloj,
    Rapidos,
    Idioma,
    Silencio,
    MenuInicio,
    Escritorio,
    EscritorioNuevo,
    CerrarEscritorio,
    IrEscritorio(usize),
    VistaTareas,
    Ocultos,
    Pronostico,
    /// Termina un programa que no tiene ventana.
    Terminar(String),
    /// Al siguiente, o al anterior.
    OtroEscritorio(bool),
    Tareas,
    Ajustes(&'static str),
    Configurar,
    ConfigurarWidgets,
    ConfigurarAspecto,
    ConfigurarAtajos,
    Widget(widgets::Orden),
    Notificaciones,
    Avisos,
    Repisa,
    DeRepisa(String),
    VaciarRepisa,
    /// Quitar las mayúsculas.
    Mayus,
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
    Ocultos,
    /// Una carpeta de la barra: `Barra::grupo`.
    Grupo,
    Avisos,
    Repisa,
    /// Se ha acabado el temporizador, que era de estos minutos.
    Aviso(u32),
}

/// Lo que hay que girar la rueda para cambiar de escritorio: una muesca.
const GIRO: f32 = 30.0;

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
    numeros: bool,
    /// De cuándo es el archivo de los atajos.
    atajos_de: Option<std::time::SystemTime>,
    atajo: lanzador::Atajo,
    selector: bool,
    candidatas: Vec<Entrada>,
    cand_tex: HashMap<String, Option<TextureHandle>>,
    busca: String,
    sistema: sistema::Estado,
    ultimo_sistema: Instant,
    desenfoque: Vec<Cristal>,
    cristal: Option<isize>,
    marco: marco::Marco,
    /// El aspecto con el que se dibujó por última vez.
    aspecto: u32,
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
    panel_mov: cajon::Movimiento,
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
    /// De cuándo es la lista de programas que se está usando.
    lista_de: Option<std::time::SystemTime>,
    solo_suyas: bool,
    esconder: bool,
    /// Cuánto se ve, de 0 a 1, y la última vez que hizo falta.
    vista: (f32, Instant),
    estancia: med::Estancia,
    logo: med::Logo,
    logo_tex: Option<TextureHandle>,
    /// La que se mueve, si se mueve siempre, y si se tiene encima el ratón.
    logo_vivo: Option<logo::Animado>,
    logo_siempre: bool,
    con_ave: bool,
    logo_sobre: bool,
    iconos: f32,
    reloj: med::Reloj,
    rueda: bool,
    apagado: bool,
    saliendo: bool,
    menu_abierto: Option<menu::Abierto>,
    miniaturas: miniaturas::Miniaturas,
    novedades: novedades::Novedades,
    panel_cierre: Option<(Panel, Instant)>,
    mes: (i32, u32),
    tablero: tablero::Tablero,
    ancla_reloj: egui::Pos2,
    ancla_bandeja: egui::Pos2,
    ancla_ocultos: egui::Pos2,
    ancla_grupo: egui::Pos2,
    /// La carpeta abierta.
    grupo: String,
    ocultos: Vec<ocultos::Oculto>,
    /// Qué se quiere en la bandeja: escritorios, temperatura y programas ocultos.
    quiere: (bool, bool, bool),
    campana: avisos::Campana,
    quiere_mayus: bool,
    avisos: avisos::Avisos,
    nueva_dicha: bool,
    ancla_avisos: egui::Pos2,
    ancla_repisa: egui::Pos2,
    repisa: repisa::Repisa,
    /// Cuándo sale, y si se vacía al arrastrar.
    quiere_repisa: (avisos::Campana, bool),
    /// Lo que ocupan los botones, en la pantalla.
    zona_bandeja: Rect,
    /// Grados, cielo y si es de día.
    grados: Option<(i32, u32, bool)>,
    lateral: lateral::Lateral,
    cima: cima::Cima,
    rapidos: rapidos::Rapidos,
    /// Lo que ha girado la rueda sin llegar a cambiar de escritorio, y cuándo se cambió por última vez.
    giro: (f32, Instant),
    /// Alto del panel abierto: si cambia, hay que volver a redondearlo.
    panel_alto: f32,
    destino: Borde,
    /// En qué pantalla se soltaría.
    destino_en: pantallas::Pantalla,
    /// Donde se dibujó la última vez.
    pantalla: Option<pantallas::Marco>,
    guia: Option<isize>,
    guia_en: Option<(Borde, pantallas::Marco)>,
    opacidad: f32,
    redim: Option<Redim>,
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
        med::ordenar(&cargar_ajustes().orden, &cargar_ajustes().sin);
        Barra {
            apps: cargar_lista(),
            tex: HashMap::new(),
            nueva: {
                let ctx = ctx.clone();
                nueva::Nueva::vigilar(cargar_ajustes().actualizar && !otras::soy(), move || ctx.request_repaint())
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
            numeros: cargar_ajustes().numeros,
            atajos_de: None,
            atajo: {
                let (a, ctx) = (cargar_ajustes(), c3);
                if !otras::soy() {
                    lanzador::escuchar(a.atajo, a.boton_lanzador, a.numeros, move || ctx.request_repaint());
                }
                a.atajo
            },
            selector: false,
            candidatas: vec![],
            cand_tex: HashMap::new(),
            busca: String::new(),
            sistema: sistema::Estado::default(),
            ultimo_sistema: Instant::now() - Duration::from_secs(10),
            desenfoque: vec![],
            cristal: None,
            marco: Default::default(),
            aspecto: tema::vez(),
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
            panel_mov: cajon::Movimiento::nuevo(),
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
            lista_de: None,
            solo_suyas: cargar_ajustes().solo_suyas,
            esconder: cargar_ajustes().esconder,
            vista: (1.0, Instant::now()),
            estancia: Default::default(),
            logo: Default::default(),
            logo_tex: None,
            logo_vivo: None,
            logo_siempre: true,
            con_ave: true,
            logo_sobre: false,
            iconos: cargar_ajustes().iconos,
            reloj: cargar_ajustes().reloj,
            rueda: true,
            apagado: cargar_ajustes().apagado,
            saliendo: false,
            menu_abierto: None,
            miniaturas: Default::default(),
            novedades: Default::default(),
            panel_cierre: None,
            mes: (2026, 1),
            tablero: Default::default(),
            ancla_reloj: pos2(0.0, 0.0),
            ancla_bandeja: pos2(0.0, 0.0),
            ancla_ocultos: pos2(0.0, 0.0),
            ancla_grupo: pos2(0.0, 0.0),
            grupo: String::new(),
            ocultos: vec![],
            quiere: (true, true, true),
            campana: Default::default(),
            quiere_mayus: true,
            avisos: Default::default(),
            nueva_dicha: false,
            ancla_avisos: egui::Pos2::ZERO,
            ancla_repisa: egui::Pos2::ZERO,
            repisa: Default::default(),
            quiere_repisa: Default::default(),
            zona_bandeja: Rect::NOTHING,
            grados: None,
            lateral: Default::default(),
            cima: Default::default(),
            rapidos: Default::default(),
            giro: (0.0, Instant::now()),
            panel_alto: 0.0,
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
            v.push(menu::orden(&format!("{} {}", if p.visible() { di("Ocultar") } else { di("Mostrar") }, di(p.corto)), Accion::VerPrograma(p)));
        }
        // Los archivos de las apps de la Tienda no se pueden abrir por su cuenta.
        if exe.ends_with(".exe") && !exe.contains("\\windowsapps\\") && !exe.ends_with("\\applicationframehost.exe") {
            v.push(menu::Nodo::Grupo(
                di("Más opciones").into(),
                vec![
                    menu::orden(di("Ejecutar como administrador"), Accion::ComoAdministrador(exe.clone())),
                    menu::orden(di("Abrir ubicación del archivo"), Accion::MostrarEnCarpeta(exe.clone())),
                    menu::orden(di("Propiedades"), Accion::Propiedades(exe.clone())),
                ],
            ));
        }
        if h.anclado {
            let mut en = vec![menu::orden(di("Carpeta nueva"), Accion::AGrupo(h.ruta.clone(), None))];
            en.extend(self.apps.iter().filter(|a| a.es_grupo()).map(|g| menu::orden(&g.nombre, Accion::AGrupo(h.ruta.clone(), Some(g.ruta.clone())))));
            v.push(menu::Nodo::Grupo(di("Meter en una carpeta").into(), en));
            v.push(menu::orden(di("Desanclar de la barra"), Accion::Quitar(h.ruta.clone())));
        } else if !h.ruta.is_empty() {
            v.push(menu::orden(di("Anclar a la barra"), Accion::Anclar(h.nombre.clone(), h.ruta.clone())));
        }
        if !h.ventanas.is_empty() {
            v.push(menu::Nodo::Raya);
            v.extend(mover::menu(&pantallas::todas(), mover::donde_estan(&h.ventanas).as_deref(), &h.ventanas));
            if se_puede_finalizar(&exe) {
                v.push(menu::orden(di("Finalizar tarea"), Accion::Finalizar(h.ventanas.clone())));
            }
            let t = if h.ventanas.len() == 1 { di("Cerrar ventana") } else { di("Cerrar todas las ventanas") };
            v.push(menu::orden(t, Accion::CerrarVentanas(h.ventanas.clone())));
        }
        v
    }

    /// Arma la lista de huecos: Inicio, ancladas, abiertas sin anclar y «+».
    fn huecos(&mut self) -> Vec<Hueco> {
        // Windows las da según cuál está encima; aquí, siempre en el orden en que aparecieron.
        let mut ventanas = self.ventanas.clone();
        if self.solo_suyas {
            let mio = pantallas::mango();
            ventanas.retain(|w| w.monitor == mio);
        }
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
            nombre: if self.boton_lanzador { di("Buscar y abrir") } else { di("Inicio") }.into(),
            ruta: String::new(),
            tipo: Tipo::Inicio,
            anclado: true,
            ventanas: vec![],
            activa: false, dentro: vec![] }];
        let apps = self.apps.clone();
        // Las carpetas, después de lo que lleva cada una.
        let mut de_grupo: HashMap<&str, Vec<(Entrada, Vec<isize>)>> = HashMap::new();
        for (a, grupo) in apps.iter().flat_map(|a| if a.es_grupo() { a.dentro.iter().map(|d| (d, Some(a))).collect() } else { vec![(a, None)] }) {
            let dest = self.destino(&a.ruta);
            let norm = solo_letras(&a.nombre);
            let mut mias = vec![];
            for w in &ventanas {
                if usadas.contains(&w.id) {
                    continue;
                }
                if w.es_de(&a.ruta, &dest, &norm) {
                    mias.push(w.id);
                }
            }
            for i in &mias {
                usadas.insert(*i);
            }
            if let Some(g) = grupo {
                let ya = de_grupo.entry(&g.ruta).or_default();
                ya.push((a.clone(), mias));
                if ya.len() == g.dentro.len() {
                    let dentro = std::mem::take(ya);
                    let activa = dentro.iter().any(|d| d.1.contains(&frente));
                    v.push(Hueco { clave: g.ruta.clone(), nombre: g.nombre.clone(), ruta: String::new(), tipo: Tipo::Grupo, anclado: true, ventanas: vec![], activa, dentro });
                }
                continue;
            }
            v.push(Hueco {
                clave: a.ruta.clone(),
                nombre: a.nombre.clone(),
                ruta: a.ruta.clone(),
                tipo: Tipo::App,
                anclado: true,
                activa: mias.contains(&frente),
                ventanas: mias, dentro: vec![] });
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
                activa: w.id == frente, dentro: vec![] });
        }
        v.extend(extras);
        self.ordenar(&mut v[1..]);
        v.push(Hueco {
            clave: "mas".into(),
            nombre: di("Añadir app").into(),
            ruta: String::new(),
            tipo: Tipo::Mas,
            anclado: true,
            ventanas: vec![],
            activa: false, dentro: vec![] });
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

    /// Cambia las carpetas y deja cada cosa en su sitio.
    fn agrupar(&mut self, f: impl FnOnce(&mut Vec<Entrada>)) {
        f(&mut self.apps);
        let suyas: Vec<String> = self.apps.iter().map(|a| a.ruta.clone()).collect();
        self.orden.retain(|c| !suyas.contains(c) && grupos::sueltas(&self.apps).all(|a| a.ruta != *c));
        self.orden.splice(0..0, suyas);
        guardar_lista(&self.apps);
    }

    fn anadir_entrada(&mut self, nombre: String, ruta: String) {
        if grupos::sueltas(&self.apps).any(|a| a.ruta.eq_ignore_ascii_case(&ruta)) {
            return;
        }
        self.apps.push(Entrada::nueva(nombre, ruta));
        guardar_lista(&self.apps);
        self.huecos();
        self.guardar_orden();
    }

    fn anadir(&mut self, ruta: PathBuf) {
        if !es_programa(&ruta) {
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
        self.lanzador.alternar(apps, grupos::sueltas(&self.apps).cloned().collect());
        if self.lanzador.abierto() {
            buscar_apps(0); // por si se instaló algo desde la última vez
        }
    }

    /// La ventana de un programa, desde el teclado. Con varias, cada vez la siguiente.
    fn traer_una(&self, suyas: &[isize]) {
        if let [una] = suyas {
            return activar(*una);
        }
        let por_uso: Vec<isize> = self.ventanas.iter().map(|w| w.id).collect();
        if let Some(id) = numeros::cual(suyas, &por_uso, unsafe { GetForegroundWindow().0 as isize }) {
            traer(id);
        }
    }

    /// Con su despedida, si se ha elegido una.
    fn irse(&self, que: animaciones::Adios, como: &'static str) {
        animaciones::despedir(cargar_ajustes().animaciones.fin, que, move || sistema::apagar(como));
    }

    /// Lo que se pide desde el lanzador.
    fn cumplir(&mut self, o: buscador::Orden) {
        use buscador::Orden;
        match o {
            Orden::Apagar => self.irse(animaciones::Adios::Apagar, "/s"),
            Orden::Reiniciar => self.irse(animaciones::Adios::Reiniciar, "/r"),
            Orden::CerrarSesion => self.irse(animaciones::Adios::Cerrar, "/l"),
            Orden::Suspender => sistema::suspender(),
            Orden::Bloquear => sistema::bloquear(),
            Orden::Escritorio => tecla_windows(Some(0x44)), // Win+D
            Orden::Silencio => {
                sistema::alternar_silencio();
                self.vigia.ya();
            }
            Orden::ConfigurarBarra => modo::abrir_configuracion(),
            Orden::OtroFondo => turno::siguiente(),
            // Lo enseña el propio lanzador.
            Orden::Fondos => {}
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
        let a = if matches!(self.borde, Borde::Izquierda | Borde::Derecha) { f.center().y - ALTO / 2.0 } else { f.center().x - ANCHO / 2.0 };
        let sitio = self.cajon(f, mi_pantalla() / ppp_sel, a, vec2(ANCHO, ALTO), ppp_sel);
        if let Ok(g) = APPS.lock() {
            if g.len() != self.candidatas.len() {
                self.candidatas = g.clone();
            }
        }
        let mut cerrar = false;
        let mut elegida: Option<Entrada> = None;
        let en_dock: Vec<String> = grupos::sueltas(&self.apps).map(|a| a.ruta.to_lowercase()).collect();

        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("selector-dock"),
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
                if !self.selector_listo {
                    self.selector_listo = vestir_panel(TITULO, sitio.tam.x * ppp_sel, sitio.tam.y * ppp_sel, sitio.recorte() * ppp_sel);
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
                        sitio.pintar(ui.painter());
                        let dentro = sitio.dentro.shrink(18.0);
                        let mut ui = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(dentro)
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        let ui = &mut ui;

                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(di("Añadir a la barra"))
                                    .font(titular(16.0))
                                    .color(tinta()),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if boton_cerrar(ui)
                                {
                                    cerrar = true;
                                }
                            });
                        });
                        ui.add_space(8.0);
                        let campo = Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 38.0));
                        ui.painter().rect_filled(campo, CornerRadius::same(19), capa(1));
                        let caja = ui.add(
                            egui::TextEdit::singleline(&mut self.busca)
                                .hint_text(di("Buscar una app…"))
                                .desired_width(f32::INFINITY)
                                .frame(false)
                                .margin(vec2(16.0, 9.0))
                                .font(FontId::proportional(15.0)),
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
                                        p.rect_filled(fila, CornerRadius::same(14), capa(2));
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
                                        if ya { tinta_suave() } else { tinta() },
                                    );
                                    if ya {
                                        p.text(
                                            pos2(fila.right() - 10.0, fila.center().y),
                                            egui::Align2::RIGHT_CENTER,
                                            di("añadida"),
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
    let g = ui.painter().layout_no_wrap(texto.to_string(), fuerte(12.5), tinta());
    let tam = vec2(ancho.unwrap_or(g.size().x + 28.0), 30.0);
    let (rc, resp) = ui.allocate_exact_size(tam, Sense::click());
    let p = ui.painter();
    p.rect_filled(rc, CornerRadius::same(15), capa(if resp.hovered() { 3 } else { 2 }));
    p.galley(rc.center() - g.size() / 2.0, g, tinta());
    resp
}

fn boton_cerrar(ui: &mut egui::Ui) -> bool {
    let (rc, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.circle_filled(rc.center(), 14.0, capa(2));
    }
    let c = rc.center();
    let tono = if resp.hovered() { tinta_viva() } else { tinta_suave() };
    p.line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], Stroke::new(1.6f32, tono));
    p.line_segment([c + vec2(-4.5, 4.5), c + vec2(4.5, -4.5)], Stroke::new(1.6f32, tono));
    resp.clicked()
}

/// Deslizador de 0 a 1. Devuelve (ha cambiado, se ha soltado).
fn deslizador(ui: &mut egui::Ui, v: &mut f32, ancho: f32) -> (bool, bool) {
    if tema::aya() {
        let (_, cambio, suelto) = pluma::deslizador(ui, v, ancho, 28.0);
        return (cambio, suelto);
    }
    let (rc, resp) = ui.allocate_exact_size(vec2(ancho, 28.0), Sense::click_and_drag());
    let pista = Rect::from_center_size(rc.center(), vec2(rc.width() - 8.0, 14.0));
    let mut cambio = false;
    if resp.is_pointer_button_down_on() || resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            *v = ((p.x - pista.left()) / pista.width()).clamp(0.0, 1.0);
            cambio = true;
        }
    }
    // Dos tramos gruesos con el tirador en medio.
    let x = pista.left() + pista.width() * v.clamp(0.0, 1.0);
    let p = ui.painter();
    let tramo = |a: f32, b: f32, e: CornerRadius, c: Color32| {
        if b - a > 2.0 {
            p.rect_filled(Rect::from_min_max(pos2(a, pista.top()), pos2(b, pista.bottom())), e, c);
        }
    };
    tramo(pista.left(), x - 5.0, CornerRadius { nw: 7, sw: 7, ne: 2, se: 2 }, acento());
    tramo(x + 5.0, pista.right(), CornerRadius { nw: 2, sw: 2, ne: 7, se: 7 }, capa(3));
    let agarrado = resp.dragged() || resp.is_pointer_button_down_on();
    p.rect_filled(Rect::from_center_size(pos2(x, pista.center().y), vec2(if agarrado { 2.5 } else { 4.0 }, 24.0)), CornerRadius::same(2), acento());
    (cambio, resp.drag_stopped() || resp.clicked())
}

const FICHAS: usize = 5;
const FICHA: f32 = 50.0;

fn ocultos_medida(n: usize) -> (f32, f32) {
    (FICHAS as f32 * FICHA + 36.0, n.div_ceil(FICHAS).max(1) as f32 * FICHA + 36.0 + 24.0)
}

/// Los programas en segundo plano, solo con su icono. Devuelve el que se pulsa, y si ha sido con el botón derecho.
fn ocultos_ui(ui: &mut egui::Ui, v: &[ocultos::Oculto], tex: &HashMap<String, Option<TextureHandle>>) -> Option<(ocultos::Oculto, bool)> {
    let r = ui.max_rect();
    let mut dice = if v.is_empty() { di("No hay ninguno ahora mismo") } else { di("Programas en segundo plano") };
    let mut pedido = None;
    for (i, o) in v.iter().enumerate() {
        let en = r.min + vec2((i % FICHAS) as f32 * FICHA, 24.0 + (i / FICHAS) as f32 * FICHA);
        let q = Rect::from_min_size(en, vec2(FICHA, FICHA));
        let resp = ui.interact(q, Id::new(("oculto", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let p = ui.painter();
        if resp.hovered() {
            dice = &o.nombre;
            p.rect_filled(q.shrink(2.0), CornerRadius::same(14), capa(2));
        }
        match tex.get(&o.exe).and_then(|t| t.as_ref()) {
            Some(t) => {
                p.image(t.id(), entero(Rect::from_center_size(q.center(), vec2(30.0, 30.0))), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                p.text(q.center(), egui::Align2::CENTER_CENTER, o.nombre.chars().next().unwrap_or('?'), FontId::proportional(17.0), tinta());
            }
        }
        if resp.clicked() || resp.secondary_clicked() {
            pedido = Some((o.clone(), resp.secondary_clicked()));
        }
    }
    let g = tablero::recortado(ui, dice, 13.0, tinta_suave(), r.width() - 8.0);
    ui.painter().galley(r.min + vec2(4.0, 0.0), g, tinta_suave());
    pedido
}

impl Barra {
    /// Lo que lleva la carpeta, y su nombre, que se puede cambiar. Devuelve la app que se pulsa, y si con el botón derecho.
    fn grupo_ui(&mut self, ui: &mut egui::Ui) -> Option<(Entrada, bool)> {
        let g = self.apps.iter().position(|a| a.ruta == self.grupo)?;
        let r = ui.max_rect();
        let mut pedido = None;
        let mut dice = None;
        for (i, a) in self.apps[g].dentro.iter().enumerate() {
            let en = r.min + vec2((i % FICHAS) as f32 * FICHA, 24.0 + (i / FICHAS) as f32 * FICHA);
            let q = Rect::from_min_size(en, vec2(FICHA, FICHA));
            let resp = ui.interact(q, Id::new(("de-grupo", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                dice = Some(a.nombre.clone());
                ui.painter().rect_filled(q.shrink(2.0), CornerRadius::same(14), capa(2));
            }
            match self.tex.get(&a.ruta).and_then(|t| t.as_ref()) {
                Some(t) => {
                    ui.painter().image(t.id(), entero(Rect::from_center_size(q.center(), vec2(34.0, 34.0))), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                None => {
                    ui.painter().text(q.center(), egui::Align2::CENTER_CENTER, a.nombre.chars().next().unwrap_or('?'), FontId::proportional(17.0), tinta());
                }
            }
            if resp.clicked() || resp.secondary_clicked() {
                pedido = Some((a.clone(), resp.secondary_clicked()));
            }
        }
        let zona = Rect::from_min_size(r.min + vec2(4.0, -2.0), vec2(r.width() - 8.0, 20.0));
        let id = Id::new("nombre-grupo");
        if let Some(t) = dice.filter(|_| !ui.memory(|m| m.has_focus(id))) {
            let t = tablero::recortado(ui, &t, 13.0, tinta_suave(), zona.width());
            ui.painter().galley(zona.min + vec2(0.0, 2.0), t, tinta_suave());
        } else {
            let mut t = self.apps[g].nombre.clone();
            let e = egui::TextEdit::singleline(&mut t).id(id).frame(false).margin(egui::Margin::ZERO).font(fuerte(13.5)).text_color(tinta()).char_limit(28).hint_text(di("Nombre"));
            let resp = ui.put(zona, e).on_hover_text(di("Clic para cambiar el nombre"));
            if resp.changed() {
                self.apps[g].nombre = t;
            }
            if resp.lost_focus() {
                if self.apps[g].nombre.trim().is_empty() {
                    self.apps[g].nombre = di("Carpeta").into();
                }
                guardar_lista(&self.apps);
            }
        }
        pedido
    }

    /// Dónde va un panel de ese tamaño, junto a la barra y a la altura de `a`.
    fn cajon(&self, f: Rect, mon: Rect, a: f32, tam: egui::Vec2, ppp: f32) -> cajon::Sitio {
        if tema::una_pieza() {
            cajon::Sitio::con_marco(self.borde, f, mon, a, tam, self.marco.grosor() as f32 / ppp)
        } else {
            cajon::Sitio::nuevo(self.borde, f, mon, a, tam)
        }
    }

    fn alternar_panel(&mut self, ctx: &Context, p: Panel) {
        if self.panel == Some(p) {
            self.panel_mov.cerrar();
            return;
        }
        // Si acaba de cerrarse porque se hizo clic en la barra, ese mismo clic no lo reabre.
        if let Some((q, t)) = self.panel_cierre {
            if q == p && t.elapsed().as_millis() < 350 {
                self.panel_cierre = None;
                return;
            }
        }
        self.tablero.cerrar();
        self.panel = Some(p);
        self.panel_foco = false;
        self.panel_recortado = false;
        self.panel_mov = cajon::Movimiento::nuevo();
        match p {
            Panel::Calendario => {
                let t = unsafe { GetLocalTime() };
                self.mes = (t.wYear as i32, t.wMonth as u32);
            }
            Panel::Rapido => self.rapidos.abrir(ctx),
            Panel::Ocultos => {
                self.ocultos = ocultos::lista();
                for o in self.ocultos.iter().filter(|o| !self.tex.contains_key(&o.exe)) {
                    self.cargador.pedir(&o.exe, iconos::LADO);
                }
            }
            Panel::Repisa => self.repisa.abrir(ctx),
            Panel::Grupo | Panel::Avisos | Panel::Aviso(_) => {}
        }
    }

    /// Panel flotante propio (ajustes rápidos o calendario), junto a la barra.
    fn panel_ui(&mut self, ctx: &Context) {
        let Some(panel) = self.panel else { return };
        let ppp = ctx.pixels_per_point();
        let (vis_w, vis_h) = match panel {
            Panel::Rapido => (372.0f32, self.rapidos.alto()),
            Panel::Aviso(_) => (320.0, 148.0),
            Panel::Avisos => self.avisos.medida(),
            Panel::Repisa => self.repisa.medida(),
            Panel::Ocultos => ocultos_medida(self.ocultos.len()),
            Panel::Grupo => ocultos_medida(self.apps.iter().find(|a| a.ruta == self.grupo).map_or(1, |a| a.dentro.len())),
            Panel::Calendario => (344.0 + 16.0 + tablero::ANCHO, 470.0),
        };
        let (ix, iy) = (vis_w, vis_h);
        let mon = mi_pantalla() / ppp;
        // En una pantalla baja no cabe entero: se desplaza.
        let vis_h = vis_h.min(mon.height() - 50.0);
        let iy = iy.min(vis_h);
        if vis_h != self.panel_alto {
            (self.panel_alto, self.panel_recortado) = (vis_h, false);
        }
        let f = self
            .franja
            .map(|r| Rect::from_min_max(r.min / ppp, r.max / ppp))
            .unwrap_or(Rect::from_min_size(pos2(60.0, 0.0), vec2(96.0, 1080.0)));
        let ancla = match panel {
            Panel::Rapido => self.ancla_bandeja,
            Panel::Ocultos => self.ancla_ocultos,
            // Centrada en su icono.
            Panel::Grupo => self.ancla_grupo + vec2(ix / 2.0 - 40.0, iy / 2.0 - 36.0),
            Panel::Avisos => self.ancla_avisos,
            Panel::Repisa => self.ancla_repisa,
            Panel::Calendario | Panel::Aviso(_) => self.ancla_reloj,
        };
        let a = if matches!(self.borde, Borde::Izquierda | Borde::Derecha) { ancla.y + 36.0 - iy } else { ancla.x + 40.0 - ix };
        let sitio = self.cajon(f, mon, a, vec2(ix, iy), ppp);
        let mut cerrar = false;
        let mut de_windows = false;
        let mut pedido = None;
        let mut de_grupo = None;
        let mut de_repisa = None;
        let id = match panel {
            Panel::Rapido => "panel-rapido",
            Panel::Calendario => "panel-calendario",
            Panel::Ocultos => "panel-ocultos",
            Panel::Grupo => "panel-grupo",
            Panel::Aviso(_) => "panel-aviso",
            Panel::Avisos => "panel-avisos",
            Panel::Repisa => "panel-repisa",
        };
        let titulo = format!("PersonalizadorBarra {id}");
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of(id),
            egui::ViewportBuilder::default()
                .with_title(titulo.clone())
                .with_inner_size(sitio.tam)
                .with_position(sitio.pos)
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
                    let plano = ui.layer_id();
                    ui.set_opacity(self.panel_mov.opacidad(&sitio));
                    sitio.pintar(ui.painter());
                    let dentro = sitio.dentro.shrink(18.0);
                    let mut ui = ui.new_child(
                        egui::UiBuilder::new()
                            .max_rect(dentro)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    let ui = &mut ui;
                    ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                    match panel {
                        Panel::Rapido => {
                            egui::ScrollArea::vertical().show(ui, |ui| self.contenido_rapido(ui, &mut cerrar));
                        }
                        Panel::Aviso(m) => {
                            let (fuera, mas) = rapidos::aviso_ui(ui, m);
                            if let Some(m) = mas {
                                self.rapidos.empezar(m);
                            }
                            cerrar |= fuera;
                        }
                        Panel::Avisos => {
                            let (fuera, w) = self.avisos.ui(ui);
                            (cerrar, de_windows) = (cerrar || fuera, w);
                        }
                        Panel::Repisa => {
                            let v: Vec<PathBuf> = ui.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
                            if !v.is_empty() {
                                self.repisa.dejar(&v);
                            }
                            let (fuera, p) = self.repisa.ui(ui, otras::ventana_mia(&titulo).ok());
                            cerrar |= fuera || p.is_some();
                            de_repisa = p;
                        }
                        Panel::Ocultos => {
                            pedido = ocultos_ui(ui, &self.ocultos, &self.tex);
                            cerrar |= pedido.is_some();
                        }
                        Panel::Grupo => {
                            de_grupo = self.grupo_ui(ui);
                            cerrar |= de_grupo.is_some();
                        }
                        Panel::Calendario => {
                            let (izq, der) = dentro.split_left_right_at_x(dentro.right() - tablero::ANCHO);
                            self.tablero.ui(ui, der, &mut cerrar);
                            let mut izq = ui.new_child(egui::UiBuilder::new().max_rect(izq.with_max_x(izq.right() - 16.0)));
                            self.contenido_calendario(&mut izq, &mut cerrar);
                        }
                    }
                    self.panel_mov.mover(ui.ctx(), plano, &sitio);
                });
                // La ventana es rectangular: se recorta con esquinas redondeadas.
                if !self.panel_recortado {
                    self.panel_recortado = vestir_panel(&titulo, sitio.tam.x * ppp, sitio.tam.y * ppp, sitio.recorte() * ppp);
                }
                ctx.request_repaint_after(Duration::from_millis(500));
            },
        );
        if de_windows {
            tecla_windows(Some(0x4E)); // Win+N
        }
        if cerrar && !self.panel_mov.cerrando() {
            self.panel_mov.cerrar();
            ctx.request_repaint();
        }
        if self.panel_mov.cerrado() {
            self.panel_cierre = Some((panel, Instant::now()));
            self.panel = None;
            self.tablero.cerrar();
        }
        if self.panel != Some(Panel::Repisa) {
            self.repisa.cerrar();
        }
        match de_repisa {
            Some(repisa::Pide::Abrir(r)) => abrir(&r),
            Some(repisa::Pide::Menu(r)) => {
                let v = vec![
                    menu::orden(di("Abrir"), Accion::AbrirRuta(r.clone())),
                    menu::orden(di("Mostrar en la carpeta"), Accion::MostrarEnCarpeta(r.clone())),
                    menu::orden(di("Quitar de la repisa"), Accion::DeRepisa(r)),
                ];
                let fr = self.franja.unwrap_or(Rect::NOTHING);
                let z = (fr.left() as i32, fr.top() as i32, fr.right() as i32, fr.bottom() as i32);
                self.menu_abierto = Some(menu::abrir(v, self.borde, z, ctx.clone()));
            }
            None => {}
        }
        if self.panel != Some(Panel::Ocultos) && !self.ocultos.is_empty() {
            // Sus iconos solo hacen falta con el panel abierto; los que use la barra se vuelven a pedir.
            for o in std::mem::take(&mut self.ocultos) {
                if !grupos::sueltas(&self.apps).any(|a| a.ruta == o.exe) && !self.ventanas.iter().any(|v| v.exe.eq_ignore_ascii_case(&o.exe)) {
                    self.tex.remove(&o.exe);
                }
            }
        }
        match de_grupo {
            Some((a, false)) => match self.huecos().iter().flat_map(|h| &h.dentro).find(|d| d.0.ruta == a.ruta).and_then(|d| d.1.first()) {
                Some(w) => activar(*w),
                None => abrir(&a.ruta),
            },
            Some((a, true)) => {
                let v = vec![
                    menu::orden(di("Abrir"), Accion::AbrirRuta(a.ruta.clone())),
                    menu::orden(di("Sacar de la carpeta"), Accion::DelGrupo(a.ruta.clone())),
                    menu::orden(di("Desanclar de la barra"), Accion::Quitar(a.ruta.clone())),
                ];
                let fr = self.franja.unwrap_or(Rect::NOTHING);
                let z = (fr.left() as i32, fr.top() as i32, fr.right() as i32, fr.bottom() as i32);
                self.menu_abierto = Some(menu::abrir(v, self.borde, z, ctx.clone()));
            }
            None => {}
        }
        match pedido {
            Some((o, false)) => match self.ventanas.iter().find(|v| v.exe.eq_ignore_ascii_case(&o.exe)) {
                Some(v) => activar(v.id),
                None => abrir(&o.ruta()),
            },
            Some((o, true)) => {
                let mut v = vec![menu::orden(di("Abrir"), Accion::AbrirRuta(o.ruta())), menu::orden(di("Mostrar en su carpeta"), Accion::MostrarEnCarpeta(o.exe.clone()))];
                if o.se_puede_terminar() {
                    v.extend([menu::Nodo::Raya, menu::orden(di("Finalizar tarea"), Accion::Terminar(o.exe.clone()))]);
                }
                let fr = self.franja.unwrap_or(Rect::NOTHING);
                let z = (fr.left() as i32, fr.top() as i32, fr.right() as i32, fr.bottom() as i32);
                self.menu_abierto = Some(menu::abrir(v, self.borde, z, ctx.clone()));
            }
            None => {}
        }
    }

    fn contenido_rapido(&mut self, ui: &mut egui::Ui, cerrar: &mut bool) {
        use rapidos::Pedido;
        match self.rapidos.ui(ui, &self.sistema) {
            Some(Pedido::Cerrar) => *cerrar = true,
            Some(Pedido::Abrir(u)) => {
                sistema::abrir_ajustes(u);
                *cerrar = true;
            }
            Some(Pedido::Orden(o)) => {
                self.cumplir(o);
                *cerrar = true;
            }
            Some(Pedido::Silencio) => {
                sistema::alternar_silencio();
                self.vigia.ya();
            }
            Some(Pedido::Volumen(v)) => {
                sistema::fijar_volumen(v);
                self.sistema.volumen = v;
                self.sistema.silencio = false;
            }
            None => {}
        }
    }

    fn contenido_calendario(&mut self, ui: &mut egui::Ui, cerrar: &mut bool) {
        let t = unsafe { GetLocalTime() };
        let hoy = (t.wYear as i32, t.wMonth as u32, t.wDay as u32);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
                let mut j = egui::text::LayoutJob::default();
                j.append(&format!("{:02}", t.wHour), 0.0, egui::TextFormat::simple(titular(36.0), acento()));
                j.append(&format!(":{:02}", t.wMinute), 0.0, egui::TextFormat::simple(titular(36.0), tinta()));
                ui.label(j);
                ui.label(
                    egui::RichText::new(idioma::fecha(t.wDayOfWeek as usize, t.wDay, t.wMonth as usize))
                    .font(fuerte(13.5))
                    .color(segundo()),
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
                egui::RichText::new(idioma::mes_y_ano(idioma::meses_largo()[(m - 1) as usize], a))
                    .font(fuerte(15.0))
                    .color(tinta()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let flecha = |ui: &mut egui::Ui, abajo: bool| -> bool {
                    let (rc, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().circle_filled(rc.center(), 14.0, capa(2));
                    }
                    let c = rc.center();
                    let d = if abajo { 1.0 } else { -1.0 };
                    ui.painter().add(egui::Shape::convex_polygon(
                        vec![c + vec2(-4.5, -2.5 * d), c + vec2(4.5, -2.5 * d), c + vec2(0.0, 3.0 * d)],
                        tinta(),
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
                if pildora(ui, di("Hoy"), None).clicked() {
                    self.mes = (hoy.0, hoy.1);
                }
            });
        });

        // Cuadrícula
        let ancho_col = ui.available_width() / 7.0;
        let (rc, _) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::hover());
        for (k, d) in idioma::dias_corto().iter().enumerate() {
            ui.painter().text(
                pos2(rc.left() + ancho_col * (k as f32 + 0.5), rc.center().y),
                egui::Align2::CENTER_CENTER,
                d,
                fuerte(11.0),
                tinta_suave(),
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
                    p.circle_filled(c, 16.0, capa(2));
                }
                p.text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    num.to_string(),
                    if es_hoy { fuerte(14.0) } else { FontId::proportional(14.0) },
                    if es_hoy {
                        sobre_acento()
                    } else if otro {
                        blanco(70)
                    } else {
                        tinta()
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
                if pildora(ui, di("Notificaciones de Windows"), None).clicked() {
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
        soltar();
        iconos_escritorio(true);
        if let Some(c) = self.cristal.take() {
            unsafe {
                let _ = DestroyWindow(hwnd(c));
            }
        }
        if let Some(h) = self.hwnd {
            liberar_reserva(hwnd(h));
        }
        if otras::soy() {
            escritorio::despues(false);
        }
    }
}

fn largo_reposo(huecos: usize) -> f32 {
    let n = huecos.max(1) as f32;
    n * med::base() + (n - 1.0) * med::hueco() + med::salto() + 2.0 * med::margen() + med::asa() + cola() + 2.0 * PAD
}

fn hora_y_fecha(r: med::Reloj) -> (String, String) {
    let t = unsafe { GetLocalTime() };
    (
        r.hora(t.wHour, t.wMinute, t.wSecond),
        idioma::fecha_corta(t.wDay, t.wMonth as usize),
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

/// Se está cambiando el tamaño con el ratón. Se guarda el zoom de partida.
#[derive(Clone, Copy, Debug)]
enum Redim {
    /// Por la punta: cuenta lo que se aleja del centro de la pantalla.
    Punta(f32, f32),
    /// Por el lado de dentro, en píxeles desde el borde de la pantalla: la barra sigue al ratón.
    Lado(f32, f32),
}

impl Redim {
    /// `grueso`: lo que mide la barra de ancho con el zoom a 1, en píxeles.
    fn zoom(self, desde_centro: f32, desde_borde: f32, grueso: f32) -> f32 {
        let z = match self {
            Redim::Punta(z0, d0) => z0 * desde_centro / d0,
            Redim::Lado(z0, d0) => z0 + (desde_borde - d0) / grueso,
        };
        (z.clamp(ZOOM_MIN, ZOOM_MAX) * 100.0).round() / 100.0
    }
}

/// Del cursor al borde de la pantalla en el que está la barra.
fn hasta_el_borde(b: Borde, m: Rect, (x, y): (f32, f32)) -> f32 {
    match b {
        Borde::Izquierda => x - m.left(),
        Borde::Derecha => m.right() - x,
        Borde::Arriba => y - m.top(),
        Borde::Abajo => m.bottom() - y,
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
                (self.region, self.asentada, self.reservado) = (None, None, None);
                self.desenfoque.clear();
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
            self.avisos.mirar(&self.sistema);
            if self.nueva.hay() && !std::mem::replace(&mut self.nueva_dicha, true) {
                self.avisos.poner(avisos::Tipo::Version, di("Hay una versión nueva"), di("Se pondrá sola cuando no uses el equipo.").into());
            }
        }
        if self.ultimo_escaneo.elapsed().as_millis() > 400 {
            self.ultimo_escaneo = Instant::now();
            pantallas::actualizar();
            if !otras::soy() {
                if atajos::mirar(&mut self.atajos_de) {
                    lanzador::cambiar_atajo(self.atajo, self.boton_lanzador, self.numeros);
                }
                for n in atajos::ocupados() {
                    self.avisos.poner(avisos::Tipo::Teclas, di("Un atajo no funciona"), frase!("{n} ya lo usa otro programa."));
                }
            }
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
                lanzador::cambiar_atajo(a.atajo, a.boton_lanzador, a.numeros);
                self.numeros = a.numeros;
                self.nueva.permitir(a.actualizar && !otras::soy());
                self.solo_suyas = a.solo_suyas;
                (self.esconder, self.iconos, self.reloj, self.rueda, self.apagado) = (a.esconder, a.iconos, a.reloj, a.rueda, a.apagado);
                med::ordenar(&a.orden, &a.sin);
                (self.logo, self.logo_siempre, self.con_ave) = (a.logo, a.logo_siempre, a.ave);
                let imagen = a.logo == med::Logo::Imagen;
                self.logo_vivo = if imagen { logo::Animado::abrir(ctx, &logo::archivo()) } else { None };
                self.logo_tex = match &self.logo_vivo {
                    Some(l) => Some(l.tex.clone()),
                    None if imagen => image::open(archivo_logo()).ok().map(|i| textura(ctx, "logo", iconos::LADO, &i.to_rgba8())),
                    None => None,
                };
                if otras::soy() && tema::leer() {
                    colores(ctx);
                }
                self.quiere = (a.escritorios, a.temperatura, a.ocultos);
                (self.campana, self.quiere_mayus, self.quiere_repisa) = (a.campana, a.mayus, (a.repisa, a.repisa_vacia));
                VER_TITULO.store(a.titulo, std::sync::atomic::Ordering::Relaxed);
                self.lateral.modo = a.lateral;
                med::mover(a.raton, a.animar);
                animaciones::ajustar(a.animaciones);
                self.ultimo_sistema = Instant::now() - Duration::from_secs(10);
            }
            // Lo que se ancla en una barra sale en las demás, y lo que se deja en la repisa también.
            self.repisa.mirar();
            let de = std::fs::metadata(archivo()).and_then(|m| m.modified()).ok();
            if de != self.lista_de && self.arrastre.is_none() {
                let nueva = cargar_lista();
                let suyas: Vec<String> = nueva.iter().map(|a| a.ruta.clone()).collect();
                if self.apps != nueva {
                    self.apps = nueva;
                    self.orden.retain(|c| !suyas.contains(c));
                    self.orden.splice(0..0, suyas);
                }
                self.lista_de = de;
            }
            // Al actualizarse la barra se cierra un momento: se espera a que nadie use el equipo.
            if self.nueva.hay() && sin_nadie() && !ambiente::pantalla_completa() && self.menu_abierto.is_none() && self.panel.is_none() && self.ayudante.is_none() {
                self.nueva.poner();
            }
        }

        self.lateral.poner(self.lateral.modo, self.borde);
        if self.arrastre.is_none() {
            use std::sync::atomic::Ordering::Relaxed;
            let hay = self.sistema.escritorio.1;
            ESCRITORIOS.store(if self.quiere.0 && hay > 1 { hay.min(MAX_ESCRITORIOS) } else { 0 }, Relaxed);
            TEMPERATURA.store(self.grados.is_some(), Relaxed);
            OCULTOS.store(self.quiere.2, Relaxed);
            AVISOS.store(self.campana == avisos::Campana::Siempre || self.campana == avisos::Campana::SiHay && self.avisos.hay(), Relaxed);
            REPISA.store(self.quiere_repisa.0 == avisos::Campana::Siempre || self.quiere_repisa.0 == avisos::Campana::SiHay && self.repisa.cuantos() > 0, Relaxed);
            APAGAR.store(self.apagado, Relaxed);
            MAYUS.store(self.quiere_mayus && vigia::mayusculas(), Relaxed);
        }
        let otro_aspecto = self.aspecto != tema::vez();
        if otro_aspecto || self.ultimo_sistema.elapsed().as_millis() > 1200 {
            self.ultimo_sistema = Instant::now();
            self.grados = if self.quiere.1 { self.tablero.clima_al_dia(ctx).map(|t| (t.temp, t.codigo, t.de_dia)) } else { None };
            if tema::seguir_windows() {
                colores(ctx);
                if !otras::soy() {
                    widgets::avisar(widgets::Que::Color);
                }
            }
            if self.aspecto != tema::vez() {
                self.aspecto = tema::vez();
                self.desenfoque.clear();
                if let Some(c) = self.cristal {
                    acrilico(hwnd(c));
                }
                if let Some(g) = self.guia {
                    acrilico(hwnd(g));
                }
            }
            let t = tema::actual().material == Material::Cristal && transparencia_del_sistema();
            if t != self.transparencia {
                self.transparencia = t;
                DESENFOQUE_REAL.store(t, std::sync::atomic::Ordering::Relaxed);
                self.desenfoque.clear();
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
        let trae: Vec<PathBuf> = ctx.input(|i| i.raw.hovered_files.iter().filter_map(|f| f.path.clone()).collect());
        if !trae.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(80)); // el ratón no avisa mientras lleva archivos
        }
        let sobre_bandeja = (!trae.is_empty() || !soltados.is_empty()) && {
            let mut p = windows::Win32::Foundation::POINT::default();
            let _ = unsafe { GetCursorPos(&mut p) };
            self.zona_bandeja.contains(pos2(p.x as f32, p.y as f32) / ppp)
        };
        // Los programas se anclan, si no se sueltan justo en los botones; lo demás va a la repisa.
        let con_repisa = self.quiere_repisa.0 != avisos::Campana::No;
        let a_repisa = |p: &PathBuf| con_repisa && (sobre_bandeja || !es_programa(p));
        let trae = (!trae.is_empty()).then(|| trae.iter().any(a_repisa));
        let (dejados, programas): (Vec<_>, Vec<_>) = soltados.into_iter().partition(a_repisa);
        if !dejados.is_empty() {
            self.repisa.dejar(&dejados);
        }
        for p in programas {
            self.repisa.en_casa();
            self.anadir(p);
        }
        self.repisa.volver(self.quiere_repisa.1);

        let huecos = self.huecos();
        let n = huecos.len();
        let borde = self.borde;
        let vertical = matches!(borde, Borde::Izquierda | Borde::Derecha);
        let forma = tema::actual().forma;
        let completa = forma == Forma::Completa;
        med::ajustar(self.iconos, self.reloj, vertical);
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
        for ruta in huecos.iter().filter(|h| h.tipo == Tipo::App).map(|h| &h.ruta).chain(huecos.iter().flat_map(|h| h.dentro.iter().map(|d| &d.0.ruta))) {
            if !ruta.is_empty() && !self.tex.contains_key(ruta) {
                let t = iconos::copia(ruta).map(|i| textura(ctx, ruta, iconos::LADO, &i));
                self.tex.insert(ruta.clone(), t);
                self.cargador.pedir(ruta, iconos::LADO);
                let ya = std::time::Instant::now();
                for ms in [500, 3000, 15000] {
                    self.repaso.push((ya + Duration::from_millis(ms), ruta.clone()));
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
        let panel = med::panel();
        // Solo cuenta el ratón sobre lo que se ve. El sitio de la etiqueta y del saltito también es de la ventana: si
        // contara, al salir despacio la barra seguiría grande y taparía los clics de lo que tiene al lado.
        let max_esc = huecos.iter().filter_map(|h| self.escala.get(&h.clave)).fold(1.0f32, |a, b| a.max(*b));
        let alcance_icono = panel.max(med::margen() + med::base() * max_esc) + 1.0;
        let (encima, asomado) = puntero.map_or((false, false), |p| {
            let (cruz, desvio) = desde_el_borde(borde, ctx.screen_rect(), p);
            let a_lo_largo = completa || desvio.abs() <= reposo / 2.0;
            ((a_lo_largo && cruz <= panel) || ctx.input(|i| i.pointer.any_down()), a_lo_largo && cruz <= alcance_icono)
        });
        // Quien solo pasa por encima, camino de otro sitio, no la mueve.
        let pulsando = ctx.input(|i| i.pointer.any_down());
        if let Some(falta) = self.estancia.mirar(puntero.filter(|_| encima || asomado), pulsando, Instant::now()) {
            ctx.request_repaint_after(falta);
        }
        let atenta = self.estancia.vale;
        let (encima, asomado) = (encima && atenta, asomado && atenta);
        let saltando = huecos.iter().any(|h| self.rebote.contains_key(&h.clave));
        let holgada = encima || menu || saltando || self.arrastre.is_some();
        let grande = holgada || asomado || moviendo;
        let quieta = panel + 2.0 * PAD;
        // Escondida: se va un momento después de dejar de usarla, y vuelve en cuanto el ratón toca el borde.
        let (con_numeros, falta) = if self.numeros && !otras::soy() { numeros::a_la_vista() } else { (false, None) };
        if let Some(d) = falta {
            ctx.request_repaint_after(d);
        }
        let en_uso = grande || con_numeros || self.menu_abierto.is_some() || self.panel.is_some() || self.selector || self.lanzador.abierto() || self.miniaturas.a_la_vista() || self.asa || self.tapada.is_some();
        if !self.esconder || en_uso {
            self.vista.1 = Instant::now();
        }
        const SE_QUEDA: Duration = Duration::from_millis(650);
        let ver = !self.esconder || self.vista.1.elapsed() < SE_QUEDA;
        if let Some(l) = &mut self.logo_vivo {
            // Si no se ve, o no hay nadie delante, no se mueve.
            if ver && med::animar() && !ambiente::pantalla_completa() && vigia::sin_tocar() < 300_000 {
                if let Some(falta) = l.paso(self.logo_siempre || self.logo_sobre, Instant::now()) {
                    ctx.request_repaint_after(falta);
                }
            } else {
                l.parar();
            }
        }
        if ver && self.esconder && !en_uso {
            ctx.request_repaint_after(SE_QUEDA.saturating_sub(self.vista.1.elapsed()) + Duration::from_millis(10));
        }
        let meta = if ver { 1.0 } else { 0.0 };
        self.vista.0 += (meta - self.vista.0) * if med::animar() { 1.0 - (-dt * 16.0).exp() } else { 1.0 };
        if (self.vista.0 - meta).abs() < 0.02 {
            self.vista.0 = meta;
        } else {
            ctx.request_repaint();
        }
        let (largo, grosor) = if holgada {
            (
                reposo + med::base() * (med::escala_max() - 1.0) * 3.0 + if menu { MENU_LIBRE } else { 0.0 },
                med::base() * med::escala_max() + 2.0 * med::margen() + 2.0 * PAD + ARRIBA_LIBRE + if menu { MENU_LIBRE } else { 0.0 },
            )
        } else if grande {
            // Lo justo para el icono ampliado.
            (reposo, quieta.max(PAD + med::margen() + med::base() * med::escala_max() + 4.0))
        } else {
            (reposo, quieta)
        };
        let largo = if completa { ctx.screen_rect().size().max_elem() } else { largo };
        // La ventana tiene siempre el tamaño máximo y recorre todo el borde: así no se mueve ni parpadea, tampoco
        // cuando se abre un programa y la barra crece. Lo que se ve y se puede pulsar lo limita una región.
        let libre = if vertical { LADO_LIBRE } else { ARRIBA_LIBRE };
        let grosor_max = med::base() * med::escala_max() + 2.0 * med::margen() + 2.0 * PAD + libre + MENU_LIBRE;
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
                if !otras::soy() {
                    modo::autoocultar(true);
                }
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
        let ancho_franja = panel + 2.0 * aire();
        let grosor_reserva = (ancho_franja * nativo * zoom_ef).round() as i32;
        let en_pixeles = |r: RECT| {
            Rect::from_min_max(pos2(r.left as f32, r.top as f32), pos2(r.right as f32, r.bottom as f32))
        };
        if self.tapada.is_some() {
            self.franja = Some(en_pixeles(franja_de(borde, grosor_reserva, pantalla)));
        }
        if let Some(h) = self.hwnd {
            if self.tray != 0 && self.esconder {
                self.franja = Some(en_pixeles(franja_de(borde, grosor_reserva, pantalla)));
                self.asentada.get_or_insert_with(Instant::now);
                if self.reservado != Some((borde, 0)) {
                    escritorio::antes();
                    if self.reservado.is_some_and(|r| r.1 != 0) {
                        liberar_reserva(hwnd(h));
                    }
                    escritorio::despues(self.reservado.is_none());
                    self.reservado = Some((borde, 0));
                }
            } else if self.tray != 0 && self.reservado != Some((borde, grosor_reserva)) && self.redim.is_none() {
                let nueva_reserva = self.reservado.is_none_or(|r| r.1 == 0);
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
                Borde::Izquierda => Rect::from_min_size(a.min, vec2(ancho_franja, a.height())),
                Borde::Derecha => Rect::from_min_max(pos2(a.right() - ancho_franja, a.top()), a.max),
                Borde::Abajo => Rect::from_min_max(pos2(a.left(), a.bottom() - ancho_franja), a.max),
                Borde::Arriba => Rect::from_min_size(a.min, vec2(a.width(), ancho_franja)),
            }
        });
        let pos = match borde {
            Borde::Abajo => pos2(f.center().x - nueva.x / 2.0, f.bottom() - aire() - panel - PAD),
            Borde::Izquierda => pos2(f.left() + aire() - PAD, f.center().y - nueva.y / 2.0),
            Borde::Derecha => pos2(f.right() - aire() - panel - PAD, f.center().y - nueva.y / 2.0),
            Borde::Arriba => pos2(f.center().x - nueva.x / 2.0, f.top() + aire() - PAD),
        };
        // Abajo: la ventana crece hacia arriba, así que se ancla por su borde inferior.
        let pos = if borde == Borde::Abajo {
            pos2(pos.x, f.bottom() - aire() + PAD - nueva.y)
        } else if borde == Borde::Derecha {
            pos2(f.right() - aire() + PAD - nueva.x, pos.y)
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
            let medio = if completa { f32::MAX } else { (reposo - 2.0 * PAD) * ppp / 2.0 };
            let c = if vertical { fr.height() / 2.0 } else { fr.width() / 2.0 };
            ambiente::poner(ambiente::Escena {
                franja: (fr.left() as i32, fr.top() as i32, fr.right() as i32, fr.bottom() as i32),
                borde,
                barra: h,
                tramo: ((c - medio).max(0.0) as i32, (c + medio).min(2.0 * c) as i32),
                activo: self.ambiente && !self.esconder && tema::actual().material != Material::Solido,
            });
            let ahora = (ambiente::luz(), ambiente::presencia());
            if (ahora.0 - self.luz_vista.0).abs() + (ahora.1 - self.luz_vista.1).abs() > ambiente::SE_NOTA {
                self.luz_vista = ahora;
                ctx.request_repaint();
            }
        }

        let mut accion: Option<Accion> = None;
        let mut menu_nuevo: Option<Vec<menu::Nodo>> = None;
        let mut panel_vista: Vec<Rect> = vec![];
        let mut plumas: Vec<pluma::Pluma> = vec![];
        let mut region_vista: Option<(Rect, Option<Rect>)> = None;
        let mut icono_sobre: Option<(usize, Rect)> = None;
        let mut sitios: Vec<Rect> = vec![];
        // El ratón está sobre algo que ya usa la rueda.
        let mut en_bandeja = false;
        let mut pulsado: Option<(usize, Rect)> = None;
        let (hora, fecha) = hora_y_fecha(self.reloj);

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                ui.set_opacity(self.opacidad * self.vista.0);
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
                let bloques = tema::bloques();
                let cola = cola(); // divisor + bandeja + divisor + reloj
                let total_reposo = n as f32 * med::base() + (n as f32 - 1.0) * med::hueco() + med::salto() + cola;
                // De punta a punta, lo demás va al final. Los iconos, al principio; en el original van en el centro y, si
                // no caben así, se corren.
                let medio_eje = if vertical { f.height() } else { f.width() } / 2.0;
                let fin_eje = cx + medio_eje;
                let al_principio = cx - medio_eje + med::margen() + med::asa();
                let inicio = if completa && !bloques {
                    let iconos = total_reposo - cola;
                    (cx - iconos / 2.0).min(fin_eje - med::margen() - cola - iconos).max(al_principio)
                } else if completa {
                    al_principio
                } else {
                    cx - total_reposo / 2.0 + med::asa() / 2.0
                };
                let tras_logo = med::salto();
                let centro = |i: usize| inicio + if i > 0 { tras_logo } else { 0.0 } + i as f32 * (med::base() + med::hueco()) + med::base() / 2.0;

                // Distancia del cursor hacia fuera desde el borde del panel: solo se amplía
                // cuando está sobre la barra, no sobre un menú o una etiqueta.
                let sobre_barra = puntero.filter(|_| atenta).filter(|p| {
                    let cruz = desde_el_borde(borde, r, *p).0;
                    let largo = a_lo_largo(*p);
                    !self.asa
                        && self.arrastre.is_none()
                        && cruz >= -2.0
                        && cruz <= alcance_icono
                        && largo >= inicio - med::margen() - med::asa()
                        && largo <= inicio + total_reposo + med::margen()
                });
                self.anima = false;
                for (i, h) in huecos.iter().enumerate() {
                    let objetivo = match sobre_barra {
                        Some(p) => {
                            let d = (a_lo_largo(p) - centro(i)).abs();
                            1.0 + (med::escala_max() - 1.0) * (-(d / med::alcance()).powi(2)).exp()
                        }
                        None if self.asa => 1.0,
                        None if menu => *self.escala.get(&h.clave).unwrap_or(&1.0),
                        None => 1.0,
                    };
                    let e = self.escala.entry(h.clave.clone()).or_insert(1.0);
                    *e += (objetivo - *e) * if med::escala_max() > 1.0 { 1.0 - (-dt * 18.0).exp() } else { 1.0 };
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
                let extra_n: f32 = escalas.iter().map(|s| med::base() * (s - 1.0)).sum();
                let hueco_v = if n > 1 { (med::hueco() - extra_n / (n as f32 - 1.0)).max(1.0) } else { med::hueco() };
                let ancho_iconos: f32 =
                    escalas.iter().map(|s| med::base() * s).sum::<f32>() + (n as f32 - 1.0) * hueco_v + tras_logo;
                let ancho_total = ancho_iconos + cola;
                let x0 = inicio - (ancho_total - total_reposo) / 2.0;
                // Dónde acaban los iconos, y dónde empieza y acaba lo que va detrás.
                let fin_iconos = x0 + ancho_iconos;
                let x_cola = if completa { fin_eje - med::margen() - cola } else { fin_iconos };
                let extremo = x_cola + cola + med::margen();
                let x_div = x_cola + paso_grupo();
                let x_ban = x_div + 1.0 + paso_grupo();
                let x_div2 = x_ban + bandeja() + paso_grupo();
                let x_rel = x_div2 + 1.0 + paso_grupo();

                // ---- panel de vidrio
                let principio = if completa { cx - medio_eje } else { x0 - med::margen() - med::asa() };
                let panel_rect = caja(principio, 0.0, extremo, panel);
                // Pegada al borde, llena justo la franja reservada: ni se queda corta ni pisa la ventana de al lado.
                let panel_rect = match self.franja.filter(|_| aire() == 0.0) {
                    Some(fr) => {
                        let en = |v: f32, w: f32| (v - (w * ppp).round()) / ppp;
                        let mut q = panel_rect;
                        if vertical {
                            (q.min.x, q.max.x) = (r.min.x + en(fr.left(), pos.x), r.min.x + en(fr.right(), pos.x));
                        } else {
                            (q.min.y, q.max.y) = (r.min.y + en(fr.top(), pos.y), r.min.y + en(fr.bottom(), pos.y));
                        }
                        q
                    }
                    None => panel_rect,
                };
                panel_vista = match forma {
                    Forma::Islas => [(principio, x_div - 4.0), (x_div + 5.0, x_div2 - 4.0), (x_div2 + 5.0, extremo)]
                        .map(|(a, b)| caja(a, 0.0, b, panel))
                        .to_vec(),
                    _ => vec![panel_rect],
                };
                let aya = tema::aya();
                if aya {
                    // El inicio, los programas, el estado y el reloj, cortados en S.
                    let (o, q) = (punto(0.0, 0.0), al_pixel(panel_rect, ppp));
                    let v = punto(0.0, 1.0) - o;
                    let (c0, c1) = ((q.min - o).dot(v), (q.max - o).dot(v));
                    let base = pluma::Pluma { o, u: punto(1.0, 0.0) - o, v, a0: 0.0, a1: 0.0, d0: 0.0, d1: 0.0, c0: c0.min(c1), c1: c0.max(c1), r0: (0.0, 0.0), r1: (0.0, 0.0) };
                    let tras_inicio = x0 + med::base() * escalas[0] + (hueco_v + tras_logo) / 2.0 - 3.0;
                    plumas = pluma::Pluma::de_barra(base, (principio, extremo), &[tras_inicio, x_div + 0.5, x_div2 + 0.5], med::CORTE, med::rendija(), med::punta());
                    if tema::actual().material != Material::Transparente && aire() > 0.0 {
                        plumas.iter().for_each(|q| q.sombra(ui.painter()));
                    }
                    for (i, q) in plumas.iter().enumerate() {
                        pluma::pieza(ui.painter(), q, i == 0, self.logo_sobre && med::resaltar());
                    }
                } else {
                    for r in &panel_vista {
                        pieza(ui.painter(), *r, esquinas(borde));
                    }
                }
                let material = tema::actual().material;
                if forma == Forma::Pegada && material == Material::Solido {
                    let (radio, pared) = (12.0, self.marco.grosor() as f32 / ppp);
                    for (a, hacia) in [(principio, -1.0), (extremo, 1.0)] {
                        let v = punto(a, pared);
                        enlace(ui.painter(), v, punto(a + hacia * radio, pared) - v, punto(a, pared + radio) - v, capa(0));
                    }
                }
                // Los programas y el estado, cada grupo sobre su pastilla.
                let grupo = |p: &Painter, a0: f32, a1: f32| {
                    let c = if material == Material::Solido { capa(1) } else { blanco(9) };
                    p.rect_filled(caja(a0, ORILLA, a1, panel - ORILLA), CornerRadius::same(14), c);
                };
                if n > 2 && bloques && !aya {
                    let primera = x0 + med::base() * escalas[0] + hueco_v / 2.0;
                    let ultima = fin_iconos - med::base() * escalas[n - 1] - hueco_v / 2.0;
                    grupo(ui.painter(), primera - 1.0, ultima + 1.0);
                }
                if bloques && !aya {
                    grupo(ui.painter(), x_ban - 5.0, x_ban + bandeja() + 5.0);
                }
                // Clic derecho en un hueco de la barra: como el de la barra de Windows.
                let resp_fondo = ui.interact(panel_rect, Id::new("fondo"), Sense::click());
                if resp_fondo.secondary_clicked() {
                    let mut v = vec![
                        menu::orden(di("Administrador de tareas"), Accion::Tareas),
                        menu::orden(di("Mostrar el escritorio"), Accion::Escritorio),
                        menu::Nodo::Raya,
                        menu::orden(di("Añadir una app…"), Accion::Mas),
                        menu_mover(borde),
                        widgets::menu_poner(),
                        menu::orden(di("Cambiar el aspecto"), Accion::ConfigurarAspecto),
                        menu::orden(di("Configuración de la barra de tareas"), Accion::Configurar),
                    ];
                    v.splice(4..4, menu_programas());
                    menu_nuevo = Some(v);
                }

                // ---- asa de puntitos (centro del extremo): arrastrar para llevar la barra a otro borde
                let zona_asa = caja(x0 - med::margen() - med::asa(), 0.0, x0 - 2.0, panel);
                let resp_asa = ui.interact(zona_asa, Id::new("asa"), Sense::click_and_drag());
                // ---- borde del otro extremo: arrastrar para agrandar o achicar toda la barra
                // De punta a punta no hay hacia dónde estirarla: solo se cambia por el lado de dentro.
                let zona_redim = if completa { Rect::NOTHING } else { caja(extremo - 16.0 - med::punta() * 0.35, 0.0, extremo, panel) };
                let resp_redim = ui.interact(zona_redim, Id::new("redim"), Sense::click_and_drag());
                {
                    let activa = (resp_asa.hovered() && atenta) || self.mover;
                    if activa && !aya {
                        ui.painter().rect_filled(
                            zona_asa.shrink2(vec2(if vertical { 4.0 } else { 3.0 }, if vertical { 3.0 } else { 4.0 })),
                            CornerRadius::same(8),
                            blanco(13),
                        );
                    }
                    // En «Bloques» solo asoma con el ratón en la barra.
                    let cerca = sobre_barra.is_some() || activa || !bloques;
                    let cerca = if med::animar() { ui.ctx().animate_bool_with_time(Id::new("asa-cerca"), cerca, 0.15) } else { cerca as u8 as f32 };
                    let tono = blanco(if activa { 205 } else { 90 }).gamma_multiply(cerca);
                    let a_c = x0 - (med::margen() + med::asa() + 2.0) / 2.0;
                    for k in 0..3 {
                        let c = if med::punta() > 0.0 {
                            // Siguiendo la curva de la punta.
                            let (cruz, largo) = pluma::corte([0.62, 0.5, 0.38][k]);
                            punto(principio + med::punta() * largo + 7.0, panel * cruz)
                        } else {
                            punto(a_c, panel / 2.0 + (k as f32 - 1.0) * 6.0)
                        };
                        ui.painter().circle_filled(c, 1.5, tono);
                    }
                    if self.mover {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    } else if (resp_asa.hovered() && atenta) && self.redim.is_none() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                    let activa = (resp_redim.hovered() && atenta && !self.mover) || matches!(self.redim, Some(Redim::Punta(..)));
                    if activa && med::punta() > 0.0 {
                        let v = (0..=12).map(|i| pluma::corte(0.26 + 0.04 * i as f32)).map(|(cruz, largo)| punto(extremo - med::punta() * (1.0 - largo) - 6.0, panel * cruz));
                        ui.painter().add(egui::Shape::line(v.collect(), Stroke::new(2.6f32, blanco(170))));
                    } else if activa {
                        ui.painter().line_segment(
                            [punto(extremo - 5.0, panel / 2.0 - 11.0), punto(extremo - 5.0, panel / 2.0 + 11.0)],
                            Stroke::new(2.6f32, blanco(170)),
                        );
                    }
                    if activa {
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
                    self.redim = Some(Redim::Punta(zoom_ef, (eje - centro).abs().max(60.0)));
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
                            // Las otras no salen de su pantalla.
                            if !otras::soy() {
                                self.destino_en = pantallas::en(px as i32, py as i32);
                            }
                            let en = self.destino_en.marco;
                            let m = rect_de(en);
                            let d = |b: Borde| hasta_el_borde(b, m, (px, py));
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
                                    let eje = if matches!(self.destino, Borde::Izquierda | Borde::Derecha) { h } else { w };
                                    let largo = if completa { eje } else { ((reposo - 2.0 * PAD) * ppp).min(0.95 * eje) };
                                    let grueso = panel * ppp;
                                    let sep = aire() * ppp;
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
                                    let sitio = (x0g as i32, y0g as i32, (x0g + gw) as i32, (y0g + gh) as i32);
                                    let e = esquinas(self.destino);
                                    mover_cristal(g, HWND_TOPMOST, &[(sitio, [e.nw, e.ne, e.se, e.sw].map(|v| (v as f32 * ppp) as i32), vec![])]);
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
                        if let Some(r) = self.redim {
                            let m = rect_de(pantalla);
                            let (eje, centro) = if vertical { (py, m.center().y) } else { (px, m.center().x) };
                            let z = r.zoom((eje - centro).abs(), hasta_el_borde(borde, m, (px, py)), panel * nativo);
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
                if !med::animar() {
                    self.desvio.clear();
                }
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
                    let lado = med::base() * escalas[i];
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
                    let rect = entero(caja(x_dibujo, med::margen() + salto, x_dibujo + lado, med::margen() + salto + lado));
                    let zona = caja(x_dibujo, 0.0, x_dibujo + lado, med::margen() + salto + lado);
                    let sentido = if matches!(h.tipo, Tipo::App | Tipo::Grupo) { Sense::click_and_drag() } else { Sense::click() };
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

                    let teja = |r: f32| CornerRadius::same((lado * r) as u8);
                    let sobre = resp.hovered() && atenta && med::resaltar();
                    if h.tipo == Tipo::Inicio {
                        self.logo_sobre = resp.hovered() && atenta;
                    }
                    if aya {
                        // Un trozo de pluma detrás de la que está delante, y más tenue en la que tiene el ratón.
                        if (h.activa || sobre) && h.tipo != Tipo::Inicio {
                            let (o, m) = (punto(0.0, 0.0), x_dibujo + lado / 2.0);
                            let (d, l) = (lado * 0.30, lado * 0.57);
                            let q = pluma::Pluma { o, u: punto(1.0, 0.0) - o, v: punto(0.0, 1.0) - o, a0: m - l - d / 2.0, a1: m + l - d / 2.0, d0: d, d1: d, c0: 8.5, c1: panel - 5.0, r0: (7.0, 14.0), r1: (14.0, 7.0) };
                            let c = match (h.activa, sobre) {
                                (true, true) => 40,
                                (true, _) => 30,
                                _ => 18,
                            };
                            q.llenar(p, |_| velo(c));
                        }
                    } else if !bloques {
                        if sobre {
                            p.rect_filled(rect.expand(lado * 0.1), CornerRadius::same(15), velo(46));
                        } else if h.activa {
                            p.rect_filled(rect.expand(lado * 0.07), CornerRadius::same(14), velo(28));
                        }
                    } else if h.activa {
                        p.rect_filled(rect.expand(lado * 0.085), teja(0.30), suave());
                    }
                    if sobre && bloques && !aya {
                        p.rect_filled(rect.expand(lado * 0.085), teja(0.30), velo(if h.activa { 16 } else { 32 }));
                    }
                    // Sobre la pieza de color, en blanco.
                    let (uno, otro) = if aya { (Color32::WHITE, Color32::from_white_alpha(200)) } else { (acento(), segundo()) };
                    match h.tipo {
                        Tipo::Inicio if aya && self.con_ave => pluma::ave(p, rect.center(), lado * if vertical { 1.28 } else { 1.42 }, Color32::WHITE),
                        Tipo::Inicio if self.logo == med::Logo::Puntos => {
                            for (i, j) in (0..9).map(|k| (k % 3 - 1, k / 3 - 1)) {
                                let q = rect.center() + vec2(i as f32, j as f32) * lado * 0.21;
                                p.circle_filled(q, lado * 0.068, if (i + j) % 2 == 0 { uno } else { otro });
                            }
                        }
                        Tipo::Inicio if self.logo == med::Logo::Lupa => {
                            let (c, radio) = (rect.center() - vec2(1.0, 1.0) * lado * 0.05, lado * 0.19);
                            let trazo = Stroke::new((lado * 0.07).max(2.0), uno);
                            p.circle_stroke(c, radio, trazo);
                            let d = vec2(1.0, 1.0) * std::f32::consts::FRAC_1_SQRT_2;
                            p.line_segment([c + d * (radio + lado * 0.03), c + d * (radio + lado * 0.17)], trazo);
                        }
                        Tipo::Inicio if self.logo == med::Logo::Imagen && self.logo_tex.is_some() => {
                            if let Some(t) = &self.logo_tex {
                                p.image(t.id(), rect.shrink(lado * 0.06), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                            }
                        }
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
                                p.rect_filled(q, CornerRadius::same(if bloques { 3 } else { 2 }), if dx * dy > 0.0 || !bloques { uno } else { otro });
                            }
                        }
                        Tipo::Grupo => {
                            p.rect_filled(rect.shrink(lado * 0.04), teja(0.26), blanco(if sobre { 40 } else { 24 }));
                            for (k, (a, _)) in h.dentro.iter().take(4).enumerate() {
                                let c = rect.center() + vec2(k as f32 % 2.0 - 0.5, (k / 2) as f32 - 0.5) * lado * 0.40;
                                let q = entero(Rect::from_center_size(c, vec2(1.0, 1.0) * lado * 0.34));
                                match self.tex.get(&a.ruta).and_then(|t| t.as_ref()) {
                                    Some(t) => {
                                        p.image(t.id(), q, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                                    }
                                    None => {
                                        p.rect_filled(q, CornerRadius::same(4), blanco(40));
                                    }
                                }
                            }
                        }
                        Tipo::Mas => {
                            let c = rect.center();
                            let l = lado * if bloques { 0.17 } else { 0.2 };
                            let g = (lado * 0.05).max(1.8);
                            let t = if sobre && bloques { tinta_viva() } else if bloques { tinta_suave() } else { tinta() };
                            p.rect_filled(Rect::from_center_size(c, vec2(l * 2.0, g)), CornerRadius::same(1), t);
                            p.rect_filled(Rect::from_center_size(c, vec2(g, l * 2.0)), CornerRadius::same(1), t);
                        }
                        Tipo::App => match self.tex.get(&h.ruta).and_then(|t| t.as_ref()) {
                            Some(t) => {
                                // Sobre claro, la sombra ensucia los iconos blancos.
                                if !bloques && !tema::claro() {
                                    // Su sombra.
                                    let todo = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                                    p.image(t.id(), rect.translate(vec2(0.0, 2.0)), todo, Color32::from_black_alpha(55));
                                }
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
                                    tinta(),
                                );
                            }
                        },
                    }

                    // Junto al borde de la pantalla: una raya en la que está delante, y en las demás un punto por ventana.
                    let abiertas = h.ventanas.len() + h.dentro.iter().map(|d| d.1.len()).sum::<usize>();
                    if aya {
                        // El ojo del ayaymama: abierto en la que está delante; en las demás, la rendija con que vigila.
                        if abiertas > 0 {
                            let abre = if med::animar() { ui.ctx().animate_bool_with_time(resp.id.with("ojo"), h.activa, 0.18) } else { h.activa as u8 as f32 };
                            let (m, u) = (x_dibujo + lado / 2.0, punto(1.0, 0.0) - punto(0.0, 0.0));
                            // Con varias ventanas, varias rendijas.
                            let cuantas = if abre > 0.0 { 1 } else { abiertas.min(3) };
                            let (paso, largo_o) = ([0.0, 11.0, 9.0][cuantas - 1], [21.0 + 4.0 * abre, 10.0, 8.0][cuantas - 1]);
                            for k in 0..cuantas {
                                let en = punto(m + (k as f32 - (cuantas as f32 - 1.0) / 2.0) * paso, 4.6);
                                pluma::ojo(ui.painter(), en, u, largo_o, abre, acento());
                            }
                        }
                    } else if !bloques {
                        // Un punto en las abiertas, y una barrita en la que está delante.
                        if abiertas > 0 {
                            let (a_c, largo_i) = (x_dibujo + lado / 2.0, if h.activa { 14.0 } else { 5.0 });
                            let ind = caja(a_c - largo_i / 2.0, 4.5, a_c + largo_i / 2.0, 7.5);
                            ui.painter().rect_filled(ind, CornerRadius::same(2), if h.activa { acento() } else { blanco(150) });
                        }
                    } else if matches!(h.tipo, Tipo::App | Tipo::Grupo) {
                        let largo_i = if h.activa { 18.0 } else { 4.0 };
                        let largo_i = if med::animar() { ui.ctx().animate_value_with_time(resp.id.with("raya"), largo_i, 0.16) } else { largo_i };
                        let puntos = if largo_i > 5.0 { 1 } else { abiertas.min(3) };
                        let medio = x_dibujo + lado / 2.0;
                        for k in 0..puntos {
                            let a_c = medio + (k as f32 - (puntos as f32 - 1.0) / 2.0) * 6.0;
                            let ind = caja(a_c - largo_i / 2.0, 0.8, a_c + largo_i / 2.0, 4.0);
                            ui.painter().rect_filled(ind, CornerRadius::same(2), if h.activa { acento() } else { blanco(130) });
                        }
                    }

                    sitios.push(rect);
                    // Con la tecla Windows mantenida, su número.
                    if con_numeros && (1..=10).contains(&i) && matches!(h.tipo, Tipo::App | Tipo::Grupo) {
                        let r = lado * 0.21;
                        let c = rect.right_top() + vec2(-r * 0.75, r * 0.75);
                        p.circle_filled(c, r, acento());
                        p.text(c, egui::Align2::CENTER_CENTER, (i % 10).to_string(), fuerte(r * 1.35), sobre_acento());
                    }

                    if resp.hovered() && atenta && self.arrastre.is_none() {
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
                            Tipo::Grupo => Accion::Grupo(i),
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
                        } else if h.tipo == Tipo::Grupo {
                            v.push(menu::orden(di("Abrir la carpeta"), Accion::Grupo(i)));
                            v.push(menu::orden(di("Deshacer la carpeta"), Accion::SinGrupo(h.clave.clone())));
                        } else {
                            v.push(menu::orden(di("Añadir una app…"), Accion::Mas));
                            v.push(menu_mover(borde));
                            v.push(menu::orden(di("Configuración de la barra de tareas"), Accion::Configurar));
                        }
                        menu_nuevo = Some(v);
                    }
                    x += lado + hueco_v + if i == 0 { tras_logo } else { 0.0 };
                }

                // ---- título de la ventana + bandeja + reloj
                let raya = |p: &Painter, a: f32| {
                    if !bloques && forma != Forma::Islas {
                        p.line_segment([punto(a, med::margen() + 6.0), punto(a, panel - med::margen() - 6.0)], Stroke::new(1.0f32, blanco(34)));
                    }
                };
                raya(ui.painter(), x_div);
                raya(ui.painter(), x_div2);
                let resalta = atenta && med::resaltar();
                let (a0, a1) = (fin_iconos + 18.0, x_div - 14.0);
                if a1 - a0 > 90.0 && ver_titulo() {
                    let frente = unsafe { GetForegroundWindow().0 as isize };
                    if let Some(w) = self.ventanas.iter().find(|w| w.id == frente && !w.titulo.is_empty()) {
                        let mut j = egui::text::LayoutJob::simple_singleline(w.titulo.clone(), fuerte(14.0), segundo());
                        j.wrap = egui::text::TextWrapping::truncate_at_width((a1 - a0).min(420.0));
                        let p = ui.painter();
                        let g = p.layout_job(j);
                        let (tam, c) = (g.size(), punto((a0 + a1) / 2.0, panel / 2.0));
                        // Se lee hacia dentro de la pantalla: de abajo arriba a la izquierda, y al revés a la derecha.
                        let (en, giro) = match borde {
                            Borde::Izquierda => (c + vec2(-tam.y, tam.x) / 2.0, -std::f32::consts::FRAC_PI_2),
                            Borde::Derecha => (c + vec2(tam.y, -tam.x) / 2.0, std::f32::consts::FRAC_PI_2),
                            _ => (c - tam / 2.0, 0.0),
                        };
                        let en = (en * ppp).round() / ppp;
                        p.add(egui::epaint::TextShape::new(en, g, segundo()).with_angle(giro));
                    }
                }
                let mut etiqueta_bandeja: Option<(String, Rect)> = None;
                {
                    let st = self.sistema.clone();
                    let medio = panel / 2.0;
                    let primero = primer_escritorio(st.escritorio);
                    let mut a = x_ban;
                    // Aunque se haya quitado el volumen, los ajustes rápidos salen de ahí.
                    self.ancla_bandeja = self.posicion + punto(x_ban + bandeja() / 2.0, medio).to_vec2();
                    self.zona_bandeja = caja(x_ban, 0.0, x_ban + bandeja(), panel).translate(self.posicion.to_vec2());
                    for (k, largo_k) in botones().iter() {
                        let k = *k;
                        let zona = caja(a, 0.0, a + largo_k, panel);
                        let c = punto(a + largo_k / 2.0, medio);
                        if k == 2 {
                            self.ancla_bandeja = self.posicion + c.to_vec2();
                        }
                        if k == B_OCULTOS {
                            self.ancla_ocultos = self.posicion + c.to_vec2();
                        }
                        if k == B_AVISOS {
                            self.ancla_avisos = self.posicion + c.to_vec2();
                        }
                        if k == B_REPISA {
                            self.ancla_repisa = self.posicion + c.to_vec2();
                        }
                        let resp = ui.interact(zona, Id::new(("bandeja", k)), Sense::click());
                        let p = ui.painter();
                        let sobre = resp.hovered() && resalta;
                        if sobre && k < B_ESCRITORIO {
                            let caja_h = if vertical {
                                Rect::from_center_size(c, vec2(panel - 2.0 * med::margen(), *largo_k + 1.0))
                            } else {
                                Rect::from_center_size(c, vec2(*largo_k + 1.0, panel - 2.0 * med::margen()))
                            };
                            p.rect_filled(caja_h, CornerRadius::same(if bloques { 9 } else { 11 }), velo(if bloques { 34 } else { 40 }));
                        }
                        let tono = if sobre { tinta_viva() } else { tinta() };
                        match k {
                            B_APAGAR => glifo(p, c, '\u{E7E8}', if bloques { 14.0 } else { 13.5 }, tono),
                            0 if !bloques => {
                                let g = p.layout_no_wrap(st.idioma.clone(), FontId::proportional(10.0), tono);
                                let chip = Rect::from_center_size(c, g.size() + vec2(8.0, 3.0));
                                p.rect_filled(chip, CornerRadius::same(7), blanco(if sobre { 30 } else { 16 }));
                                p.rect_stroke(chip, CornerRadius::same(7), Stroke::new(1.0f32, blanco(26)), StrokeKind::Inside);
                                p.galley(c - g.size() / 2.0, g, tono);
                            }
                            1 if !bloques => {
                                original::wifi(p, c, st.wifi, st.hay_wifi, tono);
                                candado(p, c, &st);
                            }
                            2 if !bloques => original::volumen(p, c, st.volumen, st.silencio, tono),
                            0 => {
                                p.text(c, egui::Align2::CENTER_CENTER, &st.idioma, fuerte(11.5), tono);
                            }
                            1 => {
                                icono_wifi(p, c, st.wifi, st.hay_wifi, tono);
                                candado(p, c, &st);
                            }
                            2 => icono_volumen(p, c, st.volumen, st.silencio, tono),
                            4 | 5 => {
                                let t = if sobre { tono } else if programas::TODOS[k - 4].visible() { acento() } else { tinta() };
                                if k == 4 { icono_nota(p, c, t) } else { icono_uso(p, c, t) }
                            }
                            B_TEMPERATURA => {
                                if let Some((g, codigo, de_dia)) = self.grados {
                                    tablero::dibujar_cielo(p, c - vec2(0.0, 7.5), 8.0, tablero::cielo(codigo).0, de_dia);
                                    p.text(c + vec2(1.5, 10.0), egui::Align2::CENTER_CENTER, format!("{g}°"), fuerte(12.0), tono);
                                }
                            }
                            B_OCULTOS => icono_ocultos(p, c, borde, tono),
                            B_AVISOS => {
                                glifo(p, c, '\u{EA8F}', GLIFO, tono);
                                if self.avisos.sin_ver > 0 {
                                    p.circle_filled(c + vec2(6.0, -6.0), 3.6, acento());
                                }
                            }
                            B_REPISA => {
                                glifo(p, c, '\u{E7B8}', GLIFO, if trae == Some(true) { acento() } else { tono });
                                if self.repisa.cuantos() > 0 {
                                    p.circle_filled(c + vec2(7.0, -7.0), 3.2, acento());
                                }
                            }
                            B_MAYUS => icono_mayus(p, c),
                            _ if k >= B_ESCRITORIO => {
                                let i = primero + k - B_ESCRITORIO;
                                let aqui = i == st.escritorio.0;
                                let chapa = Rect::from_center_size(c, vec2(18.0, 18.0));
                                p.rect_filled(chapa, CornerRadius::same(7), if aqui { acento() } else { blanco(if sobre { 40 } else { 18 }) });
                                let t = if aqui { tono::sobre_acento() } else { tono };
                                p.text(c, egui::Align2::CENTER_CENTER, (i + 1).to_string(), fuerte(11.0), t);
                            }
                            _ => {
                                if let Some(b) = st.bateria {
                                    if bloques { icono_bateria(p, c, b, st.cargando, tono) } else { original::bateria(p, c, b, st.cargando, tono) }
                                }
                            }
                        }
                        let suma = match k {
                            1 => Some(Accion::Rapidos),
                            2 => Some(Accion::Rapidos),
                            3 => Some(Accion::Rapidos),
                            4 | 5 => Some(Accion::VerPrograma(programas::TODOS[k - 4])),
                            B_TEMPERATURA => Some(Accion::Pronostico),
                            B_OCULTOS => Some(Accion::Ocultos),
                            B_AVISOS => Some(Accion::Avisos),
                            B_REPISA => Some(Accion::Repisa),
                            B_MAYUS => Some(Accion::Mayus),
                            B_APAGAR => None,
                            _ if k >= B_ESCRITORIO => Some(Accion::IrEscritorio(primero + k - B_ESCRITORIO)),
                            _ => Some(Accion::Idioma),
                        };
                        if resp.clicked() {
                            accion = suma;
                        }
                        if k == B_APAGAR && (resp.clicked() || resp.secondary_clicked()) {
                            use buscador::Orden;
                            // Nada de esto se hace con un solo clic.
                            let v = [(di("Bloquear"), Orden::Bloquear), (di("Suspender"), Orden::Suspender), (di("Cerrar sesión"), Orden::CerrarSesion), (di("Reiniciar"), Orden::Reiniciar), (di("Apagar"), Orden::Apagar)];
                            menu_nuevo = Some(v.into_iter().map(|(t, o)| menu::orden(t, Accion::Orden(o))).collect());
                        } else if resp.secondary_clicked() {
                            let items: &[(&str, &'static str)] = match k {
                                4.. => &[],
                                0 => &[(di("Preferencias de idioma"), "ms-settings:regionlanguage")],
                                1 => &[
                                    (di("Configuración de red e Internet"), "ms-settings:network"),
                                    ("Wi-Fi", "ms-settings:network-wifi"),
                                    ("VPN", "ms-settings:network-vpn"),
                                ],
                                2 => &[
                                    (di("Configuración de sonido"), "ms-settings:sound"),
                                    (di("Mezclador de volumen"), "ms-settings:apps-volume"),
                                ],
                                _ => &[
                                    (di("Configuración de energía"), "ms-settings:powersleep"),
                                    (di("Ahorro de batería"), "ms-settings:batterysaver"),
                                ],
                            };
                            let mut v = vec![];
                            if k >= B_ESCRITORIO {
                                v.push(menu::orden(di("Vista de tareas"), Accion::VistaTareas));
                                v.push(menu::orden(di("Escritorio nuevo"), Accion::EscritorioNuevo));
                                if primero + k - B_ESCRITORIO == st.escritorio.0 {
                                    v.push(menu::orden(di("Cerrar este escritorio"), Accion::CerrarEscritorio));
                                }
                            } else if k >= B_TEMPERATURA {
                                if k == B_REPISA && self.repisa.cuantos() > 0 {
                                    v.push(menu::orden(di("Vaciar la repisa"), Accion::VaciarRepisa));
                                }
                                v.push(menu::orden(di("Configuración de la barra de tareas"), Accion::Configurar));
                            } else if k >= 4 {
                                let p = programas::TODOS[k - 4];
                                v.push(menu::orden(di("Mostrar u ocultar"), Accion::VerPrograma(p)));
                                v.push(menu::orden(&frase!("Desactivar {}", di(p.corto)), Accion::Programa(p)));
                            }
                            if k == 2 {
                                v.push(menu::orden(
                                    if st.silencio { di("Activar el sonido") } else { di("Silenciar") },
                                    Accion::Silencio,
                                ));
                                v.push(menu::Nodo::Raya);
                            }
                            v.extend(items.iter().map(|(t, u)| menu::orden(t, Accion::Ajustes(u))));
                            menu_nuevo = Some(v);
                        }
                        if sobre && matches!(k, 2 | 3) && self.rueda {
                            en_bandeja = true;
                            let rueda = ui.ctx().input(|i| i.raw_scroll_delta.y);
                            if rueda != 0.0 && k == 3 {
                                sistema::mover_brillo(if rueda > 0.0 { 5 } else { -5 });
                            } else if rueda != 0.0 {
                                sistema::cambiar_volumen(if rueda > 0.0 { 0.04 } else { -0.04 });
                                self.vigia.ya();
                            }
                        }
                        let texto = match k {
                            0 => di("Idioma del teclado (clic: cambiar)").to_string(),
                            4 | 5 => format!("{} {}", if programas::TODOS[k - 4].visible() { di("Ocultar") } else { di("Mostrar") }, di(programas::TODOS[k - 4].corto)),
                            B_TEMPERATURA => match self.grados {
                                Some((_, c, _)) => frase!("{} · clic: pronóstico", tablero::cielo(c).1),
                                None => String::new(),
                            },
                            B_OCULTOS => di("Programas en segundo plano").to_string(),
                            B_AVISOS => match self.avisos.sin_ver {
                                0 => di("Avisos").to_string(),
                                1 => di("1 aviso nuevo").to_string(),
                                n => frase!("{n} avisos nuevos"),
                            },
                            B_REPISA => match self.repisa.cuantos() {
                                0 => di("Repisa · suelta aquí tus archivos").to_string(),
                                1 => di("Repisa · 1 archivo").to_string(),
                                n => frase!("Repisa · {n} archivos"),
                            },
                            B_MAYUS => di("Bloq Mayús activado · clic: quitar").to_string(),
                            B_APAGAR => di("Apagar, reiniciar o suspender").to_string(),
                            _ if k >= B_ESCRITORIO => match primero + k - B_ESCRITORIO {
                                i if i == st.escritorio.0 => frase!("Escritorio {} · estás aquí", i + 1),
                                i => frase!("Escritorio {} · clic: ir", i + 1),
                            },
                            1 => {
                                let t = match st.wifi {
                                    Some(q) => frase!("Wi-Fi conectado · señal {} %", q),
                                    None if st.hay_wifi => di("Wi-Fi sin conexión").to_string(),
                                    None => di("Sin adaptador Wi-Fi").to_string(),
                                };
                                match &st.vpn {
                                    Some(v) => frase!("{t} · VPN: {v}"),
                                    None => t,
                                }
                            }
                            2 => frase!(
                                "Volumen {} % · rueda: ajustar",
                                (st.volumen * 100.0).round() as i32
                            ),
                            _ => match st.bateria {
                                Some(b) => frase!("Batería {} %{} · rueda: brillo", b, if st.cargando { di(" · cargando") } else { "" }),
                                None => String::new(),
                            },
                        };
                        if sobre && !texto.is_empty() && !menu && self.panel.is_none() {
                            etiqueta_bandeja = Some((texto, zona));
                        }
                        a += largo_k;
                    }
                }
                if let Some(si) = trae {
                    let t = if si { di("Suelta para dejarlo en la repisa") } else { di("Suelta para anclarlo a la barra") };
                    etiqueta_bandeja = Some((t.into(), caja(x_ban, 0.0, x_ban + bandeja(), panel)));
                }
                let zona_reloj = caja(x_rel, 0.0, x_rel + med::reloj(), panel);
                let resp = ui.interact(zona_reloj, Id::new("reloj"), Sense::click());
                let p = ui.painter();
                if resp.hovered() && resalta {
                    p.rect_filled(caja(x_rel, ORILLA, x_rel + med::reloj(), panel - ORILLA), CornerRadius::same(14), velo(26));
                }
                let c = zona_reloj.center();
                self.ancla_reloj = self.posicion + c.to_vec2();
                // En «Bloques», la hora en el color del kit y los minutos en claro: apilados a los lados, seguidos arriba y abajo.
                let partes: Vec<&str> = hora.split(':').collect();
                let (h, m, s) = (partes[0], partes.get(1).copied().unwrap_or(""), partes.get(2).copied());
                let medio = egui::Align2::CENTER_CENTER;
                let con_fecha = self.reloj.fecha;
                // En la fina, a la medida de la barra.
                let (alta, tendida, paso) = if tema::pieza() { (17.0, 15.0, 19.0) } else { (20.0, 17.0, 21.5) };
                if !bloques {
                    // Con segundos, a los lados la hora no cabría a su tamaño.
                    let tam = if vertical && s.is_some() { 14.0 } else { 17.0 };
                    p.text(c - vec2(0.0, if con_fecha { 8.0 } else { 0.0 }), medio, &hora, FontId::proportional(tam), tinta());
                    if con_fecha {
                        let t = if tema::claro() { tinta_suave() } else { Color32::from_rgb(196, 203, 218) };
                        p.text(c + vec2(0.0, 10.0), medio, &fecha, FontId::proportional(12.0), t);
                    }
                } else if vertical {
                    let filas = [Some((h, acento())), Some((m, tinta())), s.map(|s| (s, tinta_suave()))];
                    let n = 2 + s.is_some() as usize + con_fecha as usize;
                    let mut y = c.y - paso * (n as f32 - 1.0) / 2.0;
                    for (t, tono) in filas.into_iter().flatten() {
                        p.text(pos2(c.x, y), medio, t, titular(alta), tono);
                        y += paso;
                    }
                    if con_fecha {
                        p.text(pos2(c.x, y), medio, &fecha, fuerte(11.0), tinta_suave());
                    }
                } else {
                    let y = c.y - if con_fecha { 7.0 } else { 0.0 };
                    let x = c.x - if s.is_some() { 12.0 } else { 0.0 };
                    p.text(pos2(x - 3.0, y), egui::Align2::RIGHT_CENTER, h, titular(tendida), acento());
                    let r = p.text(pos2(x + 3.0, y), egui::Align2::LEFT_CENTER, m, titular(tendida), tinta());
                    if let Some(s) = s {
                        p.text(pos2(r.right() + 5.0, y), egui::Align2::LEFT_CENTER, s, titular(tendida), tinta_suave());
                    }
                    if con_fecha {
                        p.text(c + vec2(0.0, 11.0), medio, &fecha, fuerte(11.0), tinta_suave());
                    }
                }
                if resp.clicked() {
                    accion = Some(Accion::Reloj);
                }

                // ---- lado de dentro: arrastrar para ensanchar o estrechar la barra. Va por encima de lo demás.
                let ancho_lado = 6.0 / ppp;
                let extremo = extremo - med::punta();
                let lado = caja(principio, panel - ancho_lado, extremo, panel);
                let resp = ui.interact(lado, Id::new("redim-lado"), Sense::drag());
                let activo = matches!(self.redim, Some(Redim::Lado(..)));
                if activo || resp.hovered() && atenta && !self.asa {
                    ui.painter().rect_filled(caja(principio, panel - 2.5 / ppp, extremo, panel), CornerRadius::ZERO, acento());
                    ui.ctx().set_cursor_icon(if vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
                }
                if resp.drag_started_by(egui::PointerButton::Primary) && !self.asa {
                    self.redim = Some(Redim::Lado(zoom_ef, hasta_el_borde(borde, rect_de(pantalla), cursor_en_pantalla())));
                    self.asa = true;
                }
                if resp.secondary_clicked() {
                    menu_nuevo = Some(vec![
                        menu::orden(di("Ajustar fecha y hora"), Accion::Ajustes("ms-settings:dateandtime")),
                        menu::orden(di("Ajustes rápidos"), Accion::Rapidos),
                        menu::orden(di("Notificaciones de Windows"), Accion::Notificaciones),
                        menu::Nodo::Raya,
                        menu::orden(di("Mostrar el escritorio"), Accion::Escritorio),
                        menu::orden(di("Escritorio virtual nuevo"), Accion::EscritorioNuevo),
                        menu::orden(di("Configuración de la barra de tareas"), Accion::Configurar),
                    ]);
                }

                // La rueda sobre el resto de la barra pasa de un escritorio virtual a otro.
                let giro = ui.ctx().input(|i| i.raw_scroll_delta.y);
                if giro != 0.0 && self.rueda && !en_bandeja && !menu && sobre_barra.is_some() {
                    if self.giro.1.elapsed().as_millis() > 1500 {
                        self.giro.0 = 0.0;
                    }
                    self.giro.0 += giro;
                    if self.giro.0.abs() >= GIRO && self.giro.1.elapsed().as_millis() > 300 {
                        let (en, hay) = sistema::escritorios();
                        let baja = self.giro.0 < 0.0;
                        if if baja { en + 1 < hay } else { en > 0 } {
                            accion = Some(Accion::OtroEscritorio(baja));
                        }
                        self.giro = (0.0, Instant::now());
                    }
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
                        titulo = Some(frase!("{} ventanas abiertas", h.ventanas.len()));
                    }
                    (h.nombre.clone(), titulo, rect)
                });
                // Las de la bandeja llevan el detalle debajo: «Wi-Fi conectado · señal 80 %».
                let etiqueta = etiqueta.or(etiqueta_bandeja.map(|(t, zona)| match t.split_once(" · ") {
                    Some((nombre, detalle)) => (nombre.to_string(), Some(detalle.to_string()), zona),
                    None => (t, None, zona),
                }));
                if let Some((nombre, titulo, rect)) = etiqueta {
                    let g1 = ui.painter().layout_no_wrap(nombre, fuerte(14.0), tinta());
                    let g2 = titulo.map(|t| ui.painter().layout_no_wrap(t, FontId::proportional(12.0), tinta_suave()));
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
                    vidrio_con(ui.painter(), cajita, 13);
                    let mut y = cajita.min.y + 9.0;
                    let alto1 = g1.size().y;
                    ui.painter().galley(pos2(cajita.min.x + 14.0, y), g1, tinta());
                    y += alto1 + 2.0;
                    if let Some(g) = g2 {
                        ui.painter().galley(pos2(cajita.min.x + 14.0, y), g, tinta_suave());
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
            let k = if asentada && ambiente::pantalla_completa() {
                ((0, 0, 0, 0), None)
            } else if self.vista.0 == 0.0 {
                // Solo un hilo junto al borde, para notar el ratón.
                let (a, hilo) = (px(reg), (PAD - aire()) * ppp);
                let (d, alto, ancho) = (hilo.round() as i32, a.3, a.2);
                (match borde {
                    Borde::Izquierda => (d, a.1, d + 3, a.3),
                    Borde::Arriba => (a.0, d, a.2, d + 3),
                    Borde::Derecha => (ancho - d - 3, a.1, ancho - d, a.3),
                    Borde::Abajo => (a.0, alto - d - 3, a.2, alto - d),
                }, None)
            } else {
                (px(reg), et.map(px))
            };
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
        let con_cristal = self.transparencia && self.tapada.is_none();
        if let (Some(c), true, false) = (self.cristal, con_cristal && self.vista.0 < 0.5, self.desenfoque.is_empty()) {
            // No sabe desvanecerse: se quita a medio camino.
            unsafe {
                let _ = ShowWindow(hwnd(c), SW_HIDE);
            }
            self.desenfoque.clear();
        }
        if let (Some(h), false, true) = (self.hwnd, panel_vista.is_empty(), con_cristal && self.vista.0 >= 0.5) {
            if self.cristal.is_none() {
                self.cristal = crear_cristal();
            }
            if let Some(c) = self.cristal {
                let mut rc = RECT::default();
                if unsafe { GetWindowRect(hwnd(h), &mut rc) }.is_ok() {
                    let e = esquinas(borde);
                    let e = [e.nw, e.ne, e.se, e.sw].map(|v| (v as f32 * ppp).round() as i32);
                    let en = |r: &Rect| {
                        let x = |v: f32| rc.left + (v * ppp).round() as i32;
                        let y = |v: f32| rc.top + (v * ppp).round() as i32;
                        ((x(r.min.x), y(r.min.y), x(r.max.x), y(r.max.y)), e, vec![])
                    };
                    let k: Vec<Cristal> = if plumas.is_empty() {
                        panel_vista.iter().map(en).collect()
                    } else {
                        // Dos píxeles menos por cada lado, como las demás: lo tapa el filo.
                        plumas
                            .iter()
                            .map(|q| {
                                let v: Vec<_> = q
                                    .borde(-2.0 / ppp)
                                    .into_iter()
                                    .map(|p| windows::Win32::Foundation::POINT { x: rc.left + (p.x * ppp).round() as i32, y: rc.top + (p.y * ppp).round() as i32 })
                                    .collect();
                                let de = |f: fn(&windows::Win32::Foundation::POINT) -> i32| (v.iter().map(f).min().unwrap_or(0), v.iter().map(f).max().unwrap_or(0));
                                let ((x0, x1), (y0, y1)) = (de(|p| p.x), de(|p| p.y));
                                ((x0, y0, x1, y1), [0; 4], v)
                            })
                            .collect()
                    };
                    if self.desenfoque != k {
                        mover_cristal(c, hwnd(h), &k);
                        self.desenfoque = k;
                    }
                }
            }
        }

        // ---- marco de la pantalla
        if let (Some(h), Some(fr), None) = (self.hwnd, self.franja, self.tapada) {
            let puesto = (tema::actual().marco && !ambiente::pantalla_completa()).then(|| {
                let m = pantalla;
                let mut fuera = (m.0, m.1, m.2, m.3);
                // Con una ventana que llega de arriba abajo solo quedan las esquinas: el resto taparía su contenido.
                let (g, radio) = if llena_la_pantalla(pantalla) { (0.0, tema::actual().curva as f32 * 0.56) } else { (tema::actual().grueso as f32, tema::actual().curva as f32) };
                let g = (g * nativo).round() as i32;
                let mut dentro = (m.0 + g, m.1 + g, m.2 - g, m.3 - g);
                // Con la barra de punta a punta, ese lado del marco es la propia barra.
                if completa && !self.esconder {
                    match borde {
                        Borde::Izquierda => (fuera.0, dentro.0) = (fr.right() as i32, fr.right() as i32),
                        Borde::Arriba => (fuera.1, dentro.1) = (fr.bottom() as i32, fr.bottom() as i32),
                        Borde::Derecha => (fuera.2, dentro.2) = (fr.left() as i32, fr.left() as i32),
                        Borde::Abajo => (fuera.3, dentro.3) = (fr.top() as i32, fr.top() as i32),
                    }
                }
                let filo = (tema::una_pieza() && g > 0).then(|| (filo(), (nativo.round() as i32).max(1)));
                marco::Puesto { fuera, dentro, radio: (radio * nativo).round() as i32, color: capa(0), filo }
            });
            self.marco.poner(puesto, hwnd(self.cristal.filter(|_| self.transparencia).unwrap_or(h)));
        }

        // ---- acciones
        // Escondida no se ve qué se pulsa: ese clic solo la hace salir.
        if self.vista.0 < 0.3 {
            (accion, pulsado, menu_nuevo) = (None, None, None);
        }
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
        // Windows + número: el programa que está en ese lugar.
        let mut de_tecla = None;
        for (n, nueva) in numeros::pedidos() {
            let Some(h) = huecos.get(n + 1).filter(|h| matches!(h.tipo, Tipo::App | Tipo::Grupo)) else { continue };
            if h.tipo == Tipo::Grupo {
                de_tecla = sitios.get(n + 1).map(|r| r.center());
                accion = Some(Accion::Grupo(n + 1));
            } else if nueva && !h.ruta.is_empty() {
                // El acceso del Explorador trae la que ya está abierta: hay que pedirla al programa.
                let explorador = self.ventanas.iter().any(|w| h.ventanas.contains(&w.id) && w.exe.ends_with("\\explorer.exe"));
                abrir(if explorador { "explorer.exe" } else { &h.ruta });
            } else {
                match h.ventanas[..] {
                    [] => accion = Some(Accion::Abrir(n + 1)),
                    _ => self.traer_una(&h.ventanas),
                }
            }
        }
        // Los atajos de cada uno.
        let (suyos, quedan) = atajos::pedidos();
        if quedan {
            ctx.request_repaint_after(Duration::from_millis(15));
        }
        for q in suyos {
            use atajos::{Funcion, Que};
            match q {
                Que::Programa { nombre, ruta } => {
                    let (dest, norm) = (self.destino(&ruta), solo_letras(&nombre));
                    let suyas: Vec<isize> = self.ventanas.iter().filter(|w| w.es_de(&ruta, &dest, &norm)).map(|w| w.id).collect();
                    if suyas.is_empty() {
                        abrir(&ruta);
                    } else {
                        self.traer_una(&suyas);
                    }
                }
                Que::Sitio(r) => abrir(&r),
                Que::Web(d) => {
                    if let Some(d) = atajos::direccion(&d) {
                        drop(win::abrir_enlace(&d));
                    }
                }
                Que::Hacer(f) => match f {
                    Funcion::Lanzador => accion = Some(Accion::Lanzador),
                    Funcion::Rapidos => accion = Some(Accion::Rapidos),
                    Funcion::Calendario => accion = Some(Accion::Reloj),
                    Funcion::Repisa => {
                        if self.ancla_repisa == egui::Pos2::ZERO {
                            self.ancla_repisa = self.ancla_reloj;
                        }
                        accion = Some(Accion::Repisa);
                    }
                    Funcion::Escritorio => accion = Some(Accion::Escritorio),
                    Funcion::Esconder => guardar_todo(&Ajustes { esconder: !self.esconder, ..cargar_ajustes() }),
                    Funcion::Recorte => abrir("ms-screenclip:"),
                    Funcion::Fondo => turno::siguiente(),
                    Funcion::Luz => tema::a_la_principal(tema::Aspecto { luz: if tema::claro() { tema::Luz::Oscuro } else { tema::Luz::Claro }, ..tema::de_la_principal() }),
                    Funcion::Silencio => accion = Some(Accion::Silencio),
                    Funcion::SubirVolumen | Funcion::BajarVolumen => {
                        sistema::cambiar_volumen(if f == Funcion::SubirVolumen { 0.02 } else { -0.02 });
                        self.vigia.ya();
                    }
                    Funcion::Pausa | Funcion::Siguiente | Funcion::Anterior => unsafe {
                        let t = match f {
                            Funcion::Pausa => 0xB3,
                            Funcion::Siguiente => 0xB0,
                            _ => 0xB1,
                        };
                        keybd_event(t, 0, Default::default(), lanzador::MIA);
                        keybd_event(t, 0, KEYEVENTF_KEYUP, lanzador::MIA);
                    },
                    Funcion::Bloquear => sistema::bloquear(),
                    Funcion::Suspender => sistema::suspender(),
                    Funcion::Configurar => modo::abrir_configuracion(),
                },
            }
        }
        // Se ha pulsado el widget del tiempo.
        if widgets::pronostico_pedido() && self.panel != Some(Panel::Calendario) {
            self.alternar_panel(ctx, Panel::Calendario);
            self.tablero.con_pronostico();
        }
        let mut accion_salir = false;
        match accion {
            Some(Accion::Lanzador) => self.alternar_lanzador(),
            Some(Accion::Orden(o)) => self.cumplir(o),
            Some(Accion::BotonLanzador(si)) => {
                self.boton_lanzador = si;
                lanzador::cambiar_atajo(self.atajo, si, self.numeros);
                guardar_todo(&Ajustes { boton_lanzador: si, ..cargar_ajustes() });
            }
            Some(Accion::Atajo(a)) => {
                self.atajo = a;
                lanzador::cambiar_atajo(a, self.boton_lanzador, self.numeros);
                guardar_todo(&Ajustes { atajo: a, ..cargar_ajustes() });
            }
            Some(Accion::Configurar) => modo::abrir_configuracion(),
            Some(Accion::ConfigurarWidgets) => modo::abrir_widgets(),
            Some(Accion::ConfigurarAspecto) => modo::abrir_aspecto(),
            Some(Accion::ConfigurarAtajos) => modo::abrir_atajos(),
            Some(Accion::Widget(o)) => widgets::cambiar(o),
            Some(Accion::Programa(p)) => {
                std::thread::spawn(|| p.poner(!p.activo()));
            }
            Some(Accion::VerPrograma(p)) => p.alternar(),
            Some(Accion::Notificaciones) => tecla_windows(Some(0x4E)), // Win+N
            Some(Accion::Inicio) => tecla_windows(None),
            Some(Accion::MenuInicio) => tecla_windows(Some(0x58)), // Win+X
            Some(Accion::Escritorio) => tecla_windows(Some(0x44)), // Win+D
            Some(Accion::OtroEscritorio(siguiente)) => tecla_ctrl_windows(if siguiente { 0x27 } else { 0x25 }), // Ctrl+Win+flecha
            Some(Accion::EscritorioNuevo) => tecla_ctrl_windows(0x44), // Ctrl+Win+D
            Some(Accion::CerrarEscritorio) => tecla_ctrl_windows(0x73), // Ctrl+Win+F4
            Some(Accion::IrEscritorio(i)) => ir_a_escritorio(self.sistema.escritorio.0, i),
            Some(Accion::VistaTareas) => tecla_windows(Some(0x09)), // Win+Tab
            Some(Accion::Ocultos) => self.alternar_panel(ctx, Panel::Ocultos),
            Some(Accion::Avisos) => self.alternar_panel(ctx, Panel::Avisos),
            Some(Accion::Repisa) => self.alternar_panel(ctx, Panel::Repisa),
            Some(Accion::DeRepisa(r)) => self.repisa.quitar(&r),
            Some(Accion::VaciarRepisa) => self.repisa.vaciar(),
            Some(Accion::Mayus) => unsafe {
                keybd_event(0x14, 0, Default::default(), 0);
                keybd_event(0x14, 0, KEYEVENTF_KEYUP, 0);
                self.vigia.ya();
            },
            Some(Accion::Terminar(exe)) => {
                std::thread::spawn(move || ocultos::terminar(&exe));
            }
            Some(Accion::Pronostico) => {
                self.alternar_panel(ctx, Panel::Calendario);
                if self.panel.is_some() {
                    self.tablero.con_pronostico();
                }
            }
            Some(Accion::Tareas) => abrir("taskmgr"),
            Some(Accion::Ajustes(u)) => sistema::abrir_ajustes(u),
            Some(Accion::Reloj) => self.alternar_panel(ctx, Panel::Calendario),
            Some(Accion::Rapidos) => self.alternar_panel(ctx, Panel::Rapido),
            Some(Accion::Idioma) => tecla_windows(Some(0x20)), // Win+Espacio
            Some(Accion::Silencio) => {
                sistema::alternar_silencio();
                self.vigia.ya();
            }
            Some(Accion::Mas) => {
                if self.selector {
                    self.selector = false;
                } else {
                    self.abrir_selector();
                }
            }
            Some(Accion::AbrirRuta(r)) => abrir(&r),
            Some(Accion::AbrirWeb(u)) => drop(win::abrir_enlace(&u)),
            Some(Accion::Abrir(i)) => {
                abrir(&huecos[i].ruta);
                if med::animar() {
                    self.rebote.insert(huecos[i].clave.clone(), 0.0);
                }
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
            Some(Accion::Grupo(i)) => {
                let h = &huecos[i];
                self.grupo = h.clave.clone();
                self.ancla_grupo = self.posicion + de_tecla.or(icono_sobre.map(|s| s.1.center())).or(ctx.input(|i| i.pointer.latest_pos())).unwrap_or_default().to_vec2();
                self.alternar_panel(ctx, Panel::Grupo);
            }
            Some(Accion::AGrupo(ruta, en)) => self.agrupar(|v| grupos::meter(v, &ruta, en.as_deref())),
            Some(Accion::DelGrupo(ruta)) => self.agrupar(|v| grupos::sacar(v, &ruta)),
            Some(Accion::SinGrupo(g)) => self.agrupar(|v| grupos::deshacer(v, &g)),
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
                grupos::sacar(&mut self.apps, &ruta);
                self.apps.retain(|a| a.ruta != ruta);
                guardar_lista(&self.apps);
            }
            Some(Accion::Anclar(nombre, ruta)) => self.anadir_entrada(nombre, iconos::ruta_estable(&ruta)),
            Some(Accion::CerrarVentanas(ids)) => cerrar_ventanas(&ids),
            Some(Accion::APantalla(ids, clave)) => mover::pasar(ids, clave),
            Some(Accion::Borde(b)) => {
                self.borde = b;
                guardar_ajustes(b, self.zoom);
            }
            Some(Accion::Sitio(b, pantalla)) => {
                self.borde = b;
                otras::mudar(&pantalla);
                pantallas::elegir(&pantalla);
                guardar_todo(&Ajustes { borde: b, zoom: self.zoom, pantalla, ..cargar_ajustes() });
                ctx.request_repaint();
            }
            Some(Accion::QuitarOtra) => {
                if let Some(c) = otras::cual() {
                    otras::poner(&c, false);
                }
                accion_salir = true;
            }
            Some(Accion::Zoom(z)) => {
                self.zoom = z.clamp(ZOOM_MIN, ZOOM_MAX);
                ctx.set_zoom_factor(self.zoom);
                guardar_ajustes(self.borde, self.zoom);
            }
            Some(Accion::Salir) => {
                self.saliendo = true;
                soltar();
                self.marco.quitar();
                if let Some(c) = self.cristal.take() {
                    unsafe {
                        let _ = DestroyWindow(hwnd(c));
                    }
                }
                if let Some(h) = self.hwnd {
                    if otras::soy() {
                        escritorio::antes();
                    }
                    liberar_reserva(hwnd(h));
                    self.hwnd = None;
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            None => {}
        }
        if accion_salir {
            modo::SALIR.store(true, std::sync::atomic::Ordering::Relaxed);
            ctx.request_repaint();
        }
        if self.ayudante.is_none() && (self.lanzador.abierto() || self.selector) {
            let ctx = ctx.clone();
            self.ayudante = iconos::Ayudante::nuevo(move || ctx.request_repaint());
        }
        if self.selector {
            self.selector_ui(ctx);
        }
        if let Some(m) = self.rapidos.acabado(ctx) {
            sistema::sonar();
            self.avisos.poner(avisos::Tipo::Temporizador, di("Se acabó el tiempo"), if m == 1 { di("Ha pasado 1 minuto.").into() } else { frase!("Han pasado {m} minutos.") });
            self.tablero.cerrar();
            (self.panel, self.panel_foco, self.panel_recortado, self.panel_mov) = (Some(Panel::Aviso(m)), false, false, cajon::Movimiento::nuevo());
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
        self.cima_ui(ctx, libre);
        let libre = libre && !self.cima.abierta();
        self.miniaturas_ui(ctx, &huecos, icono_sobre, pulsado, libre);
        let libre = libre && !self.miniaturas.a_la_vista();
        self.novedades_ui(ctx, libre);
        self.lateral_ui(ctx);
        if self.lanzador.abierto() {
            if let Ok(g) = APPS.lock() {
                self.lanzador.poner_apps(&g);
            }
            let f = if tema::una_pieza() { self.orilla(Borde::Abajo, monitor, ppp) } else { self.franja.map_or(monitor, |r| r / ppp) };
            match self.lanzador.ui(ctx, &lanzador::Lanzador::sitio(borde, f, monitor), self.atajo, self.boton_lanzador, &mut self.cand_tex, &mut self.ayudante) {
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
        if grande && !posado {
            ctx.request_repaint();
        } else {
            // En reposo la despierta el vigía. Lo de aquí es para repasar su sitio y los iconos.
            let ya = Instant::now();
            let repaso = self.repaso.iter().map(|r| r.0.saturating_duration_since(ya)).min();
            let tope = Duration::from_millis(if posado || self.panel.is_some() || self.lanzador.abierto() || self.selector { 120 } else { 2000 });
            ctx.request_repaint_after(repaso.map_or(tope, |r| r.max(Duration::from_millis(100)).min(tope)));
        }
    }
}

fn main() -> eframe::Result {
    idioma::poner(&otras::principal().idioma);
    let orden = std::env::args().nth(1).unwrap_or_default();
    match orden.as_str() {
        "--barra" => return barra(),
        "--guardian" => modo::guardian(),
        "--iconos" => iconos::ayudar(),
        "--tono" => tono::mirar(),
        "--vivo" => vivo::proceso(),
        "--figura" => figura::proceso(&std::env::args_os().skip(2).collect::<Vec<_>>()),
        "--pincel" => return pincel::abrir(std::env::args().nth(2).and_then(|n| n.parse().ok()).unwrap_or(0)),
        "--vista" => vista::proceso(&std::env::args_os().skip(2).collect::<Vec<_>>()),
        // Al iniciar sesión: solo si es la barra elegida.
        "--inicio" => {
            if modo::actual() == modo::Modo::Propia {
                modo::lanzar_guardian();
                animaciones::al_iniciar();
            }
        }
        "--configuracion" => return configuracion::abrir(&std::env::args().nth(2).unwrap_or_default()),
        // Desde el clic derecho del escritorio.
        "--widget" => {
            if let Some(c) = std::env::args().nth(2).and_then(|n| widgets::Clase::TODAS.into_iter().find(|c| format!("{c:?}").eq_ignore_ascii_case(&n))) {
                widgets::cambiar(widgets::Orden::Poner(c));
            }
        }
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
    // Con la huella de una pantalla y el proceso de la principal, es una de las otras.
    let otra = std::env::args().nth(2).zip(std::env::args().nth(3).and_then(|p| p.parse::<u32>().ok()));
    if !otra.as_ref().map_or_else(|| una_sola_vez("Local\\PersonalizadorDockUnico"), |o| otras::ser(&o.0)) {
        std::process::exit(modo::YA_ESTABA);
    }
    PREPARANDO.store(true, std::sync::atomic::Ordering::Relaxed);
    // Si algo falla: se apunta qué pasó y se devuelve la barra de Windows.
    std::panic::set_hook(Box::new(|info| {
        if !matches!(std::thread::current().name(), Some(widgets::HILO | animaciones::HILO)) {
            barra_de_windows(true);
            iconos_escritorio(true);
        }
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
    let panel = med::panel();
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
            .with_title(otras::titulo())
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
        &otras::titulo(),
        opciones,
        Box::new(move |cc| {
            seguir_fondo(&cc.egui_ctx);
            poner_estilo(&cc.egui_ctx);
            match &otra {
                Some((_, quien)) => otras::seguir_a(*quien, cc.egui_ctx.clone()),
                None => {
                    modo::escuchar_salida(cc.egui_ctx.clone());
                    programas::TODOS.iter().for_each(|p| p.adelantar_inicio());
                    otras::cuidar();
                    atender_a_windows();
                }
            }
            buscar_apps(4);
            let ctx = cc.egui_ctx.clone();
            ambiente::al_cambiar(move || ctx.request_repaint());
            if otra.is_none() {
                let ctx = cc.egui_ctx.clone();
                widgets::abrir(move || ctx.request_repaint());
                vivo::lanzar();
                turno::vigilar();
            }
            Ok(Box::new(Barra::nueva(&cc.egui_ctx)))
        }),
    )
}

/// Guarda lo dibujado en `DONDE`, con su transparencia.
#[cfg(test)]
fn foto(l: &eframe::Lamina, nombre: &str) {
    imagen_de(l).save(Path::new(&std::env::var("DONDE").unwrap()).join(format!("{nombre}.png"))).unwrap();
}

#[cfg(test)]
fn imagen_de(l: &eframe::Lamina) -> image::RgbaImage {
    let ((a, b), px) = l.copia();
    let sin = |c: u8, a: u8| if a == 0 { 0 } else { (c as u32 * 255 / a as u32).min(255) as u8 };
    let px = px.into_iter().flat_map(|p| { let [b, g, r, a] = p.to_le_bytes(); [sin(r, a), sin(g, a), sin(b, a), a] }).collect();
    image::RgbaImage::from_raw(a as u32, b as u32, px).unwrap()
}

/// Con `LENGUA=xx`, lo que se dibuja sin pasar por la traducción; con las demás, lo que no cabe o se pisa.
#[cfg(test)]
fn revisa(ctx: &Context, donde: &str) {
    use egui::Shape;
    fn textos(f: &Shape, corte: Rect, v: &mut Vec<(String, Rect, Rect, bool)>) {
        match f {
            Shape::Vec(x) => x.iter().for_each(|f| textos(f, corte, v)),
            Shape::Text(t) => v.push((t.galley.job.text.clone(), t.galley.rect.translate(t.pos.to_vec2()), corte, t.galley.elided)),
            _ => {}
        }
    }
    let mut v = vec![];
    let capas: Vec<_> = ctx.memory(|m| m.layer_ids().collect());
    ctx.graphics(|g| {
        for capa in capas {
            g.get(capa).into_iter().flat_map(|l| l.all_entries()).for_each(|f| textos(&f.shape, f.clip_rect, &mut v));
        }
    });
    let xx = std::env::var("LENGUA").is_ok_and(|l| l == "xx");
    for (i, (t, r, corte, corto)) in v.iter().enumerate() {
        if t.chars().filter(|c| c.is_alphabetic()).count() < 2 {
            continue;
        }
        if xx {
            if !t.contains('[') {
                println!("{donde}: sin traducir: {t}");
            }
            continue;
        }
        if *corto {
            println!("{donde}: recortado: {t}");
        }
        if r.left() < corte.left() - 1.0 || r.right() > corte.right() + 1.0 {
            println!("{donde}: se sale: {t}");
        }
        for (t2, r2, corte2, _) in &v[i + 1..] {
            let (r, r2) = (r.intersect(*corte), r2.intersect(*corte2));
            if t2 != t && t2.trim().len() > 1 && r.is_positive() && r2.is_positive() && r.shrink2(vec2(1.0, 3.0)).intersects(r2.shrink2(vec2(1.0, 3.0))) {
                println!("{donde}: se pisan: {t} | {t2}");
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_agranda_y_se_achica_desde_cualquier_tamano() {
        let grueso = med::panel() * 1.25;
        // Con la barra al mínimo aún se puede agrandar, y el borde queda justo bajo el ratón.
        for z0 in [ZOOM_MIN, 0.8, 1.0] {
            for z1 in [ZOOM_MIN, 0.65, 1.2] {
                let r = Redim::Lado(z0, z0 * grueso - 2.0);
                assert!((r.zoom(0.0, z1 * grueso - 2.0, grueso) - z1).abs() < 0.006, "{z0} {z1}");
            }
        }
        assert_eq!(Redim::Lado(0.8, 50.0).zoom(0.0, -400.0, grueso), ZOOM_MIN);
        assert_eq!(Redim::Lado(0.8, 50.0).zoom(0.0, 4000.0, grueso), ZOOM_MAX);
        assert_eq!(Redim::Punta(0.8, 300.0).zoom(375.0, 0.0, grueso), 1.0);
        let m = Rect::from_min_size(pos2(1920.0, 0.0), vec2(1920.0, 1080.0));
        assert_eq!([Borde::Izquierda, Borde::Derecha, Borde::Arriba, Borde::Abajo].map(|b| hasta_el_borde(b, m, (2000.0, 1000.0))), [80.0, 1840.0, 1000.0, 80.0]);
    }

    /// La barra entera en varios aspectos, en `DONDE`. No enseña ninguna ventana, y no toca la que haya puesta: se dibuja
    /// como si fuera la de otra pantalla.
    #[test]
    #[ignore]
    fn barra_en_foto() {
        use tema::{Aspecto, Diseno, Luz};
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        let _ = std::fs::create_dir_all(datos());
        otras::de_prueba();
        pantallas::en_pixeles();
        DESENFOQUE_REAL.store(true, std::sync::atomic::Ordering::Relaxed);
        let aya = tema::TEMAS.iter().find(|t| t.0 == "Ayaymama").unwrap().1;
        let de = |d: Diseno| tema::TEMAS.iter().find(|t| t.1.diseno == d).unwrap().1;
        let solo = std::env::var("SOLO").unwrap_or_default();
        for (n, borde, a, encima) in [
            ("izq", Borde::Izquierda, aya, false),
            ("der", Borde::Derecha, aya, false),
            ("abajo", Borde::Abajo, aya, false),
            ("arriba", Borde::Arriba, aya, false),
            ("raton", Borde::Izquierda, aya, true),
            ("claro", Borde::Izquierda, Aspecto { luz: Luz::Claro, ..aya }, false),
            ("islas", Borde::Izquierda, Aspecto { forma: Forma::Islas, ..aya }, false),
            ("completa", Borde::Izquierda, Aspecto { forma: Forma::Completa, material: Material::Solido, ..aya }, false),
            ("completa-abajo", Borde::Abajo, Aspecto { forma: Forma::Completa, material: Material::Solido, ..aya }, false),
            ("pegada", Borde::Abajo, Aspecto { forma: Forma::Pegada, material: Material::Solido, ..aya }, false),
            ("velo", Borde::Izquierda, Aspecto { material: Material::Transparente, ..aya }, false),
            ("original", Borde::Izquierda, de(Diseno::Original), false),
            ("bloques", Borde::Abajo, de(Diseno::Bloques), false),
            ("pieza", Borde::Abajo, de(Diseno::Pieza), false),
        ] {
            if !solo.is_empty() && !solo.split(',').any(|s| s == n) {
                continue;
            }
            let mut t = eframe::Taller::default();
            t.escala = 1.25;
            poner_estilo(&t.ctx);
            tema::fijar(a);
            colores(&t.ctx);
            guardar_todo(&Ajustes { borde, zoom: 0.97, aspecto: Some(a), ..otras::principal() });
            let mut b = Barra::nueva(&t.ctx);
            let mut l = eframe::Lamina::nueva(0, 1).unwrap();
            let vertical = matches!(borde, Borde::Izquierda | Borde::Derecha);
            let tam = if vertical { (330, 1080) } else { (1920, 330) };
            for i in 0..40 {
                b.transparencia = true;
                let en = match borde {
                    _ if !encima || i < 12 => None,
                    Borde::Izquierda => Some(pos2(38.0, 440.0)),
                    _ => None,
                };
                let events = en.map(egui::Event::PointerMoved).into_iter().collect();
                t.dibujar(&mut l, (0, 0), tam, egui::RawInput { events, ..Default::default() }, |ctx| {
                    eframe::App::update(&mut b, ctx, &mut eframe::Frame::default());
                });
                std::thread::sleep(Duration::from_millis(25));
            }
            foto(&l, &format!("barra-{n}"));
            // Al irse soltaría lo que lleva la de verdad.
            std::mem::forget(b);
        }
    }

    /// Lo mismo con los diseños de siempre: para comparar una versión con otra, en `DONDE`. No enseña ninguna ventana, y no toca la que haya puesta: se dibuja
    /// como si fuera la de otra pantalla.
    #[test]
    #[ignore]
    fn barra_de_antes_en_foto() {
        use tema::{Aspecto, Diseno, Luz};
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        let _ = std::fs::create_dir_all(datos());
        otras::de_prueba();
        pantallas::en_pixeles();
        DESENFOQUE_REAL.store(true, std::sync::atomic::Ordering::Relaxed);
        let de = |d: Diseno| tema::TEMAS.iter().find(|t| t.1.diseno == d).unwrap().1;
        let solo = std::env::var("SOLO").unwrap_or_default();
        for (n, borde, a, encima) in [
            ("v-original-izquierda", Borde::Izquierda, de(Diseno::Original), false),
            ("v-original-derecha", Borde::Derecha, de(Diseno::Original), false),
            ("v-original-abajo", Borde::Abajo, de(Diseno::Original), false),
            ("v-original-arriba", Borde::Arriba, de(Diseno::Original), false),
            ("v-original-izquierda-raton", Borde::Izquierda, de(Diseno::Original), true),
            ("v-bloques-izquierda", Borde::Izquierda, de(Diseno::Bloques), false),
            ("v-bloques-derecha", Borde::Derecha, de(Diseno::Bloques), false),
            ("v-bloques-abajo", Borde::Abajo, de(Diseno::Bloques), false),
            ("v-bloques-arriba", Borde::Arriba, de(Diseno::Bloques), false),
            ("v-bloques-izquierda-raton", Borde::Izquierda, de(Diseno::Bloques), true),
            ("v-pieza-izquierda", Borde::Izquierda, de(Diseno::Pieza), false),
            ("v-pieza-derecha", Borde::Derecha, de(Diseno::Pieza), false),
            ("v-pieza-abajo", Borde::Abajo, de(Diseno::Pieza), false),
            ("v-pieza-arriba", Borde::Arriba, de(Diseno::Pieza), false),
            ("v-pieza-izquierda-raton", Borde::Izquierda, de(Diseno::Pieza), true),
            ("v-claro", Borde::Abajo, Aspecto { luz: Luz::Claro, ..de(Diseno::Bloques) }, false),
            ("v-islas", Borde::Abajo, Aspecto { forma: Forma::Islas, ..de(Diseno::Bloques) }, false),
        ] {
            if !solo.is_empty() && !solo.split(',').any(|s| s == n) {
                continue;
            }
            let mut t = eframe::Taller::default();
            t.escala = 1.25;
            poner_estilo(&t.ctx);
            tema::fijar(a);
            colores(&t.ctx);
            guardar_todo(&Ajustes { borde, zoom: 0.97, aspecto: Some(a), ..otras::principal() });
            let mut b = Barra::nueva(&t.ctx);
            let mut l = eframe::Lamina::nueva(0, 1).unwrap();
            let vertical = matches!(borde, Borde::Izquierda | Borde::Derecha);
            let tam = if vertical { (330, 1080) } else { (1920, 330) };
            for i in 0..40 {
                b.transparencia = true;
                let en = match borde {
                    _ if !encima || i < 12 => None,
                    Borde::Izquierda => Some(pos2(38.0, 440.0)),
                    _ => None,
                };
                let events = en.map(egui::Event::PointerMoved).into_iter().collect();
                t.dibujar(&mut l, (0, 0), tam, egui::RawInput { events, ..Default::default() }, |ctx| {
                    eframe::App::update(&mut b, ctx, &mut eframe::Frame::default());
                });
                std::thread::sleep(Duration::from_millis(25));
            }
            foto(&l, &format!("barra-{n}"));
            // Al irse soltaría lo que lleva la de verdad.
            std::mem::forget(b);
        }
    }

    #[test]
    fn se_ensenan_los_escritorios_de_alrededor() {
        assert_eq!(primer_escritorio((0, 2)), 0);
        assert_eq!(primer_escritorio((3, 6)), 0);
        assert_eq!(primer_escritorio((5, 10)), 2);
        assert_eq!(primer_escritorio((9, 10)), 4);
        for hay in 1..20 {
            for en in 0..hay {
                let p = primer_escritorio((en, hay));
                assert!((p..p + MAX_ESCRITORIOS).contains(&en) && (p == 0 || p + MAX_ESCRITORIOS <= hay));
            }
        }
    }

    /// Los ajustes guardados por una versión anterior siguen valiendo, con lo nuevo puesto.
    #[test]
    fn los_ajustes_de_antes_valen() {
        let mut j = serde_json::to_value(cargar_ajustes()).unwrap();
        for k in ["escritorios", "temperatura", "ocultos", "lateral"] {
            assert!(j.as_object_mut().unwrap().remove(k).is_some());
        }
        let a: Ajustes = serde_json::from_value(j).unwrap();
        assert!(a.escritorios && a.temperatura && a.ocultos && a.lateral == lateral::Modo::Cambia);
    }

    #[test]
    fn el_panel_de_ocultos_crece_por_filas() {
        assert_eq!(ocultos_medida(0).1, ocultos_medida(5).1);
        assert_eq!(ocultos_medida(6).1, ocultos_medida(5).1 + FICHA);
    }
}
