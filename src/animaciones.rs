//! Lo que se ve al iniciar sesión, al apagar y al enchufar el cargador, si se quiere. Cada una vive en su hilo lo que
//! dura: una ventana que deja pasar el ratón y, detrás, un velo que mezcla Windows. Después no queda nada.

use crate::tono::{acento, segundo};
use crate::{fuerte, glifo, pantallas, titular};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Stroke, Ui};
use eframe::{Lamina, Taller};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Al empezar y al acabar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Estilo {
    #[default]
    No,
    Logotipo,
    Saludo,
    Anillo,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Carga {
    #[default]
    No,
    Pildora,
    Anillo,
    Luz,
}

pub const ESTILOS: [(Estilo, &str); 4] = [(Estilo::No, "No"), (Estilo::Logotipo, "Logotipo"), (Estilo::Saludo, "Saludo"), (Estilo::Anillo, "Anillo")];
pub const CARGAS: [(Carga, &str); 4] = [(Carga::No, "No"), (Carga::Pildora, "Píldora"), (Carga::Anillo, "Anillo"), (Carga::Luz, "Luz")];

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Animaciones {
    pub inicio: Estilo,
    pub fin: Estilo,
    pub cargador: Carga,
}

/// El hilo de cada una: si falla, la barra sigue como estaba.
pub const HILO: &str = "animacion";

/// La del cargador, a mano del vigía.
static CARGADOR: AtomicU8 = AtomicU8::new(0);

pub fn ajustar(a: Animaciones) {
    CARGADOR.store(CARGAS.iter().position(|c| c.0 == a.cargador).unwrap_or(0) as u8, Relaxed);
}

/// Cómo se va: lo que dice mientras tanto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Adios {
    Apagar,
    Reiniciar,
    Cerrar,
}

