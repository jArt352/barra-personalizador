//! El color del kit: sale del fondo de pantalla y es el mismo en la Barra, VorzLetras y VorzTokens.
//!
//! El primero que nota un cambio de fondo lo mira y lo apunta en el registro (`Software\Vorz`); los demás lo leen de
//! ahí. Mirar la imagen lo hace otro proceso que dura un instante, para que su memoria no se quede en el programa.
//! Mientras el fondo no cambia, esto solo es un hilo dormido.

use crate::tema::{self, claro, Variante};
use eframe::egui::Color32;
use std::io::Write;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{HANDLE, SIZE};
use windows::Win32::Graphics::Gdi::{DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::{CreateEventW, GetCurrentThreadId, WaitForMultipleObjects, INFINITE};
use windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper, IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_THUMBNAILONLY};
use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, PostThreadMessageW, MSG, WM_NULL};
use winreg::enums::{HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ};
use winreg::RegKey;

#[link(name = "advapi32")]
extern "system" {
    /// A mano: con la pieza del registro de `windows`, compilar tarda el doble.
    fn RegNotifyChangeKeyValue(clave: isize, debajo: i32, que: u32, suceso: isize, aparte: i32) -> i32;
}
/// Que cambie un valor, y que siga valiendo aunque acabe el hilo que lo pidió.
const VALORES: u32 = 0x4 | 0x1000_0000;

pub const CLAVE: &str = r"Software\Vorz";
const ESCRITORIO: &str = r"Control Panel\Desktop";
const COLORES: &str = r"Control Panel\Colors";
/// El de siempre, sin fondo del que sacarlo.
const PROPIO: Color32 = Color32::from_rgb(130, 177, 255);

/// 0: el de siempre. Si no, 0x01RRGGBB.
static TONO: AtomicU32 = AtomicU32::new(0);
/// El elegido a mano en esta barra, que va por delante. 0: ninguno.
static FIJO: AtomicU32 = AtomicU32::new(0);

pub fn fijar(v: u32) {
    FIJO.store(v, Ordering::Relaxed);
}

