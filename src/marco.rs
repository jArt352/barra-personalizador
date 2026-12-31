//! Marco de la pantalla: un borde fino del color de los paneles, con las esquinas redondeadas por dentro.
//!
//! Son cuatro tiras que dejan pasar el ratón. Se dibujan una vez y Windows las mantiene: mientras nada cambie, no
//! hacen ningún trabajo.

use crate::ambiente::Lienzo;
use eframe::egui::Color32;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Izquierda, arriba, derecha y abajo, en píxeles.
type Caja = (i32, i32, i32, i32);

#[derive(Clone, Copy, PartialEq)]
pub struct Puesto {
    pub fuera: Caja,
    pub dentro: Caja,
    pub radio: i32,
    pub color: Color32,
    /// Una raya por el lado de dentro: su color y lo que mide.
    pub filo: Option<(Color32, i32)>,
}

#[derive(Default)]
pub struct Marco {
    tiras: Vec<isize>,
    puesto: Option<Puesto>,
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, m, w, l)
}

unsafe fn crear() -> Option<isize> {
    let instancia = GetModuleHandleW(None).ok()?;
    let clase = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instancia.into(), lpszClassName: w!("PersonalizadorMarco"), ..Default::default() };
    RegisterClassW(&clase);
    let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
    let h = CreateWindowExW(ex, w!("PersonalizadorMarco"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None);
    h.ok().map(|h| h.0 as isize)
}

