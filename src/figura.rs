//! La figura de una foto cualquiera (una persona, un animal, un edificio), para que el reloj quede detrás de ella.
//!
//! La encuentra U²-Net en su versión pequeña (Xuebin Qin y otros, licencia Apache 2.0, ver `assets/figura-LICENCIA.txt`),
//! una red ya entrenada que viene dentro del programa: la foto no sale del equipo. Se hace una sola vez por imagen, en
//! otro proceso que dura un par de segundos y sin prisa, y lo encontrado se guarda; la barra nunca carga la red.

use crate::paisajes::{Paisaje, Silueta};
use image::{GrayImage, ImageBuffer, ImageDecoder, Luma, RgbImage};
use std::path::{Path, PathBuf};

/// De dónde sale lo que queda delante del reloj en una pantalla.
#[derive(Clone)]
pub enum Figura {
    Nuestra(&'static Paisaje),
    /// Una imagen de quien usa el programa.
    Suya(PathBuf),
}

impl Figura {
    pub fn clave(&self) -> String {
        match self {
            Figura::Nuestra(p) => p.clave.into(),
            Figura::Suya(f) => guardada(f).to_string_lossy().into_owned(),
        }
    }

    /// Si ya se ha mirado la imagen, o no hace falta.
    pub fn lista(&self) -> bool {
        self.mirada() || self.corregida()
    }

    fn mirada(&self) -> bool {
        match self {
            Figura::Nuestra(_) => true,
            Figura::Suya(f) => guardada(f).is_file(),
        }
    }

    /// Dónde se guarda la que se ha corregido con el pincel.
    fn a_mano(&self) -> PathBuf {
        let n = match self {
            Figura::Nuestra(p) => p.clave.into(),
            Figura::Suya(f) => huella(f, &()),
        };
        crate::datos().join("figuras").join("a-mano").join(format!("{n}.png"))
    }

    pub fn corregida(&self) -> bool {
        self.a_mano().is_file()
    }

    /// Guarda la que se ha pintado, a la medida de toda la imagen.
    pub fn corregir(&self, i: &GrayImage) -> bool {
        let a = self.a_mano();
        hacer_sitio(&a, A_MANO);
        // Primero aparte: la barra no llega a ver una a medias.
        let t = a.with_extension("nueva");
        i.save_with_format(&t, image::ImageFormat::Png).is_ok() && std::fs::rename(&t, &a).is_ok()
    }

    /// Vuelve a la que encontró el programa.
    pub fn olvidar_lo_corregido(&self) -> bool {
        let _ = std::fs::remove_file(self.a_mano());
        !self.corregida()
    }

    /// Qué parte de lo que sobra a lo alto se corta por arriba.
    pub fn corte(&self) -> f32 {
        match self {
            Figura::Nuestra(_) => 0.5,
            Figura::Suya(_) => 1.0 / 3.0,
        }
    }

    /// Lo que mide la imagen de la que sale, en una pantalla de ese tamaño.
    pub fn medidas(&self, (w, h): (i32, i32)) -> Option<(u32, u32)> {
        match self {
            Figura::Nuestra(p) => Some(p.medidas().unwrap_or((w as u32, h as u32))),
            Figura::Suya(f) => medidas(f),
        }
    }

    /// La corregida, si la hay; si no, la que encontró el programa.
    pub fn silueta(&self) -> Option<Silueta> {
        match image::open(self.a_mano()) {
            Ok(i) => Some(Silueta::a_mano(i.into_luma8(), self.corte())),
            Err(_) => self.automatica(),
        }
    }

    pub fn automatica(&self) -> Option<Silueta> {
        match self {
            Figura::Nuestra(p) => p.silueta(),
            // Un solo punto: se miró y no había figura.
            Figura::Suya(f) => image::open(guardada(f)).ok().map(|i| i.into_luma8()).filter(|i| i.width() > 1).map(Silueta::de),
        }
    }

    /// La busca, si no se había buscado ya. Tarda.
    pub fn buscar(&self) {
        if let Figura::Suya(f) = self {
            if !self.mirada() {
                aparte("--figura", &[f.as_os_str(), guardada(f).as_os_str()]);
            }
        }
    }
}

/// Las figuras que se guardan; las más viejas se borran.
const TOPE: usize = 24;
/// Y las corregidas a mano, que cuestan trabajo.
const A_MANO: usize = 300;

/// Dónde se guarda la de esa imagen. Si la imagen cambia, es otra.
fn guardada(f: &Path) -> PathBuf {
    crate::datos().join("figuras").join(format!("{}.png", huella(f, &())))
}

/// Distinta para cada imagen y cada `mas`; si la imagen cambia, también.
pub fn huella(f: &Path, mas: &impl std::hash::Hash) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    mas.hash(&mut h);
    f.to_string_lossy().to_lowercase().hash(&mut h);
    if let Ok(m) = f.metadata() {
        (m.len(), m.modified().ok()).hash(&mut h);
    }
    format!("{:016x}", h.finish())
}

