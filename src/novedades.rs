//! Después de actualizarse, un panel junto a la barra cuenta qué ha cambiado. Se queda ahí, sin tomar el foco,
//! hasta que alguien lo cierra; luego no vuelve a salir hasta la siguiente versión.

use crate::*;
use std::path::PathBuf;
use windows::Win32::UI::Shell::SetWindowSubclass;

/// Qué trae esta versión: el dibujo, el titular y una frase.
const PUNTOS: [(Dibujo, &str, &str); 3] = [
    (Dibujo::Pantallas, "La barra, en la pantalla que quieras", "Arrástrala por los tres puntos hasta un borde de otra pantalla, o elígela en su menú."),
    (Dibujo::Volver, "Vuelve sola", "Si desconectas esa pantalla, pasa a la principal y vuelve cuando la conectas."),
    (Dibujo::Panel, "Paneles sin restos", "A veces mostraban encima un título antiguo de Windows."),
];
const PAGINA: &str = "https://github.com/jArt352/barra-personalizador/releases/latest";
const TITULO: &str = "PersonalizadorBarra novedades";
const ANCHO: f32 = 350.0;
const AIRE: f32 = 18.0;
const ESQUINA: f32 = 20.0;
const CABECERA: f32 = 28.0;
const PIE: f32 = 34.0;
/// Lo que ocupa el dibujo de cada punto, con su hueco.
const SANGRIA: f32 = 34.0;
/// Primero, que se vea la barra.
const AL_ABRIR: Duration = Duration::from_secs(4);
/// La barra se actualiza cuando no hay nadie: se espera a que alguien toque el equipo.
const PRESENTE: u32 = 3_000;

#[derive(Clone, Copy)]
enum Dibujo {
    Volver,
    Pantallas,
    Panel,
}

fn marca() -> PathBuf {
    datos().join("barra-recien.txt")
}

/// Al instalar encima de otra versión.
pub fn apuntar(antes: Option<String>) {
    if antes.is_some_and(|a| a != env!("CARGO_PKG_VERSION")) {
        let _ = std::fs::write(marca(), env!("CARGO_PKG_VERSION"));
    }
}

pub struct Novedades {
    /// Hay algo que contar y nadie lo ha cerrado todavía.
    pendiente: bool,
    desde: Instant,
    a_la_vista: bool,
    ventana: isize,
    /// Dónde se puso, y con qué borde y medida: mientras no cambien, no se mueve.
    sitio: Option<(Borde, egui::Vec2, egui::Pos2)>,
}

impl Default for Novedades {
    fn default() -> Self {
        Self { pendiente: marca().exists(), desde: Instant::now(), a_la_vista: false, ventana: 0, sitio: None }
    }
}

impl Barra {
    /// `libre`: no hay nada más abierto junto a la barra.
    pub fn novedades_ui(&mut self, ctx: &Context, libre: bool) {
        let n = &mut self.novedades;
        if !n.pendiente {
            return;
        }
        if !n.a_la_vista {
            if let Some(falta) = AL_ABRIR.checked_sub(n.desde.elapsed()) {
                ctx.request_repaint_after(falta);
                return;
            }
            n.a_la_vista = vigia::sin_tocar() < PRESENTE;
        }
        let Some(franja) = self.franja.filter(|_| libre && n.a_la_vista) else {
            (n.ventana, n.sitio) = (0, None);
            return;
        };

        let ppp = ctx.pixels_per_point();
        let ancho = ANCHO - 2.0 * AIRE;
        let textos = PUNTOS.map(|(d, titular, frase)| {
            ctx.fonts(|f| {
                let hacer = |t: &str, m: f32, c: Color32| f.layout(t.to_string(), FontId::proportional(m), c, ancho - SANGRIA);
                (d, hacer(titular, 14.0, TEXTO), hacer(frase, 13.0, TENUE))
            })
        });
        let cuerpo: f32 = textos.iter().map(|(_, a, b)| a.size().y + 2.0 + b.size().y + 13.0).sum();
        let tam = vec2(ANCHO, (2.0 * AIRE + CABECERA + 14.0 + cuerpo + PIE).round());

        let mon = mi_pantalla() / ppp;
        let f = Rect::from_min_max(franja.min / ppp, franja.max / ppp);
        let pos = match n.sitio {
            Some((b, t, p)) if b == self.borde && t == tam && mon.contains(p) => p,
            _ => {
                // A la altura del reloj, como el calendario.
                let r = self.ancla_reloj;
                let y = (r.y + 36.0 - tam.y).min(mon.bottom() - tam.y - 12.0).max(mon.top() + 12.0);
                let x = (r.x + 40.0 - tam.x).min(mon.right() - tam.x - 12.0).max(mon.left() + 12.0);
                match self.borde {
                    Borde::Izquierda => pos2(f.right() + 14.0, y),
                    Borde::Derecha => pos2(f.left() - 14.0 - tam.x, y),
                    Borde::Abajo => pos2(x, f.top() - 14.0 - tam.y),
                    Borde::Arriba => pos2(x, f.bottom() + 14.0),
                }
            }
        };
        let cambia = n.sitio != Some((self.borde, tam, pos));
        n.sitio = Some((self.borde, tam, pos));
        let caja = Rect::from_min_size((pos * ppp).round(), (tam * ppp).round());
        let colocar = |v: isize| unsafe {
            let (x, y, w, al) = (caja.min.x as i32, caja.min.y as i32, caja.width() as i32, caja.height() as i32);
            let _ = SetWindowPos(hwnd(v), Some(HWND_TOPMOST), x, y, w, al, SWP_NOACTIVATE);
            recortar_panel(hwnd(v), w, al, (ESQUINA * ppp).round() as i32, true);
        };
        if cambia && n.ventana != 0 {
            colocar(n.ventana);
        }
        let (mut cerrar, mut ver) = (false, false);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("novedades"),
            egui::ViewportBuilder::default()
                .with_title(TITULO)
                .with_inner_size(tam)
                .with_position(pos)
                .with_decorations(false)
                .with_transparent(true)
                .with_always_on_top()
                .with_active(false)
                .with_taskbar(false)
                .with_resizable(false),
            |ctx, _| {
                if n.ventana == 0 {
                    n.ventana = unsafe { FindWindowW(None, &HSTRING::from(TITULO)) }.map_or(0, |h| h.0 as isize);
                    if n.ventana != 0 {
                        let _ = unsafe { SetWindowSubclass(hwnd(n.ventana), Some(miniaturas::sin_marco), 1, 0) };
                        colocar(n.ventana);
                    }
                }
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    vidrio_con(ui.painter(), ui.max_rect(), ESQUINA as u8, false);
                    (cerrar, ver) = contenido(ui, ui.max_rect().shrink(AIRE), &textos);
                });
            },
        );
        if ver {
            abrir(PAGINA);
        }
        if cerrar || ver {
            let _ = std::fs::remove_file(marca());
            *n = Novedades { pendiente: false, ..Default::default() };
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }
}

