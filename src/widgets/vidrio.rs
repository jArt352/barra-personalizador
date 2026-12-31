//! El cristal líquido: una pieza de vidrio grueso puesta sobre el fondo de pantalla. En el borde, que es curvo, la luz se
//! dobla y se ve lo de más adentro; en medio, el fondo algo desenfocado. Se calcula solo al cambiar de sitio o de fondo.

use image::RgbImage;

/// Lo que ya está calculado: los puntos, para `Lamina::debajo`, y si encima va texto oscuro.
pub struct Placa {
    pub px: Vec<u32>,
    pub claro: bool,
}

/// Lo que hace falta ver alrededor.
pub fn margen(k: f32) -> i32 {
    (14.0 * k).ceil() as i32
}

fn luz(c: [f32; 3]) -> f32 {
    c[0] * 0.30 + c[1] * 0.59 + c[2] * 0.11
}

/// La media de los que hay alrededor, en las dos direcciones y tres veces: queda como un desenfoque de verdad.
fn desenfocar(v: &mut Vec<[f32; 3]>, w: usize, r: usize) {
    let mut sale = vec![[0f32; 3]; v.len()];
    for _ in 0..3 {
        // Cada pasada deja la imagen tumbada: dos seguidas la enderezan.
        let mut w = w;
        for _ in 0..2 {
            let h = v.len() / w;
            let entre = 1.0 / (2 * r + 1) as f32;
            for y in 0..h {
                let f = &v[y * w..][..w];
                let en = |i: isize| f[i.clamp(0, w as isize - 1) as usize];
                let mut s = [0f32; 3];
                (-(r as isize)..=r as isize).for_each(|i| (0..3).for_each(|c| s[c] += en(i)[c]));
                for x in 0..w {
                    sale[x * h + y] = s.map(|c| c * entre);
                    let (a, b) = (en(x as isize + r as isize + 1), en(x as isize - r as isize));
                    (0..3).for_each(|c| s[c] += a[c] - b[c]);
                }
            }
            std::mem::swap(v, &mut sale);
            w = h;
        }
    }
}