/// Hace ese trabajo en otro proceso, y espera a que acabe.
#[cfg(test)]
pub fn aparte(que: &str, v: &[&std::ffi::OsStr]) {
    let v: Vec<_> = v.iter().map(|v| v.to_os_string()).collect();
    if que == "--vista" { crate::vista::proceso(&v) } else { proceso(&v) }
}

#[cfg(not(test))]
pub fn aparte(que: &str, v: &[&std::ffi::OsStr]) {
    use std::os::windows::process::CommandExt;
    // Sin ventana y por detrás de lo que se esté usando.
    const COMO: u32 = 0x0800_0000 | 0x0000_4000;
    let Ok(yo) = std::env::current_exe() else { return };
    let Ok(mut h) = std::process::Command::new(yo).arg(que).args(v).creation_flags(COMO).spawn() else { return };
    for _ in 0..300 {
        match h.try_wait() {
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(200)),
            _ => return,
        }
    }
    let _ = h.kill();
}

/// El proceso aparte: `--figura <imagen> <dónde dejarla>`.
pub fn proceso(v: &[std::ffi::OsString]) {
    if let [de, a] = v {
        trabajar(Path::new(de), Path::new(a));
    }
}

/// Deja sitio para `a` en su carpeta: como mucho habrá `tope` de los suyos.
pub fn hacer_sitio(a: &Path, tope: usize) {
    let Some(c) = a.parent() else { return };
    let _ = std::fs::create_dir_all(c);
    if let Ok(v) = std::fs::read_dir(c) {
        let mut v: Vec<_> = v.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).filter(|e| e.1.extension() == a.extension()).collect();
        v.sort();
        for (_, f) in v.iter().take((v.len() + 1).saturating_sub(tope)) {
            let _ = std::fs::remove_file(f);
        }
    }
}

fn trabajar(de: &Path, a: &Path) {
    hacer_sitio(a, TOPE);
    let hay = abrir(de).and_then(|i| de_la_imagen(&i)).unwrap_or_else(|| GrayImage::new(1, 1));
    // Primero aparte: nadie llega a ver una a medias.
    let t = a.with_extension("nueva");
    if hay.save_with_format(&t, image::ImageFormat::Png).is_ok() {
        let _ = std::fs::rename(&t, a);
    }
}

fn lector(f: &Path) -> Option<image::ImageReader<std::io::BufReader<std::fs::File>>> {
    image::ImageReader::open(f).ok()?.with_guessed_format().ok()
}

pub fn abrir(f: &Path) -> Option<RgbImage> {
    let mut d = lector(f)?.into_decoder().ok()?;
    // Las fotos del móvil vienen tumbadas, con una nota de cómo girarlas; Windows también le hace caso.
    let giro = d.orientation().ok()?;
    let mut i = image::DynamicImage::from_decoder(d).ok()?;
    i.apply_orientation(giro);
    Some(i.into_rgb8())
}

/// Lo que mide una imagen, sin abrirla entera. Nada, si no es de las que sabemos leer.
pub fn medidas(f: &Path) -> Option<(u32, u32)> {
    use image::metadata::Orientation::*;
    let mut d = lector(f)?.into_decoder().ok()?;
    let (a, b) = d.dimensions();
    Some(if matches!(d.orientation().ok()?, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH) { (b, a) } else { (a, b) })
}

fn hilos() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get()).div_ceil(2).min(8)
}

// ─── La red ──────────────────────────────────────────────────────────────────────────────────────────────────────────

const RED: &[u8] = include_bytes!("../assets/figura.bin");
/// El lado de lo que mira la red.
const L: usize = 320;

/// Varias capas de `h` por `w`, una detrás de otra.
struct Capas {
    n: usize,
    h: usize,
    w: usize,
    v: Vec<f32>,
}

