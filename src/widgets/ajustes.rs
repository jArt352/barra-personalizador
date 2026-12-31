//! La pestaña «Escritorio» de la ventana de configuración: poner widgets y dejarlos a gusto.

use super::temas::{self, Pieza, TEMAS};
use super::{cambiar, colores, letras_que_hay, Clase, Fondo, Letra, Lista, Orden, Widget, FONDOS, TAMANOS};
use crate::configuracion::{boton, elegir_de, fila_en, interruptor, opcion};
use crate::letra::Donde;
use crate::tono::{self, acento, capa};
use crate::{tinta, tinta_suave};
use eframe::egui::{self, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Rect, Sense, Stroke};

fn dibujo(c: Clase) -> &'static str {
    match c {
        Clase::Reloj => "\u{e121}",
        Clase::Calendario => "\u{e787}",
        Clase::Tiempo => "\u{e706}",
        Clase::Musica => "\u{e8d6}",
        Clase::Equipo => "\u{e9d9}",
        Clase::Nota => "\u{e70b}",
        Clase::Caja => "\u{f0e2}",
        Clase::Texto => "\u{e8d2}",
        Clase::Visualizador => "\u{e9e9}",
        Clase::Cancion => "\u{e720}",
        Clase::Horas => "\u{ec92}",
        Clase::Minutos => "\u{e916}",
        Clase::Fecha => "\u{e8bf}",
        Clase::Ajeno(c) => c.icono(),
    }
}

fn icono(ui: &egui::Ui, c: egui::Pos2, clase: Clase, tono: Color32) {
    ui.painter().text(c, Align2::CENTER_CENTER, dibujo(clase), FontId::new(20.0, FontFamily::Name("iconos".into())), tono);
}

fn tarjeta(ui: &mut egui::Ui, c: Clase) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(176.0, 62.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(16), capa(if resp.hovered() { 2 } else { 1 }));
    icono(ui, r.left_center() + vec2(26.0, 0.0), c, acento());
    p.text(r.left_center() + vec2(48.0, -9.0), Align2::LEFT_CENTER, c.nombre(), crate::fuerte(13.5), tinta());
    let dice = |tam| crate::tablero::recortado(ui, c.detalle(), tam, tinta_suave(), 122.0);
    let g = Some(dice(11.0)).filter(|g| !g.elided).unwrap_or_else(|| dice(9.8));
    p.galley(r.left_center() + vec2(48.0, 10.0 - g.size().y / 2.0), g, tinta_suave());
    let mas = r.right_top() + vec2(-13.0, 13.0);
    let tono = if resp.hovered() { tinta() } else { tinta_suave() };
    p.line_segment([mas - vec2(4.0, 0.0), mas + vec2(4.0, 0.0)], Stroke::new(1.5f32, tono));
    p.line_segment([mas - vec2(0.0, 4.0), mas + vec2(0.0, 4.0)], Stroke::new(1.5f32, tono));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Los widgets en miniatura, donde van a quedar.
pub fn esbozo(dentro: &egui::Painter, m: Rect, v: &[(Clase, Fondo, [f32; 4])]) {
    for (clase, fondo, c) in v {
        let c = Rect::from_min_max(m.min + vec2(c[0], c[1]) * m.width(), m.min + vec2(c[2], c[3]) * m.width());
        let nada = *fondo == Fondo::Nada;
        if !nada {
            dentro.rect_filled(c, CornerRadius::same(4), if *fondo == Fondo::Liquido { Color32::from_rgba_premultiplied(30, 30, 30, 30) } else { capa(0) });
            if *fondo == Fondo::Liquido {
                dentro.rect_stroke(c, CornerRadius::same(4), egui::Stroke::new(1.0_f32, Color32::from_white_alpha(120)), egui::StrokeKind::Inside);
            }
        }
        let tono = if nada || *fondo == Fondo::Liquido { Color32::from_white_alpha(225) } else { acento() };
        dentro.text(c.center(), Align2::CENTER_CENTER, dibujo(*clase), FontId::new((c.height() * 0.62).clamp(8.0, 15.0), FontFamily::Name("iconos".into())), tono);
    }
}

