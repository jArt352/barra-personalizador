//! Sustituto ligero de `eframe` para Windows.
//!
//! El `eframe` original dibuja con OpenGL, y solo cargar el controlador de la gráfica ocupa de 50 a 90 MB por
//! programa. Este dibuja con el procesador y repinta únicamente los trozos que cambian. Mantiene los mismos
//! nombres, así que el resto del programa no se entera.
//!
//! El manejo de las ventanas sigue el de eframe 0.31 (Emil Ernerfeldt, MIT o Apache-2.0).

mod giro;
mod lamina;
mod pintor;
mod ventana;

pub use egui;
pub use giro::Giro;
pub use lamina::{Lamina, Portapapeles, Salida, Taller};

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T = (), E = Error> = std::result::Result<T, E>;

/// Lo que se pasa a [`App::update`]. No lleva nada: existe para mantener la firma.
#[derive(Default)]
pub struct Frame(());

pub struct CreationContext {
    pub egui_ctx: egui::Context,
}

pub type AppCreator<'a> = Box<dyn 'a + FnOnce(&CreationContext) -> Result<Box<dyn 'a + App>>>;

pub trait App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut Frame);

    /// Color de fondo de la ventana, con el alfa ya multiplicado.
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.window_fill().to_normalized_gamma_f32()
    }
}

#[derive(Default)]
pub struct NativeOptions {
    pub viewport: egui::ViewportBuilder,
    pub centered: bool,
}

pub fn run_native(_nombre: &str, opciones: NativeOptions, crear: AppCreator<'_>) -> Result {
    ventana::correr(opciones, crear)
}

/// Si esa fuente se entiende. Con una que no, egui se para.
pub fn sirve(f: &egui::FontData) -> bool {
    ab_glyph::FontRef::try_from_slice_and_index(&f.font, f.index).is_ok()
}

/// El borde de ese texto, vuelta a vuelta, con la letra de tamaño uno. Nada, si a la fuente le falta alguna.
pub fn trazos(f: &egui::FontData, t: &str) -> Option<Vec<Vec<egui::Pos2>>> {
    use ab_glyph::{Font, OutlineCurve::*};
    let f = ab_glyph::FontRef::try_from_slice_and_index(&f.font, f.index).ok()?;
    let e = f.units_per_em()?;
    let (mut x, mut todas) = (0.0, vec![]);
    for c in t.chars() {
        let g = f.glyph_id(c);
        if g.0 == 0 {
            return None;
        }
        let mut v: Vec<egui::Pos2> = vec![];
        let en = |p: ab_glyph::Point| egui::pos2((x + p.x) / e, -p.y / e);
        for q in f.outline(g).map(|o| o.curves).unwrap_or_default() {
            let (de, a) = match q {
                Line(a, b) => (a, b),
                Quad(a, _, b) | Cubic(a, _, _, b) => (a, b),
            };
            // Donde acaba una vuelta empieza otra.
            if v.last().is_some_and(|u| u.distance(en(de)) > 1e-4) {
                todas.push(std::mem::take(&mut v));
            }
            if v.is_empty() {
                v.push(en(de));
            }
            const N: usize = 10;
            for i in 1..N {
                let (t, s) = (i as f32 / N as f32, 1.0 - i as f32 / N as f32);
                match q {
                    Line(..) => {}
                    Quad(a, b, c) => v.push((en(a).to_vec2() * s * s + en(b).to_vec2() * 2.0 * s * t + en(c).to_vec2() * t * t).to_pos2()),
                    Cubic(a, b, c, d) => v.push(
                        (en(a).to_vec2() * s * s * s + en(b).to_vec2() * 3.0 * s * s * t + en(c).to_vec2() * 3.0 * s * t * t + en(d).to_vec2() * t * t * t).to_pos2(),
                    ),
                }
            }
            v.push(en(a));
        }
        todas.push(v);
        x += f.h_advance_unscaled(g);
    }
    for v in &mut todas {
        // La última es la primera otra vez.
        if v.len() > 1 && v[0].distance(v[v.len() - 1]) < 1e-4 {
            v.pop();
        }
    }
    todas.retain(|v| v.len() > 2);
    Some(todas)
}

/// Abre una fuente sin copiarla: Windows lee del disco solo los trozos que se usan, y no cuentan como memoria propia.
pub fn fuente(ruta: &std::path::Path) -> Option<egui::FontData> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Memory::{CreateFileMappingW, MapViewOfFile, FILE_MAP_READ, PAGE_READONLY};
    // Cada archivo, una sola vez: al probar letras no se va llenando.
    static ABIERTAS: std::sync::Mutex<Vec<(std::path::PathBuf, &'static [u8])>> = std::sync::Mutex::new(vec![]);
    let mut abiertas = ABIERTAS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, d)) = abiertas.iter().find(|a| a.0 == ruta) {
        return Some(egui::FontData::from_static(d));
    }
    let f = std::fs::File::open(ruta).ok()?;
    let n = f.metadata().ok()?.len() as usize;
    if n == 0 {
        return None;
    }
    // SAFETY: la vista no se cierra nunca, así que sigue siendo válida toda la vida del programa.
    let datos: &'static [u8] = unsafe {
        let m = CreateFileMappingW(HANDLE(f.as_raw_handle()), None, PAGE_READONLY, 0, 0, None).ok()?;
        let v = MapViewOfFile(m, FILE_MAP_READ, 0, 0, 0);
        let _ = CloseHandle(m);
        if v.Value.is_null() {
            return None;
        }
        std::slice::from_raw_parts(v.Value as *const u8, n)
    };
    abiertas.push((ruta.into(), datos));
    Some(egui::FontData::from_static(datos))
}
