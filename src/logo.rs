//! El botón de inicio con una imagen que se mueve. Al elegirla, sus cuadros se dejan ya reducidos en un archivo; la barra
//! los va leyendo de ahí de uno en uno, y así un GIF largo no ocupa memoria.

use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use image::{AnimationDecoder, Frames, RgbaImage};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Lo que mide cada cuadro, y lo que ocupa.
const LADO: usize = 64;
const PESA: usize = LADO * LADO * 4;
/// Más seguidos no se distinguen en algo tan pequeño.
const MINIMO: Duration = Duration::from_millis(40);
/// Y más largo no se mira.
const TOPE: usize = 300;
const SENAL: &[u8; 6] = b"VORZL1";

pub fn archivo() -> PathBuf {
    crate::datos().join("boton-inicio.cuadros")
}

/// La imagen elegida se mueve.
pub fn hay() -> bool {
    archivo().exists()
}

fn cuadros(de: &Path) -> Option<Frames<'static>> {
    let abre = || Some(BufReader::new(File::open(de).ok()?));
    // Por lo que lleva dentro: la extensión puede mentir.
    let mut cabeza = [0u8; 16];
    let n = abre()?.read(&mut cabeza).ok()?;
    match image::guess_format(&cabeza[..n]).ok()? {
        image::ImageFormat::Gif => Some(image::codecs::gif::GifDecoder::new(abre()?).ok()?.into_frames()),
        image::ImageFormat::WebP => {
            let d = image::codecs::webp::WebPDecoder::new(abre()?).ok()?;
            d.has_animation().then(|| d.into_frames())
        }
        image::ImageFormat::Png => {
            let d = image::codecs::png::PngDecoder::new(abre()?).ok()?;
            d.is_apng().ok()?.then(|| d.apng().ok())?.map(|d| d.into_frames())
        }
        _ => None,
    }
}