/// Un tema de escritorio, con sus widgets en miniatura donde van a quedar: cada uno con su sitio, de 0 a 1 a lo ancho.
fn tema_ui(ui: &mut egui::Ui, nombre: &str, v: &[(Clase, Fondo, [f32; 4])]) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(176.0, 128.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(16), capa(if resp.hovered() { 2 } else { 1 }));
    let m = Rect::from_min_size(r.min + vec2(9.0, 9.0), vec2(158.0, 89.0));
    p.rect_filled(m, CornerRadius::same(8), Color32::from_rgb(44, 62, 104));
    let dentro = p.with_clip_rect(m.intersect(p.clip_rect()));
    dentro.circle_filled(m.center() + vec2(-34.0, 26.0), 46.0, Color32::from_rgb(58, 84, 140));
    esbozo(&dentro, m, v);
    p.text(egui::pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, nombre, crate::fuerte(12.5), tinta());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn de_piezas(v: &[Pieza]) -> Vec<(Clase, Fondo, [f32; 4])> {
    let sitios = temas::colocar(v, (0, 0, 1920, 1080), 1.25);
    v.iter().zip(sitios).map(|(q, c)| (q.clase, q.fondo, [c.0, c.1, c.2, c.3].map(|n| n as f32 / 1920.0))).collect()
}

/// Los guardados, y guardar lo que hay ahora.
fn mios_ui(ui: &mut egui::Ui, l: &Lista) -> Option<Orden> {
    let mut o = None;
    if !l.mios.is_empty() {
        titulo(ui, crate::di("Tus temas"));
    }
    let borrar = egui::Id::new("borrar-tema");
    let seguro: Option<usize> = ui.data(|d| d.get_temp(borrar)).flatten();
    for (n, f) in l.mios.chunks(3).enumerate() {
        ui.horizontal(|ui| {
            for (i, m) in f.iter().enumerate() {
                let i = n * 3 + i;
                let resp = tema_ui(ui, &m.nombre, &temas::en_pequeno(&m.widgets));
                let pide = seguro == Some(i);
                let x = Rect::from_min_size(resp.rect.right_top() + vec2(if pide { -76.0 } else { -36.0 }, 12.0), vec2(if pide { 64.0 } else { 24.0 }, 24.0));
                let rx = ui.interact(x, borrar.with(i), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                if resp.hovered() || rx.hovered() || pide {
                    ui.painter().rect_filled(x, CornerRadius::same(12), capa(if rx.hovered() { 3 } else { 0 }));
                    ui.painter().text(x.center(), Align2::CENTER_CENTER, if pide { crate::di("¿Borrar?") } else { "×" }, crate::fuerte(if pide { 11.5 } else { 15.0 }), tinta());
                }
                if rx.clicked() {
                    // Hace falta un segundo clic.
                    ui.data_mut(|d| d.insert_temp(borrar, (!pide).then_some(i)));
                    if pide {
                        o = Some(Orden::OlvidarMio(i));
                    }
                } else if resp.clicked() {
                    ui.data_mut(|d| d.insert_temp(borrar, None::<usize>));
                    o = Some(Orden::Mio(i));
                }
            }
        });
    }
    if !l.puestos.is_empty() {
        let lleno = l.mios.len() >= super::MIOS;
        let sub = if lleno { crate::di("Ya tienes 12: borra alguno, o usa el nombre de uno para cambiarlo") } else { crate::di("Con sus sitios, estilos y colores") };
        fila_en(ui, 0.0, crate::di("Guardar como tema"), sub, tinta_suave(), |ui| {
            let id = egui::Id::new("nombre-tema");
            let mut t: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            // De derecha a izquierda.
            let ya = boton(ui, crate::di("Guardar"), false);
            let r = ui.add_enabled(!lleno || !t.is_empty(), egui::TextEdit::singleline(&mut t).desired_width(130.0).char_limit(24).hint_text(egui::RichText::new(crate::di("Nombre")).color(tinta_suave())).background_color(capa(2)).text_color(tinta()).margin(egui::Margin::symmetric(10, 7)));
            if ya || r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                super::guardar_tema(&t);
                t.clear();
            }
            ui.data_mut(|d| d.insert_temp(id, t));
        });
    }
    o
}

/// Opciones en varias líneas si hace falta. Dice cuál se ha elegido.
fn opciones(ui: &mut egui::Ui, titulo: &str, v: &[(&str, bool)]) -> Option<usize> {
    let mut elegida = None;
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(64.0, 32.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, titulo, FontId::proportional(12.5), tinta_suave());
        ui.vertical(|ui| {
            ui.set_width(444.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (i, (t, puesta)) in v.iter().enumerate() {
                    let ancho = ui.painter().layout_no_wrap(t.to_string(), crate::fuerte(12.5), tinta()).size().x + 24.0;
                    if opcion(ui, t, ancho, *puesta) {
                        elegida = Some(i);
                    }
                }
            });
        });
    });
    elegida
}