thread_local! {
    /// El de lo que se está dibujando ahora, si tiene uno propio.
    static MIO: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Lo que se dibuje dentro usa este color. Con 0, el de siempre.
pub fn con<R>(v: u32, f: impl FnOnce() -> R) -> R {
    let antes = MIO.replace(v);
    let r = f();
    MIO.set(antes);
    r
}

fn puesto() -> u32 {
    if MIO.get() != 0 {
        return MIO.get();
    }
    match FIJO.load(Ordering::Relaxed) {
        0 => TONO.load(Ordering::Relaxed),
        v => v,
    }
}

/// Cómo se reparte el color. Las cifras de `NORMAL` son las de siempre.
struct Receta {
    /// Del acento: por cuánto se multiplica su viveza, y cuánto se aclara.
    viva: f32,
    clara: f32,
    /// De los paneles: qué parte de esa viveza llevan, y cuánta como mucho.
    tinte: f32,
    tope: f32,
    /// Cuánto se aclaran los paneles oscuros, y cuánto se gira su matiz.
    sube: f32,
    panel: f32,
    /// Del segundo color: cuánto se gira y cuánto se aclara.
    giro: f32,
    otro: f32,
    /// La claridad de cada capa, si no es la de siempre: en oscuro y en claro.
    capas: Option<([f32; 4], [f32; 4])>,
}

const NORMAL: Receta = Receta { viva: 1.0, clara: 0.0, tinte: 0.26, tope: 0.030, sube: 0.0, panel: 0.0, giro: 0.95, otro: 0.04, capas: None };

fn receta(v: Variante) -> Receta {
    const PI: f32 = std::f32::consts::PI;
    match v {
        Variante::Equilibrada => NORMAL,
        Variante::Viva => Receta { viva: 1.5, clara: -0.04, tinte: 0.40, tope: 0.045, ..NORMAL },
        Variante::Suave => Receta { viva: 0.50, clara: 0.05, tinte: 0.16, tope: 0.018, sube: 0.045, ..NORMAL },
        Variante::Profunda => Receta { viva: 1.1, tinte: 0.62, tope: 0.070, sube: 0.020, ..NORMAL },
        Variante::Neutra => Receta { tinte: 0.0, tope: 0.0, ..NORMAL },
        Variante::Duo => Receta { viva: 1.1, tinte: 0.45, tope: 0.050, panel: PI, giro: PI, ..NORMAL },
        Variante::Mono => Receta { viva: 0.0, clara: 0.10, tinte: 0.0, tope: 0.0, otro: -0.22, ..NORMAL },
        Variante::Pura => Receta { capas: Some(([0.0, 0.165, 0.220, 0.275], [1.0, 0.955, 0.920, 0.885])), ..NORMAL },
    }
}

/// La que toca aquí. Lo que tiene un color propio lo conserva entero: solo le cambian los paneles.
fn mia() -> Receta {
    let r = receta(tema::variante());
    if MIO.get() != 0 { Receta { viva: 1.0, clara: 0.0, ..r } } else { r }
}

/// Los paneles llevan algo del color.
pub fn tine() -> bool {
    receta(tema::variante()).tinte > 0.0
}

/// El color, ya con esa viveza.
fn tenido(v: u32, r: &Receta) -> (f32, f32, f32) {
    let (l, c, h) = a_lch(color(v));
    (l + r.clara, c * r.viva, h)
}

fn acento_de(v: u32, r: &Receta) -> Color32 {
    // Sin cambios, tal cual: ida y vuelta se perdería algún punto.
    if r.viva == 1.0 && r.clara == 0.0 {
        return color(v);
    }
    let (l, c, h) = tenido(v, r);
    de_lch(l, c, h)
}

fn segundo_de(v: u32, r: &Receta) -> Color32 {
    let (l, c, h) = tenido(v, r);
    de_lch(l + r.otro, c * 0.80, h + r.giro)
}

fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

/// Color de lo encendido, lo elegido y lo que avanza. Encima va `sobre_acento`.
pub fn acento() -> Color32 {
    vivo(acento_de(puesto(), &mia()))
}

fn color(v: u32) -> Color32 {
    if v == 0 { PROPIO } else { rgb(v) }
}

/// El panel, el acento y el segundo color que tendría la barra con ese aspecto, para enseñarlo antes de elegirlo.
pub fn muestra(a: &tema::Aspecto) -> (Color32, Color32, Color32) {
    let v = match a.tono() {
        0 => TONO.load(Ordering::Relaxed),
        v => v,
    };
    let (claro, r) = (tema::sera_claro(a.luz), receta(a.variante));
    (capa_de(v, claro, 0, &r), hondo_si(claro, acento_de(v, &r)), hondo_si(claro, segundo_de(v, &r)))
}

/// Con ese matiz, igual de claro y de vivo que los de la lista: 0x01RRGGBB.
pub fn de_matiz(grados: u16) -> u32 {
    let c = de_lch(0.77, 0.125, (grados % 360) as f32 * std::f32::consts::PI / 180.0);
    1 << 24 | (c.r() as u32) << 16 | (c.g() as u32) << 8 | c.b() as u32
}

/// Cinco colores del mismo aire que el de la barra, del más oscuro al más claro, para dibujar un fondo con ellos.
pub fn paisaje() -> [u32; 5] {
    let (_, c, h) = a_lch(color(puesto()));
    let viva = (c / 0.12).min(1.0);
    [(0.17, 0.045, -0.25), (0.35, 0.11, -0.12), (0.62, 0.16, 0.0), (0.78, 0.12, 0.55), (0.94, 0.04, 0.8)].map(|(l, c, g)| {
        let c = de_lch(l, c * viva, h + g);
        (c.r() as u32) << 16 | (c.g() as u32) << 8 | c.b() as u32
    })
}

/// Las superficies, del mismo matiz que el acento y cada una un paso más clara: 0 la barra y los paneles, 1 las tarjetas,
/// 2 lo que se puede pulsar y 3 lo que tiene el ratón encima. Separan las cosas sin tener que dibujar contornos.
pub fn capa(n: usize) -> Color32 {
    if n > 0 && tema::vidrio() {
        return if claro() { Color32::from_black_alpha([0, 14, 24, 36][n.min(3)]) } else { {
            let a = [0, 20, 30, 40][n.min(3)];
            Color32::from_rgba_premultiplied(a, a, a, a)
        } };
    }
    capa_de(puesto(), claro(), n, &mia())
}

fn capa_de(v: u32, claro: bool, n: usize, r: &Receta) -> Color32 {
    let (_, c, h) = a_lch(color(v));
    let (n, h) = (n.min(3), h + r.panel);
    // Negro o blanco del todo no llevan color.
    let c = if n == 0 && r.capas.is_some() { 0.0 } else { c };
    // En claro, el mismo cambio respecto a lo de siempre.
    let (k, t) = (r.tinte / NORMAL.tinte, r.tope / NORMAL.tope);
    match claro {
        true => de_lch(r.capas.map_or([0.970, 0.932, 0.896, 0.860], |c| c.1)[n], (c * 0.20 * k).min(0.020 * t), h),
        false => de_lch(r.capas.map_or([0.178, 0.228, 0.276, 0.326], |c| c.0)[n] + r.sube, (c * r.tinte).min(r.tope), h),
    }
}

/// El acento, apagado, para el fondo de lo elegido. Encima va `sobre_suave`.
pub fn suave() -> Color32 {
    let (_, c, h) = tenido(puesto(), &mia());
    if claro() { de_lch(0.865, c * 0.50, h) } else { de_lch(0.365, c * 0.62, h) }
}

pub fn sobre_suave() -> Color32 {
    let (_, c, h) = tenido(puesto(), &mia());
    if claro() { de_lch(0.34, c * 0.70, h) } else { de_lch(0.925, c * 0.35, h) }
}

/// El otro color: el del acento, girado. Para lo que acompaña sin estar encendido.
pub fn segundo() -> Color32 {
    vivo(segundo_de(puesto(), &mia()))
}

/// El acento como degradado, de lo hondo a lo vivo: encima va texto blanco.
pub fn brasa() -> (Color32, Color32) {
    let (_, c, h) = a_lch(acento());
    // Con más viveza que el acento, que se aclara para leerse sobre lo oscuro; lo que no cabe se queda en su límite.
    (de_lch(0.38, c * 1.75, h), de_lch(0.60, c * 1.85, h + 0.05))
}

/// Lo que se escribe encima del acento.
pub fn sobre_acento() -> Color32 {
    if claro() { Color32::WHITE } else { Color32::from_rgb(16, 20, 30) }
}

/// Un color pensado para fondo oscuro. Sobre fondo claro, el mismo más hondo, para que se distinga.
pub fn vivo(c: Color32) -> Color32 {
    hondo_si(claro(), c)
}

fn hondo_si(claro: bool, c: Color32) -> Color32 {
    if !claro {
        return c;
    }
    let (l, v, h) = a_lch(c);
    de_lch(l.min(0.55), v * 1.2, h)
}

/// El mismo, más hondo: encima va texto blanco.
#[allow(dead_code)]
pub fn acento_hondo() -> Color32 {
    let (_, c, h) = a_lch(acento());
    de_lch(0.60, c * 1.15, h)
}

/// Un gris oscuro de los paneles, con una pizca del color del fondo e igual de oscuro. En el modo claro, el gris claro
/// que le toca: lo que resaltaba por más claro, resalta por más oscuro.
pub fn oscuro(base: Color32) -> Color32 {
    panel(base, puesto(), claro(), tema::variante())
}

fn panel(base: Color32, v: u32, claro: bool, como: Variante) -> Color32 {
    let r = receta(como);
    let k = r.tinte / NORMAL.tinte;
    if claro {
        let (l, _, _) = a_lch(base);
        let (_, ca, h) = a_lch(color(v));
        let tope = if r.capas.is_some() { 1.0 } else { 0.985 };
        let t = de_lch(tope - (l - 0.17).max(0.0) * 0.42, (ca * 0.12 * k).min(0.014 * k), h + r.panel);
        let k = |x: u8| (x as u32 * base.a() as u32 / 255) as u8;
        return Color32::from_rgba_premultiplied(k(t.r()), k(t.g()), k(t.b()), base.a());
    }
    if v == 0 && como == Variante::Equilibrada {
        return base;
    }
    let ((l, c, _), (_, ca, h)) = (a_lch(base), a_lch(color(v)));
    // Los colores que dejan ver a través ya vienen multiplicados: el cambio, en la misma parte.
    let a = base.a() as f32 / 255.0;
    let l = if r.capas.is_some() { (l - 0.178 * a).max(0.0) } else { l + r.sube * a };
    let t = de_lch(l, (c.max(0.022) * k).min(ca * 0.4 * k), h + r.panel);
    Color32::from_rgba_premultiplied(t.r(), t.g(), t.b(), base.a())
}

// ---------------------------------------------------------------- color (OKLCH: claridad, viveza y matiz)

fn a_lch(c: Color32) -> (f32, f32, f32) {
    let l = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (l(c.r()), l(c.g()), l(c.b()));
    let x = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let y = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let z = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    let ll = 0.210_454_26 * x + 0.793_617_8 * y - 0.004_072_047 * z;
    let a = 1.977_998_5 * x - 2.428_592_2 * y + 0.450_593_7 * z;
    let bb = 0.025_904_037 * x + 0.782_771_77 * y - 0.808_675_77 * z;
    (ll, a.hypot(bb), bb.atan2(a))
}

/// Si ese color no cabe en la pantalla, el más vivo que quepa con el mismo matiz y la misma claridad.
fn de_lch(l: f32, c: f32, h: f32) -> Color32 {
    let mut c = c;
    loop {
        let (a, b) = (c * h.cos(), c * h.sin());
        let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        let v = [
            4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z,
            -1.268_438 * x + 2.609_757_4 * y - 0.341_319_38 * z,
            -0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z,
        ];
        if c < 0.004 || v.iter().all(|v| (-0.001..=1.001).contains(v)) {
            let s = |v: f32| {
                let v = v.clamp(0.0, 1.0);
                let v = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
                (v * 255.0).round() as u8
            };
            return Color32::from_rgb(s(v[0]), s(v[1]), s(v[2]));
        }
        c *= 0.94;
    }
}

/// Dos colores para un degradado que se lee con letras blancas encima: uno hondo y otro vivo.
pub fn pareja(c: Color32) -> (Color32, Color32) {
    let (_, c, h) = a_lch(c);
    (de_lch(0.22, (c * 0.75).min(0.10), h - 0.30), de_lch(0.54, (c * 1.5).min(0.18), h + 0.12))
}

/// El color que manda en una imagen, llevado a la claridad de un acento.
pub fn de_imagen(px: &[Color32]) -> Color32 {
    const N: usize = 36;
    let vuelta = std::f32::consts::TAU;
    let mut v: Vec<(f32, f32, f32)> = vec![];
    let mut cubos = [0.0f32; N];
    for p in px {
        let (l, c, h) = a_lch(*p);
        // Lo casi negro, lo casi blanco y lo gris no tienen un matiz que valga.
        if c < 0.025 || !(0.16..0.97).contains(&l) {
            continue;
        }
        let peso = c * (1.0 - (l - 0.62).abs());
        let h = h.rem_euclid(vuelta);
        cubos[((h / vuelta * N as f32) as usize).min(N - 1)] += peso;
        v.push((peso, c, h));
    }
    let total: f32 = cubos.iter().sum();
    if total / (px.len().max(1) as f32) < 0.004 {
        // Fondo en blanco y negro: plata.
        return de_lch(0.80, 0.018, 4.6);
    }
    let cerca = |i: usize| (-2i32..=2).map(|d| cubos[(i as i32 + d).rem_euclid(N as i32) as usize] / (1 + d.abs()) as f32).sum::<f32>();
    let i = (0..N).max_by(|a, b| cerca(*a).total_cmp(&cerca(*b))).unwrap_or(0);
    let centro = (i as f32 + 0.5) / N as f32 * vuelta;
    let (mut x, mut y, mut c, mut n) = (0.0, 0.0, 0.0, 0.0);
    for (peso, ci, h) in v {
        let lejos = (h - centro + vuelta * 1.5).rem_euclid(vuelta) - vuelta / 2.0;
        if lejos.abs() < 0.45 {
            (x, y, c, n) = (x + peso * h.cos(), y + peso * h.sin(), c + peso * ci, n + peso);
        }
    }
    de_lch(0.78, (c / n * 1.15).clamp(0.075, 0.13), y.atan2(x))
}

// ---------------------------------------------------------------- mirar el fondo (en el otro proceso)

/// En miniatura y como la ve Windows, así que vale cualquier formato que admita de fondo.
fn leer_imagen(ruta: &str) -> windows::core::Result<Vec<Color32>> {
    Ok(miniatura(ruta, 96)?.2.chunks_exact(4).map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect())
}

/// Ancho, alto y los colores (rojo, verde, azul y opaco), sin pasar de `lado`.
pub fn miniatura(ruta: &str, lado: i32) -> windows::core::Result<(u32, u32, Vec<u8>)> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(ruta), None)?;
        let b = f.GetImage(SIZE { cx: lado, cy: lado }, SIIGBF_THUMBNAILONLY)?;
        let mut m = BITMAP::default();
        GetObjectW(b.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut m as *mut _ as *mut _));
        let (w, h) = (m.bmWidth, m.bmHeight.abs());
        let mut px = vec![0u8; (w * h * 4) as usize];
        let mut i = BITMAPINFO {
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
        let d = GetDC(None);
        let filas = GetDIBits(d, b, 0, h as u32, Some(px.as_mut_ptr() as *mut _), &mut i, DIB_RGB_COLORS);
        ReleaseDC(None, d);
        let _ = DeleteObject(b.into());
        if filas == 0 || px.is_empty() {
            return Err(windows::core::Error::from_win32());
        }
        px.chunks_exact_mut(4).for_each(|p| {
            p.swap(0, 2);
            p[3] = 255;
        });
        Ok((w as u32, h as u32, px))
    }
}

