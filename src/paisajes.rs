//! Fondos de pantalla de Vorz: ilustraciones y dibujos que se calculan punto por punto. Todos salen al tamaño exacto de
//! la pantalla y con los colores que se les den.

type C = [f32; 3];

/// Del más oscuro al más claro.
pub type Paleta = [u32; 5];

/// De dónde sale el dibujo.
enum Arte {
    /// Dice el color de un punto: `x` va de 0 a la proporción de la pantalla, `y` de 0 (arriba) a 1.
    Punto(fn(f32, f32, f32, &[C; 5]) -> C),
    /// Una ilustración, en WebP, y otra vez en pequeño: para las muestras no hace falta abrir la grande.
    /// Las que tienen algo delante traen su silueta, en blanco sobre negro.
    Foto(&'static [u8], &'static [u8], Option<&'static [u8]>),
}

macro_rules! foto {
    ($n:literal) => {
        foto!(@ $n, None)
    };
    ($n:literal, figura) => {
        foto!(@ $n, Some(include_bytes!(concat!("../assets/fondos/", $n, "-silueta.webp"))))
    };
    (@ $n:literal, $s:expr) => {
        Arte::Foto(include_bytes!(concat!("../assets/fondos/", $n, ".webp")), include_bytes!(concat!("../assets/fondos/", $n, "-mini.webp")), $s)
    };
}

pub struct Paisaje {
    pub nombre: &'static str,
    /// Con lo que se guarda el archivo.
    pub clave: &'static str,
    pub suyos: Paleta,
    arte: Arte,
}

/// Fijos y no constantes: así las imágenes van una sola vez en el programa.
pub static TODOS: [Paisaje; 31] = [
    Paisaje { nombre: "Ayaymama", clave: "ayaymama", suyos: [0x291b39, 0x3f2a77, 0x563e8f, 0x91694b, 0xf5e1c2], arte: foto!("ayaymama", figura) },
    Paisaje { nombre: "Ballena", clave: "ballena", suyos: [0x05182f, 0x0c2e4c, 0x15576d, 0x309199, 0x5db9b6], arte: foto!("ballena", figura) },
    Paisaje { nombre: "Zorro", clave: "zorro", suyos: [0x091d47, 0x0d2657, 0x204988, 0x7b9bcb, 0xdaeafa], arte: foto!("zorro", figura) },
    Paisaje { nombre: "Globo", clave: "globo", suyos: [0x26070c, 0x83404f, 0xa45056, 0xd65f4c, 0xee7452], arte: foto!("globo", figura) },
    Paisaje { nombre: "Gato", clave: "gato", suyos: [0x18101e, 0x614c85, 0x624d86, 0x644f89, 0xfff7b7], arte: foto!("gato", figura) },
    Paisaje { nombre: "Lago", clave: "lago", suyos: [0x0c0910, 0x30224b, 0x47316f, 0x6a4b94, 0xeccaf2], arte: foto!("lago", figura) },
    Paisaje { nombre: "Ave de Vorz", clave: "ave", suyos: [0x07091b, 0x151a49, 0x3c3a96, 0x977de6, 0xf4ebf7], arte: foto!("ave", figura) },
    Paisaje { nombre: "Surfista", clave: "surfista", suyos: [0x040405, 0x0c0e1b, 0x1d3756, 0x5d9cbf, 0xcff9fe], arte: foto!("surfista", figura) },
    Paisaje { nombre: "Caballero", clave: "caballero", suyos: [0x010101, 0x030203, 0x15212e, 0x637f75, 0xc8f2d5], arte: foto!("caballero", figura) },
    Paisaje { nombre: "Flautista", clave: "flautista", suyos: [0x040509, 0x071525, 0x0a2d56, 0x16568d, 0xfbfaec], arte: foto!("flautista", figura) },
    Paisaje { nombre: "Acampada", clave: "acampada", suyos: [0x040508, 0x0d1924, 0x1f3145, 0x4c647b, 0xf9d092], arte: foto!("acampada") },
    Paisaje { nombre: "Casa del árbol", clave: "arbol", suyos: [0x1c1e15, 0x436871, 0x82b0ac, 0xcce4c2, 0xfefcec], arte: foto!("arbol", figura) },
    Paisaje { nombre: "Río", clave: "rio", suyos: [0x050806, 0x0f1914, 0x2d3d2b, 0xa7b57e, 0xfdfcd0], arte: foto!("rio") },
    Paisaje { nombre: "Cerezo", clave: "flores", suyos: [0x0e1014, 0x182034, 0x4b3e5c, 0xad728a, 0xfff5ec], arte: foto!("flores", figura) },
    Paisaje { nombre: "Velero", clave: "vela", suyos: [0x121e37, 0x1e2f51, 0x4b4c72, 0xe17f85, 0xfedfaf], arte: foto!("vela") },
    Paisaje { nombre: "Ciudad", clave: "torres", suyos: [0x0c0d1d, 0x181838, 0x2d2b59, 0x604e8c, 0xdfc1bd], arte: foto!("torres", figura) },
    Paisaje { nombre: "Valle", clave: "valle", suyos: [0x0a1118, 0x2b3948, 0x5e728b, 0xafaeb2, 0xf9eada], arte: foto!("valle") },
    Paisaje { nombre: "Santuario", clave: "santuario", suyos: [0x080506, 0x331c1e, 0x5d3135, 0xa75555, 0xf3c489], arte: foto!("santuario", figura) },
    Paisaje { nombre: "Neón", clave: "neon", suyos: [0x0a0b16, 0x283463, 0x7c4195, 0xf56281, 0xfffee5], arte: foto!("neon", figura) },
    Paisaje { nombre: "Nubes", clave: "nubes", suyos: [0x08090f, 0x2e467b, 0x62629e, 0xf49dc0, 0xffe0db], arte: foto!("nubes", figura) },
    Paisaje { nombre: "Isla", clave: "isla", suyos: [0x12191c, 0x3c6492, 0x6b93b8, 0xc4d1e2, 0xfef4c7], arte: foto!("isla", figura) },
    Paisaje { nombre: "Aurora", clave: "boreal", suyos: [0x080e1a, 0x102440, 0x1c4368, 0x32818d, 0xb2fcac], arte: foto!("boreal") },
    Paisaje { nombre: "Montaña", clave: "montana", suyos: [0x0f151a, 0x3f5775, 0x738195, 0xb5b3b7, 0xf8e6c0], arte: foto!("montana", figura) },
    Paisaje { nombre: "Dunas", clave: "desierto", suyos: [0x250f0f, 0x3b1919, 0x964438, 0xf1824a, 0xffeeac], arte: foto!("desierto", figura) },
    Paisaje { nombre: "Pliegues", clave: "pliegues", suyos: [0x0b0a24, 0x2a1f8f, 0x5a4bf0, 0xc060ff, 0xffd0f4], arte: Arte::Punto(pliegues) },
    Paisaje { nombre: "Esferas", clave: "esferas", suyos: [0x10141f, 0x27406b, 0x3f8cff, 0xff7a59, 0xffe3cf], arte: Arte::Punto(esferas) },
    Paisaje { nombre: "Relieve", clave: "relieve", suyos: [0x0d1512, 0x17352b, 0x2c8f6a, 0xa7d676, 0xf2f7d5], arte: Arte::Punto(relieve) },
    Paisaje { nombre: "Horizonte", clave: "horizonte", suyos: [0x0b0420, 0x3a0f63, 0xff3f8e, 0xff9a4d, 0xffe57a], arte: Arte::Punto(horizonte) },
    Paisaje { nombre: "Píxeles", clave: "pixeles", suyos: [0x1a1440, 0x4b2a7a, 0xc2477f, 0xf58a5b, 0xffe08a], arte: Arte::Punto(pixeles) },
    Paisaje { nombre: "Nebulosa", clave: "nebulosa", suyos: [0x04050f, 0x1d1550, 0x8a2fb0, 0x2fa8d8, 0xffe6f2], arte: Arte::Punto(nebulosa) },
    Paisaje { nombre: "Papel", clave: "papel", suyos: [0x1f3a5f, 0x3f7cac, 0x95c8d8, 0xf3c9a5, 0xfdf3e3], arte: Arte::Punto(papel) },
];

impl Paisaje {
    /// Los puntos, en rojo, verde y azul. `fino`: con los bordes suavizados, que cuesta cuatro veces más.
    pub fn dibujar(&self, ancho: u32, alto: u32, colores: &Paleta, fino: bool) -> Vec<u8> {
        let (w, h) = (ancho.max(1) as usize, alto.max(1) as usize);
        let c = colores.map(lineal);
        let punto = match self.arte {
            Arte::Punto(p) => p,
            Arte::Foto(f, mini, _) => return ilustracion(if ancho <= 640 && alto <= 360 { mini } else { f }, (ancho.max(1), alto.max(1)), (*colores != self.suyos).then_some(&c)),
        };
        let mut px = vec![0u8; w * h * 3];
        let hilos = std::thread::available_parallelism().map_or(2, |n| n.get()).div_ceil(2);
        let (filas, asp) = (h.div_ceil(hilos), w as f32 / h as f32);
        std::thread::scope(|s| {
            for (n, trozo) in px.chunks_mut(filas * w * 3).enumerate() {
                let c = &c;
                s.spawn(move || {
                    for (i, p) in trozo.chunks_mut(3).enumerate() {
                        let (x, y) = ((i % w) as f32, (n * filas + i / w) as f32);
                        let en = |dx: f32, dy: f32| punto((x + dx) / h as f32, (y + dy) / h as f32, asp, c);
                        let q = if fino {
                            let v = [en(0.125, 0.375), en(0.625, 0.125), en(0.375, 0.875), en(0.875, 0.625)];
                            std::array::from_fn(|k| v.iter().map(|v| v[k]).sum::<f32>() / 4.0)
                        } else {
                            en(0.5, 0.5)
                        };
                        // Un grano que no se ve y que evita las bandas en los degradados.
                        let g = (azar(x as i32, y as i32) - 0.5) * 1.6;
                        for k in 0..3 {
                            p[k] = (q[k].clamp(0.0, 1.0).sqrt() * 255.0 + g).round().clamp(0.0, 255.0) as u8;
                        }
                    }
                });
            }
        });
        px
    }
}

impl Paisaje {
    /// Es una ilustración, y no trae la suya.
    pub fn sin_silueta(&self) -> bool {
        matches!(self.arte, Arte::Foto(_, _, None))
    }