/// Lo que pide un complemento: se guarda al terminar de escribir.
fn pedido(ui: &mut egui::Ui, w: &Widget, p: &super::ajeno::Pide) {
    let id = egui::Id::new(("pedido", w.id));
    let puesto = if w.texto.trim().is_empty() { &p.valor } else { &w.texto };
    let mut t: String = ui.data(|d| d.get_temp(id)).unwrap_or_else(|| puesto.clone());
    ui.horizontal(|ui| {
        let largo = crate::tablero::recortado(ui, &p.nombre, 12.5, tinta_suave(), 200.0);
        let (r, _) = ui.allocate_exact_size(vec2(largo.size().x.max(64.0), 32.0), Sense::hover());
        ui.painter().galley(r.left_center() - vec2(0.0, largo.size().y / 2.0), largo, tinta_suave());
        let campo = egui::TextEdit::singleline(&mut t).desired_width(230.0).char_limit(super::ajeno::ESCRITO).background_color(capa(2)).text_color(tinta()).margin(egui::Margin::symmetric(10, 7));
        let r = ui.add(campo);
        if r.lost_focus() {
            if t.trim() != puesto.trim() {
                super::escribir(w.id, &t);
            }
            ui.data_mut(|d| d.remove::<String>(id));
        } else if r.has_focus() {
            ui.data_mut(|d| d.insert_temp(id, t));
        }
    });
}

/// Todo lo que se puede cambiar de uno.
fn detalles(ui: &mut egui::Ui, w: &Widget, l: &Lista) -> Option<Orden> {
    let mut o = None;
    egui::Frame::NONE.fill(capa(1)).corner_radius(CornerRadius::same(16)).inner_margin(egui::Margin::symmetric(14, 12)).show(ui, |ui| {
        ui.set_width(524.0);
        ui.spacing_mut().item_spacing.y = 8.0;
        ui.horizontal(|ui| {
            ui.add_space(72.0);
            if opcion(ui, crate::di("Editar en el escritorio"), 172.0, false) {
                super::editar(w.id);
            }
            ui.label(egui::RichText::new(if w.clase == Clase::Visualizador { crate::di("Tamaño, inclinación y sonido, viéndolo moverse") } else { crate::di("Tamaño, inclinación y cualquier letra") }).size(12.0).color(tinta_suave()));
        });
        if let Some(p) = w.clase.ajeno().as_ref().and_then(|c| c.pide.as_ref()) {
            pedido(ui, w, p);
        }
        let v: Vec<_> = w.clase.estilos().iter().enumerate().map(|(i, t)| (crate::di(t), w.estilo == i)).collect();
        if let Some(i) = if v.len() < 2 { None } else { opciones(ui, if w.clase == Clase::Caja { crate::di("Contenido") } else { crate::di("Estilo") }, &v) } {
            o = Some(Orden::Estilo(w.id, i));
        }
        if w.clase == Clase::Reloj {
            ui.horizontal(|ui| {
                ui.add_space(72.0);
                if opcion(ui, crate::di("Separar horas y minutos"), 178.0, false) {
                    o = Some(Orden::Separar(w.id));
                }
                ui.label(egui::RichText::new(crate::di("Quedan sueltos, con la fecha aparte")).size(12.0).color(tinta_suave()));
            });
        }
        if w.clase == Clase::Visualizador {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(64.0, 24.0), Sense::hover());
                ui.painter().text(r.left_center(), Align2::LEFT_CENTER, crate::di("Sonido"), FontId::proportional(12.5), tinta_suave());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if let Some(s) = super::sonido::mandos(ui, w, 444.0) {
                        o = Some(Orden::Sonido(w.id, s));
                    }
                });
            });
        }
        let v: Vec<_> = FONDOS.iter().map(|(f, t)| (crate::di(t), w.fondo == *f)).collect();
        if let Some(i) = opciones(ui, crate::di("Fondo"), &v) {
            o = Some(Orden::Fondo(w.id, FONDOS[i].0));
        }
        if w.fondo != Fondo::Nada && l.puestos.iter().any(|q| q.fondo != Fondo::Nada && q.fondo != w.fondo) {
            ui.horizontal(|ui| {
                ui.add_space(72.0);
                if opcion(ui, crate::di("Usar este fondo en todos"), 186.0, false) {
                    o = Some(Orden::FondoEnTodos(w.fondo));
                }
            });
        }
        let detras = w.por_detras();
        if let Some(i) = opciones(ui, crate::di("Figura"), &[(crate::di("Por delante"), !detras), (crate::di("Por detrás"), detras), (crate::di("Llevarlo a la figura"), false), (crate::di("Corregir la figura…"), false)]) {
            o = Some([Orden::Delante(w.id, true), Orden::Delante(w.id, false), Orden::ALaFigura(w.id), Orden::Figura(w.id)][i]);
        }
        ui.label(egui::RichText::new(crate::di("Por detrás, la figura del fondo tapa parte del widget. También con tus fotos: la figura se busca en tu equipo, sin internet, y la puedes corregir con un pincel.")).size(12.0).color(tinta_suave()));
        let letras: Vec<_> = letras_que_hay().chain(w.letra.filter(|l| matches!(l, Letra::Otra(_))).map(Some)).collect();
        let nombres: Vec<_> = letras.iter().map(|l| super::como_se_llama(*l)).collect();
        let v: Vec<_> = letras.iter().zip(&nombres).map(|(l, n)| (n.as_str(), w.letra == *l)).collect();
        // El visualizador no lleva letras.
        if let Some(i) = (w.clase != Clase::Visualizador).then(|| opciones(ui, crate::di("Letra"), &v)).flatten() {
            o = Some(Orden::Letra(w.id, letras[i]));
        }
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(64.0, 30.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, crate::di("Color"), FontId::proportional(12.5), tinta_suave());
            if opcion(ui, crate::di("El de la barra"), 112.0, w.color.is_none()) {
                o = Some(Orden::Color(w.id, None));
            }
            ui.spacing_mut().item_spacing.x = 4.0;
            for c in colores().flatten() {
                let (r, resp) = ui.allocate_exact_size(vec2(29.0, 30.0), Sense::click());
                ui.painter().circle_filled(r.center(), 9.5, tono::con(c.valor(), acento));
                if w.color == Some(c) || resp.hovered() {
                    ui.painter().circle_stroke(r.center(), 12.5, Stroke::new(1.8f32, if w.color == Some(c) { tinta() } else { tinta_suave() }));
                }
                if resp.on_hover_text(c.nombre()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    o = Some(Orden::Color(w.id, Some(c)));
                }
            }
        });
    });
    o
}

