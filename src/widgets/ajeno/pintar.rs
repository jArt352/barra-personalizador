//! Dibuja lo que dice un complemento, con lo que sabe la barra o con datos de muestra.

use super::cuenta::{Cuenta, Fuente, Plantilla, Valor};
use super::{red, Alinea, Complemento, Cual, Dibujo, Forma, Hace, Imagen, Letra, Tono};
use crate::tablero::{self, Equipo, Musica, Tiempo};
use crate::tono::{acento, capa, sobre_acento};
use crate::widgets::dibujo::{ahora, Ahora, Datos, Hecho, Pincel};
use crate::widgets::Widget;
use crate::{idioma, tinta, tinta_suave};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Id, Pos2, Rect, Response, Sense, Shape, Stroke, TextureHandle};
use serde_json::Value;
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::Arc;
use std::time::Duration;

/// Los puntos de una gráfica como mucho.
const PUNTOS: usize = 400;

/// Lo que se sabe en este momento.
struct Ve {
    t: Ahora,
    equipo: Equipo,
    bateria: Option<u8>,
    musica: Option<Musica>,
    clima: Option<(String, Tiempo)>,
    texto: String,
    red: Option<Arc<Value>>,
}

fn buscar(v: &Value, p: &[String]) -> Valor {
    let [este, resto @ ..] = p else {
        return match v {
            Value::Null | Value::Object(_) => Valor::Nada,
            Value::Bool(b) => Valor::Num(*b as u8 as f64),
            Value::Number(n) => n.as_f64().map_or(Valor::Nada, Valor::Num),
            Value::String(t) => Valor::Texto(t.clone()),
            Value::Array(a) => Valor::Lista(a.iter().filter_map(Value::as_f64).take(PUNTOS).collect()),
        };
    };
    match v {
        Value::Object(o) if este == "*" => reunir(o.values(), resto),
        Value::Object(o) => o.get(este).map_or(Valor::Nada, |v| buscar(v, resto)),
        Value::Array(a) => match este.as_str() {
            "*" => reunir(a.iter(), resto),
            "cuantos" => Valor::Num(a.len() as f64),
            "ultimo" => a.last().map_or(Valor::Nada, |v| buscar(v, resto)),
            n => n.parse::<usize>().ok().and_then(|n| a.get(n)).map_or(Valor::Nada, |v| buscar(v, resto)),
        },
        _ => Valor::Nada,
    }
}

fn reunir<'a>(v: impl Iterator<Item = &'a Value>, p: &[String]) -> Valor {
    let mut s = vec![];
    for x in v.take(PUNTOS) {
        match buscar(x, p) {
            Valor::Lista(l) => s.extend(l),
            x => s.extend(x.num()),
        }
    }
    s.truncate(PUNTOS);
    Valor::Lista(s)
}

fn tanto((a, b): (u64, u64)) -> f64 {
    if b == 0 { 0.0 } else { a as f64 * 100.0 / b as f64 }
}

impl Fuente for Ve {
    fn hoy(&self) -> (i64, i64, i64) {
        (self.t.ano as i64, self.t.mes as i64, self.t.dia as i64)
    }