impl Adios {
    fn dice(self) -> &'static str {
        match self {
            Adios::Apagar => crate::di("Apagando…"),
            Adios::Reiniciar => crate::di("Reiniciando…"),
            Adios::Cerrar => crate::di("Cerrando sesión…"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Escena {
    Hola(Estilo),
    Adios(Estilo, Adios),
    /// Enchufado o no, y por cuánto va la batería.
    Cargador(Carga, bool, u8),
}

// ---------------------------------------------------------------- cuándo salen

/// Lo que se ve al iniciar sesión. Vuelve cuando ha terminado.
pub fn al_iniciar() {
    let a = crate::cargar_ajustes();
    if a.animaciones.inicio == Estilo::No {
        return;
    }
    // Aún no hay ventanas en este proceso: con los píxeles de verdad, el velo cubre la pantalla entera.
    crate::pantallas::en_pixeles();
    crate::tema::leer();
    pantallas::elegir(&a.pantalla);
    correr(Escena::Hola(a.animaciones.inicio), || {});
}

/// Hace `apagar` pase lo que pase con el dibujo, y una sola vez.
struct Pendiente<F: FnOnce()>(Option<F>);

impl<F: FnOnce()> Pendiente<F> {
    fn ya(&mut self) {
        if let Some(f) = self.0.take() {
            f();
        }
    }
}

impl<F: FnOnce()> Drop for Pendiente<F> {
    fn drop(&mut self) {
        self.ya();
    }
}

/// Se despide y después hace `apagar`. Sin animación, al momento.
pub fn despedir(e: Estilo, que: Adios, apagar: impl FnOnce() + Send + 'static) {
    static YA: AtomicBool = AtomicBool::new(false);
    if e == Estilo::No {
        return apagar();
    }
    if YA.swap(true, Relaxed) {
        return;
    }
    let p = Arc::new(Mutex::new(Pendiente(Some(apagar))));
    let q = p.clone();
    // Si el hilo no llega a arrancar, `p` es la última y apaga al soltarse.
    let _ = std::thread::Builder::new().name(HILO.into()).spawn(move || {
        correr(Escena::Adios(e, que), || q.lock().unwrap_or_else(|e| e.into_inner()).ya());
        drop(q);
        // Un documento sin guardar ha podido pararlo.
        YA.store(false, Relaxed);
    });
}

/// Se ha enchufado o desenchufado.
pub fn al_enchufar(si: bool, carga: u8) {
    lanzar(Escena::Cargador(CARGAS[CARGADOR.load(Relaxed) as usize % CARGAS.len()].0, si, carga));
}

/// Una muestra, desde la configuración. No apaga nada.
pub fn ver_inicio(e: Estilo) {
    lanzar(Escena::Hola(e));
}

pub fn ver_fin(e: Estilo) {
    lanzar(Escena::Adios(e, Adios::Apagar));
}

pub fn ver_cargador(c: Carga) {
    let b = crate::sistema::enchufado().map_or(76, |b| b.1);
    lanzar(Escena::Cargador(c, true, b));
}

/// De una en una: si ya se ve alguna, la nueva no sale.
fn lanzar(e: Escena) {
    static YA: AtomicBool = AtomicBool::new(false);
    if matches!(e, Escena::Hola(Estilo::No) | Escena::Adios(Estilo::No, _) | Escena::Cargador(Carga::No, ..)) || YA.swap(true, Relaxed) {
        return;
    }
    struct Libre;
    impl Drop for Libre {
        fn drop(&mut self) {
            YA.store(false, Relaxed);
        }
    }
    let libre = Libre;
    let _ = std::thread::Builder::new().name(HILO.into()).spawn(move || {
        let _libre = libre;
        correr(e, || {});
    });
}

// ---------------------------------------------------------------- las ventanas

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

struct Hoja(HWND);

impl Hoja {
    fn nueva() -> Option<Self> {
        unsafe {
            let instancia = GetModuleHandleW(None).ok()?;
            let clase = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instancia.into(), lpszClassName: w!("PersonalizadorAnimacion"), hbrBackground: CreateSolidBrush(COLORREF(0x0012_0A08)), ..Default::default() };
            if RegisterClassW(&clase) == 0 {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(clase.hbrBackground.into());
            }
            let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
            CreateWindowExW(ex, w!("PersonalizadorAnimacion"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None).ok().map(Hoja)
        }
    }

    fn ensenar(&self, c: Option<(i32, i32, i32, i32)>) {
        let (x, y, a, b) = c.unwrap_or_default();
        let mas = if c.is_none() { SWP_NOMOVE | SWP_NOSIZE } else { SET_WINDOW_POS_FLAGS(0) };
        unsafe {
            let _ = SetWindowPos(self.0, Some(HWND_TOPMOST), x, y, a, b, SWP_NOACTIVATE | SWP_SHOWWINDOW | mas);
        }
    }

    fn velo(&self, v: f32) {
        unsafe {
            let _ = SetLayeredWindowAttributes(self.0, COLORREF(0), (v.clamp(0.0, 1.0) * 255.0) as u8, LWA_ALPHA);
        }
    }
}

impl Drop for Hoja {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

impl Escena {
    fn medida(self) -> (f32, f32) {
        match self {
            Escena::Hola(_) | Escena::Adios(..) => (720.0, 380.0),
            Escena::Cargador(Carga::Anillo, ..) => (240.0, 240.0),
            Escena::Cargador(Carga::Luz, ..) => (560.0, 120.0),
            Escena::Cargador(..) => (300.0, 96.0),
        }
    }

    /// Cuándo acaba de entrar, cuándo empieza a irse y cuándo se ha ido.
    fn tiempos(self) -> (f32, f32, f32) {
        match self {
            Escena::Hola(_) => (0.45, 2.3, 2.9),
            Escena::Adios(..) => (0.55, 5.5, 6.1),
            Escena::Cargador(..) => (0.35, 2.5, 2.95),
        }
    }

    /// Lo que se ve de todo ello en ese segundo.
    fn visible(self, t: f32) -> f32 {
        let (entra, sale, fin) = self.tiempos();
        suave(t / entra).min(1.0 - suave((t - sale) / (fin - sale)))
    }

    /// Lo que tapa el velo.
    fn velo(self) -> f32 {
        match self {
            Escena::Hola(_) => 0.86,
            Escena::Adios(..) => 1.0,
            Escena::Cargador(..) => 0.0,
        }
    }
}

/// Cuándo se apaga de verdad: ya se ha visto todo lo que se mueve.
const APAGA: f32 = 1.7;

fn correr(e: Escena, mut hecho: impl FnMut()) {
    // En la pantalla de la barra; y la del cargador, en lo que deja libre, para no taparla.
    let marco = pantallas::mia();
    let libre = pantallas::con_libre().into_iter().find(|p| p.1 == marco).map_or(marco, |p| p.2);
    let mut taller = Taller::default();
    taller.escala = pantallas::escala(marco).unwrap_or(1.0);
    crate::poner_estilo(&taller.ctx);
    let velo = if e.velo() > 0.0 { Hoja::nueva() } else { None };
    let Some(hoja) = Hoja::nueva() else { return };
    let Some(mut l) = Lamina::nueva(hoja.0 .0 as isize, 1) else { return };
    let k = taller.escala;
    let (w, h) = e.medida();
    let tam = ((w * k).round() as i32, (h * k).round() as i32);
    let c = if e.velo() > 0.0 { marco } else { libre };
    let y = match e {
        Escena::Cargador(Carga::Pildora | Carga::Luz, ..) => c.3 - tam.1 - (26.0 * k) as i32,
        _ => (c.1 + c.3 - tam.1) / 2,
    };
    let sitio = ((c.0 + c.2 - tam.0) / 2, y);
    let forma = matches!(e, Escena::Hola(Estilo::Logotipo) | Escena::Adios(Estilo::Logotipo, _)).then(|| ave(&taller.ctx)).flatten();
    let mut pintar = |t: f32| {
        taller.dibujar(&mut l, sitio, tam, Default::default(), |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| dibujar(ui, e, t, forma.as_ref()));
        });
    };
    // La primera hace las letras, y tarda: el tiempo cuenta desde después.
    pintar(0.0);
    if let Some(v) = &velo {
        v.velo(0.0);
        unsafe {
            let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
            v.ensenar(Some((x, y, GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN))));
        }
    }
    hoja.ensenar(None);
    let (ya, mut falta) = (Instant::now(), true);
    loop {
        let t = ya.elapsed().as_secs_f32();
        if falta && matches!(e, Escena::Adios(..)) && t >= APAGA {
            falta = false;
            hecho();
        }
        if t >= e.tiempos().2 {
            break;
        }
        unsafe {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
        }
        if let Some(v) = &velo {
            v.velo(e.velo() * e.visible(t));
        }
        let q = Instant::now();
        pintar(t);
        std::thread::sleep(Duration::from_millis(16).saturating_sub(q.elapsed()).max(Duration::from_millis(3)));
    }
}

// ---------------------------------------------------------------- los dibujos

fn suave(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Entra y sale despacio.
fn vaiven(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// La forma del ave de Vorz, en blanco.
fn ave(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let i = image::load_from_memory(include_bytes!("../assets/vorz-forma.png")).ok()?.to_luma8();
    let px = i.pixels().map(|p| blanca(p.0[0])).collect();
    Some(ctx.load_texture("ave", egui::ColorImage { size: [i.width() as usize, i.height() as usize], pixels: px }, egui::TextureOptions::LINEAR))
}

/// Blanco que deja ver lo de detrás en esa proporción, sin aclararlo de más.
fn blanca(a: u8) -> Color32 {
    Color32::from_rgba_premultiplied(a, a, a, a)
}

fn halo(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    resplandor(p, c, vec2(r, r), color);
}

/// Una luz redonda o alargada que se apaga hacia fuera.
fn resplandor(p: &egui::Painter, c: Pos2, r: egui::Vec2, color: Color32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, color);
    const N: u32 = 48;
    // Dos coronas: con una sola se vería el pico del centro.
    for (parte, a) in [(0.45, 0.42), (1.0, 0.0)] {
        for i in 0..N {
            let g = std::f32::consts::TAU * i as f32 / N as f32;
            m.colored_vertex(c + vec2(g.cos() * r.x, g.sin() * r.y) * parte, color.gamma_multiply(a));
        }
    }
    for i in 0..N {
        let j = (i + 1) % N;
        m.add_triangle(0, 1 + i, 1 + j);
        m.add_triangle(1 + i, 1 + N + i, 1 + N + j);
        m.add_triangle(1 + i, 1 + N + j, 1 + j);
    }
    p.add(m);
}

/// Un trozo de circunferencia desde arriba, con los extremos redondos. De una sola pieza: medio transparente, no se
/// le ven uniones.
fn arco(p: &egui::Painter, c: Pos2, r: f32, parte: f32, ancho: f32, color: impl Fn(f32) -> Color32) {
    if parte <= 0.002 {
        return;
    }
    let dir = |v: f32| {
        let a = v * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        vec2(a.cos(), a.sin())
    };
    // El borde se difumina en un píxel.
    let (medio, f) = (ancho / 2.0, 0.5 / p.ctx().pixels_per_point());
    let mut m = egui::Mesh::default();
    let n = (parte * 120.0).ceil().max(2.0) as u32;
    for i in 0..=n {
        let v = i as f32 / n as f32;
        let (d, tono) = (dir(parte * v), color(v));
        for (lado, tono) in [(-medio - f, Color32::TRANSPARENT), (-medio + f, tono), (medio - f, tono), (medio + f, Color32::TRANSPARENT)] {
            m.colored_vertex(c + d * (r + lado), tono);
        }
        if i > 0 {
            for k in 0..3 {
                let a = (i - 1) * 4 + k;
                m.add_triangle(a, a + 1, a + 4);
                m.add_triangle(a + 1, a + 4, a + 5);
            }
        }
    }
    if parte < 0.999 {
        for (v, tono, sentido) in [(0.0, color(0.0), -1.0), (parte, color(1.0), 1.0)] {
            let d = dir(v);
            let (o, lado) = (c + d * r, vec2(-d.y, d.x) * sentido);
            let de = m.vertices.len() as u32;
            m.colored_vertex(o, tono);
            for i in 0..=10 {
                let g = std::f32::consts::PI * i as f32 / 10.0;
                let q = d * g.cos() + lado * g.sin();
                m.colored_vertex(o + q * (medio - f), tono);
                m.colored_vertex(o + q * (medio + f), Color32::TRANSPARENT);
                if i > 0 {
                    let a = de + 1 + 2 * i;
                    m.add_triangle(de, a - 2, a);
                    m.add_triangle(a - 2, a - 1, a);
                    m.add_triangle(a - 1, a, a + 1);
                }
            }
        }
    }
    p.add(m);
}

/// Un rótulo cuyas letras van llegando desde abajo, una tras otra.
fn letras(p: &egui::Painter, c: Pos2, t: f32, texto: &str, letra: FontId, color: impl Fn(f32) -> Color32) {
    let g = p.layout_no_wrap(texto.into(), letra.clone(), Color32::WHITE);
    let (de, n) = (c - g.size() / 2.0, texto.chars().count().max(1) as f32);
    let Some(fila) = g.rows.first() else { return };
    for (i, q) in fila.glyphs.iter().enumerate() {
        let i = i as f32;
        let va = suave((t - 0.45 * i / n) / 0.5);
        if va > 0.0 {
            p.text(pos2(de.x + q.pos.x, de.y + 16.0 * (1.0 - va)), Align2::LEFT_TOP, q.chr, letra.clone(), color(i / n).gamma_multiply(va));
        }
    }
}

fn saludo(hora: u16) -> &'static str {
    match hora {
        5..=11 => crate::di("Buenos días"),
        12..=19 => crate::di("Buenas tardes"),
        _ => crate::di("Buenas noches"),
    }
}

fn dibujar(ui: &mut Ui, e: Escena, t: f32, forma: Option<&egui::TextureHandle>) {
    ui.set_opacity(e.visible(t));
    let (w, h) = e.medida();
    let c = pos2(w / 2.0, h / 2.0);
    match e {
        Escena::Hola(s) => {
            let q = unsafe { GetLocalTime() };
            let fecha = crate::idioma::fecha(q.wDayOfWeek as usize, q.wDay, q.wMonth as usize);
            grande(ui, c, s, t, saludo(q.wHour), &fecha, &format!("{}:{:02}", q.wHour, q.wMinute), forma, false);
        }
        Escena::Adios(s, que) => grande(ui, c, s, t, crate::di("Hasta pronto"), que.dice(), "\u{E7E8}", forma, true),
        Escena::Cargador(s, si, b) => cargador(ui, c, (w, h), s, si, b, t),
    }
}

/// La de empezar y la de acabar. Al acabar, lo que se llenaba se vacía.
#[allow(clippy::too_many_arguments)]
fn grande(ui: &mut Ui, c: Pos2, s: Estilo, t: f32, dice: &str, menor: &str, dentro: &str, forma: Option<&egui::TextureHandle>, acaba: bool) {
    let p = ui.painter();
    let blanco = Color32::from_rgb(240, 243, 252);
    let tono = |v: f32| acento().lerp_to_gamma(segundo(), v.clamp(0.0, 1.0));
    let abajo = |y: f32, desde: f32| {
        let a = suave((t - desde) / 0.6);
        p.text(pos2(c.x, y + 8.0 * (1.0 - a)), Align2::CENTER_CENTER, menor, FontId::proportional(17.0), blanco.gamma_multiply(0.72 * a));
    };
    match s {
        Estilo::No => {}
        // El ave se enciende de abajo arriba.
        Estilo::Logotipo => {
            let late = 0.85 + 0.15 * (t * 2.6).sin();
            let sube = vaiven(t / 1.25);
            halo(p, c - vec2(0.0, 40.0), 190.0, tono(0.3).gamma_multiply(0.34 * sube * late));
            if let Some(f) = forma {
                let alto = 218.0 * (0.94 + 0.06 * suave(t / 1.4));
                let r = Rect::from_center_size(c - vec2(0.0, 42.0), vec2(alto * f.aspect_ratio(), alto));
                let mut m = egui::Mesh::with_texture(f.id());
                const N: u32 = 24;
                for i in 0..=N {
                    let y = i as f32 / N as f32;
                    let va = ((sube * 1.35 - (1.0 - y)) / 0.35).clamp(0.0, 1.0);
                    let color = blanco.lerp_to_gamma(tono(y), 0.15 + 0.65 * y).gamma_multiply(va);
                    for x in [0.0, 1.0] {
                        m.vertices.push(egui::epaint::Vertex { pos: pos2(r.left() + r.width() * x, r.top() + r.height() * y), uv: pos2(x, y), color });
                    }
                    if i > 0 {
                        let n = 2 * i;
                        m.add_triangle(n - 2, n - 1, n);
                        m.add_triangle(n - 1, n, n + 1);
                    }
                }
                p.add(m);
            }
            letras(p, c + vec2(0.0, 112.0), t - 0.55, dice, titular(30.0), |_| blanco);
            abajo(c.y + 152.0, 0.95);
        }
        Estilo::Saludo => {
            letras(p, c - vec2(0.0, 16.0), t - 0.10, dice, titular(66.0), |v| blanco.lerp_to_gamma(tono(v), 0.55));
            let r = 130.0 * vaiven((t - 0.5) / 0.7);
            p.rect_filled(Rect::from_center_size(c + vec2(0.0, 40.0), vec2(2.0 * r, 3.0)), CornerRadius::same(2), tono(0.4));
            abajo(c.y + 70.0, 0.75);
        }
        Estilo::Anillo => {
            let o = c - vec2(0.0, 36.0);
            let va = vaiven(t / 1.2);
            let parte = if acaba { 1.0 - va } else { va };
            halo(p, o, 170.0, tono(0.3).gamma_multiply(0.22 * va));
            // Al cerrarse, una onda sale hacia fuera.
            let onda = suave((t - 1.05) / 0.9);
            if onda > 0.0 && onda < 1.0 {
                p.circle_stroke(o, 86.0 + 46.0 * onda, Stroke::new(3.0 * (1.0 - onda), tono(0.2).gamma_multiply(0.8 * (1.0 - onda))));
            }
            p.circle_stroke(o, 86.0, Stroke::new(7.0_f32, blanco.gamma_multiply(0.10)));
            arco(p, o, 86.0, parte, 7.0, tono);
            let a = suave((t - 0.3) / 0.6);
            if acaba {
                glifo(p, o, dentro.chars().next().unwrap_or(' '), 46.0 * (0.85 + 0.15 * a), blanco.gamma_multiply(a));
            } else {
                p.text(o, Align2::CENTER_CENTER, dentro, titular(38.0), blanco.gamma_multiply(a));
            }
            letras(p, c + vec2(0.0, 98.0), t - 0.45, dice, titular(26.0), |_| blanco);
            abajo(c.y + 134.0, 0.85);
        }
    }
}

const RAYO: char = '\u{E945}';
const PILA: char = '\u{E83F}';

/// La batería: se llena hasta donde está de verdad.
fn cargador(ui: &mut Ui, c: Pos2, (w, h): (f32, f32), s: Carga, si: bool, b: u8, t: f32) {
    let p = ui.painter();
    let parte = b.min(100) as f32 / 100.0;
    let va = vaiven((t - 0.15) / 1.1);
    // Desenchufado, sin el color de la carga.
    let tono = |v: f32| if si { acento().lerp_to_gamma(segundo(), v) } else { blanco_apagado() };
    let blanco = Color32::from_rgb(240, 243, 252);
    let dice = if si && b >= 100 { crate::di("Batería cargada") } else if si { crate::di("Cargando") } else { crate::di("Con batería") };
    let cifra = format!("{:.0} %", parte * va * 100.0);
    let signo = |en: Pos2, tam: f32, color: Color32| {
        // El rayo da un golpe al llegar.
        let golpe = 1.0 + 0.30 * (1.0 - suave((t - 0.15) / 0.5));
        glifo(p, en, if si { RAYO } else { PILA }, tam * golpe, color);
    };
    let fondo = Color32::from_rgba_unmultiplied(12, 15, 24, 232);
    match s {
        Carga::No => {}
        Carga::Pildora => {
            let sube = 26.0 * (1.0 - suave(t / 0.45));
            let r = Rect::from_center_size(c + vec2(0.0, sube), vec2(w - 24.0, h - 28.0));
            p.rect_filled(r, CornerRadius::same(34), fondo);
            p.rect_stroke(r, CornerRadius::same(34), Stroke::new(1.0_f32, blanca(26)), egui::StrokeKind::Inside);
            let o = pos2(r.left() + 34.0, r.center().y);
            p.circle_filled(o, 21.0, tono(0.0).gamma_multiply(0.20));
            signo(o, 20.0, tono(0.0));
            p.text(pos2(o.x + 34.0, r.center().y - 9.0), Align2::LEFT_CENTER, dice, fuerte(14.5), blanco);
            p.text(pos2(r.right() - 26.0, r.center().y - 9.0), Align2::RIGHT_CENTER, cifra, titular(16.0), blanco);
            let (x0, x1, y) = (o.x + 34.0, r.right() - 26.0, r.center().y + 13.0);
            let raya = |x: f32| Rect::from_min_max(pos2(x0, y - 3.0), pos2(x, y + 3.0));
            p.rect_filled(raya(x1), CornerRadius::same(3), blanca(28));
            p.rect_filled(raya(x0 + ((x1 - x0) * parte * va).max(6.0)), CornerRadius::same(3), tono(0.0));
        }
        Carga::Anillo => {
            let e = 0.86 + 0.14 * suave(t / 0.45);
            halo(p, c, 118.0 * e, tono(0.2).gamma_multiply(0.30));
            p.circle_filled(c, 88.0 * e, fondo);
            p.circle_stroke(c, 74.0 * e, Stroke::new(8.0_f32, blanca(24)));
            arco(p, c, 74.0 * e, parte * va, 8.0, tono);
            signo(c - vec2(0.0, 24.0), 24.0, tono(0.0));
            p.text(c + vec2(0.0, 10.0), Align2::CENTER_CENTER, cifra, titular(27.0), blanco);
            p.text(c + vec2(0.0, 36.0), Align2::CENTER_CENTER, dice, FontId::proportional(12.0), blanco.gamma_multiply(0.72));
        }
        // Una raya de luz que crece desde el centro.
        Carga::Luz => {
            let y = h - 26.0;
            let largo = (w - 60.0) / 2.0;
            let r = largo * parte * va;
            p.rect_filled(Rect::from_center_size(pos2(c.x, y), vec2(largo * 2.0, 4.0)), CornerRadius::same(2), blanca(34));
            resplandor(p, pos2(c.x, y), vec2(r, 22.0), tono(0.0).gamma_multiply(0.55));
            p.rect_filled(Rect::from_center_size(pos2(c.x, y), vec2((2.0 * r).max(4.0), 4.0)), CornerRadius::same(2), blanco.lerp_to_gamma(tono(0.0), 0.45));
            let cartel = Rect::from_center_size(pos2(c.x, y - 48.0), vec2(214.0, 40.0));
            p.rect_filled(cartel, CornerRadius::same(20), fondo);
            signo(pos2(cartel.left() + 24.0, cartel.center().y), 16.0, tono(0.0));
            p.text(pos2(cartel.left() + 44.0, cartel.center().y), Align2::LEFT_CENTER, dice, fuerte(13.5), blanco);
            p.text(pos2(cartel.right() - 18.0, cartel.center().y), Align2::RIGHT_CENTER, cifra, titular(14.5), blanco);
        }
    }
}

fn blanco_apagado() -> Color32 {
    Color32::from_rgb(178, 186, 204)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_apaga_una_vez_y_pase_lo_que_pase() {
        static N: AtomicU8 = AtomicU8::new(0);
        let suma = || {
            N.fetch_add(1, Relaxed);
        };
        // Sin animación, al momento.
        despedir(Estilo::No, Adios::Apagar, suma);
        assert_eq!(N.load(Relaxed), 1);
        // Hecho a su hora, no se repite al soltarlo.
        let mut p = Pendiente(Some(suma));
        p.ya();
        drop(p);
        assert_eq!(N.load(Relaxed), 2);
        // Y si el dibujo falla antes, se hace igual.
        let r = std::thread::spawn(move || {
            let _p = Pendiente(Some(suma));
            std::panic::resume_unwind(Box::new(()));
        });
        assert!(r.join().is_err());
        assert_eq!(N.load(Relaxed), 3);
    }

    #[test]
    fn entra_se_queda_y_se_va() {
        for e in [Escena::Hola(Estilo::Saludo), Escena::Adios(Estilo::Anillo, Adios::Cerrar), Escena::Cargador(Carga::Luz, true, 40)] {
            let (entra, sale, fin) = e.tiempos();
            assert_eq!((e.visible(0.0), e.visible(entra), e.visible(sale), e.visible(fin)), (0.0, 1.0, 1.0, 0.0), "{e:?}");
            assert!(entra < APAGA && APAGA < Escena::Adios(Estilo::Anillo, Adios::Cerrar).tiempos().1);
        }
        assert_eq!([4, 5, 12, 20].map(saludo), ["Buenas noches", "Buenos días", "Buenas tardes", "Buenas noches"]);
        // Sin tocar nada, no sale ninguna.
        assert_eq!(serde_json::from_str::<Animaciones>("{}").unwrap(), Animaciones { inicio: Estilo::No, fin: Estilo::No, cargador: Carga::No });
    }

    fn todas() -> Vec<Escena> {
        let mut v = vec![];
        for (s, _) in &ESTILOS[1..] {
            v.extend([Escena::Hola(*s), Escena::Adios(*s, Adios::Apagar)]);
        }
        for (s, _) in &CARGAS[1..] {
            v.extend([Escena::Cargador(*s, true, 76), Escena::Cargador(*s, false, 34)]);
        }
        v
    }

    /// Cada una en seis momentos, en `DONDE`, y lo que se tarda en dibujar.
    #[test]
    #[ignore]
    fn en_fotos() {
        for (n, e) in todas().into_iter().enumerate() {
            let mut taller = Taller::default();
            taller.escala = 1.25;
            crate::poner_estilo(&taller.ctx);
            let forma = ave(&taller.ctx);
            let mut l = Lamina::nueva(0, 1).unwrap();
            let (w, h) = e.medida();
            let mut tarda = Duration::ZERO;
            for (i, t) in [0.0, 0.25, 0.6, 1.0, 1.5, 2.2].into_iter().enumerate() {
                let q = Instant::now();
                taller.dibujar(&mut l, (0, 0), ((w * 1.25) as i32, (h * 1.25) as i32), Default::default(), |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| dibujar(ui, e, t, forma.as_ref()));
                });
                if i > 0 {
                    tarda += q.elapsed() / 5;
                }
                crate::foto(&l, &format!("anim-{n:02}-{i}"));
            }
            println!("{n:02} {e:?}: {:.1} ms", tarda.as_secs_f32() * 1000.0);
        }
    }

    /// De verdad, en esta pantalla: la que diga `CUAL`. Apagar solo apunta que se habría apagado.
    #[test]
    #[ignore]
    fn en_ventana() {
        #[link(name = "user32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn SetProcessDpiAwarenessContext(c: isize) -> i32;
        }
        #[link(name = "kernel32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn GetProcessTimes(p: isize, a: *mut u64, b: *mut u64, c: *mut u64, d: *mut u64) -> i32;
        }
        unsafe { SetProcessDpiAwarenessContext(-4) };
        let gasta = || {
            let mut v = [0u64; 4];
            let [a, b, c, d] = &mut v;
            unsafe { GetProcessTimes(-1, a, b, c, d) };
            (v[2] + v[3]) as f64 / 1e7
        };
        for n in std::env::var("CUAL").unwrap().split(',') {
            let e = todas()[n.parse::<usize>().unwrap()];
            let (antes, ya, mut apagado) = (gasta(), Instant::now(), None);
            correr(e, || apagado = Some(ya.elapsed().as_secs_f32()));
            println!("{e:?}: {:.2} s, {:.2} s de procesador, apaga {apagado:?}", ya.elapsed().as_secs_f32(), gasta() - antes);
            assert_eq!(apagado.is_some(), matches!(e, Escena::Adios(..)));
        }
    }
}