fn uno(ui: &mut egui::Ui, w: &Widget, l: &Lista, abierto: &mut u32) -> Option<Orden> {
    let mut o = None;
    let nombre = if w.clase.escribe() && !w.texto.trim().is_empty() { crate::corto(w.texto.trim().lines().next().unwrap_or(""), 16) } else { w.clase.nombre().into() };
    let sub = match w.clase {
        Clase::Ajeno(c) if super::ajeno::de(c).is_none() => crate::di("Falta el complemento"),
        Clase::Ajeno(_) => crate::di("Complemento"),
        c => crate::di(c.estilos()[w.estilo]),
    };
    let r = fila_en(ui, 28.0, &nombre, sub, tinta_suave(), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        // De derecha a izquierda.
        if boton(ui, crate::di("Quitar"), false) {
            o = Some(Orden::Quitar(w.id));
        }
        ui.add_space(6.0);
        for (v, _, t) in TAMANOS.iter().rev() {
            if opcion(ui, t, 34.0, w.tam == *v) {
                o = Some(Orden::Tamano(w.id, *v));
            }
        }
        ui.add_space(6.0);
        let suyo = *abierto == w.id;
        if boton(ui, if suyo { crate::di("Listo") } else { crate::di("Cambiar") }, suyo) {
            *abierto = if suyo { 0 } else { w.id };
        }
    });
    icono(ui, Rect::from_min_size(r.min, vec2(50.0, r.height())).center(), w.clase, acento());
    if *abierto == w.id {
        o = detalles(ui, w, l).or(o);
    }
    o
}

fn titulo(ui: &mut egui::Ui, t: &str) {
    ui.add_space(4.0);
    ui.label(egui::RichText::new(t).font(crate::fuerte(13.5)).color(tinta()));
}