/// Distancia al hueco de dentro: negativa si está en él.
fn lejos(p: &Puesto, x: i32, y: i32) -> f32 {
    let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
    let (a, b, c, d) = (p.dentro.0 as f32, p.dentro.1 as f32, p.dentro.2 as f32, p.dentro.3 as f32);
    let r = p.radio as f32;
    let (qx, qy) = ((x - (a + c) / 2.0).abs() - (c - a) / 2.0 + r, (y - (b + d) / 2.0).abs() - (d - b) / 2.0 + r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

/// Cuánto cubre el marco este píxel, de 0 a 1.
fn cubre(p: &Puesto, x: i32, y: i32) -> f32 {
    (lejos(p, x, y) + 0.5).clamp(0.0, 1.0)
}

/// El color del píxel, con el filo.
fn pixel(p: &Puesto, x: i32, y: i32) -> Color32 {
    let v = cubre(p, x, y);
    let marco = p.color.gamma_multiply(v);
    let Some((tono, ancho)) = p.filo else { return marco };
    // Lo que queda del filo por fuera del marco.
    let f = (lejos(p, x, y) + 0.5 + ancho as f32).clamp(0.0, 1.0) - v;
    if f <= 0.0 {
        return marco;
    }
    let f = tono.gamma_multiply(f);
    Color32::from_rgba_premultiplied(marco.r().saturating_add(f.r()), marco.g().saturating_add(f.g()), marco.b().saturating_add(f.b()), marco.a().saturating_add(f.a()))
}

/// Las tiras de arriba y abajo llevan las esquinas; las de los lados, solo el resto. Alguna puede quedar vacía.
fn repartir(p: &Puesto) -> [Caja; 4] {
    let (f, d, r, m) = (p.fuera, p.dentro, p.radio, p.filo.map_or(0, |f| f.1));
    [
        (f.0, f.1, f.2, d.1 + r),
        (f.0, d.3 - r, f.2, f.3),
        (f.0, d.1 + r, d.0 + m, d.3 - r),
        (d.2 - m, d.1 + r, f.2, d.3 - r),
    ]
}

impl Marco {
    /// Lo que asoma ahora mismo junto al borde de la pantalla.
    pub fn grosor(&self) -> i32 {
        self.puesto.map_or(0, |p| (p.dentro.0 - p.fuera.0).max(p.fuera.2 - p.dentro.2))
    }

    /// `None` lo quita. `debajo_de`: la ventana de la barra, que queda por encima.
    pub fn poner(&mut self, p: Option<Puesto>, debajo_de: HWND) {
        if self.puesto == p {
            return;
        }
        self.puesto = p;
        let Some(p) = p else {
            self.quitar();
            return;
        };
        unsafe {
            while self.tiras.len() < 4 {
                let Some(h) = crear() else { return };
                self.tiras.push(h);
            }
            for (h, c) in self.tiras.iter().zip(repartir(&p)) {
                let h = HWND(*h as *mut _);
                let (w, al) = (c.2 - c.0, c.3 - c.1);
                if w <= 0 || al <= 0 {
                    let _ = ShowWindow(h, SW_HIDE);
                    continue;
                }
                let Some(mut l) = Lienzo::nuevo(w, al) else { continue };
                for (i, px) in l.pixeles().iter_mut().enumerate() {
                    let v = pixel(&p, c.0 + i as i32 % w, c.1 + i as i32 / w);
                    *px = (v.a() as u32) << 24 | (v.r() as u32) << 16 | (v.g() as u32) << 8 | v.b() as u32;
                }
                l.entregar(h, c.0, c.1);
                let _ = SetWindowPos(h, Some(debajo_de), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
    }

    pub fn quitar(&mut self) {
        self.puesto = None;
        for h in self.tiras.drain(..) {
            unsafe {
                let _ = DestroyWindow(HWND(h as *mut _));
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_cubre_el_borde() {
        let p = Puesto { fuera: (0, 0, 1000, 600), dentro: (8, 8, 992, 592), radio: 20, color: Color32::BLACK, filo: None };
        for (x, y, v) in [(0, 300, 1.0), (7, 300, 1.0), (8, 300, 0.0), (500, 300, 0.0), (991, 300, 0.0), (992, 300, 1.0), (9, 9, 1.0), (28, 9, 0.0)] {
            assert_eq!(cubre(&p, x, y), v, "{x},{y}");
        }
        // Las tiras no se pisan y no dejan nada sin tapar.
        let t = repartir(&p);
        for y in 0..600 {
            for x in (0..1000).step_by(3) {
                let en = t.iter().filter(|c| x >= c.0 && x < c.2 && y >= c.1 && y < c.3).count();
                assert!(en <= 1 && (en == 1 || cubre(&p, x, y) == 0.0), "{x},{y}");
            }
        }
    }

    #[test]
    fn el_filo_va_por_dentro_y_sin_cortes() {
        let p = Puesto { fuera: (80, 0, 1000, 600), dentro: (80, 8, 992, 592), radio: 20, color: Color32::BLACK, filo: Some((Color32::from_rgb(200, 0, 0), 1)) };
        // Junto a la barra, abajo y arriba.
        for (x, y) in [(80, 300), (500, 8), (500, 591), (991, 300)] {
            assert_eq!(pixel(&p, x, y).r(), 200, "{x},{y}");
        }
        assert_eq!(pixel(&p, 500, 300), Color32::TRANSPARENT);
        assert_eq!(pixel(&p, 995, 300), Color32::BLACK);
        // Todo lo que se ve cae en alguna tira.
        let t = repartir(&p);
        for y in 0..600 {
            for x in 80..1000 {
                let en = t.iter().any(|c| x >= c.0 && x < c.2 && y >= c.1 && y < c.3);
                assert!(en || pixel(&p, x, y).a() == 0, "{x},{y}");
            }
        }
    }

    #[test]
    fn el_lado_de_la_barra_puede_no_tener_marco() {
        // Con la barra de punta a punta a la izquierda, el marco empieza donde acaba ella.
        let p = Puesto { fuera: (80, 0, 1000, 600), dentro: (80, 8, 992, 592), radio: 20, color: Color32::BLACK, filo: None };
        assert_eq!(repartir(&p)[2].2 - repartir(&p)[2].0, 0);
        assert_eq!(cubre(&p, 80, 300), 0.0);
        assert_eq!(cubre(&p, 80, 8), 1.0);
    }
}