    /// Lo que mide la ilustración. Los que se dibujan aquí no tienen medida propia.
    pub fn medidas(&self) -> Option<(u32, u32)> {
        let Arte::Foto(f, ..) = self.arte else { return None };
        image::ImageReader::with_format(std::io::Cursor::new(f), image::ImageFormat::WebP).into_dimensions().ok()
    }

    /// Lo que queda delante, si hay algo: el reloj puede ir detrás.
    pub fn silueta(&self) -> Option<Silueta> {
        let Arte::Foto(_, _, Some(f)) = self.arte else { return None };
        image::load_from_memory_with_format(f, image::ImageFormat::WebP).ok().map(|i| Silueta(i.into_luma8(), 0.5, false))
    }
}

/// Lo que tapa, en blanco; qué parte de lo que sobra a lo alto se corta por arriba, y si el borde ya es el definitivo.
pub struct Silueta(image::GrayImage, f32, bool);

impl Silueta {
    /// La de una imagen que coloca Windows: a lo alto no la centra, corta un tercio por arriba y dos por abajo.
    pub fn de(i: image::GrayImage) -> Self {
        Silueta(i, 1.0 / 3.0, false)
    }

    /// Una corregida con el pincel: tapa justo lo que se pintó.
    pub fn a_mano(i: image::GrayImage, corte: f32) -> Self {
        Silueta(i, corte, true)
    }