/// La copia que guarda Windows no tiene extensión, y sin ella no hay miniatura.
fn leer_copia() -> Option<Vec<Color32>> {
    let t = std::env::temp_dir().join(format!("vorz-fondo-{}.jpg", std::process::id()));
    std::fs::copy(copia()?, &t).ok()?;
    let px = leer_imagen(&t.display().to_string()).ok();
    let _ = std::fs::remove_file(&t);
    px
}

/// La imagen que se está viendo, también con un pase de fotos. Vacío: un color liso.
fn imagen_puesta() -> Option<String> {
    unsafe {
        let texto = |p: PWSTR| {
            let t = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            t
        };
        let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).ok()?;
        let m = texto(d.GetMonitorDevicePathAt(0).ok()?)?;
        texto(d.GetWallpaper(&HSTRING::from(m)).ok()?)
    }
}

fn liso() -> Option<Color32> {
    let t: String = RegKey::predef(HKEY_CURRENT_USER).open_subkey(COLORES).ok()?.get_value("Background").ok()?;
    let v: Vec<u8> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    (v.len() == 3).then(|| Color32::from_rgb(v[0], v[1], v[2]))
}

/// Con `--tono`: escribe el color del fondo y termina.
pub fn mirar() {
    sin_espera();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let apuntada = RegKey::predef(HKEY_CURRENT_USER).open_subkey(ESCRITORIO).and_then(|k| k.get_value::<String, _>("WallPaper")).ok();
    let rutas = [imagen_puesta(), apuntada];
    let px = if rutas[0].as_deref() == Some("") {
        None
    } else {
        rutas.iter().flatten().filter(|r| !r.is_empty()).find_map(|r| leer_imagen(r).ok()).or_else(leer_copia)
    };
    if let Some(px) = px.or_else(|| liso().map(|c| vec![c])) {
        let c = de_imagen(&px);
        let _ = writeln!(std::io::stdout(), "{}", 1 << 24 | (c.r() as u32) << 16 | (c.g() as u32) << 8 | c.b() as u32);
    }
}

