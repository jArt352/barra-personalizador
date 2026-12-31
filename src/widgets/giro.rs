//! Un widget inclinado: gira en el espacio alrededor de su centro y se ve en perspectiva.

use eframe::egui::{pos2, Pos2};

/// Lo que se puede inclinar hacia arriba o abajo, a los lados, y girar.
pub const TOPES: [f32; 3] = [45.0, 45.0, 60.0];

#[derive(Clone, PartialEq, Debug)]
pub struct Postura {
    /// Lo que ocupa en pantalla.
    pub tam: (i32, i32),
    ida: [f32; 9],
    vuelta: [f32; 9],
}

/// Cómo queda algo de ese tamaño con esos grados. Nada, si está de frente.
pub fn postura((w, h): (i32, i32), grados: [f32; 3]) -> Option<Postura> {
    if plano(&grados) {
        return None;
    }
    let (w, h) = (w as f32, h as f32);
    let [(sx, cx), (sy, cy), (sz, cz)] = grados.map(|g| g.to_radians().sin_cos());
    // Primero a los lados, luego arriba o abajo y al final el giro.
    let r = [[cz * cy - sz * sx * sy, -sz * cx], [sz * cy + cz * sx * sy, cz * cx], [-cx * sy, sx]];
    // Desde dónde se mira.
    let lejos = 1.9 * w.max(h);
    // Con el centro en el origen.
    let p = |x: f32, y: f32| {
        let q = lejos / (lejos + r[2][0] * x + r[2][1] * y);
        ((r[0][0] * x + r[0][1] * y) * q, (r[1][0] * x + r[1][1] * y) * q)
    };
    let v = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].map(|(a, b)| p(a * w, b * h));
    let de = v.iter().fold((f32::MAX, f32::MAX), |a, b| (a.0.min(b.0), a.1.min(b.1)));
    let a = v.iter().fold((f32::MIN, f32::MIN), |a, b| (a.0.max(b.0), a.1.max(b.1)));
    let tam = ((a.0 - de.0).ceil() as i32 + 2, (a.1 - de.1).ceil() as i32 + 2);
    let (ox, oy) = (1.0 - de.0, 1.0 - de.1);
    // La misma cuenta como matriz, contando desde las esquinas.
    let m = [r[0][0] * lejos + ox * r[2][0], r[0][1] * lejos + ox * r[2][1], ox * lejos, r[1][0] * lejos + oy * r[2][0], r[1][1] * lejos + oy * r[2][1], oy * lejos, r[2][0], r[2][1], lejos];
    let (a, b) = (w / 2.0, h / 2.0);
    let ida = [m[0], m[1], m[2] - m[0] * a - m[1] * b, m[3], m[4], m[5] - m[3] * a - m[4] * b, m[6], m[7], m[8] - m[6] * a - m[7] * b];
    Some(Postura { tam, ida, vuelta: del_reves(ida)? })
}

pub fn plano(g: &[f32; 3]) -> bool {
    g.iter().all(|g| g.abs() < 0.5)
}

fn del_reves(m: [f32; 9]) -> Option<[f32; 9]> {
    let m = m.map(|v| v as f64);
    let c = |a: usize, b: usize, c: usize, d: usize| m[a] * m[b] - m[c] * m[d];
    let v = [c(4, 8, 5, 7), c(2, 7, 1, 8), c(1, 5, 2, 4), c(5, 6, 3, 8), c(0, 8, 2, 6), c(2, 3, 0, 5), c(3, 7, 4, 6), c(1, 6, 0, 7), c(0, 4, 1, 3)];
    let det = m[0] * v[0] + m[1] * v[3] + m[2] * v[6];
    // Todo por igual no cambia nada, y así los números quedan a mano.
    (det.abs() > 1e-9).then(|| v.map(|n| (n / det * m[8]) as f32))
}

fn por(m: &[f32; 9], p: Pos2) -> Pos2 {
    let q = m[6] * p.x + m[7] * p.y + m[8];
    pos2((m[0] * p.x + m[1] * p.y + m[2]) / q, (m[3] * p.x + m[4] * p.y + m[5]) / q)
}

impl Postura {
    /// De lo dibujado, a la pantalla.
    pub fn afuera(&self, p: Pos2) -> Pos2 {
        por(&self.ida, p)
    }

    /// De la pantalla, a lo dibujado.
    pub fn adentro(&self, p: Pos2) -> Pos2 {
        por(&self.vuelta, p)
    }

    /// Lo que cae detrás de cada punto de algo de tamaño `dentro` y su margen `m`, para que al inclinarlo coincida con el fondo.
    /// `t`: el fondo, con el doble de margen.
    pub fn lo_de_detras(&self, t: &image::RgbImage, dentro: (i32, i32), m: i32) -> image::RgbImage {
        let en = |v: f32, n: u32| (v + 2.0 * m as f32).clamp(0.0, n as f32 - 1.0) as u32;
        image::RgbImage::from_fn((dentro.0 + 2 * m) as u32, (dentro.1 + 2 * m) as u32, |x, y| {
            let q = self.afuera(pos2(x as f32 - m as f32 + 0.5, y as f32 - m as f32 + 0.5));
            *t.get_pixel(en(q.x, t.width()), en(q.y, t.height()))
        })
    }

    pub fn para_la_lamina(&self) -> eframe::Giro {
        eframe::Giro { al_reves: self.vuelta, tam: self.tam }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ida_y_vuelta() {
        assert!(postura((300, 200), [0.0; 3]).is_none());
        for g in [[20.0, 0.0, 0.0], [0.0, -30.0, 0.0], [10.0, 25.0, -40.0], [45.0, 45.0, 60.0]] {
            let p = postura((300, 200), g).unwrap();
            for q in [pos2(0.0, 0.0), pos2(300.0, 0.0), pos2(300.0, 200.0), pos2(0.0, 200.0), pos2(77.0, 140.0)] {
                let f = p.afuera(q);
                assert!(f.x > 0.0 && f.y > 0.0 && f.x < p.tam.0 as f32 && f.y < p.tam.1 as f32, "{g:?} {f:?}");
                assert!(p.adentro(f).distance(q) < 0.1, "{g:?} {q:?}");
            }
        }
        // Hacia un lado, ese lado queda más lejos: se ve más bajo.
        let p = postura((300, 200), [0.0, -30.0, 0.0]).unwrap();
        let alto = |x: f32| p.afuera(pos2(x, 200.0)).y - p.afuera(pos2(x, 0.0)).y;
        assert!(alto(300.0) < alto(0.0));
    }
}