    fn ruta(&self, p: &[String]) -> Valor {
        let (n, si) = (Valor::Num, |t: &str| if t.is_empty() { Valor::Nada } else { Valor::Texto(t.into()) });
        let gb = |b: u64| Valor::Num(b as f64 / (1u64 << 30) as f64);
        let t = &self.t;
        let del_dia = (t.hora * 60 + t.minuto) as f64 / 1440.0;
        let v: Vec<&str> = p.iter().map(String::as_str).collect();
        match v[..] {
            ["segundo"] => n(t.segundo as f64),
            ["minuto"] => n(t.minuto as f64),
            ["hora"] => n(t.hora as f64),
            ["hora12"] => n(((t.hora + 11) % 12 + 1) as f64),
            ["dia"] => n(t.dia as f64),
            ["mes"] => n(t.mes as f64),
            ["ano"] => n(t.ano as f64),
            ["dia_semana"] => si(idioma::dias_largo()[t.semana % 7]),
            ["nombre_mes"] => si(idioma::meses_largo()[(t.mes as usize + 11) % 12]),
            ["avance_dia"] => n(del_dia * 100.0),
            ["avance_mes"] => n((t.dia as f64 - 1.0 + del_dia) * 100.0 / crate::dias_del_mes(t.ano, t.mes) as f64),
            ["avance_ano"] => {
                let de = |a: i64, m, d| super::cuenta::en_dias(a, m, d) as f64;
                let a = t.ano as i64;
                n((de(a, t.mes as i64, t.dia as i64) - de(a, 1, 1) + del_dia) * 100.0 / (de(a + 1, 1, 1) - de(a, 1, 1)))
            }
            ["idioma"] => si(idioma::codigo()),
            ["texto"] => si(&self.texto),
            ["procesador"] => n(self.equipo.procesador as f64 * 100.0),
            ["memoria"] => n(tanto(self.equipo.memoria)),
            ["disco"] => n(tanto(self.equipo.disco)),
            ["memoria_gb"] => gb(self.equipo.memoria.0),
            ["memoria_total"] => gb(self.equipo.memoria.1),
            ["disco_gb"] => gb(self.equipo.disco.0),
            ["disco_total"] => gb(self.equipo.disco.1),
            ["bateria"] => self.bateria.map_or(Valor::Nada, |b| n(b as f64)),
            ["musica", q] => self.musica.as_ref().map_or(Valor::Nada, |m| match q {
                "titulo" => si(&m.titulo),
                "artista" => si(&m.artista),
                "album" => si(&m.album),
                "sonando" => n(m.sonando as u8 as f64),
                "segundos" => n(m.segundo()),
                "duracion" if m.dura >= 1.0 => n(m.dura),
                "avance" if m.dura >= 1.0 => n(m.segundo() * 100.0 / m.dura),
                _ => Valor::Nada,
            }),
            ["tiempo", q] => self.clima.as_ref().map_or(Valor::Nada, |(lugar, c)| match q {
                "ciudad" => si(lugar),
                "grados" => n(c.temp as f64),
                "sensacion" => n(c.sensacion as f64),
                "humedad" => n(c.humedad as f64),
                "viento" => n(c.viento as f64),
                "max" => c.dias.first().map_or(Valor::Nada, |d| n(d.max as f64)),
                "min" => c.dias.first().map_or(Valor::Nada, |d| n(d.min as f64)),
                "lluvia" => c.dias.first().map_or(Valor::Nada, |d| n(d.lluvia as f64)),
                "estado" => si(tablero::cielo(c.codigo).1),
                _ => Valor::Nada,
            }),
            ["datos", ..] => self.red.as_ref().map_or(Valor::Nada, |v| buscar(v, &p[1..])),
            _ => Valor::Nada,
        }
    }
}

fn hasta_el_segundo() -> Duration {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_millis());
    Duration::from_millis(1005 - ms as u64)
}

/// Un complemento puesto en el escritorio.
pub fn widget(p: &Pincel, w: &Widget, cual: Cual, d: &mut Datos, base: &Response, h: &mut Hecho) {
    let Some(c) = super::de(cual) else {
        p.texto_en(20.0, 38.0, Align2::LEFT_CENTER, &crate::frase!("Falta el complemento «{}»", cual.id()), crate::fuerte(14.0), tinta(), 260.0);
        return p.texto(20.0, 60.0, Align2::LEFT_CENTER, crate::di("Añádelo en Configuración"), 12.0, tinta_suave(), 260.0);
    };
    let (u, ctx) = (c.usa, p.ui.ctx());
    let mut luego: Option<Duration> = None;
    let mut antes = |d: Duration| luego = Some(luego.map_or(d, |l| l.min(d)));
    let (t, minuto) = ahora();
    if u.segundos {
        antes(hasta_el_segundo());
    }
    if u.minutos {
        antes(minuto);
    }
    if u.equipo {
        antes(Duration::from_secs(2));
    }
    if u.bateria || u.tiempo {
        antes(Duration::from_secs(60));
    }
    let (musica, portada) = if u.musica { d.tablero.musica(ctx) } else { (None, None) };
    if u.avance && musica.as_ref().is_some_and(|m| m.sonando) {
        antes(Duration::from_secs(1));
    }
    let clima = if u.tiempo { d.tablero.clima(ctx) } else { (None, None) };
    let escrito = w.texto.trim();
    let texto = if escrito.is_empty() { c.pide.as_ref().map_or("", |p| p.valor.as_str()) } else { escrito };
    let mut ve = Ve {
        t,
        equipo: d.equipo,
        bateria: if u.bateria { crate::sistema::enchufado().map(|b| b.1) } else { None },
        musica,
        clima: clima.0.zip(clima.1),
        texto: texto.chars().take(super::ESCRITO).collect(),
        red: None,
    };
    if let Some((url, cada)) = &c.red {
        #[cfg(test)]
        let (muestra, url) = (std::env::var_os("DONDE").is_some() && std::env::var_os("VIVO").is_none(), url);
        #[cfg(not(test))]
        let muestra = false;
        if muestra {
            ve.red = Some(c.muestra.clone());
        } else if let Some(url) = url.enlace(&ve) {
            let ctx = ctx.clone();
            let (v, falta) = red::datos(&url, *cada, move || crate::despertar(&ctx));
            ve.red = v;
            antes(falta);
        }
    }
    let r = piezas(p, &c, &ve, portada.as_ref(), true);
    h.luego = luego;
    if let Some(o) = r.hace {
        d.tablero.mandar(match o {
            Hace::Pausa => tablero::Orden::Pausa,
            Hace::Siguiente => tablero::Orden::Siguiente,
            Hace::Anterior => tablero::Orden::Anterior,
        });
    }
    let todo = c.abre.as_ref().filter(|_| base.clone().on_hover_cursor(CursorIcon::PointingHand).clicked()).and_then(|t| t.enlace(&ve));
    h.web = r.abre.or(todo).filter(|u| red::sitio(u).is_some());
}

