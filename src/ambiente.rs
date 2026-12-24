//! Fondo adaptable: una franja detrás de la barra que toma los colores de la ventana abierta.
//!
//! La franja ocupa el espacio que la barra reserva. Nace del color exacto que tiene la ventana en
//! su límite, lo mantiene un poco y desde ahí se difumina: hacia el borde de la pantalla se oscurece
//! y deja ver el fondo de escritorio. Así no se nota dónde acaba una y empieza la otra.
//! Solo se guardan en memoria los colores de ese canto: nunca una imagen de la pantalla.

use crate::Borde;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Píxeles de la ventana que se miran junto al límite, y cuántos se saltan (su borde fino).
const CANTO: i32 = 3;
const SALTO: i32 = 1;
/// Parte de la franja, junto a la ventana, que conserva su color sin oscurecerse.
const IGUAL: f32 = 0.30;
/// Lado de la miniatura de la que sale el color dominante.
const M: usize = 24;

type Rgb = [f32; 3];

#[derive(Clone, Copy, PartialEq)]
pub struct Escena {
    /// Franja reservada, en píxeles de pantalla.
    pub franja: (i32, i32, i32, i32),
    pub borde: Borde,
    pub barra: isize,
    /// Dónde empieza y acaba la barra a lo largo de la franja, en píxeles.
    pub tramo: (i32, i32),
    pub activo: bool,
}

static ESCENA: Mutex<Option<Escena>> = Mutex::new(None);
static LUZ: AtomicU32 = AtomicU32::new(0);
static PRESENCIA: AtomicU32 = AtomicU32::new(0);
static COMPLETA: AtomicBool = AtomicBool::new(false);

/// Qué tan claro (0..1) es lo que hay detrás de la barra.
pub fn luz() -> f32 {
    f32::from_bits(LUZ.load(Ordering::Relaxed))
}

/// Cuánto se ve la franja (0 = solo el fondo de escritorio).
pub fn presencia() -> f32 {
    f32::from_bits(PRESENCIA.load(Ordering::Relaxed))
}

/// Hay un vídeo, juego o presentación a pantalla completa.
pub fn pantalla_completa() -> bool {
    COMPLETA.load(Ordering::Relaxed)
}

pub fn poner(e: Escena) {
    static HILO: Once = Once::new();
    if let Ok(mut m) = ESCENA.lock() {
        *m = Some(e);
    }
    HILO.call_once(|| {
        std::thread::spawn(|| unsafe { bucle() });
    });
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_CLOSE {
        return LRESULT(0);
    }
    DefWindowProcW(h, m, w, l)
}

unsafe fn crear() -> Option<HWND> {
    let instancia = GetModuleHandleW(None).ok()?;
    let clase = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instancia.into(),
        lpszClassName: w!("PersonalizadorAmbiente"),
        ..Default::default()
    };
    RegisterClassW(&clase);
    CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
        w!("PersonalizadorAmbiente"),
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
    .ok()
}

/// Mapa de bits de 32 bits con su propio contexto de dibujo.
struct Lienzo {
    dc: HDC,
    bmp: HBITMAP,
    previo: HGDIOBJ,
    px: *mut u32,
    w: i32,
    h: i32,
}

impl Lienzo {
    unsafe fn nuevo(w: i32, h: i32) -> Option<Self> {
        let dc = CreateCompatibleDC(None);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut px = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut px, None, 0) else {
            let _ = DeleteDC(dc);
            return None;
        };
        let previo = SelectObject(dc, bmp.into());
        Some(Lienzo { dc, bmp, previo, px: px as *mut u32, w, h })
    }

    unsafe fn pixeles(&mut self) -> &mut [u32] {
        std::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize)
    }
}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previo);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Marco visible de una ventana de app, o None si no cuenta (oculta, minimizada, del sistema…).
unsafe fn marco(h: HWND) -> Option<RECT> {
    if h.0.is_null() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
        return None;
    }
    let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
    if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_TRANSPARENT.0) != 0 {
        return None;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(h, Some(&mut pid));
    if pid == std::process::id() {
        return None;
    }
    let mut oculta = 0u32;
    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut oculta as *mut u32 as *mut _, 4);
    if oculta != 0 {
        return None;
    }
    let mut c = [0u16; 64];
    let n = GetClassNameW(h, &mut c).max(0) as usize;
    let clase = String::from_utf16_lossy(&c[..n]);
    if matches!(
        clase.as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "XamlExplorerHostIslandWindow"
    ) {
        return None;
    }
    let mut r = RECT::default();
    let tam = std::mem::size_of::<RECT>() as u32;
    if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut RECT as *mut _, tam).is_err() {
        return None;
    }
    (r.right - r.left > 220 && r.bottom - r.top > 160).then_some(r)
}

