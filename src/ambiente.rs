//! Fondo adaptable: una franja detrás de la barra que toma los colores de la ventana abierta.
//!
//! La franja ocupa el espacio que la barra reserva. Por el lado de la ventana continúa sus
//! colores; hacia el borde de la pantalla se oscurece y deja ver el fondo de escritorio.
//! Solo se guardan en memoria unos pocos colores promedio: nunca una imagen de la pantalla.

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

/// Muestras de color a lo largo de la franja.
const N: usize = 48;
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

#[derive(Clone, Copy)]
struct Tono {
    /// Color del canto de la ventana, a lo largo de la franja.
    canto: [Rgb; N],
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
        for (a, b) in self.canto.iter().zip(&o.canto) {
            for i in 0..3 {
                d = d.max((a[i] - b[i]).abs());
            }
        }
        d
    }

    fn acercar(&mut self, o: &Tono, k: f32) {
        self.presencia += (o.presencia - self.presencia) * k;
        self.pegada += (o.pegada - self.pegada) * k;
        self.tinte = mezcla(self.tinte, o.tinte, k);
        for (a, b) in self.canto.iter_mut().zip(&o.canto) {
            *a = mezcla(*a, *b, k);
        }
    }
}

unsafe fn muestrear(e: &Escena, r: RECT, canto: &mut Lienzo, mini: &mut Lienzo) -> Option<Tono> {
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

    let pantalla = GetDC(None);
    SetStretchBltMode(mini.dc, HALFTONE);
    let ok_mini = StretchBlt(
        mini.dc, 0, 0, M as i32, M as i32, Some(pantalla), v.left, v.top, vw, vh, SRCCOPY,
    )
    .as_bool();
    SetStretchBltMode(canto.dc, HALFTONE);
    const FONDO: i32 = 36;
    let (x, y, w, h) = match e.borde {
        Borde::Izquierda => (v.left + 3, v.top, FONDO, vh),
        Borde::Derecha => (v.right - 3 - FONDO, v.top, FONDO, vh),
        Borde::Arriba => (v.left, v.top + 3, vw, FONDO),
        Borde::Abajo => (v.left, v.bottom - 3 - FONDO, vw, FONDO),
    };
    let (dw, dh) = if vertical { (1, N as i32) } else { (N as i32, 1) };
    let ok_canto = StretchBlt(canto.dc, 0, 0, dw, dh, Some(pantalla), x, y, w, h, SRCCOPY).as_bool();
    ReleaseDC(None, pantalla);
    let _ = GdiFlush();
    if !ok_mini || !ok_canto {
        return None;
    }

    // El color dominante: pesan más los colores vivos que los grises.
    let (mut suma, mut peso) = ([0.0f32; 3], 0.0f32);
    for p in mini.pixeles().iter() {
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
    let tinte = [suma[0] / peso, suma[1] / peso, suma[2] / peso];

    let ancho = canto.w as usize;
    let crudo = canto.pixeles();
    let mut c = [[0.0f32; 3]; N];
    for (i, d) in c.iter_mut().enumerate() {
        *d = rgb(if vertical { crudo[i * ancho] } else { crudo[i] });
    }
    // Se difumina a lo largo: que se lean manchas de luz, no letras ni iconos.
    for _ in 0..6 {
        let previo = c;
        for i in 0..N {
            let a = previo[i.saturating_sub(1)];
            let b = previo[(i + 1).min(N - 1)];
            for j in 0..3 {
                c[i][j] = (a[j] + previo[i][j] * 2.0 + b[j]) / 4.0;
            }
        }
    }
    Some(Tono { canto: c, tinte, pegada: pegada as u8 as f32, presencia: 1.0 })
}

/// Dibuja la franja y la entrega a Windows con transparencia por píxel.
unsafe fn pintar(h: HWND, l: &mut Lienzo, e: &Escena, t: &Tono) {
    let vertical = matches!(e.borde, Borde::Izquierda | Borde::Derecha);
    let (w, al) = (l.w, l.h);
    let (largo, grueso) = if vertical { (al, w) } else { (w, al) };
    let centro = (e.tramo.0 + e.tramo.1) as f32 / 2.0;
    let radio = ((e.tramo.1 - e.tramo.0) as f32 * 0.62).max(120.0);

    // A lo ancho: 0 en el borde de la pantalla, 1 junto a la ventana.
    let fondo: Vec<f32> = (0..grueso)
        .map(|c| {
            let t = (c as f32 + 0.5) / grueso as f32;
            if matches!(e.borde, Borde::Derecha | Borde::Abajo) { 1.0 - t } else { t }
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

    let mut luz_total = 0.0;
    let px = l.pixeles();
    for a in 0..largo {
        let s = (a as f32 + 0.5) / largo as f32 * N as f32 - 0.5;
        let i = (s.max(0.0) as usize).min(N - 1);
        let base = mezcla(t.canto[i], t.canto[(i + 1).min(N - 1)], (s - i as f32).clamp(0.0, 1.0));
        let d = (a as f32 - centro) / radio;
        let halo = (-d * d * 1.6).exp();
        for c in 0..grueso {
            let f = fondo[c as usize];
            let cerca = suave(f);
            // Pegada: sigue el color de la ventana y se hunde hacia el borde, con un halo del tinte.
            let hondo = mezcla([base[0] * 0.5, base[1] * 0.5, base[2] * 0.5], viva, 0.18 + 0.42 * halo);
            let col = mezcla(hondo, base, cerca);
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
            if c == grueso / 2 && a >= e.tramo.0 && a <= e.tramo.1 {
                luz_total += brillo(col);
            }
        }
    }
    let largo_tramo = (e.tramo.1.min(largo - 1) - e.tramo.0.max(0) + 1).max(1) as f32;
    LUZ.store((luz_total / largo_tramo).clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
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
    let (Some(mut canto), Some(mut mini)) = (Lienzo::nuevo(N as i32, N as i32), Lienzo::nuevo(M as i32, M as i32))
    else {
        return;
    };
    let mut lienzo: Option<Lienzo> = None;
    let mut puesta: Option<Escena> = None;
    let vacio = Tono { canto: [[24.0; 3]; N], tinte: [60.0; 3], pegada: 0.0, presencia: 0.0 };
    let (mut actual, mut meta) = (vacio, vacio);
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
            actual.presencia = 0.0;
            lienzo = Lienzo::nuevo(w, al);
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
                    _ => muestra.elapsed().as_millis() > 600,
                };
                if toca {
                    tomadas += 1;
                    muestra = Instant::now();
                    match muestrear(&e, r, &mut canto, &mut mini) {
                        Some(t) => {
                            // Si aún no se veía nada, aparece ya con su color (sin pasar por gris).
                            if actual.presencia < 0.02 {
                                actual = Tono { presencia: actual.presencia, ..t };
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
        if d > 0.6 || mover || tramo {
            if d > 0.6 {
                actual.acercar(&meta, 1.0 - (-dt / 0.17).exp());
            } else {
                actual = meta;
            }
            if let Some(l) = lienzo.as_mut() {
                pintar(h, l, &e, &actual);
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
            std::thread::sleep(Duration::from_millis(14));
        } else {
            std::thread::sleep(Duration::from_millis(90));
        }
    }
}