/// Windows pone el cursor de «trabajando» al abrir un programa hasta que este atiende su primer mensaje.
pub fn sin_espera() {
    unsafe {
        let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, Default::default(), Default::default());
        let _ = GetMessageW(&mut MSG::default(), None, 0, 0);
    }
}

// ---------------------------------------------------------------- estar al tanto

/// Copia del fondo que guarda Windows. Cambia con cada foto del pase.
fn copia() -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| std::path::PathBuf::from(d).join(r"Microsoft\Windows\Themes\TranscodedWallpaper"))
}

/// Cambia cuando cambia el fondo.
fn huella() -> String {
    let fecha = |r: &std::path::Path| {
        let t = std::fs::metadata(r).and_then(|m| m.modified()).ok();
        t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis())
    };
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(ESCRITORIO).ok();
    let ruta: String = k.as_ref().and_then(|k| k.get_value("WallPaper").ok()).unwrap_or_default();
    let pase = k.and_then(|k| k.get_raw_value("TranscodedImageCache").ok()).map_or(0, |v| {
        v.bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100_0000_01b3))
    });
    let color = RegKey::predef(HKEY_CURRENT_USER).open_subkey(COLORES).and_then(|k| k.get_value::<String, _>("Background")).unwrap_or_default();
    format!("1|{ruta}|{}|{}|{pase:x}|{color}", fecha(std::path::Path::new(&ruta)), copia().map_or(0, |c| fecha(&c)))
}

