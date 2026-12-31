//! Ventanas de escritorio con transparencia, dibujadas con egui sin winit: las crea y las atiende quien las usa.
//! Cada una se pinta solo cuando se pide, y todas comparten las letras.

use crate::giro::Giro;
use crate::pintor::Texturas;
use crate::ventana::Papel;
use egui::{Context, RawInput, ViewportId};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

/// Lo que comparten las láminas de un hilo.
pub struct Taller {
    pub ctx: Context,
    texturas: Texturas,
    inicio: Instant,
    /// Píxeles por punto.
    pub escala: f32,
}

/// Lo dibujado en una ventana `WS_EX_LAYERED`.
pub struct Lamina {
    papel: Papel,
    id: ViewportId,
}

/// Lo que queda por hacer después de dibujar.
pub struct Salida {
    pub cursor: egui::CursorIcon,
    /// Lo que se ha copiado.
    pub copiado: Option<String>,
    /// Cuándo quiere volver a dibujarse, si quiere.
    pub otra_vez: Option<Duration>,
}

impl Lamina {
    /// `h` es la ventana, propia y con `WS_EX_LAYERED`; `n`, un número distinto para cada una.
    pub fn nueva(h: isize, n: u64) -> Option<Self> {
        Some(Self { papel: Papel::de(HWND(h as *mut _))?, id: ViewportId(egui::Id::new(("lamina", n))) })
    }

    /// Lo que se ve por delante de lo dibujado, de 0 a 255 por cada punto: ahí no se pinta. Sin nada, se ve todo.
    /// Si taparía más de `tope` partes de cien, no se hace caso. Se nota al volver a dibujar.
    pub fn tapar(&mut self, m: Option<Vec<u8>>, tope: u64) {
        self.papel.tapar(m, tope);
    }

    /// Lo que se ve por debajo de lo dibujado (azul, verde, rojo y alfa, ya multiplicado), a la medida de la lámina.
    /// Se nota al volver a dibujar.
    pub fn debajo(&mut self, m: Option<Vec<u32>>) {
        self.papel.debajo(m);
    }

    /// Cómo se ve lo dibujado. Sin nada, de frente. Se nota al volver a dibujar.
    pub fn inclinar(&mut self, g: Option<Giro>) {
        self.papel.inclinar(g);
    }

    /// Los puntos que hay pintados (azul, verde, rojo y alfa, ya multiplicado), y cuánto mide.
    pub fn copia(&self) -> ((i32, i32), Vec<u32>) {
        self.papel.copia()
    }
}

impl Default for Taller {
    fn default() -> Self {
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        // Una sola escala para todas: el tamaño lo pone quien dibuja, y así hay una sola hoja de letras.
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        Self { ctx, texturas: Texturas::default(), inicio: Instant::now(), escala: 1.0 }
    }
}

impl Taller {
    /// Dibuja la lámina en su sitio de la pantalla. `tam`, lo que se dibuja, en píxeles: inclinada, la ventana mide otra cosa.
    pub fn dibujar(&mut self, l: &mut Lamina, sitio: (i32, i32), tam: (i32, i32), mut e: RawInput, mut ui: impl FnMut(&Context)) -> Salida {
        e.viewport_id = l.id;
        e.viewports = std::iter::once((l.id, egui::ViewportInfo { native_pixels_per_point: Some(self.escala), ..Default::default() })).collect();
        e.screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(tam.0 as f32, tam.1 as f32) / (self.escala * self.ctx.zoom_factor())));
        e.max_texture_side = Some(2048);
        e.time = Some(self.inicio.elapsed().as_secs_f64());
        let s = self.ctx.run(e, |ctx| ui(ctx));
        self.texturas.poner(&s.textures_delta);
        l.papel.pintar_lamina(sitio, tam, s.pixels_per_point, &self.ctx, s.shapes, &self.texturas);
        self.texturas.quitar(&s.textures_delta);
        Salida {
            cursor: s.platform_output.cursor_icon,
            copiado: s.platform_output.commands.into_iter().find_map(|c| match c {
                egui::OutputCommand::CopyText(t) => Some(t),
                _ => None,
            }),
            otra_vez: s.viewport_output.get(&l.id).map(|v| v.repaint_delay).filter(|d| *d < Duration::from_secs(3600)),
        }
    }
}

/// El texto del portapapeles, y cómo poner otro.
pub struct Portapapeles(egui_winit::clipboard::Clipboard);

impl Default for Portapapeles {
    fn default() -> Self {
        Self(egui_winit::clipboard::Clipboard::new(None))
    }
}

impl Portapapeles {
    pub fn leer(&mut self) -> Option<String> {
        self.0.get().map(|t| t.replace("\r\n", "\n"))
    }

    pub fn poner(&mut self, t: String) {
        self.0.set_text(t);
    }
}