fn media(b: [u8; 2]) -> f32 {
    let h = u16::from_le_bytes(b) as u32;
    let (s, e, m) = ((h >> 15) << 31, (h >> 10) & 31, h & 1023);
    let v = if e == 0 { m as f32 * 2f32.powi(-24) } else { f32::from_bits((e + 112) << 23 | m << 13) };
    f32::from_bits(v.to_bits() | s)
}

/// Suma a `a` las tres filas por sus nueve pesos. `d`: lo separadas que están las columnas.
#[inline(always)]
fn sumar<const JUNTO: bool>(a: &mut [f32], f: [&[f32]; 3], d: usize, p: &[f32]) {
    let n = a.len();
    let en = |k: usize, j: usize| &f[k][j * d..j * d + n];
    let (a0, a1, a2) = (en(0, 0), en(0, 1), en(0, 2));
    let (b0, b1, b2) = (en(1, 0), en(1, 1), en(1, 2));
    let (c0, c1, c2) = (en(2, 0), en(2, 1), en(2, 2));
    let p: [f32; 9] = std::array::from_fn(|i| p[i]);
    let mas = |s: f32, x: f32, y: f32| if JUNTO { x.mul_add(y, s) } else { s + x * y };
    for i in 0..n {
        let s = mas(mas(mas(a[i], a0[i], p[0]), a1[i], p[1]), a2[i], p[2]);
        let s = mas(mas(mas(s, b0[i], p[3]), b1[i], p[4]), b2[i], p[5]);
        a[i] = mas(mas(mas(s, c0[i], p[6]), c1[i], p[7]), c2[i], p[8]);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn sumar_deprisa(a: &mut [f32], f: [&[f32]; 3], d: usize, p: &[f32]) {
    sumar::<true>(a, f, d, p)
}

fn conv(x: &Capas, sale: usize, k: usize, d: usize, relu: bool, p: &[f32], b: &[f32]) -> Capas {
    let (h, w) = (x.h, x.w);
    let mut r = Capas { n: sale, h, w, v: vec![0.0; sale * h * w] };
    #[cfg(target_arch = "x86_64")]
    let deprisa = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
    // Con un margen de ceros alrededor, para no mirar los bordes en cada cuenta.
    let (m, a) = if k == 3 { (d, w + 2 * d) } else { (0, w) };
    let c = a * (h + 2 * m);
    let mut z = vec![0.0f32; if k == 3 { x.n * c } else { 0 }];
    if k == 3 {
        for (i, f) in x.v.chunks_exact(w).enumerate() {
            let o = (i / h) * c + (i % h + m) * a + m;
            z[o..o + w].copy_from_slice(f);
        }
    }
    let por = sale.div_ceil(hilos());
    std::thread::scope(|s| {
        for (t, trozo) in r.v.chunks_mut(por * h * w).enumerate() {
            let z = &z;
            s.spawn(move || {
                for (i, capa) in trozo.chunks_mut(h * w).enumerate() {
                    let o = t * por + i;
                    let p = &p[o * x.n * k * k..][..x.n * k * k];
                    for (y, f) in capa.chunks_mut(w).enumerate() {
                        f.fill(b[o]);
                        for e in 0..x.n {
                            if k == 1 {
                                f.iter_mut().zip(&x.v[(e * h + y) * w..]).for_each(|(a, v)| *a += v * p[e]);
                                continue;
                            }
                            let en = |j: usize| &z[e * c + (y + j * d) * a..][..a];
                            let (v, q) = ([en(0), en(1), en(2)], &p[e * 9..][..9]);
                            #[cfg(target_arch = "x86_64")]
                            if deprisa {
                                unsafe { sumar_deprisa(f, v, d, q) };
                                continue;
                            }
                            sumar::<false>(f, v, d, q);
                        }
                        if relu {
                            f.iter_mut().for_each(|v| *v = v.max(0.0));
                        }
                    }
                }
            });
        }
    });
    r
}

/// A la mitad, con el mayor de cada cuatro.
fn mitad(x: &Capas) -> Capas {
    let (h, w) = (x.h.div_ceil(2), x.w.div_ceil(2));
    let mut v = Vec::with_capacity(x.n * h * w);
    for c in x.v.chunks_exact(x.h * x.w) {
        for y in 0..h {
            let (f, g) = (&c[2 * y * x.w..][..x.w], &c[(2 * y + 1).min(x.h - 1) * x.w..][..x.w]);
            v.extend((0..w).map(|i| (2 * i, (2 * i + 1).min(x.w - 1))).map(|(i, j)| f[i].max(f[j]).max(g[i]).max(g[j])));
        }
    }
    Capas { n: x.n, h, w, v }
}

fn a_medida(x: &Capas, h: usize, w: usize) -> Capas {
    let eje = |n: usize, de: usize| -> Vec<(usize, usize, f32)> {
        (0..n)
            .map(|i| {
                let v = ((i as f32 + 0.5) * de as f32 / n as f32 - 0.5).clamp(0.0, (de - 1) as f32);
                (v as usize, (v as usize + 1).min(de - 1), v.fract())
            })
            .collect()
    };
    let (xs, ys) = (eje(w, x.w), eje(h, x.h));
    let mut v = Vec::with_capacity(x.n * h * w);
    for c in x.v.chunks_exact(x.h * x.w) {
        for &(y0, y1, fy) in &ys {
            let (f, g) = (&c[y0 * x.w..][..x.w], &c[y1 * x.w..][..x.w]);
            v.extend(xs.iter().map(|&(x0, x1, fx)| {
                let (a, b) = (f[x0] + (f[x1] - f[x0]) * fx, g[x0] + (g[x1] - g[x0]) * fx);
                a + (b - a) * fy
            }));
        }
    }
    Capas { n: x.n, h, w, v }
}

/// Cuánto parece figura cada punto, de 0 a 1.
fn red(x: Capas) -> Option<Capas> {
    let n = u32::from_le_bytes(RED.get(..4)?.try_into().ok()?) as usize;
    let (p, pesos) = RED[4..].split_at(n * 2);
    let p: Vec<usize> = p.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize).collect();
    let mut pesos = pesos.chunks_exact(2).map(|b| media([b[0], b[1]]));
    // Los pasos, y hasta cuál hace falta cada resultado.
    let (mut pasos, mut i) = (vec![], 0);
    while i < p.len() {
        let l = match p[i] {
            1 => 8,
            2 => 3,
            3 | 5 => 4,
            4 => 3 + p[i + 2],
            6 => 2,
            _ => return None,
        };
        pasos.push(&p[i..i + l]);
        i += l;
    }
    let lee = |q: &[usize]| -> Vec<usize> {
        match q[0] {
            1 | 2 => vec![q[2]],
            3 | 5 => vec![q[2], q[3]],
            4 => q[3..].to_vec(),
            _ => vec![q[1]],
        }
    };
    let cuantos = pasos.iter().filter(|q| q[0] != 6).map(|q| q[1]).max()? + 1;
    let mut fin = vec![0; cuantos];
    for (i, q) in pasos.iter().enumerate() {
        lee(q).into_iter().for_each(|t| fin[t] = i);
    }
    let mut hay: Vec<Option<Capas>> = (0..cuantos).map(|_| None).collect();
    hay[0] = Some(x);
    for (i, q) in pasos.iter().enumerate() {
        let t = |k: usize| hay[q[k]].as_ref();
        let r = match q[0] {
            1 => {
                let (sale, k) = (q[4], q[5]);
                let w: Vec<f32> = pesos.by_ref().take(q[3] * sale * k * k).collect();
                let b: Vec<f32> = pesos.by_ref().take(sale).collect();
                conv(t(2)?, sale, k, q[6], q[7] == 1, &w, &b)
            }
            2 => mitad(t(2)?),
            3 => {
                let (h, w) = t(3).map(|r| (r.h, r.w))?;
                a_medida(t(2)?, h, w)
            }
            4 => {
                let v: Vec<&Capas> = q[3..].iter().filter_map(|k| hay[*k].as_ref()).collect();
                Capas { n: v.iter().map(|c| c.n).sum(), h: v[0].h, w: v[0].w, v: v.iter().flat_map(|c| c.v.iter().copied()).collect() }
            }
            5 => {
                let (a, b) = (t(2)?, t(3)?);
                Capas { v: a.v.iter().zip(&b.v).map(|(a, b)| a + b).collect(), ..*a }
            }
            _ => {
                let mut r = hay[q[1]].take()?;
                r.v.iter_mut().for_each(|v| *v = 1.0 / (1.0 + (-*v).exp()));
                return Some(r);
            }
        };
        hay[q[1]] = Some(r);
        for (h, f) in hay.iter_mut().zip(&fin) {
            if *f <= i && *f > 0 {
                *h = None;
            }
        }
    }
    None
}

type Mapa = ImageBuffer<Luma<f32>, Vec<f32>>;

/// Lo que ve la red en esa imagen, a su mismo tamaño.
fn mirar(i: &RgbImage) -> Option<Mapa> {
    let p = image::imageops::resize(i, L as u32, L as u32, image::imageops::FilterType::Triangle);
    let tope = p.iter().copied().max().unwrap_or(1).max(1) as f32;
    let mut v = Vec::with_capacity(3 * L * L);
    for (c, (m, d)) in [(0.485, 0.229), (0.456, 0.224), (0.406, 0.225)].into_iter().enumerate() {
        v.extend(p.pixels().map(|q| (q[c] as f32 / tope - m) / d));
    }
    let r = red(Capas { n: 3, h: L, w: L, v })?;
    let m = Mapa::from_raw(L as u32, L as u32, r.v)?;
    Some(image::imageops::resize(&m, i.width(), i.height(), image::imageops::FilterType::CatmullRom))
}

// ─── De ahí a la figura ──────────────────────────────────────────────────────────────────────────────────────────────

/// Las piezas sueltas que pasan de `corte`: sus puntos.
fn piezas(v: &[f32], w: usize, corte: f32) -> Vec<Vec<usize>> {
    let (mut visto, mut r) = (vec![false; v.len()], vec![]);
    for i in 0..v.len() {
        if visto[i] || v[i] <= corte {
            continue;
        }
        let (mut q, mut k) = (vec![i], 0);
        visto[i] = true;
        while k < q.len() {
            let j = q[k];
            k += 1;
            let x = j % w;
            for (vale, n) in [(x > 0, j.wrapping_sub(1)), (x + 1 < w, j + 1), (j >= w, j.wrapping_sub(w)), (j + w < v.len(), j + w)] {
                if vale && !visto[n] && v[n] > corte {
                    visto[n] = true;
                    q.push(n);
                }
            }
        }
        r.push(q);
    }
    r
}

/// Desde la esquina hasta la esquina, sin contar la última.
fn caja(q: &[usize], w: usize) -> [usize; 4] {
    q.iter().fold([usize::MAX, usize::MAX, 0, 0], |c, i| [c[0].min(i % w), c[1].min(i / w), c[2].max(i % w + 1), c[3].max(i / w + 1)])
}

/// Cuánto hay de «puede que sí» por cada punto que es figura seguro.
fn duda(v: &[f32]) -> f32 {
    let (mut a, mut b) = (0, 0);
    for m in v {
        a += (0.15..0.85).contains(m) as u32;
        b += (*m > 0.5) as u32;
    }
    a as f32 / b.max(1) as f32
}

/// Un disco claro y suelto: la luna o el sol, que están detrás de todo.
fn es_luna(q: &[usize], i: &RgbImage) -> bool {
    let c = caja(q, i.width() as usize);
    let (a, b) = ((c[2] - c[0]) as f32, (c[3] - c[1]) as f32);
    let lleno = q.len() as f32 / (a * b);
    let luz: f32 = q.iter().map(|k| i.as_raw()[k * 3..][..3].iter().map(|v| *v as f32).sum::<f32>() / 3.0).sum::<f32>() / q.len() as f32;
    (a / b - 1.0).abs() < 0.12 && (0.72..0.86).contains(&lleno) && luz > 165.0
}

/// Lo que queda delante en esa imagen, en blanco. Nada, si no hay una figura clara.
pub fn de_la_imagen(i: &RgbImage) -> Option<GrayImage> {
    // A este tamaño sobra detalle para los bordes.
    let e = (1360.0 / i.width().max(i.height()) as f32).min(1.0);
    let (w, h) = ((i.width() as f32 * e).round().max(16.0) as u32, (i.height() as f32 * e).round().max(16.0) as u32);
    let i = image::imageops::resize(i, w, h, image::imageops::FilterType::Triangle);
    let mut m = mirar(&i)?.into_raw();
    if m.iter().fold(0.0f32, |a, b| a.max(*b)) < 0.8 {
        return None;
    }
    let (an, al) = (w as usize, h as usize);
    let v = piezas(&m, an, 0.4);
    let mayor = v.iter().map(Vec::len).max()?;
    let c = v.iter().filter(|q| q.len() * 12 >= mayor).map(|q| caja(q, an)).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
    if (c[2] - c[0]) * (c[3] - c[1]) * 10 < an * al * 6 {
        // Otra vez, de cerca. Vale si se ve lo mismo y mejor.
        let l = (((c[2] - c[0]).max(c[3] - c[1]) as f32 * 1.35) as usize).max(200);
        let (lx, ly) = (l.min(an), l.min(al));
        let x = ((c[0] + c[2]) / 2).saturating_sub(lx / 2).min(an - lx);
        let y = ((c[1] + c[3]) / 2).saturating_sub(ly / 2).min(al - ly);
        let z = mirar(&image::imageops::crop_imm(&i, x as u32, y as u32, lx as u32, ly as u32).to_image())?.into_raw();
        let (mut menos, mut mas) = (0.0, 0.0);
        for (k, b) in z.iter().enumerate() {
            let a = m[(y + k / lx) * an + x + k % lx];
            (menos, mas) = (menos + a.min(*b), mas + a.max(*b));
        }
        if menos > 0.3 * mas && duda(&z) < duda(&m) {
            m.fill(0.0);
            for (k, b) in z.iter().enumerate() {
                m[(y + k / lx) * an + x + k % lx] = *b;
            }
        }
    }
    if duda(&m) > 1.3 {
        return None;
    }
    let v = piezas(&m, an, 0.4);
    if v.len() > 1 {
        for q in v.iter().filter(|q| q.len() * 2000 > an * al && es_luna(q, &i)) {
            let c = caja(q, an);
            // Con su halo.
            let r = (c[2] - c[0]) / 4 + 6;
            for y in c[1].saturating_sub(r)..(c[3] + r).min(al) {
                m[y * an + c[0].saturating_sub(r)..y * an + (c[2] + r).min(an)].fill(0.0);
            }
        }
    }
    let parte = m.iter().filter(|m| **m > 0.5).count() as f32 / m.len() as f32;
    if !(0.0015..0.8).contains(&parte) {
        return None;
    }
    m.iter_mut().for_each(|m| *m = ((*m - 0.12) / 0.76).clamp(0.0, 1.0));
    let m = afinar(&i, &m);
    GrayImage::from_raw(w, h, m.iter().map(|m| (m * 255.0).round() as u8).collect())
}

// ─── El borde ────────────────────────────────────────────────────────────────────────────────────────────────────────

/// Dónde hay algo a `r` puntos o menos.
fn crecer(v: &[bool], w: usize, r: i32) -> Vec<bool> {
    let h = v.len() / w;
    // Cuántos hay en cada fila hasta ahí.
    let mut s = vec![0u32; (w + 1) * h];
    for y in 0..h {
        for x in 0..w {
            s[y * (w + 1) + x + 1] = s[y * (w + 1) + x] + v[y * w + x] as u32;
        }
    }
    let lados: Vec<(i32, usize)> = (-r..=r).map(|d| (d, ((r * r + 1 - d * d) as f32).sqrt() as usize)).collect();
    (0..v.len())
        .map(|i| {
            let (x, y) = (i % w, (i / w) as i32);
            lados.iter().any(|&(d, a)| {
                (0..h as i32).contains(&(y + d)) && {
                    let f = &s[(y + d) as usize * (w + 1)..];
                    f[(x + a + 1).min(w)] > f[x.saturating_sub(a)]
                }
            })
        })
        .collect()
}

/// Los colores alrededor de un punto: su media y, al revés, cuánto varían juntos.
struct Ventana {
    i: usize,
    media: [f32; 3],
    al_reves: [f32; 6],
}

/// El borde, siguiendo los colores de la imagen: cada punto se parece a sus vecinos tanto como se parezcan sus colores
/// (Levin, Lischinski y Weiss, 2008). Solo se mueve una franja alrededor de lo que dijo la red.
fn afinar(i: &RgbImage, m: &[f32]) -> Vec<f32> {
    let (w, h) = (i.width() as usize, i.height() as usize);
    let c: Vec<[f32; 3]> = i.pixels().map(|p| p.0.map(|v| v as f32 / 255.0)).collect();
    let no_es: Vec<bool> = m.iter().map(|m| *m <= 0.92).collect();
    let algo: Vec<bool> = m.iter().map(|m| *m > 0.08).collect();
    let (fuera, cerca) = (crecer(&no_es, w, 6), crecer(&algo, w, 8));
    let franja: Vec<bool> = fuera.iter().zip(&cerca).map(|(f, c)| *f && *c).collect();
    let toca = crecer(&franja, w, 1);
    const EPS: f32 = 1e-5 / 9.0;
    let vecinos = [-(w as isize) - 1, -(w as isize), -(w as isize) + 1, -1, 0, 1, w as isize - 1, w as isize, w as isize + 1];
    let en = |i: usize, d: isize| (i as isize + d) as usize;
    // Por filas, para repartirlas.
    let ventanas: Vec<Vec<Ventana>> = (0..h)
        .map(|y| {
            let dentro = if y == 0 || y == h - 1 { 0..0 } else { y * w + 1..y * w + w - 1 };
            dentro
                .filter(|i| toca[*i])
                .map(|i| {
                    let mut media = [0f32; 3];
                    vecinos.iter().for_each(|d| (0..3).for_each(|k| media[k] += c[en(i, *d)][k] / 9.0));
                    let mut s = [EPS as f64, 0.0, 0.0, EPS as f64, 0.0, EPS as f64];
                    for d in vecinos {
                        let q: [f64; 3] = std::array::from_fn(|k| (c[en(i, d)][k] - media[k]) as f64);
                        for (s, (a, b)) in s.iter_mut().zip([(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)]) {
                            *s += q[a] * q[b] / 9.0;
                        }
                    }
                    let [a, b, d, e, f, g] = s;
                    let r = [e * g - f * f, d * f - b * g, b * f - d * e, a * g - d * d, b * d - a * f, a * e - b * b];
                    let det = a * r[0] + b * r[1] + d * r[2];
                    Ventana { i, media, al_reves: r.map(|v| (v / det) as f32) }
                })
                .collect()
        })
        .collect();
    let n = hilos();
    let por = h.div_ceil(n);
    // Lo que se aparta cada punto de lo que dirían sus vecinos.
    let c = &c;
    let aplicar = |p: &[f32], sale: &mut [f32], plano: &mut [[f32; 4]]| {
        std::thread::scope(|s| {
            for (vs, pl) in ventanas.chunks(por).zip(plano.chunks_mut(por * w)).enumerate().map(|(t, x)| ((t * por * w, x.0), x.1)) {
                s.spawn(move || {
                    for v in vs.1.iter().flatten() {
                        let (mut b, mut x) = (0f32, [0f32; 3]);
                        for d in vecinos {
                            let j = en(v.i, d);
                            b += p[j] / 9.0;
                            (0..3).for_each(|k| x[k] += (c[j][k] - v.media[k]) * p[j] / 9.0);
                        }
                        let r = &v.al_reves;
                        let a = [r[0] * x[0] + r[1] * x[1] + r[2] * x[2], r[1] * x[0] + r[3] * x[1] + r[4] * x[2], r[2] * x[0] + r[4] * x[1] + r[5] * x[2]];
                        pl[v.i - vs.0] = [a[0], a[1], a[2], b - (0..3).map(|k| a[k] * v.media[k]).sum::<f32>()];
                    }
                });
            }
        });
        let plano = &*plano;
        std::thread::scope(|s| {
            for (t, f) in sale.chunks_mut(por * w).enumerate() {
                let (franja, toca) = (&franja, &toca);
                s.spawn(move || {
                    for (k, r) in f.iter_mut().enumerate() {
                        let i = t * por * w + k;
                        if !franja[i] {
                            continue;
                        }
                        let (x, y, mut s) = (i % w, i / w, 0.0);
                        for d in vecinos {
                            let (nx, ny) = (x as isize + (d + w as isize + 1).rem_euclid(w as isize) - 1, y as isize + (d + w as isize + 1).div_euclid(w as isize) - 1);
                            if nx < 1 || ny < 1 || nx > w as isize - 2 || ny > h as isize - 2 || !toca[ny as usize * w + nx as usize] {
                                continue;
                            }
                            let q = &plano[ny as usize * w + nx as usize];
                            s += p[i] - (q[0] * c[i][0] + q[1] * c[i][1] + q[2] * c[i][2] + q[3]);
                        }
                        *r = s;
                    }
                });
            }
        });
    };
    // Lo seguro no se mueve; lo demás empieza donde dijo la red y tira un poco hacia ello.
    const TIRA: f32 = 0.002;
    let mut x: Vec<f32> = (0..m.len()).map(|i| if franja[i] { m[i] } else { !fuera[i] as u32 as f32 }).collect();
    let (mut ax, mut plano) = (vec![0f32; x.len()], vec![[0f32; 4]; x.len()]);
    aplicar(&x, &mut ax, &mut plano);
    let mut r: Vec<f32> = ax.iter().map(|a| -a).collect();
    let mut d = r.clone();
    let suma = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(a, b)| *a as f64 * *b as f64).sum::<f64>();
    let mut rr = suma(&r, &r);
    let meta = rr * 1e-6;
    for _ in 0..160 {
        if rr <= meta || rr == 0.0 {
            break;
        }
        aplicar(&d, &mut ax, &mut plano);
        ax.iter_mut().zip(&d).for_each(|(a, d)| *a += TIRA * d);
        let paso = (rr / suma(&d, &ax).max(1e-30)) as f32;
        x.iter_mut().zip(&d).for_each(|(x, d)| *x += paso * d);
        r.iter_mut().zip(&ax).for_each(|(r, a)| *r -= paso * a);
        let otro = suma(&r, &r);
        let b = (otro / rr) as f32;
        d.iter_mut().zip(&r).for_each(|(d, r)| *d = r + b * *d);
        rr = otro;
    }
    x.iter_mut().for_each(|x| *x = x.clamp(0.0, 1.0));
    x
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn nuestra(n: &str) -> (RgbImage, Option<GrayImage>) {
        let c = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/fondos");
        (abrir(&c.join(format!("{n}.webp"))).unwrap(), image::open(c.join(format!("{n}-silueta.webp"))).ok().map(|i| i.into_luma8()))
    }

    #[test]
    fn media_precision() {
        for (b, v) in [(0x3c00u16, 1.0f32), (0xc000, -2.0), (0x3555, 0.33325195), (0, 0.0), (0x0001, 5.9604645e-8)] {
            assert_eq!(media(b.to_le_bytes()), v);
        }
    }

    /// Una foto vertical en una pantalla apaisada: por arriba se corta un tercio de lo que sobra, como hace Windows.
    #[test]
    fn se_corta_como_windows() {
        let s = Silueta::de(GrayImage::from_fn(160, 240, |_, y| Luma([if y < 60 { 255 } else { 0 }])));
        // A 1920 de ancho mide 2880 de alto: sobran 1800 y se cortan 600. Lo blanco acaba en 720, o sea en 120.
        let t = s.trozo((1920, 1080), (0, 0), (8, 200)).unwrap();
        assert!(t[100 * 8] == 255 && t[140 * 8] == 0);
    }

    #[test]
    fn crece_en_redondo() {
        let mut v = vec![false; 21 * 21];
        v[10 * 21 + 10] = true;
        let c = crecer(&v, 21, 5);
        assert!(c[10 * 21 + 15] && c[15 * 21 + 10] && !c[15 * 21 + 15] && !c[10 * 21 + 16]);
    }

    /// Encuentra la figura de una imagen que sí tiene, y no se la inventa en un degradado.
    #[test]
    fn encuentra_la_figura() {
        let (i, s) = nuestra("surfista");
        let m = de_la_imagen(&i).unwrap();
        let s = image::imageops::resize(&s.unwrap(), m.width(), m.height(), image::imageops::FilterType::Triangle);
        let (mut y, mut o) = (0, 0);
        for (a, b) in m.iter().zip(s.iter()) {
            y += (*a > 127 && *b > 127) as u32;
            o += (*a > 127 || *b > 127) as u32;
        }
        assert!(y * 10 > o * 8, "{y} de {o}");
        assert!(de_la_imagen(&RgbImage::from_fn(640, 360, |x, y| image::Rgb([(x / 4) as u8, (y / 3) as u8, 90]))).is_none());
    }

    /// `FOTOS`: imágenes separadas por `|`. Deja en `DONDE` cada una con barras claras detrás de su figura.
    #[test]
    #[ignore]
    fn en_fotos() {
        let donde = PathBuf::from(std::env::var("DONDE").unwrap());
        for f in std::env::var("FOTOS").unwrap().split('|').map(Path::new) {
            let i = abrir(f).unwrap();
            let ya = std::time::Instant::now();
            let m = de_la_imagen(&i);
            println!("{}: {} en {:.2} s", f.file_stem().unwrap().to_string_lossy(), m.is_some(), ya.elapsed().as_secs_f32());
            let Some(m) = m else { continue };
            let mut i = image::imageops::resize(&i, m.width(), m.height(), image::imageops::FilterType::Triangle);
            for (x, y, p) in i.enumerate_pixels_mut() {
                let a = ((m.get_pixel(x, y)[0] as f32 - 60.0) / 160.0).clamp(0.0, 1.0);
                let detras = if x / 90 % 2 == 1 { [204.0, 222.0, 250.0] } else { p.0.map(|v| v as f32 * 0.35) };
                p.0 = std::array::from_fn(|k| (p[k] as f32 * a + detras[k] * (1.0 - a)) as u8);
            }
            i.save(donde.join(format!("f-{}.png", f.file_stem().unwrap().to_string_lossy()))).unwrap();
        }
    }
}