    /// Dónde queda mejor detrás de la figura algo de ese tamaño, sin salirse de `libre`: tapado un cuarto, por abajo y no
    /// por arriba, y con la figura hacia el medio. Encima de lo que haya en `estorba`, solo si no queda otro.
    pub fn mejor_sitio(&self, (ancho, alto): (i32, i32), libre: (i32, i32, i32, i32), (w, h): (i32, i32), aire: i32, estorba: &[(i32, i32, i32, i32)]) -> Option<(i32, i32)> {
        // En cuadros de ocho puntos, y sumados desde la esquina: cada sitio se mira con cuatro restas.
        const C: i32 = 8;
        let (a, b) = (ancho / C, alto / C);
        let m = self.trozo((a, b), (0, 0), (a, b))?;
        let l = a as usize + 1;
        // Lo tapado, y lo mismo por su distancia a la izquierda.
        let mut s = vec![(0f64, 0f64); l * (b as usize + 1)];
        for y in 0..b as usize {
            let mut fila = (0.0, 0.0);
            for x in 0..a as usize {
                let v = m[y * a as usize + x] as f64 / 255.0;
                fila = (fila.0 + v, fila.1 + v * x as f64);
                let q = s[y * l + x + 1];
                s[(y + 1) * l + x + 1] = (q.0 + fila.0, q.1 + fila.1);
            }
        }
        let suma = |x0: i32, y0: i32, x1: i32, y1: i32| {
            let en = |x: i32, y: i32| s[(y / C).clamp(0, b) as usize * l + (x / C).clamp(0, a) as usize];
            let (p, q, r, t) = (en(x1, y1), en(x0, y1), en(x1, y0), en(x0, y0));
            (p.0 - q.0 - r.0 + t.0, p.1 - q.1 - r.1 + t.1)
        };
        let cuadros = |w: i32, h: i32| (w as f64 / C as f64) * (h as f64 / C as f64);
        let (mut mejor, mut nota) = (None, (true, f64::MAX));
        for y in (libre.1 + aire..=libre.3 - aire - h).step_by(C as usize) {
            for x in (libre.0 + aire..=libre.2 - aire - w).step_by(C as usize) {
                let (hay, por_x) = suma(x, y, x + w, y + h);
                let parte = hay / cuadros(w, h);
                if !(0.03..0.42).contains(&parte) {
                    continue;
                }
                let arriba = suma(x, y, x + w, y + h / 4).0 / cuadros(w, h / 4);
                let lejos = (por_x / hay * C as f64 - (x + w / 2) as f64).abs() / w as f64;
                let pisa = estorba.iter().any(|q| x < q.2 && q.0 < x + w && y < q.3 && q.1 < y + h);
                let n = (pisa, (parte - 0.24).abs() * 2.0 + arriba * 2.5 + lejos * 0.8);
                if n < nota {
                    (mejor, nota) = (Some((x, y)), n);
                }
            }
        }
        mejor
    }