/// Vale para todo el kit.
pub fn activo() -> bool {
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(CLAVE);
    k.and_then(|k| k.get_value::<u32, _>("ColoresDelFondo")).map_or(true, |v| v != 0)
}

pub fn poner(si: bool) {
    if let Ok((k, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(CLAVE) {
        let _ = k.set_value("ColoresDelFondo", &(si as u32));
    }
}

/// Al desinstalar: si no queda ningún otro programa del kit, tampoco queda lo apuntado.
pub fn olvidar() {
    let raiz = RegKey::predef(HKEY_CURRENT_USER);
    let puesto = |n: &str| raiz.open_subkey(format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{n}")).is_ok();
    if !["BarraPersonalizador", "VorzLetras", "VorzTokens"].into_iter().any(puesto) {
        for v in ["ColoresDelFondo", crate::di("Tono"), crate::di("Fondo")] {
            let _ = raiz.open_subkey_with_flags(CLAVE, winreg::enums::KEY_SET_VALUE).and_then(|k| k.delete_value(v));
        }
        // Solo si se queda vacía.
        let _ = raiz.delete_subkey(CLAVE);
    }
}

/// Lo apuntado, si es de este fondo.
fn apuntado(huella: &str) -> Option<u32> {
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(CLAVE).ok()?;
    let s: String = k.get_value("Fondo").ok()?;
    let t: u32 = k.get_value("Tono").ok()?;
    (s == huella && t >> 24 == 1).then_some(t)
}

fn calcular() -> Option<u32> {
    let s = std::process::Command::new(std::env::current_exe().ok()?)
        .arg("--tono")
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    String::from_utf8(s.stdout).ok()?.trim().parse().ok().filter(|t: &u32| t >> 24 == 1)
}

/// Pone el color y lo mantiene al día. `avisar` pide volver a dibujar.
pub fn vigilar(avisar: impl Fn() + Send + 'static) {
    let poner = |t: u32| TONO.swap(t, Ordering::Relaxed) != t;
    if activo() {
        // Lo último que se supo, aunque sea de otro fondo: así no arranca con un color y cambia al instante.
        let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(CLAVE);
        poner(k.and_then(|k| k.get_value::<u32, _>(crate::di("Tono"))).unwrap_or(0));
    }
    tema::leer();
    std::thread::spawn(move || unsafe {
        // Que exista, para poder escucharla.
        let _ = RegKey::predef(HKEY_CURRENT_USER).create_subkey(CLAVE);
        let mut claves = vec![];
        for c in [CLAVE, ESCRITORIO, COLORES] {
            let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(c, KEY_NOTIFY | KEY_READ);
            if let (Ok(k), Ok(e)) = (k, CreateEventW(None, false, false, None)) {
                claves.push((k, e));
            }
        }
        let sucesos: Vec<HANDLE> = claves.iter().map(|c| c.1).collect();
        let escuchar = |i: usize| {
            let (k, e) = &claves[i];
            RegNotifyChangeKeyValue(k.raw_handle() as isize, 0, VALORES, e.0 as isize, 1) == 0
        };
        // Se escucha antes de mirar: lo que cambie entre medias no se pierde.
        if claves.is_empty() || !(0..claves.len()).all(escuchar) {
            return;
        }
        let mut fallida = String::new();
        loop {
            // Lo elegido a mano se ve al momento, sin esperar a mirar el fondo.
            if tema::leer() {
                avisar();
            }
            let nuevo = if activo() {
                let s = huella();
                match apuntado(&s) {
                    Some(t) => Some(t),
                    // Lo mira la principal, y al apuntarlo llega aquí.
                    None if crate::otras::soy() => None,
                    None if s == fallida => None,
                    None => {
                        let t = calcular();
                        match (t, RegKey::predef(HKEY_CURRENT_USER).create_subkey(CLAVE)) {
                            (Some(t), Ok((k, _))) => {
                                let _ = k.set_value("Tono", &t);
                                let _ = k.set_value("Fondo", &s);
                            }
                            _ => fallida = s,
                        }
                        t
                    }
                }
            } else {
                Some(0)
            };
            if nuevo.is_some_and(poner) {
                avisar();
            }
            let i = WaitForMultipleObjects(&sucesos, false, INFINITE).0 as usize;
            if i >= claves.len() || !escuchar(i) {
                return;
            }
            if i != 0 {
                // Windows apunta varias cosas al cambiar el fondo. Cada programa espera un poco distinto: el primero
                // hace el trabajo y los demás lo encuentran hecho.
                std::thread::sleep(Duration::from_millis(600 + (std::process::id() / 4 % 4) as u64 * 350));
            }
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn matiz(c: Color32) -> f32 {
        a_lch(c).2.to_degrees().rem_euclid(360.0)
    }

    #[test]
    fn ida_y_vuelta() {
        for c in [[130, 177, 255], [20, 22, 28], [255, 120, 0], [0, 0, 0], [255, 255, 255], [12, 200, 90]] {
            let c = Color32::from_rgb(c[0], c[1], c[2]);
            let (l, v, h) = a_lch(c);
            let d = de_lch(l, v, h);
            for (a, b) in [(c.r(), d.r()), (c.g(), d.g()), (c.b(), d.b())] {
                assert!(a.abs_diff(b) <= 2, "{c:?} {d:?}");
            }
        }
    }

    #[test]
    fn manda_el_color_que_mas_se_ve() {
        let (azul, naranja, gris) = (Color32::from_rgb(40, 90, 190), Color32::from_rgb(240, 130, 30), Color32::from_rgb(90, 90, 92));
        let mezcla = |a: usize, n: usize, g: usize| {
            let v = [vec![azul; a], vec![naranja; n], vec![gris; g]].concat();
            matiz(de_imagen(&v))
        };
        let cerca = |a: f32, b: Color32| ((a - matiz(b) + 540.0).rem_euclid(360.0) - 180.0).abs() < 8.0;
        assert!(cerca(mezcla(700, 100, 200), azul));
        assert!(cerca(mezcla(100, 700, 200), naranja));
        // Un fondo casi gris con algo de color: ese color.
        assert!(cerca(mezcla(0, 80, 900), naranja));
    }

    #[test]
    fn siempre_se_lee() {
        // Cualquier matiz, vivo o apagado: claro para el acento, oscuro para los paneles.
        for h in (0..360).step_by(5) {
            for (l, c) in [(0.3, 0.05), (0.5, 0.2), (0.8, 0.1), (0.65, 0.3)] {
                let a = de_imagen(&[de_lch(l, c, (h as f32).to_radians()); 50]);
                assert!((a_lch(a).0 - 0.78).abs() < 0.02, "{h} {a:?}");
            }
        }
        for g in [0, 30, 128, 255] {
            let (l, c, _) = a_lch(de_imagen(&[Color32::from_gray(g); 20]));
            assert!(l > 0.75 && c < 0.03);
        }
        assert!(a_lch(de_imagen(&[])).0 > 0.75);
    }

    #[test]
    fn los_paneles_siguen_igual_de_oscuros() {
        let base = Color32::from_rgb(20, 22, 28);
        assert_eq!(oscuro(base), base);
        for c in tema::Color::TODOS.into_iter().filter(|c| c.valor() != 0) {
            let l = a_lch(rgb(c.valor())).0;
            assert!((l - 0.78).abs() < 0.025, "{c:?} {l}");
        }
        for t in [0x01FF9040u32, 0x0140E090, 0x01C0C4D0] {
            TONO.store(t, Ordering::Relaxed);
            let (a, b) = (a_lch(oscuro(base)), a_lch(base));
            assert!((a.0 - b.0).abs() < 0.015 && a.1 < 0.035, "{t:x} {a:?}");
            assert!((a_lch(acento_hondo()).0 - 0.60).abs() < 0.02);
        }
        TONO.store(0, Ordering::Relaxed);
    }

    #[test]
    fn todas_las_variantes_se_leen() {
        let luz = |c: Color32| {
            let l = |v: u8| if v <= 10 { v as f32 / 3294.6 } else { ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4) };
            0.2126 * l(c.r()) + 0.7152 * l(c.g()) + 0.0722 * l(c.b())
        };
        let contraste = |a, b| {
            let (a, b) = (luz(a), luz(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        let colores = tema::Color::TODOS.map(|c| c.valor()).into_iter().chain((0..360).step_by(20).map(de_matiz)).collect::<Vec<_>>();
        for como in Variante::TODAS {
            let r = receta(como);
            for claro in [false, true] {
                for v in &colores {
                    let (texto, a) = (if claro { Color32::from_rgb(20, 24, 33) } else { Color32::WHITE }, hondo_si(claro, acento_de(*v, &r)));
                    for n in 0..4 {
                        let c = contraste(texto, capa_de(*v, claro, n, &r));
                        assert!(c > 9.0, "{como:?} {claro} {v:x} capa {n}: {c}");
                    }
                    let c = contraste(a, capa_de(*v, claro, 0, &r));
                    assert!(c > if claro { 3.5 } else { 6.0 }, "{como:?} {claro} {v:x} acento: {c}");
                    let c = contraste(if claro { Color32::WHITE } else { Color32::from_rgb(16, 20, 30) }, a);
                    assert!(c > if claro { 4.0 } else { 6.0 }, "{como:?} {claro} {v:x} sobre el acento: {c}");
                }
            }
        }
        // La de siempre, igual que siempre.
        for v in [0].into_iter().chain(colores) {
            let (l, c, h) = a_lch(color(v));
            assert_eq!(acento_de(v, &NORMAL), color(v));
            assert_eq!(segundo_de(v, &NORMAL), de_lch(l + 0.04, c * 0.80, h + 0.95));
            for n in 0..4 {
                assert_eq!(capa_de(v, false, n, &NORMAL), de_lch([0.178, 0.228, 0.276, 0.326][n], (c * 0.26).min(0.030), h));
                assert_eq!(capa_de(v, true, n, &NORMAL), de_lch([0.970, 0.932, 0.896, 0.860][n], (c * 0.20).min(0.020), h));
            }
        }
        // Y las que lo prometen: negro del todo, y sin color.
        assert_eq!(capa_de(0, false, 0, &receta(Variante::Pura)), Color32::BLACK);
        assert_eq!(capa_de(0, true, 0, &receta(Variante::Pura)), Color32::WHITE);
        let g = acento_de(0x01FA_987F, &receta(Variante::Mono));
        assert!(g.r().abs_diff(g.b()) < 3, "{g:?}");
    }

    /// Con los fondos que trae Windows: `cargo test muestrario -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn muestrario() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let mut carpetas = vec![std::path::PathBuf::from(r"C:\Windows\Web")];
        while let Some(c) = carpetas.pop() {
            for e in std::fs::read_dir(c).into_iter().flatten().flatten() {
                let r = e.path();
                if r.is_dir() {
                    carpetas.push(r);
                } else if let Ok(px) = leer_imagen(&r.display().to_string()) {
                    let c = de_imagen(&px);
                    println!("{}|{},{},{}", r.display(), c.r(), c.g(), c.b());
                }
            }
        }
        assert!(leer_copia().is_some());
    }
}