pub fn ui(ui: &mut egui::Ui, l: &Lista, abierto: &mut u32, activa: bool) {
    let mut o = None;
    if !activa {
        ui.label(egui::RichText::new(crate::di("Los widgets se ven con la barra Personalizador puesta.")).size(13.0).color(tinta_suave()));
        ui.add_space(4.0);
    }
    titulo(ui, crate::di("Temas de escritorio"));
    for (n, f) in TEMAS.chunks(3).enumerate() {
        ui.horizontal(|ui| {
            for (i, (t, v)) in f.iter().enumerate() {
                if tema_ui(ui, crate::di(t), &de_piezas(v)).clicked() {
                    o = Some(Orden::Tema(n * 3 + i));
                }
            }
        });
    }
    if l.antes.is_some() {
        fila_en(ui, 0.0, crate::di("Lo que tenías antes"), crate::di("Vuelve a la colocación anterior al tema. Tus textos no se pierden"), tinta_suave(), |ui| {
            if boton(ui, crate::di("Volver"), false) {
                o = Some(Orden::Volver);
            }
        });
    }
    o = mios_ui(ui, l).or(o);
    titulo(ui, crate::di("Añadir un widget"));
    for f in Clase::las_que_hay().chunks(3) {
        ui.horizontal(|ui| {
            for c in f {
                if tarjeta(ui, *c) {
                    o = Some(Orden::Poner(*c));
                }
            }
        });
    }
    if !l.puestos.is_empty() {
        titulo(ui, crate::di("Los que tienes puestos"));
    }
    if l.puestos.is_empty() {
        fila_en(ui, 0.0, crate::di("Conjunto de inicio"), crate::di("Reloj, tiempo, música y equipo, ya colocados"), tinta_suave(), |ui| {
            if boton(ui, crate::di("Poner"), true) {
                o = Some(Orden::Conjunto);
            }
        });
    } else {
        let mut fijos = l.fijos;
        fila_en(ui, 0.0, crate::di("Fijar en su sitio"), crate::di("Si no, se mueven arrastrándolos. Con clic derecho hay más opciones"), tinta_suave(), |ui| {
            if interruptor(ui, &mut fijos) {
                o = Some(Orden::Fijar(fijos));
            }
        });
    }
    if l.hay(Clase::Caja) {
        let mut sin = l.sin_iconos;
        fila_en(ui, 0.0, crate::di("Ocultar los iconos de Windows"), crate::di("Vuelven al quitar las cajas o al cerrar la barra"), tinta_suave(), |ui| {
            if interruptor(ui, &mut sin) {
                o = Some(Orden::SinIconos(sin));
            }
        });
    }
    if l.hay(Clase::Cancion) {
        let mut d = l.buscar_letras;
        let sub = match d {
            Donde::Los2 => crate::di("LRCLIB, y Unison por el tiempo de cada palabra"),
            Donde::Lrclib => crate::di("La que más canciones tiene. Casi siempre por líneas"),
            Donde::Unison => crate::di("Palabra a palabra, pero con menos canciones"),
        };
        fila_en(ui, 0.0, crate::di("Buscar las letras en"), sub, tinta_suave(), |ui| {
            if elegir_de(ui, &mut d, &Donde::TODOS, 78.0) {
                o = Some(Orden::LetrasDe(d));
            }
        });
    }
    for w in &l.puestos {
        o = uno(ui, w, l, abierto).or(o);
    }
    if let Some(o) = o {
        cambiar(o);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// La página, con un reloj sin caja abierto. En `DONDE`, sin enseñar ninguna ventana.
    #[test]
    #[ignore]
    fn en_foto() {
        let lista = std::env::var("LISTA").unwrap_or_else(|_| r#"{"puestos":[{"id":1,"clase":"Reloj","estilo":15,"fondo":"Nada","tam":1.25},{"id":2,"clase":"Musica"}]}"#.into());
        let l: Lista = serde_json::from_str(&lista).unwrap();
        let mut t = eframe::Taller::default();
        crate::poner_estilo(&t.ctx);
        let mut f = eframe::Lamina::nueva(0, 1).unwrap();
        for _ in 0..3 {
            t.dibujar(&mut f, (0, 0), (600, 1900), Default::default(), |ctx| {
                let marco = egui::Frame::NONE.fill(egui::Color32::from_rgb(24, 26, 34)).inner_margin(egui::Margin::same(16));
                egui::CentralPanel::default().frame(marco).show(ctx, |u| ui(u, &l, &mut 1, true));
                crate::revisa(ctx, "ajustes-widgets");
            });
        }
        crate::foto(&f, "ajustes-widgets");
    }
}