    /// La parte que cae en ese trozo de una pantalla de `ancho` por `alto`, recortada como la ilustración. Nada, si ahí no
    /// hay figura.
    pub fn trozo(&self, (ancho, alto): (i32, i32), (x, y): (i32, i32), (w, h): (i32, i32)) -> Option<Vec<u8>> {
        let (a, b) = (self.0.width() as i32, self.0.height() as i32);
        let e = (ancho as f32 / a as f32).max(alto as f32 / b as f32);
        // Cada punto, con los cuatro que tiene alrededor.
        let eje = |n: i32, de: i32, total: i32, suyo: i32, antes: f32| -> Vec<(usize, usize, u32)> {
            (0..n)
                .map(|i| {
                    let v = ((de + i) as f32 + 0.5 + (suyo as f32 * e - total as f32) * antes) / e - 0.5;
                    let v = v.clamp(0.0, (suyo - 1) as f32);
                    (v as usize, (v as usize + 1).min(suyo as usize - 1), (v.fract() * 256.0) as u32)
                })
                .collect()
        };
        let (xs, ys, px) = (eje(w, x, ancho, a, 0.5), eje(h, y, alto, b, self.1), self.0.as_raw());
        let mut v = Vec::with_capacity((w.max(0) * h.max(0)) as usize);
        for (y0, y1, fy) in ys {
            let (f0, f1) = (&px[y0 * a as usize..][..a as usize], &px[y1 * a as usize..][..a as usize]);
            for (x0, x1, fx) in &xs {
                let en = |f: &[u8]| f[*x0] as u32 * (256 - fx) + f[*x1] as u32 * fx;
                v.push(((en(f0) * (256 - fy) + en(f1) * fy) >> 16) as u8);
            }
        }
        // El borde, más justo: si no, alrededor de la figura se ve un hilo del fondo.
        if !self.2 {
            v.iter_mut().for_each(|m| *m = ((*m as i32 - 60) * 255 / 160).clamp(0, 255) as u8);
        }
        v.iter().any(|m| *m > 0).then_some(v)
    }
}

/// La ilustración, recortada a la forma de la pantalla. Con otros colores se tiñe: lo oscuro toma los oscuros y lo claro,
/// los claros, y queda algo de los suyos para que no parezca de una sola tinta.
fn ilustracion(f: &[u8], (ancho, alto): (u32, u32), colores: Option<&[C; 5]>) -> Vec<u8> {
    let Ok(i) = image::load_from_memory_with_format(f, image::ImageFormat::WebP) else { return vec![0; (ancho * alto * 3) as usize] };
    let mut px = i.resize_to_fill(ancho, alto, image::imageops::FilterType::CatmullRom).into_rgb8().into_raw();
    if let Some(c) = colores {
        let tinta: Vec<C> = (0..256).map(|l| rampa(c, l as f32 / 255.0).map(|v| v.sqrt() * 255.0)).collect();
        for p in px.chunks_mut(3) {
            let l = (p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29) >> 8;
            for (v, t) in p.iter_mut().zip(tinta[l as usize]) {
                *v = (*v as f32 * 0.2 + t * 0.8).round() as u8;
            }
        }
    }
    px
}

// ---------------------------------------------------------------- con qué se dibujan

fn lineal(c: u32) -> C {
    [c >> 16, c >> 8, c].map(|v| ((v & 255) as f32 / 255.0).powi(2))
}

fn mezcla(a: C, b: C, t: f32) -> C {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

fn suma(a: C, b: C, t: f32) -> C {
    std::array::from_fn(|k| a[k] + b[k] * t)
}

fn por(a: C, t: f32) -> C {
    a.map(|v| v * t)
}

fn paso(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Un degradado por toda la paleta.
fn rampa(c: &[C; 5], t: f32) -> C {
    let t = t.clamp(0.0, 1.0) * 4.0;
    let i = (t as usize).min(3);
    mezcla(c[i], c[i + 1], t - i as f32)
}

fn azar(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
}

fn ruido(x: f32, y: f32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let suave = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (u, v, i, j) = (suave(x - i), suave(y - j), i as i32, j as i32);
    let fila = |j| azar(i, j) + (azar(i + 1, j) - azar(i, j)) * u;
    let (a, b) = (fila(j), fila(j + 1));
    a + (b - a) * v
}

/// Ruido en varias escalas, entre 0 y 1.
fn nubes(mut x: f32, mut y: f32, veces: u32) -> f32 {
    let (mut s, mut a, mut t) = (0.0, 0.5, 0.0);
    for _ in 0..veces {
        s += a * ruido(x, y);
        t += a;
        a *= 0.5;
        // Girado, para que no se note la cuadrícula.
        (x, y) = (1.62 * x + 1.18 * y + 17.3, 1.62 * y - 1.18 * x + 9.1);
    }
    s / t
}

/// Estrellas repartidas en celdas de ese lado.
fn estrellas(x: f32, y: f32, lado: f32, cuantas: f32) -> f32 {
    let (cx, cy) = ((x / lado).floor(), (y / lado).floor());
    let (i, j) = (cx as i32, cy as i32);
    if azar(i, j) > cuantas {
        return 0.0;
    }
    let (px, py) = ((cx + 0.2 + 0.6 * azar(i + 91, j)) * lado, (cy + 0.2 + 0.6 * azar(i, j + 57)) * lado);
    let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
    let r = 0.0006 + 0.0012 * azar(i + 7, j + 3).powi(4);
    (1.0 - paso(r * 0.4, r * 1.6, d)) * (0.35 + 0.65 * azar(i + 31, j + 13))
}

fn lejos(x: f32, y: f32, a: f32, b: f32) -> f32 {
    ((x - a).powi(2) + (y - b).powi(2)).sqrt()
}

// ---------------------------------------------------------------- los paisajes

fn pliegues(x: f32, y: f32, asp: f32, c: &[C; 5]) -> C {
    let (u, v) = ((x - asp / 2.0) * 0.86 + (y - 0.5) * 0.5, (y - 0.5) * 0.86 - (x - asp / 2.0) * 0.5);
    let mut r = mezcla(c[0], c[1], 0.35 * (1.0 - lejos(x, y, asp * 0.55, 0.45)));
    for i in -4..19 {
        let n = i as f32;
        let t = n / 14.0;
        // Cada cinta nace casi en el mismo punto y se abre en abanico.
        let abre = 0.055 + 0.075 * paso(-1.1, 1.0, u) + 0.02 * (u * 2.0).sin();
        let borde = (n - 6.0) * abre + 0.16 * (u * 2.3 + 0.7 + n * 0.10).sin() + 0.05 * (u * 4.6 + n * 0.22).sin();
        let d = v - borde;
        if d > 0.0 {
            let tono = rampa(c, 0.18 + 0.72 * paso(0.0, 1.0, t * 0.75 + 0.30 * (u * 1.7 + n * 0.35).sin() * 0.5 + 0.12));
            let brillo = (-d / 0.010).exp() * 0.55 + (-d / 0.075).exp() * 0.75;
            let sombra = 0.10 + 0.55 * (1.0 - paso(0.0, abre * 1.9, d));
            r = suma(por(tono, sombra), mezcla(tono, c[4], 0.35), brillo * 0.42);
        } else {
            // La cinta de encima oscurece un poco lo que tapa.
            r = por(r, 1.0 - 0.5 * (d / 0.030).exp());
        }
    }
    let orilla = paso(0.55, 1.25, lejos(x / asp, y, 0.5, 0.5) * 1.35);
    mezcla(r, c[0], orilla * 0.8)
}

fn horizonte(x: f32, y: f32, asp: f32, c: &[C; 5]) -> C {
    let (cx, linea) = (asp / 2.0, 0.62);
    if y < linea {
        let mut r = mezcla(mezcla(c[0], c[1], paso(0.0, 0.42, y)), c[2], paso(0.34, 0.66, y) * 0.75);
        r = suma(r, c[4], estrellas(x, y, 0.035, 0.45) * (1.0 - paso(0.15, 0.45, y)));
        let (sy, radio) = (0.415, 0.215);
        let d = lejos(x, y, cx, sy);
        r = suma(r, c[2], 0.55 * (-(d - radio).max(0.0) * 9.0).exp());
        if d < radio {
            // Las rendijas del sol, más anchas cuanto más abajo.
            let q = (y - sy + 0.03) / 0.036;
            let rendija = if q > 0.0 && q.fract() < 0.10 + 0.075 * q.floor() { 1.0 } else { 0.0 };
            let sol = mezcla(c[4], c[2], paso(sy - radio, sy + radio * 0.9, y));
            r = mezcla(sol, r, rendija * 0.92);
        }
        let lado = ((x - cx).abs() / cx).powf(1.3);
        let sierra = linea - 0.17 * lado * (0.35 + 1.0 * (1.0 - (2.0 * nubes(x * 3.4, 6.0, 3) - 1.0).abs())) + 0.012;
        if y > sierra {
            let filo = (-(y - sierra) / 0.0035).exp();
            r = suma(mezcla(por(c[0], 0.7), c[1], 0.35 * paso(sierra, linea, y)), c[3], filo * 0.55);
        }
        return r;
    }
    let z = 0.085 / (y - linea + 0.004);
    let u = (x - cx) * z * 9.0;
    let fondo = mezcla(mezcla(c[2], c[1], paso(linea, linea + 0.10, y)), c[0], paso(linea + 0.03, 0.98, y));
    let raya = |v: f32, ancho: f32| {
        let d = (v - v.round()).abs();
        (1.0 - paso(ancho * 0.5, ancho, d)) + 0.45 * (-d / (ancho * 3.2)).exp()
    };
    let (gx, gz) = ((0.0022 * z * 9.0).min(0.45), (0.0026 * z * z * 9.0 / 0.085 * 0.16).clamp(0.008, 0.45));
    let red = raya(u, gx).max(raya(z * 1.5, gz)) * (1.0 - paso(1.2, 8.0, z));
    let brillo = 0.35 * (-((x - cx) / 0.24).powi(2)).exp() * (1.0 - paso(linea, linea + 0.3, y));
    suma(suma(por(fondo, 0.55), mezcla(c[2], c[3], 0.25), red * 0.85), c[3], brillo)
}

fn esferas(x: f32, y: f32, asp: f32, c: &[C; 5]) -> C {
    // Dónde, tamaño y los dos colores de cada una, de atrás adelante.
    const B: [(f32, f32, f32, usize, usize); 7] =
        [(0.20, 0.20, 0.10, 2, 1), (0.86, 0.78, 0.13, 3, 2), (0.60, 0.40, 0.27, 2, 1), (0.36, 0.70, 0.20, 3, 1), (0.80, 0.22, 0.075, 4, 3), (0.48, 0.82, 0.055, 4, 2), (0.11, 0.62, 0.05, 3, 2)];
    let mut r = mezcla(mezcla(c[1], c[0], paso(0.0, 0.9, lejos(x / asp, y, 0.62, 0.35))), c[0], 0.35);
    r = mezcla(r, c[2], 0.10 * (1.0 - paso(0.0, 0.5, lejos(x / asp, y, 0.2, 0.9))));
    for (n, (bx, by, radio, a, b)) in B.into_iter().enumerate() {
        let (px, py) = ((x - bx * asp) / radio, (y - by) / radio);
        // Su sombra, abajo a la derecha.
        r = por(r, 1.0 - 0.45 * (1.0 - paso(0.55, 1.65, lejos(px, py, 0.22, 0.34))));
        let d = px * px + py * py;
        if d < 1.0 {
            let z = (1.0 - d).sqrt();
            let luz = (px * -0.50 + py * -0.62 + z * 0.60).max(0.0);
            let borde = (1.0 - z).powi(3);
            let mut e = mezcla(por(mezcla(c[b], c[0], 0.55), 0.8), c[a], luz.powf(0.9));
            e = mezcla(e, c[4], 0.55 * paso(0.72, 1.0, luz));
            e = suma(e, c[(n + 2) % 3 + 1], borde * 0.45 * (px * 0.6 + py * 0.8).clamp(0.0, 1.0));
            r = suma(e, [1.0; 3], 0.55 * luz.powi(60));
        }
    }
    r
}

fn relieve(x: f32, y: f32, _: f32, c: &[C; 5]) -> C {
    let alto = |x: f32, y: f32| nubes(x * 1.35 + 0.35 * nubes(x * 2.0, y * 2.0, 2) + 5.0, y * 1.35 + 2.0, 3);
    let v = alto(x, y);
    let e = 0.0012;
    let (gx, gy) = ((alto(x + e, y) - v) / e, (alto(x, y + e) - v) / e);
    let pendiente = (gx * gx + gy * gy).sqrt().max(0.05);
    let t = ((v - 0.22) / 0.56).clamp(0.0, 1.0);
    let base = mezcla(mezcla(c[0], c[1], paso(0.05, 0.55, t)), c[2], 0.42 * paso(0.5, 1.0, t));
    let base = por(base, 1.0 + 0.30 * ((-gx - gy) / 1.6).clamp(-1.0, 1.0));
    let raya = |cada: f32, ancho: f32| {
        let q = v / cada;
        let d = (q - q.round()).abs() * cada / pendiente;
        1.0 - paso(ancho * 0.45, ancho, d)
    };
    let tinta = mezcla(c[2], c[4], paso(0.25, 0.95, t));
    mezcla(mezcla(base, tinta, 0.42 * raya(0.016, 0.0013)), mezcla(tinta, c[3], 0.5), 0.85 * raya(0.08, 0.0021))
}

fn pixeles(x: f32, y: f32, asp: f32, c: &[C; 5]) -> C {
    const N: f32 = 135.0;
    const TRAMA: [[f32; 4]; 4] = [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];
    let (i, j) = ((x * N).floor(), (y * N).floor());
    let (x, y, ancho) = ((i + 0.5) / N, (j + 0.5) / N, (asp * N).floor());
    let trama = (TRAMA[(j as i32).rem_euclid(4) as usize][(i as i32).rem_euclid(4) as usize] + 0.5) / 16.0;
    // Doce tonos y nada más; entre uno y otro, la trama.
    let tono = |t: f32| rampa(c, ((t * 11.0 + trama).floor() / 11.0).clamp(0.0, 1.0));
    let agua = 0.70;
    let cielo = |x: f32, y: f32| {
        let (sx, sy) = ((ancho * 0.64).floor() / N, 0.50);
        let d = lejos(x, y, sx, sy);
        if d < 0.105 {
            return c[4];
        }
        if d < 0.125 {
            return mezcla(c[3], c[4], 0.45);
        }
        if y < 0.36 && azar((x * N) as i32, (y * N) as i32) > 0.9965 {
            return c[4];
        }
        for k in 0..4 {
            let n = k as f32;
            let base = 0.17 + 0.085 * n;
            let bulto = (nubes(x * (2.4 - 0.2 * n) + n * 13.0, n * 4.0, 4) - 0.50) * (0.13 + 0.05 * n);
            if bulto > 0.0 && y < base && y > base - bulto {
                return rampa(c, 0.36 + 0.13 * n + if y < base - bulto + 0.016 { 0.17 } else { 0.0 });
            }
        }
        tono(0.12 + 0.72 * (y / agua).powf(1.25))
    };
    if y < agua {
        for k in (0..3).rev() {
            let n = k as f32;
            let l = agua + 0.045 - 0.050 * n - (0.13 + 0.05 * n) * nubes(x * (3.4 - 0.6 * n) + 4.0 + n * 6.0, n * 2.0, 4);
            if y > l {
                let pino = k == 0 && y < l + 0.022 && azar((x * N) as i32, 3) > 0.5;
                return if pino { por(c[0], 0.7) } else { mezcla(por(c[0], 0.8), mezcla(c[1], c[2], 0.30 * n), 0.10 + 0.40 * n) };
            }
        }
        return cielo(x, y);
    }
    let fila = ((y - agua) * N).floor();
    let mueve = ((azar(fila as i32, 5) - 0.5) * (2.0 + fila * 0.22)).round() / N;
    let r = mezcla(cielo(x + mueve, agua - 0.03 - (y - agua) * 1.25), c[0], 0.34 + 0.5 * paso(agua, 1.05, y));
    if azar((i / 5.0) as i32, fila as i32 * 3) > 0.975 { mezcla(r, c[3], 0.45) } else { r }
}

fn nebulosa(x: f32, y: f32, asp: f32, c: &[C; 5]) -> C {
    let (a, b) = (nubes(x * 1.5 + 3.0, y * 1.5, 4), nubes(x * 1.5 + 9.0, y * 1.5 + 4.0, 4));
    let v = nubes(x * 1.8 + 2.4 * a, y * 1.8 + 2.4 * b, 6);
    let banda = (-((y - 0.5 - (x / asp - 0.5) * -0.45 + 0.35 * (a - 0.5)) / 0.36).powi(2)).exp();
    let gas = paso(0.34, 0.80, v) * banda;
    let mut r = mezcla(c[0], c[1], 0.55 * banda + 0.15 * a);
    r = suma(r, mezcla(c[2], c[3], paso(0.38, 0.62, b)), gas * 1.15);
    r = suma(r, c[4], paso(0.60, 0.92, v) * banda * 0.75);
    // Polvo oscuro por delante.
    let polvo = paso(0.52, 0.72, nubes(x * 3.0 + 1.5 * b + 20.0, y * 3.0 + 1.5 * a, 5));
    r = por(r, 1.0 - 0.72 * polvo * banda);
    let e = estrellas(x, y, 0.017, 0.40) * 0.6 + estrellas(x + 5.0, y + 3.0, 0.05, 0.5);
    r = suma(r, mezcla(c[4], [1.0; 3], 0.5), e * (1.0 - 0.6 * polvo * banda));
    // Unas pocas grandes, con su destello.
    for (sx, sy, s) in [(0.22, 0.30, 1.0), (0.71, 0.62, 0.8), (0.84, 0.18, 0.6), (0.43, 0.80, 0.5)] {
        let (dx, dy) = ((x - sx * asp).abs(), (y - sy).abs());
        let d = (dx * dx + dy * dy).sqrt();
        let cruz = (-dx / 0.0009).exp() * (-dy / (0.016 * s)).exp() + (-dy / 0.0009).exp() * (-dx / (0.016 * s)).exp();
        r = suma(r, c[4], s * ((-d / 0.0030).exp() * 1.6 + 0.16 * (-d / 0.022).exp() + cruz * 0.9));
    }
    r
}

fn papel(x: f32, y: f32, asp: f32, c: &[C; 5]) -> C {
    let hoja = |i: i32, x: f32, y: f32| {
        // Lo que falta para el borde de esa hoja: dentro del hueco, negativo.
        let n = i as f32;
        let (dx, dy) = ((x - asp * 0.56) / 1.30, y - 0.47);
        let a = dy.atan2(dx);
        let r = 0.80 - 0.115 * n;
        let onda = 0.055 * (a * 3.0 + n * 0.9).sin() + 0.035 * (a * 5.0 - n * 1.7).sin() + 0.018 * (a * 8.0 + n * 2.3).cos();
        (dx * dx + dy * dy).sqrt() - r - onda * (1.0 - 0.09 * n)
    };
    let grano = 1.0 + 0.045 * (ruido(x * 420.0, y * 420.0) - 0.5);
    for i in 0..7 {
        let d = hoja(i, x, y);
        if d > 0.0 {
            let base = rampa(c, 1.0 - i as f32 / 7.0);
            let filo = 0.10 * (-d / 0.0035).exp();
            return por(mezcla(base, [1.0; 3], filo), grano * sombra_de(i, x, y, &hoja));
        }
    }
    por(rampa(c, 0.0), grano * sombra_de(7, x, y, &hoja))
}

/// La sombra que echa sobre una hoja la que tiene encima.
fn sombra_de(i: i32, x: f32, y: f32, hoja: &dyn Fn(i32, f32, f32) -> f32) -> f32 {
    if i == 0 {
        return 1.0;
    }
    let d = -hoja(i - 1, x - 0.010, y - 0.018);
    1.0 - 0.50 * (-d.max(0.0) / 0.026).exp()
}
