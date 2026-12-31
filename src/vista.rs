//! El fondo de pantalla tal como se ve en una pantalla, punto por punto, para poder leer solo un trozo: lo usa el cristal
//! líquido de los widgets. Lo prepara una vez otro proceso, que dura menos de un segundo, y queda en un archivo.

use image::{imageops, RgbImage};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq, Debug)]
pub struct Vista {
    /// La imagen puesta. Vacía: un color liso.
    imagen: PathBuf,
    /// Cómo la coloca Windows (`DWPOS_*`) y el color de lo que no cubre.
    ajuste: i32,
    color: [u8; 3],
    pub tam: (i32, i32),
    archivo: PathBuf,
}

/// Las que se guardan; las más viejas se borran.
const TOPE: usize = 4;

impl Vista {
    pub fn nueva(imagen: PathBuf, ajuste: i32, color: [u8; 3], tam: (i32, i32)) -> Self {
        let n = crate::figura::huella(&imagen, &(ajuste, color, tam));
        Vista { imagen, ajuste, color, tam, archivo: crate::datos().join("vistas").join(format!("{n}.rgb")) }
    }

    pub fn lista(&self) -> bool {
        self.archivo.metadata().is_ok_and(|m| m.len() == self.tam.0 as u64 * self.tam.1 as u64 * 3)
    }

    /// La prepara, si no lo estaba ya. Tarda.
    pub fn preparar(&self) {
        if !self.lista() {
            let [r, g, b] = self.color;
            let v = [self.ajuste, self.tam.0, self.tam.1, r as i32, g as i32, b as i32].map(|n| n.to_string()).join(",");
            crate::figura::aparte("--vista", &[self.imagen.as_os_str(), self.archivo.as_os_str(), v.as_ref()]);
        }
    }

    /// Los puntos de ese trozo de la pantalla. Fuera de ella se repite el borde.
    pub fn trozo(&self, (x, y): (i32, i32), (w, h): (i32, i32)) -> Option<RgbImage> {
        let (a, b) = self.tam;
        let (y0, y1) = (y.clamp(0, b - 1), (y + h - 1).clamp(0, b - 1));
        let fila = a as usize * 3;
        let mut f = std::fs::File::open(&self.archivo).ok()?;
        f.seek(SeekFrom::Start(y0 as u64 * fila as u64)).ok()?;
        let mut v = vec![0; (y1 - y0 + 1) as usize * fila];
        f.read_exact(&mut v).ok()?;
        let mut r = Vec::with_capacity((w * h * 3) as usize);
        for j in y..y + h {
            let f = &v[(j.clamp(y0, y1) - y0) as usize * fila..][..fila];
            if x >= 0 && x + w <= a {
                r.extend_from_slice(&f[x as usize * 3..(x + w) as usize * 3]);
            } else {
                (x..x + w).for_each(|i| r.extend_from_slice(&f[i.clamp(0, a - 1) as usize * 3..][..3]));
            }
        }
        RgbImage::from_raw(w as u32, h as u32, r)
    }
}

/// El proceso aparte: `--vista <imagen> <dónde dejarla> <ajuste, medida y color>`.
pub fn proceso(v: &[std::ffi::OsString]) {
    let [de, a, como] = v else { return };
    let n: Vec<i32> = como.to_string_lossy().split(',').filter_map(|n| n.parse().ok()).collect();
    let [ajuste, w, h, r, g, b] = n[..] else { return };
    if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
        return;
    }
    let color = [r, g, b].map(|c| c as u8);
    let i = if de.is_empty() { None } else { Some(crate::figura::abrir(Path::new(de))) };
    let px = match i {
        None => RgbImage::from_pixel(w as u32, h as u32, image::Rgb(color)),
        Some(Some(i)) => colocar(i, ajuste, color, (w as u32, h as u32)),
        // Una imagen que no sabemos leer.
        Some(None) => return,
    };
    let a = Path::new(a);
    crate::figura::hacer_sitio(a, TOPE);
    let t = a.with_extension("nueva");
    if std::fs::write(&t, px.as_raw()).is_ok() {
        let _ = std::fs::rename(&t, a);
    }
}

/// Como la pone Windows.
fn colocar(i: RgbImage, ajuste: i32, color: [u8; 3], (w, h): (u32, u32)) -> RgbImage {
    let (a, b) = i.dimensions();
    if (a, b) == (w, h) {
        return i;
    }
    let medir = |i: &RgbImage, w: u32, h: u32| {
        let como = if w < i.width() { imageops::FilterType::Triangle } else { imageops::FilterType::CatmullRom };
        imageops::resize(i, w.max(1), h.max(1), como)
    };
    let (ex, ey) = (w as f32 / a as f32, h as f32 / b as f32);
    let mut r = RgbImage::from_pixel(w, h, image::Rgb(color));
    match ajuste {
        // Centrar, mosaico, estirar y ajustar.
        0 => imageops::replace(&mut r, &i, (w as i64 - a as i64) / 2, (h as i64 - b as i64) / 2),
        1 => imageops::tile(&mut r, &i),
        2 => return medir(&i, w, h),
        3 => {
            let e = ex.min(ey);
            let i = medir(&i, (a as f32 * e).round() as u32, (b as f32 * e).round() as u32);
            imageops::replace(&mut r, &i, (w as i64 - i.width() as i64) / 2, (h as i64 - i.height() as i64) / 2);
        }
        // Rellenar: a lo ancho, centrada; a lo alto se corta un tercio por arriba y dos por abajo.
        _ => {
            let e = ex.max(ey);
            let (cw, ch) = ((w as f32 / e).round().clamp(1.0, a as f32) as u32, (h as f32 / e).round().clamp(1.0, b as f32) as u32);
            return medir(&imageops::crop_imm(&i, (a - cw) / 2, (b - ch) / 3, cw, ch).to_image(), w, h);
        }
    }
    r
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_coloca_como_windows() {
        let i = RgbImage::from_fn(100, 300, |_, y| image::Rgb([(y / 2) as u8, 0, 0]));
        // Rellenar: sobran 250 a lo alto; se ven de la 83 a la 133.
        let r = colocar(i.clone(), 4, [9; 3], (200, 100));
        assert!(r.get_pixel(100, 0)[0].abs_diff(41) <= 1 && r.get_pixel(100, 99)[0].abs_diff(66) <= 1);
        // Ajustar: a los lados, el color.
        let r = colocar(i.clone(), 3, [9; 3], (200, 150));
        assert!(r.get_pixel(5, 70)[0] == 9 && r.get_pixel(100, 75)[1] == 0);
        assert_eq!(colocar(i, 2, [9; 3], (50, 40)).dimensions(), (50, 40));
    }

    #[test]
    fn un_trozo() {
        let f = std::env::temp_dir().join(format!("vista-{}.rgb", std::process::id()));
        let i = RgbImage::from_fn(40, 30, |x, y| image::Rgb([x as u8, y as u8, 7]));
        std::fs::write(&f, i.as_raw()).unwrap();
        let v = Vista { imagen: PathBuf::new(), ajuste: 4, color: [0; 3], tam: (40, 30), archivo: f.clone() };
        let t = v.trozo((35, -2), (10, 5)).unwrap();
        std::fs::remove_file(f).unwrap();
        assert!(v.tam == (40, 30) && t.get_pixel(0, 0).0 == [35, 0, 7] && t.get_pixel(9, 4).0 == [39, 2, 7]);
    }
}
