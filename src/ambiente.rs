//! Fondo adaptable: una franja detrás de la barra que continúa lo que haya a su lado.
//!
//! La franja ocupa el espacio que la barra reserva. Nace del color exacto que se ve en el límite,
//! sea de la ventana que sea, lo mantiene un poco y desde ahí se difumina y se oscurece apenas. Donde
//! ninguna ventana llega al límite se ve el fondo de escritorio, que ya es continuo.
//! Solo se guardan en memoria los colores de ese canto: nunca una imagen de la pantalla.

use crate::gasto::{self, Perfil};
use crate::vigia::sin_tocar;
use crate::Borde;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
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
/// Cuánto se oscurece y cuánto deja ver el fondo de escritorio al llegar al borde de la pantalla.
const HONDO: f32 = 0.80;
const OPACA: f32 = 0.94;
/// Separación máxima con la franja para que una ventana cuente como pegada a ella.
const CERCA: i32 = 12;

/// Rojo, verde, azul y opacidad, ya multiplicados por ella. Opacidad 0: ahí se ve el escritorio.
type Color = [f32; 4];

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

/// Lo que tienen que cambiar la luz y la presencia para que en la barra se note. Con menos no se redibuja.
pub const SE_NOTA: f32 = 0.03;

/// Cuánto se ve la franja (0 = solo el fondo de escritorio).
pub fn presencia() -> f32 {
    f32::from_bits(PRESENCIA.load(Ordering::Relaxed))
}

/// Hay un vídeo, juego o presentación a pantalla completa.
pub fn pantalla_completa() -> bool {
    COMPLETA.load(Ordering::Relaxed)
}

/// A quién se avisa en cuanto algo pasa a ocupar toda la pantalla, o deja de hacerlo.
static AVISO: Mutex<Option<Box<dyn Fn() + Send>>> = Mutex::new(None);

pub fn al_cambiar(f: impl Fn() + Send + 'static) {
    if let Ok(mut a) = AVISO.lock() {
        *a = Some(Box::new(f));
    }
}