/// Reducida y centrada en un cuadrado, con los colores ya multiplicados por su alfa: si no, al reducir se oscurece el
/// contorno.
fn cuadrar(mut i: RgbaImage, lado: u32) -> RgbaImage {
    for p in i.pixels_mut() {
        let a = p.0[3] as u32;
        for c in &mut p.0[..3] {
            *c = ((*c as u32 * a + 127) / 255) as u8;
        }
    }
    let (w, h) = i.dimensions();
    let k = lado as f32 / w.max(h).max(1) as f32;
    // Lo pequeño se queda como está: agrandarlo aquí solo lo emborrona.
    if k < 1.0 {
        i = image::imageops::thumbnail(&i, ((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    }
    let l = if k < 1.0 { lado } else { w.max(h) };
    let mut r = RgbaImage::new(l, l);
    image::imageops::replace(&mut r, &i, ((l - i.width()) / 2) as i64, ((l - i.height()) / 2) as i64);
    r
}

fn suelta(mut i: RgbaImage) -> RgbaImage {
    for p in i.pixels_mut() {
        let a = p.0[3] as u32;
        for c in &mut p.0[..3] {
            *c = if a == 0 { 0 } else { (*c as u32 * 255 / a).min(255) as u8 };
        }
    }
    i
}

/// Deja lista la imagen para el botón: la fija siempre y, si se mueve, también sus cuadros.
pub fn preparar(de: &Path, fija: &Path, a: &Path) -> bool {
    let primera = image::ImageReader::open(de).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.decode().ok());
    let Some(primera) = primera else { return false };
    let t = fija.with_extension("tmp");
    if suelta(cuadrar(primera.into_rgba8(), 128)).save_with_format(&t, image::ImageFormat::Png).and_then(|_| Ok(std::fs::rename(&t, fija)?)).is_err() {
        return false;
    }
    let t = a.with_extension("nuevos");
    if cuadros(de).and_then(|c| escribir(c, &t).ok()).is_some_and(|n| n > 1) && std::fs::rename(&t, a).is_ok() {
        return true;
    }
    // Se queda quieta.
    let _ = std::fs::remove_file(&t);
    let _ = std::fs::remove_file(a);
    true
}

/// Los cuadros uno tras otro y, al final, lo que dura cada uno. Dice cuántos son.
fn escribir(c: Frames<'static>, a: &Path) -> std::io::Result<usize> {
    let mut f = BufWriter::new(File::create(a)?);
    f.write_all(SENAL)?;
    let mut duran: Vec<u16> = vec![];
    // Lo que falta por enseñar del último escrito: los cuadros más seguidos de la cuenta se saltan.
    let mut debe = Duration::ZERO;
    // Uno cortado por la mitad vale hasta ahí.
    for c in c.map_while(Result::ok) {
        let d = crate::lienzo::dura(c.delay());
        if debe.is_zero() {
            if duran.len() == TOPE {
                break;
            }
            let i = cuadrar(c.into_buffer(), LADO as u32);
            let mut q = RgbaImage::new(LADO as u32, LADO as u32);
            let m = (LADO as u32 - i.width()) / 2;
            image::imageops::replace(&mut q, &i, m as i64, m as i64);
            f.write_all(q.as_raw())?;
            duran.push(0);
            debe = MINIMO;
        }
        debe = debe.saturating_sub(d);
        if let Some(u) = duran.last_mut() {
            *u = u.saturating_add(d.as_millis().min(60_000) as u16);
        }
    }
    for d in &duran {
        f.write_all(&d.to_le_bytes())?;
    }
    f.write_all(&(duran.len() as u16).to_le_bytes())?;
    f.flush()?;
    Ok(duran.len())
}

/// El que se está viendo.
pub struct Animado {
    f: File,
    duran: Vec<u16>,
    i: usize,
    toca: Option<Instant>,
    pub tex: TextureHandle,
}

impl Animado {
    pub fn abrir(ctx: &egui::Context, ruta: &Path) -> Option<Self> {
        let mut f = File::open(ruta).ok()?;
        let mut s = [0u8; 6];
        f.read_exact(&mut s).ok()?;
        f.seek(SeekFrom::End(-2)).ok()?;
        let mut n = [0u8; 2];
        f.read_exact(&mut n).ok()?;
        let n = u16::from_le_bytes(n) as usize;
        if s != *SENAL || !(2..=TOPE).contains(&n) || f.metadata().ok()?.len() != (6 + n * (PESA + 2) + 2) as u64 {
            return None;
        }
        f.seek(SeekFrom::Start((6 + n * PESA) as u64)).ok()?;
        let mut d = vec![0u8; n * 2];
        f.read_exact(&mut d).ok()?;
        let duran = d.chunks_exact(2).map(|d| u16::from_le_bytes([d[0], d[1]]).max(20)).collect();
        let tex = ctx.load_texture("logo-animado", leer(&mut f, 0)?, TextureOptions::LINEAR);
        Some(Self { f, duran, i: 0, toca: None, tex })
    }

    /// Pasa al que toque, si toca, y dice cuánto falta para el siguiente. Cuando ya no se quiere, termina la vuelta y se
    /// queda en el primero.
    pub fn paso(&mut self, quiere: bool, ya: Instant) -> Option<Duration> {
        if self.i == 0 && !quiere {
            self.toca = None;
            return None;
        }
        let dura = |i: usize| Duration::from_millis(self.duran[i] as u64);
        let toca = *self.toca.get_or_insert(ya + dura(self.i));
        if ya >= toca {
            let i = (self.i + 1) % self.duran.len();
            self.tex.set(leer(&mut self.f, i)?, TextureOptions::LINEAR);
            // Si el equipo ha estado ocupado no se corre para alcanzarlo.
            (self.toca, self.i) = (Some((toca + dura(i)).max(ya + Duration::from_millis(15))), i);
            if i == 0 && !quiere {
                self.toca = None;
                return None;
            }
        }
        self.toca.map(|t| t.saturating_duration_since(ya))
    }

    /// Se queda donde está, y después sigue desde ahí.
    pub fn parar(&mut self) {
        self.toca = None;
    }
}

fn leer(f: &mut File, i: usize) -> Option<ColorImage> {
    f.seek(SeekFrom::Start((6 + i * PESA) as u64)).ok()?;
    let mut b = vec![0u8; PESA];
    f.read_exact(&mut b).ok()?;
    let pixels = b.chunks_exact(4).map(|p| Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3])).collect();
    Some(ColorImage { size: [LADO, LADO], pixels })
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use image::{Delay, Frame, Rgba};

    fn gif(a: &Path, n: u32, ms: u32) {
        let mut e = image::codecs::gif::GifEncoder::new(File::create(a).unwrap());
        for k in 0..n {
            let i = RgbaImage::from_fn(200, 100, |x, _| if x < 100 { Rgba([(k * 40) as u8, 0, 200, 255]) } else { Rgba([0; 4]) });
            e.encode_frame(Frame::from_parts(i, 0, 0, Delay::from_numer_denom_ms(ms, 1))).unwrap();
        }
    }

    #[test]
    fn se_mueve_a_su_ritmo_y_descansa() {
        let d = std::env::temp_dir().join(format!("vorz-logo-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (de, fija, a) = (d.join("a.gif"), d.join("a.png"), d.join("a.cuadros"));
        let ctx = egui::Context::default();
        gif(&de, 4, 100);
        assert!(preparar(&de, &fija, &a));
        let i = image::open(&fija).unwrap().into_rgba8();
        // Centrada, y lo de fuera sigue transparente.
        assert_eq!((i.dimensions(), i.get_pixel(20, 64).0[3], i.get_pixel(20, 10).0[3], i.get_pixel(100, 64).0[3]), ((128, 128), 255, 0, 0));
        let mut l = Animado::abrir(&ctx, &a).unwrap();
        assert_eq!(l.duran, [100; 4]);
        let ya = Instant::now();
        let en = |ms| ya + Duration::from_millis(ms);
        // Quieta hasta que se quiere.
        assert_eq!((l.paso(false, en(0)), l.i), (None, 0));
        assert_eq!((l.paso(true, en(0)), l.i), (Some(Duration::from_millis(100)), 0));
        assert_eq!((l.paso(true, en(60)), l.i), (Some(Duration::from_millis(40)), 0));
        assert_eq!((l.paso(true, en(100)), l.i), (Some(Duration::from_millis(100)), 1));
        // Después de una espera larga sigue desde donde estaba, sin carreras.
        assert_eq!((l.paso(true, en(5000)), l.i), (Some(Duration::from_millis(15)), 2));
        // Al quitar el ratón acaba la vuelta.
        assert!(l.paso(false, en(6000)).is_some() && l.i == 3);
        assert_eq!((l.paso(false, en(7000)), l.i), (None, 0));
        // Con el archivo abierto se puede poner otra, aunque sea fija.
        gif(&de, 12, 20);
        assert!(preparar(&de, &fija, &a));
        // Tan seguidos no se distinguen: la mitad, y dura lo mismo.
        let l = Animado::abrir(&ctx, &a).unwrap();
        assert_eq!((l.duran.len(), l.duran.iter().map(|d| *d as u32).sum::<u32>()), (6, 240));
        gif(&de, 1, 100);
        assert!(preparar(&de, &fija, &a) && Animado::abrir(&ctx, &a).is_none());
        std::fs::write(&de, b"esto no es una imagen").unwrap();
        assert!(!preparar(&de, &fija, &a) && fija.exists());
        std::fs::write(&a, b"VORZL1 cortado").unwrap();
        assert!(Animado::abrir(&ctx, &a).is_none());
        drop(l);
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// Prepara `IMAGEN` en `DONDE`, como al elegirla, y guarda sus cuadros en una tira para verlos.
    #[test]
    #[ignore]
    fn preparar_esta() {
        let d = PathBuf::from(std::env::var("DONDE").unwrap());
        for de in std::env::var("IMAGEN").unwrap().split('|') {
            let ya = Instant::now();
            assert!(preparar(Path::new(de), &d.join("boton-inicio.png"), &d.join("boton-inicio.cuadros")));
            let tarda = ya.elapsed();
            let ctx = egui::Context::default();
            let mut l = Animado::abrir(&ctx, &d.join("boton-inicio.cuadros")).expect(de);
            let n = l.duran.len();
            let mut tira = RgbaImage::new((LADO * n) as u32, LADO as u32);
            let ya = Instant::now();
            for i in 0..n {
                let c = leer(&mut l.f, i).unwrap();
                let i2 = RgbaImage::from_raw(LADO as u32, LADO as u32, c.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect()).unwrap();
                image::imageops::replace(&mut tira, &i2, (i * LADO) as i64, 0);
            }
            println!("{de}: {n} cuadros en {tarda:.0?}; {:.2?} cada lectura; duran {:?}", ya.elapsed() / n as u32, l.duran);
            tira.save(d.join(format!("tira-{}.png", Path::new(de).extension().unwrap().to_string_lossy()))).unwrap();
        }
    }
}