/// Dice si se ha cerrado y si se quieren ver todos los cambios.
fn contenido(ui: &mut egui::Ui, r: Rect, textos: &[(Dibujo, Arc<egui::Galley>, Arc<egui::Galley>)]) -> (bool, bool) {
    let cab = Rect::from_min_size(r.min, vec2(r.width(), CABECERA));
    let aspa = Rect::from_min_size(pos2(r.right() - CABECERA, r.top()), vec2(CABECERA, CABECERA));
    let mut cerrar = boton_cerrar(&mut ui.new_child(egui::UiBuilder::new().max_rect(aspa)));
    let p = ui.painter();
    p.text(cab.left_center(), egui::Align2::LEFT_CENTER, "Novedades", FontId::proportional(19.0), TEXTO);
    let v = p.layout_no_wrap(env!("CARGO_PKG_VERSION").to_string(), FontId::proportional(12.5), acento());
    let chapa = Rect::from_center_size(pos2(aspa.left() - 8.0 - v.size().x / 2.0 - 9.0, cab.center().y), v.size() + vec2(18.0, 7.0));
    p.rect_filled(chapa, CornerRadius::same(8), acento().gamma_multiply(0.18));
    p.galley(chapa.center() - v.size() / 2.0, v, acento());

    let mut y = cab.bottom() + 14.0;
    for (dibujo, titular, frase) in textos {
        trazar(p, *dibujo, pos2(r.left() + 11.0, y + 11.0));
        let x = r.left() + SANGRIA;
        p.galley(pos2(x, y), titular.clone(), TEXTO);
        y += titular.size().y + 2.0;
        p.galley(pos2(x, y), frase.clone(), TENUE);
        y += frase.size().y + 13.0;
    }

    let pie = Rect::from_min_max(pos2(r.left(), r.bottom() - PIE), r.max);
    let bien = Rect::from_min_size(pos2(pie.right() - 108.0, pie.top()), vec2(108.0, PIE));
    let resp = ui.interact(bien, Id::new("novedades-bien"), Sense::click());
    let fondo = if resp.hovered() { acento() } else { acento().gamma_multiply(0.88) };
    ui.painter().rect_filled(bien, CornerRadius::same(10), fondo);
    ui.painter().text(bien.center(), egui::Align2::CENTER_CENTER, "Entendido", FontId::proportional(13.5), Color32::from_rgb(14, 18, 30));
    cerrar |= resp.clicked();

    let enlace = Rect::from_min_size(pie.min, vec2(150.0, PIE));
    let resp = ui.interact(enlace, Id::new("novedades-ver"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let tono = if resp.hovered() { TEXTO } else { acento() };
    ui.painter().text(enlace.left_center(), egui::Align2::LEFT_CENTER, "Ver todos los cambios", FontId::proportional(13.0), tono);
    (cerrar, resp.clicked())
}

fn trazar(p: &Painter, d: Dibujo, c: egui::Pos2) {
    let s = Stroke::new(1.6f32, acento());
    let marco = |c: egui::Pos2, t: egui::Vec2, radio: u8| p.rect_stroke(Rect::from_center_size(c, t), CornerRadius::same(radio), s, StrokeKind::Middle);
    match d {
        Dibujo::Volver => {
            p.line_segment([c + vec2(-8.0, 0.0), c + vec2(8.0, 0.0)], s);
            p.line_segment([c + vec2(-8.0, 0.0), c + vec2(-2.5, -5.5)], s);
            p.line_segment([c + vec2(-8.0, 0.0), c + vec2(-2.5, 5.5)], s);
        }
        Dibujo::Pantallas => {
            marco(c + vec2(0.0, -2.0), vec2(20.0, 13.0), 3);
            p.line_segment([c + vec2(0.0, 4.5), c + vec2(0.0, 8.0)], s);
            p.line_segment([c + vec2(-4.5, 8.0), c + vec2(4.5, 8.0)], s);
        }
        Dibujo::Panel => {
            marco(c, vec2(18.0, 18.0), 4);
            p.line_segment([c + vec2(-5.0, 1.0), c + vec2(5.0, 1.0)], s);
            p.line_segment([c + vec2(-5.0, 5.0), c + vec2(2.0, 5.0)], s);
        }
    }
}