pub fn poner(e: Escena) {
    static HILO: Once = Once::new();
    if let Ok(mut m) = ESCENA.lock() {
        *m = Some(e);
    }
    HILO.call_once(|| {
        let _ = std::thread::Builder::new().name("ambiente".into()).spawn(|| unsafe { bucle() });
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
pub struct Lienzo {
    dc: HDC,
    bmp: HBITMAP,
    previo: HGDIOBJ,
    px: *mut u32,
    w: i32,
    h: i32,
}

impl Lienzo {
    pub unsafe fn nuevo(w: i32, h: i32) -> Option<Self> {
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

    pub unsafe fn pixeles(&mut self) -> &mut [u32] {
        std::slice::from_raw_parts_mut(self.px, (self.w * self.h) as usize)
    }

    /// Lo da a Windows como contenido de esa ventana, con transparencia por píxel, en ese sitio de la pantalla.
    pub unsafe fn entregar(&self, h: HWND, x: i32, y: i32) {
        let pos = POINT { x, y };
        let tam = SIZE { cx: self.w, cy: self.h };
        let mezclar = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let _ = UpdateLayeredWindow(h, None, Some(&pos), Some(&tam), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&mezclar), ULW_ALPHA);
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

/// Una ventana que no se dejó recolocar: se queda como está.
static REBELDE: AtomicIsize = AtomicIsize::new(0);

fn clase_de(h: HWND) -> String {
    let mut clase = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut clase) } as usize;
    String::from_utf16_lossy(&clase[..n])
}

/// Maximizada, y no a pantalla completa: esas se quitan el marco, y algunas solo el título.
unsafe fn maximizada(h: HWND) -> bool {
    if !IsZoomed(h).as_bool() || !IsWindowVisible(h).as_bool() {
        return false;
    }
    let estilo = GetWindowLongW(h, GWL_STYLE) as u32;
    if estilo & WS_THICKFRAME.0 == 0 {
        return false;
    }
    // Chrome y los programas hechos con Electron siempre quitan el marco a pantalla completa.
    if estilo & WS_CAPTION.0 != WS_CAPTION.0 && !clase_de(h).starts_with("Chrome_WidgetWin") {
        let mut recorte = RECT::default();
        return GetWindowRgnBox(h, &mut recorte).0 > NULLREGION.0;
    }
    true
}

/// Dónde debería estar una ventana maximizada que pisa el borde de la barra, o nada si está bien.
/// Pasa cuando el borde se reserva y el programa va lento: Windows no llega a encogerla.
unsafe fn descolocada(h: HWND) -> Option<RECT> {
    if REBELDE.load(Ordering::Relaxed) == h.0 as isize || !maximizada(h) || clase_de(h) == "ApplicationFrameWindow" {
        return None;
    }
    let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut r = RECT::default();
    if !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi).as_bool() || GetWindowRect(h, &mut r).is_err() {
        return None;
    }
    encajar(r, mi.rcMonitor, mi.rcWork)
}

/// El sitio de una ventana maximizada que ocupa el monitor entero cuando hay un borde reservado.
fn encajar(r: RECT, m: RECT, t: RECT) -> Option<RECT> {
    let llena = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
    (llena && t != m).then(|| RECT {
        left: r.left + t.left - m.left,
        top: r.top + t.top - m.top,
        right: r.right + t.right - m.right,
        bottom: r.bottom + t.bottom - m.bottom,
    })
}

/// Las descolocadas que se van viendo: desde cuándo y cuántas veces se han movido ya.
#[derive(Default)]
struct Descolocadas(Vec<(isize, Instant, u32)>);

impl Descolocadas {
    unsafe fn mirar(&mut self, h: HWND) {
        let id = h.0 as isize;
        let Some(r) = descolocada(h) else {
            self.0.retain(|d| d.0 != id);
            return;
        };
        let Some(d) = self.0.iter_mut().find(|d| d.0 == id) else {
            self.0.push((id, Instant::now(), 0));
            return;
        };
        // Se le da tiempo a Windows, que normalmente lo hace solo.
        if d.1.elapsed().as_millis() < 350 {
            return;
        }
        if d.2 >= 4 {
            REBELDE.store(id, Ordering::Relaxed);
            return;
        }
        (d.1, d.2) = (Instant::now(), d.2 + 1);
        let _ = SetWindowPos(
            h,
            None,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_ASYNCWINDOWPOS,
        );
    }

    unsafe fn mirar_todas(&mut self) {
        let mut h = GetTopWindow(None).ok();
        for _ in 0..600 {
            let Some(q) = h else { break };
            self.mirar(q);
            h = GetWindow(q, GW_HWNDNEXT).ok();
        }
        self.0.retain(|d| IsWindow(Some(HWND(d.0 as *mut _))).as_bool());
    }
}

/// La ventana de delante ocupa toda la pantalla de la barra.
unsafe fn es_completa() -> bool {
    let m = crate::pantallas::mia();
    let h = GetForegroundWindow();
    marco(h).is_some_and(|r| r.left <= m.0 && r.top <= m.1 && r.right >= m.2 && r.bottom >= m.3)
        && descolocada(h).is_none()
        // Sin sitio reservado, una maximizada también llega a todos los bordes.
        && !(crate::pantallas::libre() == Some(m) && maximizada(h))
}

/// Espera, pero no más de lo que tarde algo en ocupar toda la pantalla o en dejarla.
unsafe fn esperar(ms: u64, completa: bool) {
    let paso = if completa || sin_tocar() < 2000 { 40 } else { 100 };
    let mut queda = ms;
    while queda > 0 {
        let t = queda.min(paso);
        std::thread::sleep(Duration::from_millis(t));
        queda -= t;
        if es_completa() != completa {
            return;
        }
    }
}

/// Una ventana que llega al límite de la franja: por dónde y a qué distancia.
#[derive(Clone, Copy, PartialEq)]
struct Pegada {
    ventana: isize,
    /// De dónde a dónde, a lo largo de la franja.
    tramo: (i32, i32),
    hueco: i32,
}

fn vertical(b: Borde) -> bool {
    matches!(b, Borde::Izquierda | Borde::Derecha)
}

fn pegada(e: &Escena, r: RECT) -> Option<((i32, i32), i32)> {
    let (x0, y0, x1, y1) = e.franja;
    // Lo que quede por debajo de la franja no cuenta; al otro lado tiene que asomar algo.
    let (hueco, asoma) = match e.borde {
        Borde::Izquierda => (r.left - x1, r.right - x1),
        Borde::Derecha => (x0 - r.right, x0 - r.left),
        Borde::Arriba => (r.top - y1, r.bottom - y1),
        Borde::Abajo => (y0 - r.bottom, y0 - r.top),
    };
    let (a, b, largo) = if vertical(e.borde) { (r.top - y0, r.bottom - y0, y1 - y0) } else { (r.left - x0, r.right - x0, x1 - x0) };
    let (a, b) = (a.clamp(0, largo), b.clamp(0, largo));
    (hueco <= CERCA && asoma > 40 && b - a > 20).then_some(((a, b), hueco.max(0)))
}

/// Qué ventanas se ven junto a la franja, de arriba a abajo en el orden de apilado.
unsafe fn vecinas(e: &Escena) -> Vec<Pegada> {
    let largo = if vertical(e.borde) { e.franja.3 - e.franja.1 } else { e.franja.2 - e.franja.0 };
    let mut v: Vec<Pegada> = vec![];
    let mut h = GetTopWindow(None).ok();
    for _ in 0..600 {
        let Some(q) = h else { break };
        if let Some((tramo, hueco)) = marco(q).and_then(|r| pegada(e, r)) {
            let tapada = v.iter().any(|p| p.tramo.0 <= tramo.0 && p.tramo.1 >= tramo.1);
            if !tapada {
                v.push(Pegada { ventana: q.0 as isize, tramo, hueco });
            }
            // Ya no queda sitio por el que asome otra.
            if tramo == (0, largo) {
                break;
            }
        }
        h = GetWindow(q, GW_HWNDNEXT).ok();
    }
    v
}

fn mezcla(a: Color, b: Color, t: f32) -> Color {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn brillo(c: Color) -> f32 {
    (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255.0
}

fn suave(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// El canto de la ventana, píxel a píxel a lo largo de la franja, y el mismo cada vez más difuminado.
#[derive(Clone, PartialEq)]
struct Canto([Vec<Color>; 3]);

impl Canto {
    fn vacio(largo: usize) -> Self {
        Canto(std::array::from_fn(|_| vec![[0.0; 4]; largo]))
    }

    fn nuevo(v: Vec<Color>) -> Self {
        let poco = difuminar(&v, 3);
        let mucho = difuminar(&poco, 14);
        Canto([v, poco, mucho])
    }
}

/// Difumina a lo largo: tres pasadas de media móvil, que casi son una campana de Gauss.
fn difuminar(v: &[Color], radio: usize) -> Vec<Color> {
    let n = v.len();
    let mut a = v.to_vec();
    if n == 0 {
        return a;
    }
    for _ in 0..3 {
        let en = |i: isize| a[i.clamp(0, n as isize - 1) as usize];
        let r = radio as isize;
        let mut suma = [0.0f32; 4];
        for i in -r..=r {
            let c = en(i);
            (0..4).for_each(|k| suma[k] += c[k]);
        }
        let ancho = (2 * radio + 1) as f32;
        let mut b = Vec::with_capacity(n);
        for i in 0..n as isize {
            b.push(suma.map(|x| x / ancho));
            let (entra, sale) = (en(i + r + 1), en(i - r));
            (0..4).for_each(|k| suma[k] += entra[k] - sale[k]);
        }
        a = b;
    }
    a
}

/// Rellena lo que tapa la propia barra: con lo que se vio antes ahí o, si no, enlazando los extremos.
fn destapar(v: &mut [Color], tapado: (i32, i32), antes: Option<&[Color]>) {
    let n = v.len();
    let (a, b) = (tapado.0.clamp(0, n as i32) as usize, tapado.1.clamp(0, n as i32) as usize);
    if a >= b {
        return;
    }
    if let Some(q) = antes.filter(|q| q.len() == n) {
        // Si lo de alrededor ha cambiado, lo de antes cambia con ello: si no, quedaría un trozo de otro color.
        let resta = |i: usize| -> Color { std::array::from_fn(|k| v[i][k] - q[i][k]) };
        let (i, f) = match (a > 0, b < n) {
            (true, true) => (resta(a - 1), resta(b)),
            (true, false) => (resta(a - 1), resta(a - 1)),
            (false, true) => (resta(b), resta(b)),
            (false, false) => ([0.0; 4], [0.0; 4]),
        };
        for k in a..b {
            let d = mezcla(i, f, (k - a + 1) as f32 / (b - a + 1) as f32);
            v[k] = std::array::from_fn(|n| (q[k][n] + d[n]).clamp(0.0, 255.0));
        }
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
    /// Lo que se ve en el límite, a lo largo de la franja.
    canto: Canto,
    presencia: f32,
}

impl Tono {
    fn distancia(&self, o: &Tono) -> f32 {
        let mut d = (self.presencia - o.presencia).abs() * 255.0;
        for (a, b) in self.canto.0[0].iter().zip(&o.canto.0[0]) {
            for i in 0..4 {
                d = d.max((a[i] - b[i]).abs());
            }
        }
        d
    }

    /// Se nota la diferencia en ese punto del canto.
    fn cambia(&self, o: &Tono, i: usize) -> bool {
        (0..3).any(|n| (0..4).any(|k| (self.canto.0[n][i][k] - o.canto.0[n][i][k]).abs() > 0.4))
    }

    /// Copia lo que se acaba de pintar en ese punto.
    fn anotar(&mut self, o: &Tono, i: usize) {
        (0..3).for_each(|n| self.canto.0[n][i] = o.canto.0[n][i]);
    }

    fn acercar(&mut self, o: &Tono, k: f32) {
        self.presencia += (o.presencia - self.presencia) * k;
        for (v, w) in self.canto.0.iter_mut().zip(&o.canto.0) {
            for (a, b) in v.iter_mut().zip(w) {
                *a = mezcla(*a, *b, k);
            }
        }
    }
}

/// Partes del límite que tapa la propia barra, a lo largo de la franja: el icono crecido y la
/// etiqueta bajo el ratón, y sus menús.
unsafe fn tapado(e: &Escena, ventana: isize) -> Vec<(i32, i32)> {
    let (x0, y0, x1, y1) = e.franja;
    let vertical = vertical(e.borde);
    let mut v = vec![];
    let mut h = GetTopWindow(None).ok();
    for _ in 0..600 {
        let Some(q) = h.filter(|q| q.0 as isize != ventana) else { break };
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

/// Mira lo que hay en el límite. `antes`: lo último que se vio de esas mismas ventanas.
unsafe fn muestrear(e: &Escena, vecinas: &[Pegada], canto: &mut Lienzo, antes: Option<&Tono>) -> Option<Tono> {
    let (x0, y0, x1, y1) = e.franja;
    let vertical = vertical(e.borde);
    let (ancho, largo) = (canto.w as usize, if vertical { canto.h } else { canto.w });
    let mut c: Vec<Color> = vec![[0.0; 4]; largo as usize];
    // De la de más abajo a la de más arriba: cada una pisa a las que tapa.
    for p in vecinas.iter().rev() {
        let (a, b) = p.tramo;
        let lejos = p.hueco + SALTO;
        // Se copia a tamaño real, alineado con la franja.
        let (x, y, w, h) = match e.borde {
            Borde::Izquierda => (x1 + lejos, y0 + a, CANTO, b - a),
            Borde::Derecha => (x0 - lejos - CANTO, y0 + a, CANTO, b - a),
            Borde::Arriba => (x0 + a, y1 + lejos, b - a, CANTO),
            Borde::Abajo => (x0 + a, y0 - lejos - CANTO, b - a, CANTO),
        };
        let (dx, dy) = if vertical { (0, a) } else { (a, 0) };
        let pantalla = GetDC(None);
        let ok = BitBlt(canto.dc, dx, dy, w, h, Some(pantalla), x, y, SRCCOPY).is_ok();
        ReleaseDC(None, pantalla);
        let _ = GdiFlush();
        if !ok {
            return None;
        }
        let crudo = canto.pixeles();
        // En las esquinas redondas se ve lo de detrás: repiten el último color de la ventana.
        let esquina = |libre: bool| if libre { 10 } else { 0 };
        let (ia, ib) = (a + esquina(a > 0 || p.hueco > 0), b - 1 - esquina(b < largo || p.hueco > 0));
        for i in a..b {
            let j = i.max(ia).min(ib).clamp(a, b - 1) as usize;
            let mut s = [0.0, 0.0, 0.0, 255.0f32];
            for k in 0..CANTO as usize {
                let q = crudo[if vertical { j * ancho + k } else { k * ancho + j }];
                for (n, bits) in [16, 8, 0].into_iter().enumerate() {
                    s[n] += ((q >> bits) & 255) as f32 / CANTO as f32;
                }
            }
            c[i as usize] = s;
        }
    }
    for t in tapado(e, vecinas.last()?.ventana) {
        destapar(&mut c, t, antes.map(|q| &q.canto.0[0][..]));
    }
    Some(Tono { canto: Canto::nuevo(c), presencia: 1.0 })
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

/// Lo que pone cada uno de los tres cantos (exacto, poco y muy difuminado) en el color, y en la opacidad, a una
/// distancia de la ventana. Es igual para toda la franja: calcularlo una vez ahorra casi todo el trabajo.
fn pesos(Paso { poco, mucho, cerca }: Paso, presencia: f32) -> [[f32; 3]; 2] {
    let ve = (OPACA + (1.0 - OPACA) * cerca) * presencia;
    let tono = (HONDO + (1.0 - HONDO) * cerca) * ve;
    let parte = [(1.0 - poco) * (1.0 - mucho), poco * (1.0 - mucho), mucho];
    [parte.map(|p| p * tono), parte.map(|p| p * ve)]
}

/// Grano finísimo, entre -0,5 y 0,5: sin él, un degradado oscuro se ve a franjas.
fn grano(x: u32, y: u32) -> f32 {
    let n = x.wrapping_mul(374761393).wrapping_add(y.wrapping_mul(668265263));
    let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    ((n >> 16) & 255) as f32 / 255.0 - 0.5
}

/// Un punto de la franja. `c`: los tres cantos ahí.
#[inline]
fn punto(c: [&Color; 3], [tono, ve]: &[[f32; 3]; 2], grano: f32) -> u32 {
    let suma = |k: usize, p: &[f32; 3]| c[0][k] * p[0] + c[1][k] * p[1] + c[2][k] * p[2];
    // Sumar medio y cortar es redondear, y mucho más rápido que `round`.
    let aa = (suma(3, ve) + 0.5) as u32;
    let aa = aa.min(255);
    let v = |k: usize| ((suma(k, tono) + grano + 0.5) as u32).min(aa);
    (aa << 24) | (v(0) << 16) | (v(1) << 8) | v(2)
}

/// Dibuja la franja y la entrega a Windows con transparencia por píxel.
unsafe fn pintar(h: HWND, l: &mut Lienzo, e: &Escena, t: &Tono, puesto: &mut Option<Pintado>) {
    let vertical = vertical(e.borde);
    let (w, al) = (l.w, l.h);
    let (largo, grueso) = if vertical { (al, w) } else { (w, al) };
    // A lo ancho, desde la ventana hacia el borde de la pantalla.
    let paso_de = |c: i32| {
        let t = c as f32 / (grueso - 1).max(1) as f32;
        paso(if matches!(e.borde, Borde::Derecha | Borde::Abajo) { t } else { 1.0 - t })
    };
    let columnas: Vec<_> = (0..grueso).map(|c| pesos(paso_de(c), t.presencia)).collect();
    let medio = paso_de(grueso / 2);
    if puesto.as_ref().is_none_or(|p| (p.tono.presencia - t.presencia).abs() > 0.001 || p.luces.len() != largo as usize) {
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
        let (exacto, poco, mucho) = (&t.canto.0[0][i], &t.canto.0[1][i], &t.canto.0[2][i]);
        hecho.luces[a as usize] = brillo(mezcla(mezcla(*exacto, *poco, medio.poco), *mucho, medio.mucho));
        for (c, p) in columnas.iter().enumerate() {
            let (x, y) = if vertical { (c as i32, a) } else { (a, c as i32) };
            px[(y * w + x) as usize] = punto([exacto, poco, mucho], p, grano(x as u32, y as u32));
        }
    }
    let (a, b) = (e.tramo.0.clamp(0, largo - 1) as usize, e.tramo.1.clamp(0, largo - 1) as usize);
    let tramo = &hecho.luces[a.min(b)..=b];
    // Sobre lo que se ve de ventana; lo que es escritorio lo cuenta la presencia.
    let visto = t.canto.0[2].get(a.min(b)..=b).map_or(0.0, |v| v.iter().map(|c| c[3] / 255.0).sum::<f32>() / v.len() as f32);
    let luz = tramo.iter().sum::<f32>() / tramo.len() as f32 / visto.max(0.05);
    LUZ.store(luz.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    PRESENCIA.store((t.presencia * visto).to_bits(), Ordering::Relaxed);

    l.entregar(h, e.franja.0, e.franja.1);
}

/// Lleva más de dos segundos cambiando sin parar, y no es por haber pasado a otra ventana.
fn agitada(desde: Instant, seguido: Instant, distinto: Instant) -> bool {
    desde.elapsed().as_millis() > 2000 && distinto.elapsed().as_millis() < 1200 && (distinto - seguido).as_millis() > 2000
}

unsafe fn bucle() {
    let Some(h) = crear() else { return };
    let mut lienzo: Option<Lienzo> = None;
    let mut canto: Option<Lienzo> = None;
    let mut pintado: Option<Pintado> = None;
    let mut puesta: Option<Escena> = None;
    let vacio = Tono { canto: Canto::vacio(1), presencia: 0.0 };
    let (mut actual, mut meta) = (vacio.clone(), vacio);
    let mut ultimas: Vec<Pegada> = vec![];
    let mut desde = Instant::now();
    let mut tomadas = 0u32;
    let mut muestra = Instant::now();
    let mut reloj = Instant::now();
    // La franja está escondida y hay que volver a ponerla.
    let mut falta = false;
    let mut descolocadas = Descolocadas::default();
    let (mut reservada, mut repaso) = (Instant::now(), Instant::now());
    let mut distinto = Instant::now(); // la última vez que el límite cambió de color
    let mut seguido = distinto; // desde cuándo cambia sin descanso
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
            let vertical = vertical(e.borde);
            actual.presencia = 0.0;
            actual.canto = Canto::vacio(if vertical { al } else { w } as usize);
            meta = actual.clone();
            lienzo = Lienzo::nuevo(w, al);
            canto = if vertical { Lienzo::nuevo(CANTO, al) } else { Lienzo::nuevo(w, CANTO) };
            ultimas.clear();
        }
        let tramo = puesta.is_none_or(|p| p.tramo != e.tramo);
        puesta = Some(e);

        falta |= mover;
        if mover {
            reservada = Instant::now();
        }
        // Tras reservar el borde se repasan todas las ventanas; después basta con la de delante.
        if reservada.elapsed().as_secs() < 15 && repaso.elapsed().as_millis() > 400 {
            repaso = Instant::now();
            descolocadas.mirar_todas();
        }
        descolocadas.mirar(GetForegroundWindow());
        let completa = es_completa();
        if COMPLETA.swap(completa, Ordering::Relaxed) != completa {
            if completa {
                let _ = ShowWindow(h, SW_HIDE);
            } else {
                // Vuelve con los colores que tenía, y se miran otra vez cuando acabe la animación.
                desde = Instant::now();
                tomadas = tomadas.min(1);
            }
            falta = true;
            if let Some(f) = AVISO.lock().ok().as_ref().and_then(|a| a.as_ref()) {
                f();
            }
            // Explorer aprovecha el cambio para enseñar su barra.
            crate::vigilar_barra_de_windows(1500);
        }
        if completa {
            esperar(500, true);
            reloj = Instant::now();
            continue;
        }
        let ahora = if e.activo { vecinas(&e) } else { vec![] };
        if ahora.is_empty() {
            meta.presencia = 0.0;
            ultimas.clear();
        } else {
            if ahora != ultimas {
                ultimas = ahora;
                desde = Instant::now();
                tomadas = 0;
            }
            // Al cambiar de ventana se mira enseguida y otra vez cuando termina su animación. Luego se
            // sigue de cerca: si no, al desplazar la página se vería la línea.
            let pasado = desde.elapsed().as_millis();
            let agitada = agitada(desde, seguido, distinto);
            // Si hace rato que no cambia nada, y menos aún si nadie toca el equipo, se mira más despacio.
            // Con un vídeo o una animación sin fin al lado, seguirla tan de cerca no se nota y gasta.
            let cada = match gasto::ahora() {
                Perfil::Minimo => 3000,
                Perfil::Completo if sin_tocar() < 2000 => 120,
                _ if agitada && sin_tocar() > 10_000 => 1600,
                _ if agitada && sin_tocar() > 2000 => 800,
                _ if agitada => 450,
                _ if distinto.elapsed().as_secs() < 3 => 250,
                _ if sin_tocar() < 2000 => 350,
                // Cada mirada copia un trozo de pantalla: si nadie toca el equipo y nada cambia, bastan pocas.
                _ if sin_tocar() > 10_000 && distinto.elapsed().as_secs() > 10 => 3000,
                _ => 1000,
            };
            let toca = match tomadas {
                0 => true,
                1 => pasado > 180,
                2 => pasado > 450,
                _ => muestra.elapsed().as_millis() > cada,
            };
            if toca {
                let vista = (tomadas > 0 && meta.presencia > 0.0).then_some(&meta);
                tomadas = (tomadas + 1).min(3);
                muestra = Instant::now();
                match canto.as_mut().and_then(|l| muestrear(&e, &ultimas, l, vista)) {
                    Some(t) => {
                        // Si aún no se veía nada, aparece ya con su color (sin pasar por gris).
                        if actual.presencia < 0.02 {
                            actual = Tono { presencia: actual.presencia, ..t.clone() };
                        }
                        if meta.distancia(&t) > 0.6 {
                            if distinto.elapsed().as_millis() > 1200 {
                                seguido = Instant::now();
                            }
                            distinto = Instant::now();
                        }
                        meta = t;
                    }
                    None => meta.presencia = 0.0,
                }
            }
        }

        let dt = reloj.elapsed().as_secs_f32().min(0.10);
        reloj = Instant::now();
        let d = actual.distancia(&meta);
        if falta || tramo {
            pintado = None;
        }
        if d > 0.6 || falta || tramo {
            if d > 0.6 {
                // Entre ventanas, con calma; dentro de la misma, casi al momento.
                let agitada = agitada(desde, seguido, distinto);
                let tarda = if agitada && sin_tocar() > 2000 { 0.35 } else if agitada { 0.20 } else if desde.elapsed().as_millis() < 900 { 0.17 } else { 0.07 };
                // Con el perfil de menos gasto, de una vez.
                actual.acercar(&meta, if gasto::minimo() { 1.0 } else { 1.0 - (-dt / tarda).exp() });
            } else {
                actual = meta.clone();
            }
            if let Some(l) = lienzo.as_mut() {
                pintar(h, l, &e, &actual, &mut pintado);
            }
            if std::mem::take(&mut falta) {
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
            std::thread::sleep(Duration::from_millis(match desde.elapsed().as_millis() {
                _ if agitada(desde, seguido, distinto) => if sin_tocar() > 2000 { 110 } else { 75 },
                0..900 => 14,
                _ if gasto::ahora() == Perfil::Completo => 14,
                _ => 28,
            }));
        } else {
            esperar(if sin_tocar() > 2000 { 200 } else { 90 }, false);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_maximizada_vuelve_a_su_sitio() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let m = r(0, 0, 1920, 1080);
        // Con el marco por fuera de la pantalla y sin él; la barra a la derecha, a la izquierda y arriba.
        assert_eq!(encajar(r(-9, -9, 1929, 1089), m, r(0, 0, 1836, 1080)), Some(r(-9, -9, 1845, 1089)));
        assert_eq!(encajar(m, m, r(84, 0, 1920, 1080)), Some(r(84, 0, 1920, 1080)));
        assert_eq!(encajar(m, m, r(0, 84, 1920, 1080)), Some(r(0, 84, 1920, 1080)));
        // Ya en su sitio, o sin ningún borde reservado.
        assert_eq!(encajar(r(-9, -9, 1845, 1089), m, r(0, 0, 1836, 1080)), None);
        assert_eq!(encajar(m, m, m), None);
    }

    #[test]
    fn cada_punto_es_la_mezcla_de_los_tres_cantos() {
        let (a, b, c) = ([250.0, 10.0, 40.0, 255.0], [90.0, 120.0, 0.0, 255.0], [0.0, 60.0, 200.0, 180.0]);
        for i in 0..=50 {
            for presencia in [0.0, 0.4, 1.0] {
                let (p, g) = (paso(i as f32 / 50.0), grano(i, 7 * i));
                assert!(g.abs() <= 0.5);
                let col = mezcla(mezcla(a, b, p.poco), c, p.mucho);
                let ve = (OPACA + (1.0 - OPACA) * p.cerca) * presencia;
                let tono = (HONDO + (1.0 - HONDO) * p.cerca) * ve;
                let aa = (col[3] * ve).round();
                let bien = |k: usize| (col[k] * tono + g).round().clamp(0.0, 255.0).min(aa);
                let v = punto([&a, &b, &c], &pesos(p, presencia), g).to_be_bytes();
                for (x, y) in v.into_iter().zip([aa, bien(0), bien(1), bien(2)]) {
                    assert!((x as f32 - y).abs() <= 1.0, "{i} {presencia}: {x} {y}");
                }
            }
        }
    }

    /// `cargo test --release cuanto_tarda -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn cuanto_tarda() {
        let e = Escena { franja: (0, 0, 84, 1080), borde: Borde::Izquierda, barra: 0, tramo: (100, 900), activo: true };
        let tono = |v: f32| Tono { canto: Canto::nuevo(vec![[v, 90.0, 40.0, 255.0]; 1080]), presencia: 1.0 };
        let (mut l, mut p) = (unsafe { Lienzo::nuevo(84, 1080) }.unwrap(), None);
        let t = [tono(20.0), tono(200.0)];
        let ya = Instant::now();
        (0..200).for_each(|i| unsafe { pintar(HWND::default(), &mut l, &e, &t[i % 2], &mut p) });
        println!("dibujar {:.2} ms", ya.elapsed().as_secs_f32() * 5.0);
        let ya = Instant::now();
        (0..200).for_each(|i| drop(std::hint::black_box(tono(i as f32))));
        println!("difuminar {:.2} ms", ya.elapsed().as_secs_f32() * 5.0);
    }

    /// Lo que cuesta cada parte, con lo que haya en la pantalla. Solo mira.
    #[test]
    #[ignore]
    fn cuanto_cuesta_mirar() {
        unsafe {
            let (_, _, _, al) = crate::pantallas::mia();
            let e = Escena { barra: 0, franja: (0, 0, 45, al), borde: Borde::Izquierda, activo: true, tramo: (0, al) };
            let mut l = Lienzo::nuevo(CANTO, al).unwrap();
            let v = vecinas(&e);
            let t = Instant::now();
            (0..100).for_each(|_| drop(vecinas(&e)));
            println!("vecinas ({}): {:?}", v.len(), t.elapsed() / 100);
            let t = Instant::now();
            (0..100).for_each(|_| { es_completa(); });
            println!("completa: {:?}", t.elapsed() / 100);
            for ms in [0, 100] {
                let mut s = Duration::ZERO;
                for _ in 0..20 {
                    std::thread::sleep(Duration::from_millis(ms));
                    let t = Instant::now();
                    drop(muestrear(&e, &v, &mut l, None));
                    s += t.elapsed();
                }
                println!("muestrear cada {ms} ms: {:?}", s / 20);
            }
        }
    }

    #[test]
    fn solo_se_calma_con_lo_que_no_para() {
        let ya = Instant::now();
        let Some(hace) = ya.checked_sub(Duration::from_secs(10)) else { return };
        let casi = ya - Duration::from_millis(300);
        assert!(agitada(hace, hace, casi));
        // Un cambio suelto, una ventana recién puesta y algo que ya se paró.
        assert!(!agitada(hace, casi, ya));
        assert!(!agitada(casi, hace, ya));
        assert!(!agitada(hace, hace, ya - Duration::from_secs(3)));
    }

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
        let v = vec![[10.0, 200.0, 30.0, 255.0]; 300];
        for c in difuminar(&v, 44) {
            assert!((0..4).all(|i| (c[i] - v[0][i]).abs() < 0.1));
        }
        assert!(difuminar(&[], 5).is_empty());
    }

    #[test]
    fn lo_tapado_se_rellena() {
        let mut v = vec![[0.0; 4]; 10];
        v[8..].fill([90.0; 4]);
        v[3..8].fill([255.0; 4]); // la etiqueta de un icono
        let mut q = v.clone();
        destapar(&mut q, (3, 8), None);
        assert!(q.windows(2).all(|w| w[0][0] <= w[1][0]) && q[7][0] < 90.0);
        // Si ya se había visto, se queda lo que había.
        let mut antes = vec![[0.0; 4]; 10];
        antes[8..].fill([90.0; 4]);
        antes[5] = [7.0; 4];
        destapar(&mut v, (3, 8), Some(&antes));
        assert_eq!((v[2][0], v[5][0], v[8][0]), (0.0, 7.0, 90.0));
        // Y si alrededor ha cambiado de color, lo de antes cambia igual; fuera de los límites no falla.
        let mut otro = vec![[50.0; 4]; 10];
        destapar(&mut otro, (3, 8), Some(&[[7.0; 4]; 10]));
        assert!(otro.iter().all(|c| (c[0] - 50.0).abs() < 0.01));
        destapar(&mut v, (-50, 400), None);
        destapar(&mut v, (20, 30), None);
    }

    #[test]
    fn quien_toca_el_limite() {
        let e = |borde, franja| Escena { franja, borde, barra: 0, tramo: (200, 800), activo: true };
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let i = e(Borde::Izquierda, (0, 0, 84, 1080));
        assert_eq!(pegada(&i, r(84, 0, 1920, 1080)), Some(((0, 1080), 0)));
        // Media pantalla de alto, y una que se mete por debajo de la barra.
        assert_eq!(pegada(&i, r(84, 540, 900, 1080)), Some(((540, 1080), 0)));
        assert_eq!(pegada(&i, r(-300, 100, 500, 700)), Some(((100, 700), 0)));
        // La que flota en el centro no cuenta, ni la que queda entera debajo.
        assert_eq!(pegada(&i, r(250, 60, 1500, 960)), None);
        assert_eq!(pegada(&i, r(-600, 0, 60, 1080)), None);
        assert_eq!(pegada(&e(Borde::Derecha, (1836, 0, 1920, 1080)), r(0, 0, 1836, 1080)), Some(((0, 1080), 0)));
        assert_eq!(pegada(&e(Borde::Abajo, (0, 996, 1920, 1080)), r(0, 0, 960, 990)), Some(((0, 960), 6)));
        assert_eq!(pegada(&e(Borde::Arriba, (0, 0, 1920, 84)), r(960, 84, 1920, 1080)), Some(((960, 1920), 0)));
    }
}