/// Cómo queda, con datos inventados y sin preguntar nada a nadie.
pub fn muestra(ui: &egui::Ui, r: Rect, c: &Complemento) {
    let k = (r.width() / c.tam.0).min(r.height() / c.tam.1);
    let caja = Rect::from_center_size(r.center(), vec2(c.tam.0, c.tam.1) * k);
    let p = Pincel::de_muestra(ui, caja.min.to_vec2(), k);
    if !c.suelto {
        ui.painter().rect_filled(caja, p.radio(24.0), capa(0));
    }
    let gb = |n: u64| n << 30;
    let ve = Ve {
        t: ahora().0,
        equipo: Equipo { procesador: 0.18, memoria: (gb(7), gb(16)), disco: (gb(240), gb(512)) },
        bateria: Some(80),
        musica: Some(Musica { titulo: crate::di("Título de la canción").into(), artista: crate::di("Artista").into(), album: "Vorz".into(), sonando: true, pos: 84.0, dura: 210.0, en: None }),
        clima: Some((
            crate::di("Tu ciudad").into(),
            Tiempo { de: 0, temp: 21, sensacion: 22, humedad: 60, viento: 12, codigo: 2, de_dia: true, dias: vec![tablero::Dia { semana: 1, codigo: 2, max: 24, min: 16, lluvia: 10 }], horas: vec![], sol: Default::default() },
        )),
        texto: c.pide.as_ref().map(|p| p.valor.clone()).unwrap_or_default(),
        red: Some(c.muestra.clone()),
    };
    piezas(&p, c, &ve, None, false);
}

#[derive(Default)]
struct Pulsado {
    abre: Option<String>,
    hace: Option<Hace>,
}

fn color(t: Tono, opacidad: f32) -> Color32 {
    let c = match t {
        Tono::Tinta => tinta(),
        Tono::Suave => tinta_suave(),
        Tono::Acento => acento(),
        Tono::SobreAcento => sobre_acento(),
        Tono::Capa => capa(3),
        Tono::Fijo(c) => c,
    };
    if opacidad < 1.0 { c.gamma_multiply(opacidad) } else { c }
}

