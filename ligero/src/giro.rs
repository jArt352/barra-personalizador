//! Lo dibujado, visto en perspectiva.

use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HBITMAP, HDC,
};

/// Cómo se ve una lámina inclinada.
#[derive(Clone, PartialEq, Debug)]
pub struct Giro {
    /// De cada punto de la ventana, al que le toca de lo dibujado: una matriz de tres por tres, por filas.
    pub al_reves: [f32; 9],
    /// Lo que mide la ventana.
    pub tam: (i32, i32),
}

/// La memoria donde queda lo inclinado.
pub(crate) struct Hoja {
    pub dc: HDC,
    mapa: HBITMAP,
    puntos: *mut u32,
    pub tam: (i32, i32),
}

impl Hoja {
    pub fn nueva((w, h): (i32, i32)) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let cab = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut p = std::ptr::null_mut();
        // SAFETY: el contexto y el mapa son propios, y se sueltan en `drop`.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let Ok(mapa) = CreateDIBSection(None, &BITMAPINFO { bmiHeader: cab, ..Default::default() }, DIB_RGB_COLORS, &mut p, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            SelectObject(dc, mapa.into());
            Some(Self { dc, mapa, puntos: p as *mut u32, tam: (w, h) })
        }
    }

    pub fn px(&mut self) -> &mut [u32] {
        // SAFETY: el mapa es propio, de ese tamaño, y solo se llega a él por aquí.
        unsafe { std::slice::from_raw_parts_mut(self.puntos, (self.tam.0 * self.tam.1) as usize) }
    }

    pub fn copia(&self) -> Vec<u32> {
        // SAFETY: lo mismo, y mientras se copia no cambia.
        unsafe { std::slice::from_raw_parts(self.puntos, (self.tam.0 * self.tam.1) as usize) }.to_vec()
    }

    /// Pone aquí lo de `de`, que mide `w` por `h`, como lo ve `m`.
    pub fn girar(&mut self, de: &[u32], (w, h): (i32, i32), m: &[f32; 9]) {
        let ancho = self.tam.0 as usize;
        let en = |x: i32, y: i32| if x < 0 || y < 0 || x >= w || y >= h { 0 } else { de[(y * w + x) as usize] };
        // De dos en dos colores.
        let entre = |a: u32, b: u32, t: u32| {
            let uno = |a: u32, b: u32| ((a & 0x00ff_00ff) * (256 - t) + (b & 0x00ff_00ff) * t) >> 8 & 0x00ff_00ff;
            uno(a, b) | uno(a >> 8, b >> 8) << 8
        };
        for (j, fila) in self.px().chunks_mut(ancho).enumerate() {
            let y = j as f32 + 0.5;
            let (mut u, mut v, mut q) = (m[1] * y + m[2] + m[0] * 0.5, m[4] * y + m[5] + m[3] * 0.5, m[7] * y + m[8] + m[6] * 0.5);
            for p in fila {
                let (x, y) = (u / q - 0.5, v / q - 0.5);
                (u, v, q) = (u + m[0], v + m[3], q + m[6]);
                if x <= -1.0 || y <= -1.0 || x >= w as f32 || y >= h as f32 {
                    *p = 0;
                    continue;
                }
                let (x0, y0) = (x.floor(), y.floor());
                let (fx, fy) = (((x - x0) * 256.0) as u32, ((y - y0) * 256.0) as u32);
                let (x0, y0) = (x0 as i32, y0 as i32);
                *p = entre(entre(en(x0, y0), en(x0 + 1, y0), fx), entre(en(x0, y0 + 1), en(x0 + 1, y0 + 1), fx), fy);
            }
        }
    }
}

impl Drop for Hoja {
    fn drop(&mut self) {
        // SAFETY: son propios; el contexto primero, que es quien usa el mapa.
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.mapa.into());
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sin_girar_queda_igual() {
        let de: Vec<u32> = (0..60).map(|i| 0xff00_0000 | i * 1000).collect();
        let mut h = Hoja::nueva((14, 10)).unwrap();
        // Solo movido dos a la derecha y tres abajo.
        h.girar(&de, (10, 6), &[1.0, 0.0, -2.0, 0.0, 1.0, -3.0, 0.0, 0.0, 1.0]);
        let p = h.px();
        assert!(p[3 * 14 + 2] == de[0] && p[8 * 14 + 11] == de[59] && p[0] == 0 && p[9 * 14 + 5] == 0);
    }
}