/// `i`: el fondo que hay debajo, con su margen alrededor. `antes`: cómo iba el texto, para que no baile al arrastrarlo.
/// `tinte`: el color de los paneles en oscuro.
pub fn hacer(i: &RgbImage, (w, h): (i32, i32), k: f32, radio: f32, tinte: [u8; 3], antes: Option<bool>) -> Option<Placa> {
    let m = margen(k);
    if i.dimensions() != ((w + 2 * m) as u32, (h + 2 * m) as u32) {
        return None;
    }
    // El desenfoque, a la mitad: no se nota y cuesta la cuarta parte.
    let (a, b) = (i.width() as usize, i.height() as usize);
    let (ma, mb) = (a / 2, b / 2);
    let px = i.as_raw();
    let mut suave: Vec<[f32; 3]> = Vec::with_capacity(ma * mb);
    for y in 0..mb {
        for x in 0..ma {
            let o = (2 * y * a + 2 * x) * 3;
            suave.push(std::array::from_fn(|c| (px[o + c] as f32 + px[o + 3 + c] as f32 + px[o + a * 3 + c] as f32 + px[o + a * 3 + 3 + c] as f32) / 4.0));
        }
    }
    desenfocar(&mut suave, ma, ((1.5 * k).round() as usize).max(1));
    // Más vivo, como a través de un vidrio.
    for c in &mut suave {
        let l = luz(*c);
        *c = c.map(|v| (l + (v - l) * 1.25).clamp(0.0, 255.0));
    }
    // Cuánto tinte hace falta para que se lea, en oscuro y en claro: va el que menos tape.
    let mut l: Vec<f32> = suave.iter().step_by(7).map(|c| luz(*c) / 255.0).collect();
    l.sort_by(f32::total_cmp);
    let (poca, mucha) = (l[l.len() / 20], l[l.len() - 1 - l.len() / 20]);
    let oscuro = ((mucha - 0.36) / mucha.max(0.05)).clamp(0.14, 0.80);
    let blanco = ((0.74 - poca) / (1.0 - poca).max(0.05)).clamp(0.16, 0.80);
    let claro = blanco + if antes == Some(true) { -0.12 } else { 0.06 } < oscuro;
    let (tinte, cuanto) = if claro { ([250.0; 3], blanco) } else { (tinte.map(|c| c as f32), oscuro) };

    // El ancho del borde curvo y lo que llega a doblarse la luz en él.
    let r = radio.min(w.min(h) as f32 / 2.0);
    let borde = (21.0 * k).min(w.min(h) as f32 * 0.32);
    let fuerza = borde * 1.75;
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let nitido = |x: f32, y: f32, c: usize| {
        let (x, y) = ((x + m as f32 - 0.5).clamp(0.0, (a - 2) as f32), (y + m as f32 - 0.5).clamp(0.0, (b - 2) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy, o) = (x - x0 as f32, y - y0 as f32, (y0 * a + x0) * 3 + c);
        let (p, q) = (px[o] as f32, px[o + a * 3] as f32);
        let (p, q) = (p + (px[o + 3] as f32 - p) * fx, q + (px[o + a * 3 + 3] as f32 - q) * fx);
        p + (q - p) * fy
    };
    let borroso = |x: f32, y: f32| -> [f32; 3] {
        let (x, y) = (((x + m as f32) / 2.0 - 0.5).clamp(0.0, (ma - 2) as f32), ((y + m as f32) / 2.0 - 0.5).clamp(0.0, (mb - 2) as f32));
        let (x0, y0) = (x as usize, y as usize);
        let (fx, fy, o) = (x - x0 as f32, y - y0 as f32, y0 * ma + x0);
        let (p, q, s, t) = (suave[o], suave[o + 1], suave[o + ma], suave[o + ma + 1]);
        std::array::from_fn(|c| {
            let (p, q) = (p[c] + (q[c] - p[c]) * fx, s[c] + (t[c] - s[c]) * fx);
            p + (q - p) * fy
        })
    };
    let fila = |j: i32, sale: &mut [u32]| {
        for (i, sale) in sale.iter_mut().enumerate() {
            let (x, y) = (i as f32 + 0.5, j as f32 + 0.5);
            // Lo que falta hasta el borde, y hacia dónde queda.
            let (dx, dy) = (x - cx, y - cy);
            let (qx, qy) = (dx.abs() - cx + r, dy.abs() - cy + r);
            let (d, nx, ny) = if qx > 0.0 && qy > 0.0 {
                let l = (qx * qx + qy * qy).sqrt();
                (r - l, qx / l * dx.signum(), qy / l * dy.signum())
            } else if qx > qy {
                (r - qx, dx.signum(), 0.0)
            } else {
                (r - qy, 0.0, dy.signum())
            };
            let hay = (d + 0.5).clamp(0.0, 1.0);
            if hay == 0.0 {
                continue;
            }
            let mut c;
            if d >= borde {
                c = borroso(x, y);
                c = std::array::from_fn(|n| c[n] + (tinte[n] - c[n]) * cuanto);
            } else {
                let t = 1.0 - (d / borde).max(0.0);
                // La sección de un canto redondo: llano por dentro y a plomo en el filo.
                let dobla = 1.0 - (1.0 - t * t).max(0.0).sqrt();
                let s = fuerza * dobla;
                // Cerca del filo cae mucho fondo en cada punto: se mira en tres sitios y no salen dientes.
                let salto = (fuerza / borde * t / (1.0 - t * t).max(0.02).sqrt() + 1.0).min(7.0) / 3.0;
                let b = borroso(x - nx * s, y - ny * s);
                // En el filo se ve nítido, y cada color se dobla un poco distinto.
                let n = (t * 1.4 - 0.15).clamp(0.0, 0.85);
                c = std::array::from_fn(|q| {
                    let s = s * [0.90, 1.0, 1.10][q];
                    let v = [-salto, 0.0, salto].map(|e| nitido(x - nx * (s + e), y - ny * (s + e), q)).iter().sum::<f32>() / 3.0;
                    b[q] + (v - b[q]) * n
                });
                let menos = cuanto * (1.0 - t * 0.45);
                c = std::array::from_fn(|n| c[n] + (tinte[n] - c[n]) * menos);
                // La luz viene de arriba a la izquierda, y sale por el lado contrario.
                let de_cara = -(nx * 0.55 + ny * 0.835);
                let brillo = if de_cara > 0.0 { de_cara.powi(3) } else { -de_cara.powi(3) * 0.6 };
                let filo = (1.0 - (d - 0.9 * k.min(1.6)).abs() / (0.9 * k.min(1.6))).max(0.0);
                let halo = t * t * t * 0.16;
                let b = (filo * (0.20 + 0.75 * brillo) + halo * (0.20 + 1.3 * brillo)).min(0.9);
                // Al fondo del canto, una sombra suave que le da grueso.
                let honda = (1.0 - ((t - 0.42) / 0.42).abs()).max(0.0) * if claro { 0.13 } else { 0.09 };
                c = c.map(|v| (v * (1.0 - honda)) + (255.0 - v) * b);
            }
            let v = c.map(|v| (v * hay + 0.5) as u32);
            *sale = ((hay * 255.0 + 0.5) as u32) << 24 | v[0].min(255) << 16 | v[1].min(255) << 8 | v[2].min(255);
        }
    };
    // Entre cuatro, para que siga al ratón sin saltos.
    let mut sale = vec![0; (w * h) as usize];
    let por = (h as usize).div_ceil(4);
    std::thread::scope(|s| {
        for (t, trozo) in sale.chunks_mut(por * w as usize).enumerate() {
            let fila = &fila;
            s.spawn(move || trozo.chunks_mut(w as usize).enumerate().for_each(|(j, v)| fila((t * por + j) as i32, v)));
        }
    });
    Some(Placa { px: sale, claro })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn liso(c: u8) -> Placa {
        let m = margen(1.0) as u32;
        hacer(&RgbImage::from_pixel(200 + 2 * m, 120 + 2 * m, image::Rgb([c; 3])), (200, 120), 1.0, 24.0, [30; 3], None).unwrap()
    }

    /// El texto, oscuro sobre lo claro y al revés; las esquinas, transparentes, y en medio nada que ver a través.
    #[test]
    fn se_lee_y_es_redondo() {
        let (n, d) = (liso(20), liso(235));
        assert!(!n.claro && d.claro);
        for p in [&n, &d] {
            let medio = p.px[60 * 200 + 100];
            assert!(p.px[0] == 0 && medio >> 24 == 255);
            let v = medio & 255;
            assert!(if p.claro { v > 185 } else { v < 95 });
            // Multiplicado: ningún color pasa de su alfa.
            assert!(p.px.iter().all(|p| (p & 255) <= p >> 24 && (p >> 16 & 255) <= p >> 24));
        }
    }
}