/// La ventana en uso; si el foco está en el escritorio o en la barra, la que esté más arriba.
unsafe fn ventana_abierta() -> Option<(HWND, RECT)> {
    let f = GetForegroundWindow();
    if let Some(r) = marco(f) {
        return Some((f, r));
    }
    let mut h = GetTopWindow(None).ok();
    for _ in 0..600 {
        let v = h?;
        if let Some(r) = marco(v) {
            return Some((v, r));
        }
        h = GetWindow(v, GW_HWNDNEXT).ok();
    }
    None
}

fn rgb(p: u32) -> Rgb {
    [((p >> 16) & 255) as f32, ((p >> 8) & 255) as f32, (p & 255) as f32]
}

fn mezcla(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn brillo(c: Rgb) -> f32 {
    (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255.0
}

fn suave(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// El canto de la ventana, píxel a píxel a lo largo de la franja, y el mismo cada vez más difuminado.
#[derive(Clone, PartialEq)]
struct Canto([Vec<Rgb>; 3]);

impl Canto {
    fn liso(largo: usize, c: Rgb) -> Self {
        Canto([vec![c; largo], vec![c; largo], vec![c; largo]])
    }

    fn nuevo(v: Vec<Rgb>) -> Self {
        let poco = difuminar(&v, 10);
        let mucho = difuminar(&poco, 44);
        Canto([v, poco, mucho])
    }
}

/// Difumina a lo largo: tres pasadas de media móvil, que casi son una campana de Gauss.
fn difuminar(v: &[Rgb], radio: usize) -> Vec<Rgb> {
    let n = v.len();
    let mut a = v.to_vec();
    if n == 0 {
        return a;
    }
    for _ in 0..3 {
        let en = |i: isize| a[i.clamp(0, n as isize - 1) as usize];
        let r = radio as isize;
        let mut suma = [0.0f32; 3];
        for i in -r..=r {
            let c = en(i);
            (0..3).for_each(|k| suma[k] += c[k]);
        }
        let ancho = (2 * radio + 1) as f32;
        let mut b = Vec::with_capacity(n);
        for i in 0..n as isize {
            b.push([suma[0] / ancho, suma[1] / ancho, suma[2] / ancho]);
            let (entra, sale) = (en(i + r + 1), en(i - r));
            (0..3).for_each(|k| suma[k] += entra[k] - sale[k]);
        }
        a = b;
    }
    a
}

/// Rellena lo que tapa la propia barra: con lo que se vio antes ahí o, si no, enlazando los extremos.
fn destapar(v: &mut [Rgb], tapado: (i32, i32), antes: Option<&[Rgb]>) {
    let n = v.len();
    let (a, b) = (tapado.0.clamp(0, n as i32) as usize, tapado.1.clamp(0, n as i32) as usize);
    if a >= b {
        return;
    }
    if let Some(q) = antes.filter(|q| q.len() == n) {
        v[a..b].copy_from_slice(&q[a..b]);
        return;
    }
    let (i, f) = match (a > 0, b < n) {
        (true, true) => (v[a - 1], v[b]),
        (true, false) => (v[a - 1], v[a - 1]),
        (false, true) => (v[b], v[b]),
        (false, false) => return,
    };
    for k in a..b {
        v[k] = mezcla(i, f, (k - a + 1) as f32 / (b - a + 1) as f32);
    }
}

#[derive(Clone)]
struct Tono {
    /// Color del canto de la ventana, a lo largo de la franja.
    canto: Canto,
    /// Color dominante de la ventana (el más vivo).
    tinte: Rgb,
    /// 1 si la ventana llega hasta la franja; 0 si flota.
    pegada: f32,
    presencia: f32,
}

impl Tono {
    fn distancia(&self, o: &Tono) -> f32 {
        let mut d = (self.presencia - o.presencia).abs().max((self.pegada - o.pegada).abs()) * 255.0;
        for i in 0..3 {
            d = d.max((self.tinte[i] - o.tinte[i]).abs());
        }
        for (a, b) in self.canto.0[0].iter().zip(&o.canto.0[0]) {
            for i in 0..3 {
                d = d.max((a[i] - b[i]).abs());
            }
        }
        d
    }

    /// Cambia algo que afecta a toda la franja.
    fn otro_ambiente(&self, o: &Tono) -> bool {
        (self.presencia - o.presencia).abs().max((self.pegada - o.pegada).abs()) > 0.001
            || (0..3).any(|i| (self.tinte[i] - o.tinte[i]).abs() > 0.4)
            || self.canto.0[0].len() != o.canto.0[0].len()
    }

    /// Se nota la diferencia en ese punto del canto.
    fn cambia(&self, o: &Tono, i: usize) -> bool {
        (0..3).any(|n| (0..3).any(|k| (self.canto.0[n][i][k] - o.canto.0[n][i][k]).abs() > 0.4))
    }

    /// Copia lo que se acaba de pintar en ese punto.
    fn anotar(&mut self, o: &Tono, i: usize) {
        (0..3).for_each(|n| self.canto.0[n][i] = o.canto.0[n][i]);
    }

    fn acercar(&mut self, o: &Tono, k: f32) {
        self.presencia += (o.presencia - self.presencia) * k;
        self.pegada += (o.pegada - self.pegada) * k;
        self.tinte = mezcla(self.tinte, o.tinte, k);
        for (v, w) in self.canto.0.iter_mut().zip(&o.canto.0) {
            for (a, b) in v.iter_mut().zip(w) {
                *a = mezcla(*a, *b, k);
            }
        }
    }
}

/// Partes del límite que tapa la propia barra, a lo largo de la franja: el icono crecido y la
/// etiqueta bajo el ratón, y sus menús.
unsafe fn tapado(e: &Escena, ventana: HWND) -> Vec<(i32, i32)> {
    let (x0, y0, x1, y1) = e.franja;
    let vertical = matches!(e.borde, Borde::Izquierda | Borde::Derecha);
    let mut v = vec![];
    let mut h = GetTopWindow(None).ok();
    for _ in 0..600 {
        let Some(q) = h.filter(|q| *q != ventana) else { break };
        h = GetWindow(q, GW_HWNDNEXT).ok();
        let (mut pid, mut r) = (0u32, RECT::default());
        GetWindowThreadProcessId(q, Some(&mut pid));
        if pid != std::process::id()
            || q.0 as isize == e.barra
            || !IsWindowVisible(q).as_bool()
            || GetWindowLongPtrW(q, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0
            || GetWindowRect(q, &mut r).is_err()
        {
            continue;
        }
        let toca = match e.borde {
            Borde::Izquierda => r.left < x1 + 8 && r.right > x1,
            Borde::Derecha => r.right > x0 - 8 && r.left < x0,
            Borde::Arriba => r.top < y1 + 8 && r.bottom > y1,
            Borde::Abajo => r.bottom > y0 - 8 && r.top < y0,
        };
        if toca {
            v.push(if vertical { (r.top - y0, r.bottom - y0) } else { (r.left - x0, r.right - x0) });
        }
    }
    let mut p = POINT::default();
    let _ = GetCursorPos(&mut p);
    let cerca = (if vertical { x1 - x0 } else { y1 - y0 }) / 2;
    if p.x >= x0 - cerca && p.x < x1 + cerca && p.y >= y0 - cerca && p.y < y1 + cerca {
        let (s, medio) = if vertical { (p.y - y0, 2 * cerca) } else { (p.x - x0, 4 * cerca) };
        if s >= e.tramo.0 - medio && s <= e.tramo.1 + medio {
            v.push((s - medio, s + medio));
        }
    }
    v
}

/// Mira la ventana. `antes`: lo último que se vio de ella; con `rapido` se conserva su color dominante.
unsafe fn muestrear(e: &Escena, (ventana, r): (HWND, RECT), canto: &mut Lienzo, mini: &mut Lienzo, antes: Option<&Tono>, rapido: bool) -> Option<Tono> {
    let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let (fx0, fy0, fx1, fy1) = e.franja;
    let vertical = matches!(e.borde, Borde::Izquierda | Borde::Derecha);
    // La parte de la ventana que se ve fuera de la franja.
    let mut v = RECT { left: r.left.max(0), top: r.top.max(0), right: r.right.min(sw), bottom: r.bottom.min(sh) };
    let hueco = match e.borde {
        Borde::Izquierda => {
            v.left = v.left.max(fx1);
            v.left - fx1
        }
        Borde::Derecha => {
            v.right = v.right.min(fx0);
            fx0 - v.right
        }
        Borde::Arriba => {
            v.top = v.top.max(fy1);
            v.top - fy1
        }
        Borde::Abajo => {
            v.bottom = v.bottom.min(fy0);
            fy0 - v.bottom
        }
    };
    let (vw, vh) = (v.right - v.left, v.bottom - v.top);
    if vw < 80 || vh < 80 {
        return None;
    }
    let cubre = if vertical { vh as f32 / sh as f32 } else { vw as f32 / sw as f32 };
    let pegada = hueco <= 12 && cubre > 0.8;

    // El canto se copia a tamaño real, alineado con la franja.
    let (x, y) = match e.borde {
        Borde::Izquierda => (v.left + SALTO, fy0),
        Borde::Derecha => (v.right - SALTO - CANTO, fy0),
        Borde::Arriba => (fx0, v.top + SALTO),
        Borde::Abajo => (fx0, v.bottom - SALTO - CANTO),
    };
    let pantalla = GetDC(None);
    let ok_canto = BitBlt(canto.dc, 0, 0, canto.w, canto.h, Some(pantalla), x, y, SRCCOPY).is_ok();
    let ok_mini = rapido && antes.is_some() || {
        SetStretchBltMode(mini.dc, HALFTONE);
        StretchBlt(mini.dc, 0, 0, M as i32, M as i32, Some(pantalla), v.left, v.top, vw, vh, SRCCOPY).as_bool()
    };
    ReleaseDC(None, pantalla);
    let _ = GdiFlush();
    if !ok_mini || !ok_canto {
        return None;
    }

    let tinte = match antes {
        Some(a) if rapido => a.tinte,
        _ => dominante(mini.pixeles()),
    };

    let (ancho, largo) = (canto.w as usize, if vertical { canto.h } else { canto.w } as usize);
    let crudo = canto.pixeles();
    // Lo que quede fuera de la ventana (o en sus esquinas redondas) repite su último color.
    let (a, b) = if vertical { (v.top - fy0, v.bottom - fy0) } else { (v.left - fx0, v.right - fx0) };
    let esquina = |libre: bool| if libre { 10 } else { 0 };
    let (a, b) = (a + esquina(hueco > 0 || a > 0), b - 1 - esquina(hueco > 0 || b < largo as i32));
    let mut c: Vec<Rgb> = (0..largo)
        .map(|i| {
            let i = (i as i32).clamp(a, b).clamp(0, largo as i32 - 1) as usize;
            let mut s = [0.0f32; 3];
            for k in 0..CANTO as usize {
                let q = rgb(crudo[if vertical { i * ancho + k } else { k * ancho + i }]);
                (0..3).for_each(|j| s[j] += q[j] / CANTO as f32);
            }
            s
        })
        .collect();
    for t in tapado(e, ventana) {
        destapar(&mut c, t, antes.map(|q| &q.canto.0[0][..]));
    }
    Some(Tono { canto: Canto::nuevo(c), tinte, pegada: pegada as u8 as f32, presencia: 1.0 })
}

/// El color dominante: pesan más los colores vivos que los grises.
fn dominante(px: &[u32]) -> Rgb {
    let (mut suma, mut peso) = ([0.0f32; 3], 0.0f32);
    for p in px {
        let c = rgb(*p);
        let max = c[0].max(c[1]).max(c[2]);
        let min = c[0].min(c[1]).min(c[2]);
        let croma = (max - min) / 255.0;
        let p = 0.02 + croma * croma * 4.0;
        for i in 0..3 {
            suma[i] += c[i] * p;
        }
        peso += p;
    }
    [suma[0] / peso, suma[1] / peso, suma[2] / peso]
}

/// Cómo se mezcla a cada distancia de la ventana (0 junto a ella, 1 en el borde de la pantalla).
#[derive(Clone, Copy)]
struct Paso {
    /// Del canto exacto al poco difuminado, y de este al muy difuminado.
    poco: f32,
    mucho: f32,
    /// Cuánto queda del color de la ventana.
    cerca: f32,
}

fn paso(u: f32) -> Paso {
    Paso { poco: suave(u / 0.25), mucho: suave((u - 0.12) / 0.6), cerca: 1.0 - suave((u - IGUAL) / (1.0 - IGUAL)) }
}

/// Lo que hay pintado en la franja, para tocar solo lo que cambie.
struct Pintado {
    tono: Tono,
    luces: Vec<f32>,
}

/// Dibuja la franja y la entrega a Windows con transparencia por píxel.
unsafe fn pintar(h: HWND, l: &mut Lienzo, e: &Escena, t: &Tono, puesto: &mut Option<Pintado>) {
    let vertical = matches!(e.borde, Borde::Izquierda | Borde::Derecha);
    let (w, al) = (l.w, l.h);
    let (largo, grueso) = if vertical { (al, w) } else { (w, al) };
    let centro = (e.tramo.0 + e.tramo.1) as f32 / 2.0;
    let radio = ((e.tramo.1 - e.tramo.0) as f32 * 0.62).max(120.0);

    // A lo ancho, desde la ventana hacia el borde de la pantalla.
    let pasos: Vec<Paso> = (0..grueso)
        .map(|c| {
            let t = c as f32 / (grueso - 1).max(1) as f32;
            paso(if matches!(e.borde, Borde::Derecha | Borde::Abajo) { t } else { 1.0 - t })
        })
        .collect();
    // Tinte legible: ni apagado ni fosforescente.
    let luz_t = brillo(t.tinte).max(0.02);
    let viva = {
        let k = (0.42 / luz_t).clamp(0.6, 2.2);
        let gris = luz_t * 255.0;
        let v = |c: f32| ((gris + (c - gris) * 1.7) * k).clamp(0.0, 255.0);
        [v(t.tinte[0]), v(t.tinte[1]), v(t.tinte[2])]
    };

    if puesto.as_ref().is_none_or(|p| p.tono.otro_ambiente(t)) {
        *puesto = None;
    }
    let nuevo = puesto.is_none();
    let hecho = puesto.get_or_insert_with(|| Pintado { tono: t.clone(), luces: vec![0.0; largo as usize] });
    let px = l.pixeles();
    for a in 0..largo {
        let i = (a as usize).min(t.canto.0[0].len() - 1);
        if !nuevo {
            if !hecho.tono.cambia(t, i) {
                continue;
            }
            hecho.tono.anotar(t, i);
        }
        let (exacto, poco, mucho) = (t.canto.0[0][i], t.canto.0[1][i], t.canto.0[2][i]);
        let d = (a as f32 - centro) / radio;
        let halo = (-d * d * 1.6).exp();
        // Pegada: lejos de la ventana se hunde, con un halo del tinte.
        let hondo = mezcla([mucho[0] * 0.5, mucho[1] * 0.5, mucho[2] * 0.5], viva, 0.18 + 0.42 * halo);
        for c in 0..grueso {
            let Paso { poco: q1, mucho: q2, cerca } = pasos[c as usize];
            let col = mezcla(hondo, mezcla(mezcla(exacto, poco, q1), mucho, q2), cerca);
            let alfa_p = 0.80 + 0.20 * cerca;
            // Flotante: solo un velo del tinte sobre el fondo de escritorio.
            let alfa_f = (0.16 + 0.34 * halo) * (1.0 - cerca);
            let alfa = (alfa_f + (alfa_p - alfa_f) * t.pegada) * t.presencia;
            let col = mezcla(viva, col, t.pegada);
            // Grano finísimo: sin él, un degradado oscuro se ve a franjas.
            let (x, y) = if vertical { (c, a) } else { (a, c) };
            let n = (x as u32).wrapping_mul(374761393).wrapping_add((y as u32).wrapping_mul(668265263));
            let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
            let grano = ((n >> 16) & 255) as f32 / 255.0 - 0.5;
            let v = |k: usize| ((col[k] * alfa + grano).round()).clamp(0.0, 255.0) as u32;
            let aa = ((alfa * 255.0).round() as u32).min(255);
            let (r, g, b) = (v(0).min(aa), v(1).min(aa), v(2).min(aa));
            px[(y * w + x) as usize] = (aa << 24) | (r << 16) | (g << 8) | b;
            if c == grueso / 2 {
                hecho.luces[a as usize] = brillo(col);
            }
        }
    }
    let (a, b) = (e.tramo.0.clamp(0, largo - 1) as usize, e.tramo.1.clamp(0, largo - 1) as usize);
    let tramo = &hecho.luces[a.min(b)..=b];
    LUZ.store((tramo.iter().sum::<f32>() / tramo.len() as f32).clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    PRESENCIA.store((t.presencia * t.pegada).to_bits(), Ordering::Relaxed);

    let pos = POINT { x: e.franja.0, y: e.franja.1 };
    let tam = SIZE { cx: w, cy: al };
    let origen = POINT::default();
    let mezclar = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };
    let _ = UpdateLayeredWindow(
        h, None, Some(&pos), Some(&tam), Some(l.dc), Some(&origen), COLORREF(0), Some(&mezclar), ULW_ALPHA,
    );
}

unsafe fn bucle() {
    let Some(h) = crear() else { return };
    let Some(mut mini) = Lienzo::nuevo(M as i32, M as i32) else { return };
    let mut lienzo: Option<Lienzo> = None;
    let mut canto: Option<Lienzo> = None;
    let mut pintado: Option<Pintado> = None;
    let mut puesta: Option<Escena> = None;
    let vacio = Tono { canto: Canto::liso(1, [24.0; 3]), tinte: [60.0; 3], pegada: 0.0, presencia: 0.0 };
    let (mut actual, mut meta) = (vacio.clone(), vacio);
    let mut ultima: isize = 0;
    let mut desde = Instant::now();
    let mut tomadas = 0u32;
    let mut muestra = Instant::now();
    let mut reloj = Instant::now();
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        let Some(e) = ESCENA.lock().ok().and_then(|g| *g) else {
            std::thread::sleep(Duration::from_millis(60));
            continue;
        };

        // Otro borde u otro grosor: se recoloca y vuelve a aparecer desde cero.
        let mover = puesta.is_none_or(|p| p.franja != e.franja || p.borde != e.borde);
        if mover {
            let (w, al) = (e.franja.2 - e.franja.0, e.franja.3 - e.franja.1);
            if w < 4 || al < 4 {
                std::thread::sleep(Duration::from_millis(60));
                continue;
            }
            let vertical = matches!(e.borde, Borde::Izquierda | Borde::Derecha);
            actual.presencia = 0.0;
            actual.canto = Canto::liso(if vertical { al } else { w } as usize, [24.0; 3]);
            meta = actual.clone();
            lienzo = Lienzo::nuevo(w, al);
            canto = if vertical { Lienzo::nuevo(CANTO, al) } else { Lienzo::nuevo(w, CANTO) };
            ultima = 0;
        }
        let tramo = puesta.is_none_or(|p| p.tramo != e.tramo);
        puesta = Some(e);

        let abierta = ventana_abierta();
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let completa = abierta
            .is_some_and(|(_, r)| r.left <= 0 && r.top <= 0 && r.right >= sw && r.bottom >= sh);
        COMPLETA.store(completa, Ordering::Relaxed);
        match abierta {
            Some((v, r)) if e.activo && !completa => {
                let id = v.0 as isize;
                if id != ultima {
                    ultima = id;
                    desde = Instant::now();
                    tomadas = 0;
                }
                // Al cambiar de ventana se mira enseguida y otra vez cuando termina su animación.
                let pasado = desde.elapsed().as_millis();
                let toca = match tomadas {
                    0 => true,
                    1 => pasado > 180,
                    2 => pasado > 450,
                    _ => muestra.elapsed().as_millis() > 250,
                };
                if toca {
                    tomadas = tomadas.wrapping_add(1).max(1);
                    muestra = Instant::now();
                    // El canto se sigue de cerca (si no, al desplazar la página se vería la línea);
                    // el color dominante, que cuesta más, de vez en cuando.
                    let vista = (tomadas > 1 && meta.presencia > 0.0).then_some(&meta);
                    match canto.as_mut().and_then(|l| muestrear(&e, (v, r), l, &mut mini, vista, tomadas > 3 && tomadas % 4 != 0)) {
                        Some(t) => {
                            // Si aún no se veía nada, aparece ya con su color (sin pasar por gris).
                            if actual.presencia < 0.02 {
                                actual = Tono { presencia: actual.presencia, ..t.clone() };
                            }
                            meta = t;
                        }
                        None => meta.presencia = 0.0,
                    }
                }
            }
            _ => {
                meta.presencia = 0.0;
                ultima = 0;
            }
        }

        let dt = reloj.elapsed().as_secs_f32().min(0.05);
        reloj = Instant::now();
        let d = actual.distancia(&meta);
        if mover || tramo {
            pintado = None;
        }
        if d > 0.6 || mover || tramo {
            if d > 0.6 {
                // Entre ventanas, con calma; dentro de la misma, casi al momento.
                let tarda = if desde.elapsed().as_millis() < 900 { 0.17 } else { 0.07 };
                actual.acercar(&meta, 1.0 - (-dt / tarda).exp());
            } else {
                actual = meta.clone();
            }
            if let Some(l) = lienzo.as_mut() {
                pintar(h, l, &e, &actual, &mut pintado);
            }
            if mover {
                // Justo debajo de la barra y por encima de las ventanas.
                let _ = SetWindowPos(
                    h,
                    Some(HWND(e.barra as *mut _)),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            // Dentro de la misma ventana bastan menos pasos.
            std::thread::sleep(Duration::from_millis(if desde.elapsed().as_millis() < 900 { 14 } else { 28 }));
        } else {
            std::thread::sleep(Duration::from_millis(90));
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn junto_a_la_ventana_es_su_color() {
        let p = paso(0.0);
        assert_eq!((p.poco, p.mucho, p.cerca), (0.0, 0.0, 1.0));
        // Sigue igual un tramo y luego baja sin saltos hasta el borde de la pantalla.
        assert_eq!(paso(IGUAL).cerca, 1.0);
        assert_eq!(paso(1.0).cerca, 0.0);
        let v: Vec<f32> = (0..=84).map(|i| paso(i as f32 / 84.0).cerca).collect();
        assert!(v.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] < 0.04));
    }

    #[test]
    fn difuminar_conserva_lo_liso() {
        let v = vec![[10.0, 200.0, 30.0]; 300];
        for c in difuminar(&v, 44) {
            assert!((0..3).all(|i| (c[i] - v[0][i]).abs() < 0.1));
        }
        assert!(difuminar(&[], 5).is_empty());
    }

    #[test]
    fn lo_tapado_se_rellena() {
        let mut v = vec![[0.0; 3]; 10];
        v[8..].fill([90.0; 3]);
        v[3..8].fill([255.0; 3]); // la etiqueta de un icono
        let mut q = v.clone();
        destapar(&mut q, (3, 8), None);
        assert!(q.windows(2).all(|w| w[0][0] <= w[1][0]) && q[7][0] < 90.0);
        // Si ya se había visto, se queda lo que había; fuera de los límites no falla.
        destapar(&mut v, (3, 8), Some(&[[7.0; 3]; 10]));
        assert_eq!((v[2][0], v[5][0], v[8][0]), (0.0, 7.0, 90.0));
        destapar(&mut v, (-50, 400), None);
        destapar(&mut v, (20, 30), None);
    }
}