/// `vivo`: se puede pulsar.
fn piezas(p: &Pincel, c: &Complemento, ve: &Ve, portada: Option<&TextureHandle>, vivo: bool) -> Pulsado {
    let mut h = Pulsado::default();
    let g = p.ui.painter();
    for (i, q) in c.piezas.iter().enumerate() {
        if q.si.as_ref().is_some_and(|s| !s.vale(ve).si()) {
            continue;
        }
        let tono = color(q.color, q.opacidad);
        let (x, y) = q.en;
        // De 0 a 1; sin dato, vacía.
        let parte = |v: &Cuenta| (v.vale(ve).num().unwrap_or(0.0) / 100.0).clamp(0.0, 1.0) as f32;
        let zona = match &q.dibujo {
            Dibujo::Texto { texto, tam, ancho, alinea, letra, lineas, encoge } => rotulo(p, (x, y), texto, ve, (*tam, *ancho, *alinea, *letra, *lineas, *encoge), tono),
            Dibujo::Barra { tam: (w, h), valor, fondo, radio } => {
                let r = p.caja(x, y, *w, *h);
                g.rect_filled(r, p.radio(*radio), color(*fondo, q.opacidad));
                let v = parte(valor);
                if v > 0.0 {
                    let mut d = r;
                    if h > w {
                        d.min.y = r.bottom() - (r.height() * v).max(r.width().min(r.height()));
                    } else {
                        d.max.x = r.left() + (r.width() * v).max(r.height().min(r.width()));
                    }
                    g.rect_filled(d, p.radio(*radio), tono);
                }
                r
            }
            Dibujo::Anillo { radio, grosor, valor, fondo } => {
                let (o, r) = (p.en(x, y), radio * p.k);
                g.circle_stroke(o, r, Stroke::new(grosor * p.k, color(*fondo, q.opacidad)));
                let v = parte(valor);
                if v > 0.004 {
                    let n = (72.0 * v).ceil().max(1.0) as usize;
                    let v = (0..=n)
                        .map(|i| {
                            let a = v * TAU * i as f32 / n as f32 - FRAC_PI_2;
                            o + vec2(a.cos(), a.sin()) * r
                        })
                        .collect();
                    g.add(Shape::line(v, Stroke::new(grosor * p.k, tono)));
                }
                Rect::from_center_size(o, vec2(2.0, 2.0) * (r + grosor * p.k / 2.0))
            }
            Dibujo::Grafica { tam, valores, forma, grosor } => {
                let r = p.caja(x, y, tam.0, tam.1);
                if let Valor::Lista(v) = valores.vale(ve) {
                    grafica(p, r, &v, *forma, *grosor, tono);
                }
                r
            }
            Dibujo::Caja { tam, radio } => {
                let r = p.caja(x, y, tam.0, tam.1);
                g.rect_filled(r, p.radio(*radio), tono);
                r
            }
            Dibujo::Circulo { radio } => {
                g.circle_filled(p.en(x, y), radio * p.k, tono);
                Rect::from_center_size(p.en(x, y), vec2(2.0, 2.0) * *radio * p.k)
            }
            Dibujo::Raya { hasta, grosor } => {
                let (a, b) = (p.en(x, y), p.en(hasta.0, hasta.1));
                g.line_segment([a, b], Stroke::new(grosor * p.k, tono));
                Rect::from_two_pos(a, b)
            }
            Dibujo::Icono { icono, tam } => {
                let z = Rect::from_center_size(p.en(x, y), vec2(1.0, 1.0) * *tam * p.k);
                if p.sombra {
                    crate::glifo(g, z.center() + vec2(0.0, 1.5 * p.k), *icono, tam * p.k, Color32::from_black_alpha(130));
                }
                crate::glifo(g, z.center(), *icono, tam * p.k, tono);
                z
            }
            Dibujo::Imagen { tam, radio, imagen } => {
                let r = p.caja(x, y, tam.0, tam.1);
                let pon = |t: &TextureHandle| {
                    // Entera y sin deformar: lo que sobre de un lado se recorta.
                    let (a, b) = (t.aspect_ratio(), r.aspect_ratio());
                    let (w, h) = if a > b { (b / a, 1.0) } else { (1.0, a / b) };
                    egui::Image::new(t).uv(Rect::from_center_size(pos2(0.5, 0.5), vec2(w, h))).tint(Color32::WHITE.gamma_multiply(q.opacidad)).corner_radius(p.radio(*radio)).paint_at(p.ui, r);
                };
                match imagen {
                    Imagen::Cielo => {
                        if let Some((_, t)) = &ve.clima {
                            tablero::dibujar_cielo(g, r.center(), r.width().min(r.height()) / 2.0, tablero::cielo(t.codigo).0, t.de_dia);
                        }
                    }
                    Imagen::Portada => match portada {
                        Some(t) => pon(t),
                        None => {
                            g.rect_filled(r, p.radio(*radio), capa(2));
                            crate::glifo(g, r.center(), '\u{e8d6}', r.height() * 0.4, tinta_suave());
                        }
                    },
                    Imagen::Suya(n) => {
                        if let Some(t) = textura(p.ui, c, *n) {
                            pon(&t);
                        }
                    }
                }
                r
            }
        };
        if vivo && (q.abre.is_some() || q.hace.is_some()) {
            // Los muy pequeños se pueden pulsar igual.
            let falta = (vec2(22.0, 22.0) * p.k - zona.size()).max(egui::Vec2::ZERO) / 2.0;
            let r = p.ui.interact(zona.expand2(falta), Id::new(("ajeno", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            if r.clicked() {
                h.hace = q.hace;
                h.abre = q.abre.as_ref().and_then(|t| t.enlace(ve));
            }
        }
    }
    h
}

fn rotulo(p: &Pincel, (x, y): (f32, f32), t: &Plantilla, ve: &Ve, (tam, ancho, alinea, letra, lineas, encoge): (f32, f32, Alinea, Letra, usize, bool), c: Color32) -> Rect {
    let t = t.texto(ve);
    let ancho = ancho * p.k;
    let hacer = |tam: f32, c: Color32| {
        let l = p.letra_de(match letra {
            Letra::Normal => FontId::proportional(tam),
            Letra::Fuerte => crate::fuerte(tam),
            Letra::Titular => crate::titular(tam),
        });
        let mut j = egui::text::LayoutJob::simple(t.clone(), l, c, ancho);
        if lineas == 1 {
            j.break_on_newline = false;
            j.wrap = egui::text::TextWrapping::truncate_at_width(ancho);
        } else {
            j.wrap.max_rows = lineas;
        }
        j.halign = match alinea {
            Alinea::Izquierda => egui::Align::LEFT,
            Alinea::Centro => egui::Align::Center,
            Alinea::Derecha => egui::Align::RIGHT,
        };
        p.ui.fonts(|f| f.layout_job(j))
    };
    let mut g = hacer(tam, c);
    let mut suyo = tam;
    // Baja de tamaño hasta que quepa, sin llegar a no leerse.
    while encoge && g.elided && suyo > 9.0 {
        suyo = (suyo * 0.9).max(9.0);
        g = hacer(suyo, c);
    }
    // El que se ha encogido sigue a la altura del suyo.
    let en: Pos2 = p.en(x, y) + vec2(0.0, (tam - suyo) * p.k * 0.6);
    if p.sombra {
        p.ui.painter().galley(en + vec2(0.0, (1.5 * p.k).max(1.0)), hacer(suyo, Color32::from_black_alpha(130)), c);
    }
    let r = g.rect.translate(en.to_vec2());
    p.ui.painter().galley(en, g, c);
    r
}

fn grafica(p: &Pincel, r: Rect, v: &[f64], forma: Forma, grosor: f32, c: Color32) {
    let g = p.ui.painter();
    let (menos, mas) = v.iter().fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(*x), b.max(*x)));
    if v.len() < 2 {
        return;
    }
    let grosor = grosor * p.k;
    match forma {
        Forma::Linea => {
            let r = r.shrink(grosor);
            // Si no cambia nada, va por en medio.
            let alto = |x: f64| if mas - menos < 1e-12 { 0.5 } else { ((x - menos) / (mas - menos)) as f32 };
            let en = |(i, x): (usize, &f64)| pos2(r.left() + r.width() * i as f32 / (v.len() - 1) as f32, r.bottom() - r.height() * alto(*x));
            let puntos: Vec<Pos2> = v.iter().enumerate().map(en).collect();
            let fin = puntos[puntos.len() - 1];
            g.add(Shape::line(puntos, Stroke::new(grosor, c)));
            g.circle_filled(fin, grosor * 1.6, c);
        }
        Forma::Barras => {
            // Desde el cero, para que el doble se vea el doble.
            let (menos, mas) = (menos.min(0.0), mas.max(0.0).max(menos + 1e-12));
            let paso = r.width() / v.len() as f32;
            let ancho = (paso * 0.7).max(1.0);
            for (i, x) in v.iter().enumerate() {
                let a = |x: f64| r.bottom() - r.height() * ((x - menos) / (mas - menos)) as f32;
                let d = Rect::from_two_pos(pos2(r.left() + paso * i as f32 + (paso - ancho) / 2.0, a(*x)), pos2(r.left() + paso * i as f32 + (paso + ancho) / 2.0, a(0.0)));
                g.rect_filled(d, (ancho / 3.0).min(4.0 * p.k), c);
            }
        }
    }
}

/// La imagen del archivo, preparada una vez.
fn textura(ui: &egui::Ui, c: &Complemento, n: usize) -> Option<TextureHandle> {
    let (huella, b) = c.imagenes.get(n)?;
    let id = Id::new(("imagen de complemento", huella));
    if let Some(t) = ui.data(|d| d.get_temp::<Option<TextureHandle>>(id)) {
        return t;
    }
    let i = image::load_from_memory(b).ok().map(|i| i.to_rgba8());
    let t = i.map(|i| crate::textura(ui.ctx(), c.cual.id(), n as i32, &i));
    ui.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}
