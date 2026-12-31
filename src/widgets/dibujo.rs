//! Cómo se ve cada widget. Las medidas se dan sin escalar y `Pincel` las pasa a píxeles.

use super::caja::{self, Escritorio};
use super::{ajeno, cantada, mas, piezas, sonido, Clase, Fondo, Letra, Widget};
use crate::tablero::{self, Equipo, Medidor, Musica, Orden, Tablero};
use crate::{tema, tono};
use crate::tono::{acento, capa, segundo, sobre_acento, vivo};
use crate::{blanco, idioma, fuerte, titular, dia_semana, dias_del_mes, tinta, tinta_suave};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Id, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2};
use std::time::Duration;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Lo que comparten todos: se mira una vez aunque haya varios.
#[derive(Default)]
pub struct Datos {
    pub tablero: Tablero,
    pub medidor: Medidor,
    pub equipo: Equipo,
    pub escritorio: Escritorio,
    pub letra: crate::letra::Buscador,
    /// El que se dibuja lleva debajo el cristal líquido, y con texto oscuro o no.
    pub vidrio: Option<bool>,
    /// El que se está cambiando en el escritorio.
    pub edita: Option<u32>,
    pub desde: Option<std::time::Instant>,
    pub estelas: Vec<super::sonido::Estela>,
}

/// Lo que ha pasado al dibujarlo.
#[derive(Default)]
pub struct Hecho {
    /// Se ha empezado a arrastrar.
    pub arrastra: bool,
    /// Hay que abrir el pronóstico de la barra.
    pub pronostico: bool,
    /// Se ha escrito en la nota.
    pub escrito: bool,
    /// Lo que se ha pulsado en una caja.
    pub abre: Option<String>,
    /// Un enlace pulsado.
    pub web: Option<String>,
    /// Cuándo hay que volver a dibujarlo aunque nadie lo toque.
    pub luego: Option<Duration>,
}

pub(super) struct Pincel<'a> {
    pub ui: &'a Ui,
    pub k: f32,
    /// Sin fondo, las letras llevan sombra para leerse sobre cualquier imagen.
    pub sombra: bool,
    /// La elegida para este widget.
    letra: Option<FontFamily>,
    pub propia: Option<Letra>,
    /// Dónde cae su esquina: cero, menos en las vistas previas.
    pub origen: Vec2,
}

impl Pincel<'_> {
    pub fn de_muestra(ui: &Ui, origen: Vec2, k: f32) -> Pincel<'_> {
        Pincel { ui, k, sombra: false, letra: None, propia: None, origen }
    }

    pub fn en(&self, x: f32, y: f32) -> Pos2 {
        pos2(x * self.k, y * self.k) + self.origen
    }

    pub fn caja(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.en(x, y), vec2(w, h) * self.k)
    }

    pub fn radio(&self, r: f32) -> CornerRadius {
        CornerRadius::same((r * self.k).round().min(255.0) as u8)
    }

    /// La letra a la escala de este widget y, si tiene una propia, con ella.
    pub fn letra_de(&self, l: FontId) -> FontId {
        FontId::new(l.size * self.k, self.letra.clone().unwrap_or(l.family))
    }

    /// Cuánto hay que achicar ese titular para que quepa a lo ancho; si cabe, nada.
    pub fn cabe(&self, t: &str, tam: f32, ancho: f32) -> f32 {
        // Medido en pequeño: a tamaño real solo gastaría memoria.
        let l = self.letra_de(crate::titular(40.0 / self.k));
        let w = self.ui.painter().layout_no_wrap(t.into(), l, Color32::WHITE).size().x * tam / 40.0;
        (ancho / w.max(1.0)).min(1.0)
    }

    /// El mismo, con sombra en los textos o sin ella.
    pub fn con_sombra(&self, sombra: bool) -> Pincel<'_> {
        Pincel { ui: self.ui, k: self.k, sombra, letra: self.letra.clone(), propia: self.propia, origen: self.origen }
    }

    /// Una línea de texto; si pasa de `ancho`, termina en puntos suspensivos.
    #[allow(clippy::too_many_arguments)]
    pub fn texto(&self, x: f32, y: f32, a: Align2, t: &str, tam: f32, c: Color32, ancho: f32) {
        self.texto_en(x, y, a, t, FontId::proportional(tam), c, ancho)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn texto_en(&self, x: f32, y: f32, a: Align2, t: &str, letra: FontId, c: Color32, ancho: f32) {
        let letra = self.letra_de(letra);
        let poner = |c: Color32, d: f32| {
            let g = tablero::recortado_en(self.ui, t, letra.clone(), c, ancho * self.k);
            let r = a.anchor_size(self.en(x, y) + vec2(0.0, d), g.size());
            self.ui.painter().galley(r.min, g, c);
        };
        if self.sombra {
            poner(Color32::from_black_alpha(130), (1.5 * self.k).max(1.0));
        }
        poner(c, 0.0);
    }

    pub fn boton(&self, nombre: &str, i: usize, c: Pos2, r: f32) -> Response {
        let z = Rect::from_center_size(c, vec2(2.0, 2.0) * r * self.k);
        self.ui.interact(z, Id::new((nombre, i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand)
    }
}

pub(super) struct Ahora {
    pub ano: i32,
    pub mes: u32,
    pub dia: u32,
    pub semana: usize,
    pub hora: u32,
    pub minuto: u32,
    pub segundo: u32,
}

pub(super) fn ahora() -> (Ahora, Duration) {
    #[allow(unused_mut)]
    let mut t = unsafe { GetLocalTime() };
    // En las pruebas, otro momento: año, mes, día, día de la semana, hora y minuto.
    #[cfg(test)]
    if let Some(v) = std::env::var("MOMENTO").ok().and_then(|m| serde_json::from_str::<[u16; 6]>(&m).ok()) {
        (t.wYear, t.wMonth, t.wDay, t.wDayOfWeek, t.wHour, t.wMinute) = (v[0], v[1], v[2], v[3], v[4], v[5]);
    }
    let falta = 60_000 - (t.wSecond as u64 * 1000 + t.wMilliseconds as u64).min(59_999);
    let a = Ahora {
        ano: t.wYear as i32,
        mes: (t.wMonth as u32).clamp(1, 12),
        dia: t.wDay as u32,
        semana: t.wDayOfWeek as usize % 7,
        hora: t.wHour as u32,
        minuto: t.wMinute as u32,
        segundo: (t.wSecond as u32).min(59),
    };
    (a, Duration::from_millis(falta + 15))
}

/// Sin fondo, el texto va sobre la imagen del escritorio: siempre en blanco, con su sombra.
pub fn pintar(ui: &mut Ui, w: &mut Widget, d: &mut Datos, k: f32, tam: (f32, f32)) -> Hecho {
    tono::con(w.color.map_or(0, |c| c.valor()), || match d.vidrio.filter(|_| w.fondo == Fondo::Liquido) {
        Some(claro) => tema::sobre_vidrio(claro, || pintar_todo(ui, w, d, k, tam)),
        None => tema::a_oscuras(w.fondo == Fondo::Nada, || pintar_todo(ui, w, d, k, tam)),
    })
}

fn pintar_todo(ui: &mut Ui, w: &mut Widget, d: &mut Datos, k: f32, (ancho, alto): (f32, f32)) -> Hecho {
    let todo = Rect::from_min_size(Pos2::ZERO, vec2(ancho, alto) * k);
    let familia = w.letra.map(|l| l.familia());
    let p = Pincel { ui, k, sombra: w.fondo == Fondo::Nada, letra: familia.clone(), propia: w.letra, origen: Vec2::ZERO };
    let fondo = match w.fondo {
        // Casi invisible, pero así también se puede coger por los huecos.
        Fondo::Nada => Color32::from_rgba_premultiplied(0, 0, 0, 1),
        Fondo::Liquido if tema::vidrio() => Color32::TRANSPARENT,
        // El líquido, mientras no se sabe qué hay detrás.
        Fondo::Cristal | Fondo::Liquido => capa(0).gamma_multiply(if tema::claro() { 0.90 } else { 0.80 }),
        Fondo::Solido => capa(0),
    };
    let r = p.radio(24.0);
    // El líquido ya trae su forma.
    let r = if tema::aya() && w.fondo != Fondo::Liquido { CornerRadius { ne: crate::pluma::punta_de(r.ne), ..r } } else { r };
    ui.painter().rect_filled(todo, r, fondo);
    // Debajo de todo lo demás: lo que no pulse un botón, lo arrastra.
    let base = ui.interact(todo, Id::new("base"), Sense::click_and_drag());
    let mut h = Hecho { arrastra: base.drag_started_by(egui::PointerButton::Primary), ..Default::default() };
    match w.clase {
        Clase::Reloj => reloj(&p, w.estilo, &mut h),
        Clase::Horas | Clase::Minutos => {
            let (t, falta) = ahora();
            h.luego = Some(falta);
            piezas::suelta(&p, w.estilo, &t, w.clase == Clase::Minutos);
        }
        Clase::Fecha => {
            let (t, falta) = ahora();
            h.luego = Some(falta);
            piezas::fecha(&p, w.estilo, &t, w.estilo == 8 && d.tablero.al_sur());
        }
        Clase::Calendario => calendario(&p, w.estilo, &mut h),
        Clase::Tiempo => {
            tiempo(&p, w.estilo, d, &mut h);
            h.pronostico = base.on_hover_cursor(CursorIcon::PointingHand).clicked();
        }
        Clase::Musica => musica(&p, w.estilo, d, &mut h),
        Clase::Visualizador => sonido::visualizador(&p, w.id, w.estilo, w.sonido, d, &mut h),
        Clase::Cancion => cantada::letra(&p, w.estilo, d, &mut h),
        Clase::Equipo => equipo(&p, w.estilo, d.equipo, &mut h),
        Clase::Ajeno(c) => ajeno::pintar::widget(&p, w, c, d, &base, &mut h),
        Clase::Caja => {
            let sombra = p.sombra;
            iconos(ui, w, k, sombra, familia, &mut d.escritorio, &mut h);
        }
        Clase::Nota => {
            let sombra = p.sombra;
            nota(ui, w, k, sombra, familia, &mut h);
        }
        Clase::Texto => {
            let sombra = p.sombra;
            rotulo(ui, w, k, sombra, familia, &mut h);
        }
    }
    h
}

fn reloj(p: &Pincel, estilo: usize, h: &mut Hecho) {
    let (t, falta) = ahora();
    h.luego = Some(falta);
    let fecha = idioma::fecha(t.semana, t.dia, t.mes as usize);
    let c = Align2::CENTER_CENTER;
    match estilo {
        0 => {
            p.texto_en(141.0, 47.0, Align2::RIGHT_CENTER, &format!("{:02}", t.hora), titular(56.0), acento(), 140.0);
            p.texto_en(159.0, 47.0, Align2::LEFT_CENTER, &format!("{:02}", t.minuto), titular(56.0), tinta(), 140.0);
            for y in [36.0, 58.0] {
                p.ui.painter().circle_filled(p.en(150.0, y), 3.2 * p.k, segundo());
            }
            p.texto_en(150.0, 95.0, c, &fecha, fuerte(14.0), if p.sombra { tinta() } else { segundo() }, 270.0);
        }
        1 => {
            p.texto_en(72.0, 52.0, c, &format!("{:02}", t.hora), titular(68.0), acento(), 143.0);
            p.texto_en(72.0, 118.0, c, &format!("{:02}", t.minuto), titular(68.0), tinta(), 143.0);
            p.texto(72.0, 175.0, c, &format!("{} {}", idioma::dias()[t.semana], t.dia), 14.0, segundo(), 140.0);
        }
        3.. => mas::reloj(p, estilo, &t, h),
        _ => {
            let (o, r) = (p.en(72.0, 72.0), 58.0 * p.k);
            let g = p.ui.painter();
            let punta = |v: f32, l: f32| {
                let a = v * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                o + vec2(a.cos(), a.sin()) * r * l
            };
            for i in 0..12 {
                let grande = i % 3 == 0;
                let v = i as f32 / 12.0;
                g.line_segment([punta(v, if grande { 0.84 } else { 0.92 }), punta(v, 1.0)], Stroke::new(if grande { 2.6 } else { 1.4 } * p.k, if grande { tinta() } else { blanco(110) }));
            }
            let aguja = |v: f32, l: f32, ancho: f32, c: Color32| {
                let (a, b) = (punta(v, -0.12), punta(v, l));
                g.line_segment([a, b], Stroke::new(ancho * p.k, c));
                for q in [a, b] {
                    g.circle_filled(q, ancho * p.k / 2.0, c);
                }
            };
            aguja((t.hora % 12) as f32 / 12.0 + t.minuto as f32 / 720.0, 0.50, 5.0, tinta());
            aguja(t.minuto as f32 / 60.0, 0.76, 3.4, acento());
            g.circle_filled(o, 4.6 * p.k, tinta());
        }
    }
}

fn calendario(p: &Pincel, estilo: usize, h: &mut Hecho) {
    let (t, falta) = ahora();
    h.luego = Some(falta);
    let c = Align2::CENTER_CENTER;
    if estilo == 1 {
        p.texto(72.0, 26.0, c, idioma::dias_largo()[t.semana], 14.0, segundo(), 136.0);
        p.texto_en(72.0, 74.0, c, &t.dia.to_string(), titular(58.0), acento(), 136.0);
        p.texto(72.0, 120.0, c, idioma::meses_largo()[t.mes as usize - 1], 14.0, tinta_suave(), 136.0);
        return;
    }
    p.texto(28.0, 26.0, Align2::LEFT_CENTER, &idioma::mes_y_ano(idioma::meses_largo()[t.mes as usize - 1], t.ano), 15.0, segundo(), 216.0);
    let x = |col: u32| 17.0 + 38.0 * (col as f32 + 0.5);
    for (i, d) in idioma::dias_corto().iter().enumerate() {
        p.texto(x(i as u32), 55.0, c, d, 10.5, tinta_suave(), 32.0);
    }
    let primero = dia_semana(t.ano, t.mes, 1);
    for d in 1..=dias_del_mes(t.ano, t.mes) {
        let n = primero + d - 1;
        let (px, py) = (x(n % 7), 82.0 + 31.0 * (n / 7) as f32);
        let hoy = d == t.dia;
        if hoy {
            p.ui.painter().circle_filled(p.en(px, py), 13.5 * p.k, acento());
        }
        let tono = if hoy { sobre_acento() } else if n % 7 == 0 { tinta_suave() } else { tinta() };
        p.texto(px, py, c, &d.to_string(), 13.0, tono, 32.0);
    }
}

fn tiempo(p: &Pincel, estilo: usize, d: &mut Datos, h: &mut Hecho) {
    let (lugar, t) = d.tablero.clima(p.ui.ctx());
    h.luego = Some(Duration::from_secs(60));
    let (izq, der, c) = (Align2::LEFT_CENTER, Align2::RIGHT_CENTER, Align2::CENTER_CENTER);
    let (w, alto) = Clase::Tiempo.medida(estilo);
    let g = p.ui.painter();
    let (Some(lugar), t) = (lugar, t) else {
        tablero::dibujar_cielo(g, p.en(w / 2.0, alto / 2.0 - 24.0), 24.0 * p.k, tablero::Cielo::Claros, true);
        p.texto(w / 2.0, alto / 2.0 + 20.0, c, crate::di("Elegir ciudad"), 14.0, tinta(), w - 20.0);
        p.texto(w / 2.0, alto / 2.0 + 40.0, c, crate::di("Pulsa aquí"), 12.0, tinta_suave(), w - 20.0);
        return;
    };
    let Some(t) = t else {
        p.texto(w / 2.0, alto / 2.0 - 8.0, c, &lugar, 15.0, tinta(), w - 24.0);
        p.texto(w / 2.0, alto / 2.0 + 14.0, c, crate::di("Consultando el tiempo…"), 12.0, tinta_suave(), w - 20.0);
        return;
    };
    let (que, dicho) = tablero::cielo(t.codigo);
    if estilo == 1 {
        p.texto(16.0, 20.0, izq, &lugar, 13.5, tinta(), w - 32.0);
        tablero::dibujar_cielo(g, p.en(38.0, 60.0), 22.0 * p.k, que, t.de_dia);
        p.texto(70.0, 58.0, izq, &format!("{}°", t.temp), 36.0, tinta(), 74.0);
        p.texto(16.0, 95.0, izq, dicho, 13.0, tinta(), w - 32.0);
        if let Some(d) = t.dias.first() {
            p.texto(16.0, 113.0, izq, &crate::frase!("Máx. {}°  Mín. {}°", d.max, d.min), 11.5, tinta_suave(), w - 24.0);
        }
        p.texto(16.0, 132.0, izq, "Open-Meteo.com", 8.5, blanco(90), 120.0);
        return;
    }
    if estilo == 2 {
        p.texto_en(18.0, 34.0, izq, &format!("{}°", t.temp), titular(34.0), tinta(), 104.0);
        tablero::dibujar_cielo(g, p.en(154.0, 36.0), 23.0 * p.k, que, t.de_dia);
        p.texto(18.0, 65.0, izq, dicho, 12.5, tinta_suave(), w - 36.0);
        p.texto(18.0, 82.0, izq, "Open-Meteo.com", 7.5, blanco(90), 100.0);
        return;
    }
    tablero::dibujar_cielo(g, p.en(40.0, 40.0), 24.0 * p.k, que, t.de_dia);
    p.texto(76.0, 34.0, izq, &format!("{}°", t.temp), 34.0, tinta(), 80.0);
    p.texto(76.0, 60.0, izq, dicho, 12.5, tinta_suave(), 110.0);
    p.texto(284.0, 26.0, der, &lugar, 13.5, tinta(), 130.0);
    p.texto(284.0, 45.0, der, &crate::frase!("Sensación {}°", t.sensacion), 11.5, tinta_suave(), 120.0);
    p.texto(284.0, 60.0, der, &crate::frase!("Viento {} km/h", t.viento), 11.5, tinta_suave(), 120.0);
    let paso = 268.0 / t.dias.len().clamp(1, 5) as f32;
    for (i, d) in t.dias.iter().take(5).enumerate() {
        let x = 16.0 + paso * (i as f32 + 0.5);
        p.texto(x, 86.0, c, tablero::nombre_dia(i, d), 11.5, tinta_suave(), paso);
        tablero::dibujar_cielo(g, p.en(x, 108.0), 11.0 * p.k, tablero::cielo(d.codigo).0, true);
        p.texto(x, 132.0, c, &format!("{}° {}°", d.max, d.min), 12.0, tinta(), paso);
    }
    // Lo pide la licencia de los datos; el enlace está en el pronóstico, que se abre al pulsar.
    p.texto(284.0, 149.0, der, "Open-Meteo.com", 8.5, blanco(90), 120.0);
}

/// Un solo botón, sobre la portada: para o sigue.
pub(super) fn punteo(p: &Pincel, m: &Musica, d: &mut Datos, (x, y): (f32, f32), r: f32) {
    let c = p.en(x, y);
    let b = p.boton("portada", 0, c, r);
    if !m.sonando || b.hovered() {
        p.ui.painter().circle_filled(c, r * p.k, Color32::from_black_alpha(if b.hovered() { 170 } else { 120 }));
        tema::a_oscuras(true, || tablero::boton_de_musica(p.ui.painter(), c, Orden::Pausa, m.sonando, p.k * 1.3));
    }
    if b.clicked() {
        d.tablero.mandar(Orden::Pausa);
    }
}

pub(super) fn mandos(p: &Pincel, m: &Musica, d: &mut Datos, x: f32, y: f32, paso: f32) {
    for (i, o) in [Orden::Anterior, Orden::Pausa, Orden::Siguiente].into_iter().enumerate() {
        let c = p.en(x + paso * i as f32, y);
        let r = p.boton("mando", i, c, 15.0);
        if r.hovered() {
            p.ui.painter().circle_filled(c, 15.0 * p.k, blanco(30));
        }
        tablero::boton_de_musica(p.ui.painter(), c, o, m.sonando, p.k);
        if r.clicked() {
            d.tablero.mandar(o);
        }
    }
}

fn musica(p: &Pincel, estilo: usize, d: &mut Datos, h: &mut Hecho) {
    let (m, foto) = d.tablero.musica(p.ui.ctx());
    let (w, alto) = Clase::Musica.medida(estilo);
    let g = p.ui.painter();
    let nota = |c: Pos2, tam: f32| {
        g.text(c, Align2::CENTER_CENTER, "♪", FontId::proportional(tam * p.k), tinta_suave());
    };
    let Some(m) = m else {
        if estilo == 2 || estilo == 3 {
            if estilo == 2 {
                vinilo(p, None, 0.0);
            } else {
                let caja = p.caja(14.0, 14.0, 172.0, 172.0);
                g.rect_filled(caja, p.radio(14.0), blanco(14));
                nota(caja.center(), 54.0);
            }
            p.texto(w / 2.0, alto - 52.0, Align2::CENTER_CENTER, crate::di("No suena nada"), 13.0, tinta_suave(), w - 20.0);
            return;
        }
        if estilo == 9 {
            mas::inclinada(p, None, None, 0.0, d);
            return;
        }
        nota(p.en(w / 2.0, alto / 2.0 - 14.0), 30.0);
        p.texto(w / 2.0, alto / 2.0 + 20.0, Align2::CENTER_CENTER, crate::di("No suena nada"), 13.0, tinta_suave(), w - 20.0);
        return;
    };
    let parte = if m.dura > 1.0 { (m.segundo() / m.dura) as f32 } else { 0.0 };
    // El progreso se mueve poco: con una vez por segundo se ve continuo.
    h.luego = (m.sonando && m.dura > 1.0).then_some(Duration::from_secs(1));
    if estilo >= 5 {
        return mas::musica(p, estilo, &m, foto.as_ref(), d, h);
    }
    if estilo == 1 {
        let todo = p.caja(0.0, 0.0, w, alto);
        match &foto {
            Some(t) => egui::Image::new(t).corner_radius(p.radio(18.0)).paint_at(p.ui, todo),
            None => nota(p.en(w / 2.0, 70.0), 54.0),
        }
        // Un degradado para que las letras se lean sobre cualquier portada, con las esquinas de abajo redondas.
        let (arriba, r) = (72.0, 18.0);
        let mut puntos = vec![vec2(w, arriba)];
        for (cx, de) in [(w - r, 0.0), (r, 90.0)] {
            puntos.extend((0..=8).map(|i| {
                let a = (de + 11.25 * i as f32).to_radians();
                vec2(cx + r * a.cos(), alto - r + r * a.sin())
            }));
        }
        puntos.push(vec2(0.0, arriba));
        let mut malla = egui::Mesh::default();
        for q in &puntos {
            malla.colored_vertex(p.en(q.x, q.y), Color32::from_black_alpha((225.0 * (q.y - arriba) / (alto - arriba)) as u8));
        }
        (1..puntos.len() as u32 - 1).for_each(|i| malla.add_triangle(0, i, i + 1));
        g.add(malla);
        p.texto_en(14.0, 126.0, Align2::LEFT_CENTER, &m.titulo, fuerte(14.0), Color32::WHITE, w - 28.0);
        p.texto(14.0, 145.0, Align2::LEFT_CENTER, &m.artista, 12.0, blanco(190), w - 28.0);
        mandos(p, &m, d, w / 2.0 - 38.0, 171.0, 38.0);
        if m.dura > 1.0 {
            tablero::barra(g, p.caja(16.0, 189.0, w - 32.0, 2.5), parte, acento());
        }
        return;
    }
    let hora = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
    let c = Align2::CENTER_CENTER;
    if estilo == 2 {
        vinilo(p, foto.as_ref(), parte);
        p.texto_en(w / 2.0, 194.0, c, &m.titulo, fuerte(14.0), tinta(), w - 24.0);
        p.texto(w / 2.0, 213.0, c, &m.artista, 12.0, tinta_suave(), w - 24.0);
        mandos(p, &m, d, w / 2.0 - 38.0, 244.0, 38.0);
        return;
    }
    if estilo == 3 {
        let caja = p.caja(14.0, 14.0, 172.0, 172.0);
        match &foto {
            Some(t) => egui::Image::new(t).corner_radius(p.radio(14.0)).paint_at(p.ui, caja),
            None => {
                g.rect_filled(caja, p.radio(14.0), blanco(14));
                nota(caja.center(), 54.0);
            }
        }
        p.texto_en(16.0, 205.0, Align2::LEFT_CENTER, &m.titulo, fuerte(16.0), tinta(), w - 32.0);
        p.texto(16.0, 225.0, Align2::LEFT_CENTER, &m.artista, 12.5, tinta_suave(), w - 32.0);
        if m.dura > 1.0 {
            tablero::barra(g, p.caja(16.0, 241.0, w - 32.0, 3.0), parte, acento());
            p.texto(16.0, 254.0, Align2::LEFT_CENTER, &hora(m.segundo()), 10.0, tinta_suave(), 60.0);
            p.texto(w - 16.0, 254.0, Align2::RIGHT_CENTER, &hora(m.dura), 10.0, tinta_suave(), 60.0);
        }
        mandos(p, &m, d, w / 2.0 - 38.0, 270.0, 38.0);
        return;
    }
    if estilo == 4 {
        p.texto_en(18.0, 21.0, Align2::LEFT_CENTER, &m.titulo, fuerte(13.5), tinta(), 166.0);
        p.texto(18.0, 39.0, Align2::LEFT_CENTER, &m.artista, 11.5, tinta_suave(), 166.0);
        mandos(p, &m, d, 206.0, 29.0, 34.0);
        onda(p, &m.clave(), parte);
        return;
    }
    let caja = p.caja(14.0, 14.0, 80.0, 80.0);
    match &foto {
        Some(t) => egui::Image::new(t).corner_radius(p.radio(11.0)).paint_at(p.ui, caja),
        None => {
            g.rect_filled(caja, p.radio(11.0), blanco(14));
            nota(caja.center(), 30.0);
        }
    }
    p.texto_en(108.0, 26.0, Align2::LEFT_CENTER, &m.titulo, fuerte(14.0), tinta(), 178.0);
    p.texto(108.0, 45.0, Align2::LEFT_CENTER, &m.artista, 12.0, tinta_suave(), 178.0);
    mandos(p, &m, d, 121.0, 71.0, 33.0);
    if m.dura > 1.0 {
        p.texto(286.0, 72.0, Align2::RIGHT_CENTER, &format!("{} / {}", hora(m.segundo()), hora(m.dura)), 11.0, tinta_suave(), 90.0);
        tablero::barra(g, p.caja(108.0, 91.0, 178.0, 3.0), parte, acento());
    }
}

/// Un disco con la portada en el centro y, alrededor, lo que lleva la canción. No gira: así no gasta.
fn vinilo(p: &Pincel, foto: Option<&egui::TextureHandle>, parte: f32) {
    let (g, k, o) = (p.ui.painter(), p.k, p.en(100.0, 96.0));
    g.circle_filled(o, 76.0 * k, Color32::from_rgb(15, 15, 19));
    for i in 0..7 {
        g.circle_stroke(o, (40.0 + 5.2 * i as f32) * k, Stroke::new(1.0f32, Color32::from_white_alpha(if i % 3 == 0 { 26 } else { 13 })));
    }
    let arco = |r: f32, de: f32, hasta: f32, ancho: f32, c: Color32| {
        let n = ((hasta - de).abs() * 72.0).ceil().max(1.0) as usize;
        let punto = |i: usize| {
            let a = (de + (hasta - de) * i as f32 / n as f32) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
            o + vec2(a.cos(), a.sin()) * r * k
        };
        g.add(Shape::line((0..=n).map(punto).collect(), Stroke::new(ancho * k, c)));
    };
    // El brillo de la luz sobre los surcos.
    for de in [0.06, 0.56] {
        for i in 0..5 {
            let d = 0.012 * i as f32;
            arco(56.0, de + d, de + 0.12 - d, 34.0, Color32::from_white_alpha(3));
        }
    }
    let centro = Rect::from_center_size(o, vec2(68.0, 68.0) * k);
    match foto {
        Some(t) => egui::Image::new(t).corner_radius(p.radio(34.0)).paint_at(p.ui, centro),
        None => drop(g.circle_filled(o, 34.0 * k, acento())),
    }
    g.circle_filled(o, 4.5 * k, Color32::from_rgb(15, 15, 19));
    g.circle_stroke(o, 81.0 * k, Stroke::new(3.0 * k, blanco(34)));
    if parte > 0.002 {
        arco(81.0, 0.0, parte.min(1.0), 3.0, acento());
    }
}

/// Barras de alturas distintas para cada canción, encendidas hasta donde va. Son un adorno: no miran el sonido.
fn onda(p: &Pincel, cual: &str, parte: f32) {
    onda_en(p, cual, parte, (18.0, 74.0, 264.0))
}

/// Dónde empieza, a qué altura va por el medio y cuánto mide.
pub(super) fn onda_en(p: &Pincel, cual: &str, parte: f32, (de, medio, largo): (f32, f32, f32)) {
    let cuantas = (largo / 6.0) as usize;
    let mut s = cual.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)) | 1;
    let mut antes = 0.5;
    for i in 0..cuantas {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        // Cada una se parece algo a la de al lado, y los extremos bajan.
        antes = antes * 0.45 + (s % 1000) as f32 / 1000.0 * 0.55;
        let x = (i as f32 + 0.5) / cuantas as f32;
        let alto = 4.0 + 30.0 * antes * (x * std::f32::consts::PI).sin().powf(0.45);
        let r = Rect::from_center_size(p.en(de + largo * x, medio), vec2(3.2, alto) * p.k);
        p.ui.painter().rect_filled(r, p.radio(1.6), if x <= parte { acento() } else { blanco(46) });
    }
}

fn equipo(p: &Pincel, estilo: usize, e: Equipo, h: &mut Hecho) {
    h.luego = Some(Duration::from_secs(2));
    let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
    let parte = |(a, b): (u64, u64)| if b == 0 { 0.0 } else { a as f32 / b as f32 };
    let filas = [
        (crate::di("Procesador"), e.procesador, String::new()),
        (crate::di("Memoria"), parte(e.memoria), crate::idioma::con_coma(format!("{:.1} GB", gb(e.memoria.0)))),
        (crate::di("Disco"), parte(e.disco), format!("{:.0} GB", gb(e.disco.0))),
    ];
    let g = p.ui.painter();
    for (i, (n, v, t)) in filas.into_iter().enumerate() {
        let tono = if v > 0.9 { vivo(Color32::from_rgb(255, 140, 120)) } else { acento() };
        let tanto = format!("{:.0} %", v * 100.0);
        if estilo == 1 {
            let y = 28.0 + 38.0 * i as f32;
            p.texto(18.0, y, Align2::LEFT_CENTER, n, 13.0, tinta(), 100.0);
            p.texto(282.0, y, Align2::RIGHT_CENTER, &if t.is_empty() { tanto } else { format!("{t} · {tanto}") }, 12.0, tinta_suave(), 140.0);
            tablero::barra(g, p.caja(18.0, y + 13.0, 264.0, 4.0), v, tono);
            continue;
        }
        let x = 54.0 + 96.0 * i as f32;
        let (o, r) = (p.en(x, 48.0), 30.0 * p.k);
        let arco = |hasta: f32, c: Color32| {
            let n = (48.0 * hasta).ceil().max(1.0) as usize;
            let v: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = hasta * std::f32::consts::TAU * i as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
                    o + vec2(a.cos(), a.sin()) * r
                })
                .collect();
            g.add(Shape::line(v, Stroke::new(6.0 * p.k, c)));
        };
        g.circle_stroke(o, r, Stroke::new(6.0 * p.k, capa(3)));
        if v > 0.004 {
            arco(v.min(1.0), tono);
        }
        p.texto_en(x, 48.0, Align2::CENTER_CENTER, &format!("{:.0}", v * 100.0), fuerte(17.0), tinta(), 60.0);
        p.texto_en(x, 98.0, Align2::CENTER_CENTER, n, fuerte(12.0), tinta_suave(), 92.0);
    }
}

fn nota(ui: &mut Ui, w: &mut Widget, k: f32, sombra: bool, familia: Option<FontFamily>, h: &mut Hecho) {
    let titulo = w.estilo == 1;
    if w.estilo == 2 {
        return tareas(ui, w, k, familia, h);
    }
    let (ancho, alto) = w.clase.medida(w.estilo);
    // Un papel de color, con la letra oscura.
    let papel = w.estilo == 3;
    let sombra = sombra && !papel;
    if papel {
        let c = acento();
        let r = Rect::from_min_size(Pos2::ZERO, vec2(ancho, alto) * k);
        ui.painter().rect_filled(r, CornerRadius::same((10.0 * k) as u8), c.lerp_to_gamma(Color32::WHITE, 0.45));
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width(), 20.0 * k)), CornerRadius { nw: (10.0 * k) as u8, ne: (10.0 * k) as u8, sw: 0, se: 0 }, c.lerp_to_gamma(Color32::WHITE, 0.18));
    }
    let tinta_ = if papel { Color32::from_rgb(34, 30, 42) } else { tinta() };
    // El margen queda libre para arrastrarla.
    let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(ancho, alto) * k).shrink2(vec2(16.0, if titulo { 14.0 } else if papel { 30.0 } else { 22.0 }) * k);
    if !titulo && !papel {
        let raya = Rect::from_center_size(pos2(ancho / 2.0 * k, 11.0 * k), vec2(34.0, 4.0) * k);
        ui.painter().rect_filled(raya, CornerRadius::same(2), acento().gamma_multiply(0.7));
    }
    let letra = FontId::new(if titulo { 27.0 } else { 14.5 } * k, familia.unwrap_or_default());
    if sombra && !w.texto.is_empty() {
        let mut j = egui::text::LayoutJob::simple(w.texto.clone(), letra.clone(), Color32::from_black_alpha(130), if titulo { f32::INFINITY } else { r.width() });
        j.wrap.max_rows = if titulo { 1 } else { usize::MAX };
        let g = ui.fonts(|f| f.layout_job(j));
        ui.painter().with_clip_rect(r.expand(2.0)).galley(r.min + vec2(0.0, 1.5 * k), g, Color32::BLACK);
    }
    let editor = if titulo { egui::TextEdit::singleline(&mut w.texto) } else { egui::TextEdit::multiline(&mut w.texto) };
    let editor = editor
        .id(Id::new("nota"))
        .frame(false)
        .margin(egui::Margin::ZERO)
        .font(letra)
        .text_color(tinta_)
        .hint_text(egui::RichText::new(if titulo { crate::di("Un título") } else { crate::di("Escribe aquí…") }).color(tinta_.gamma_multiply(0.5)))
        .char_limit(4000)
        .desired_width(r.width());
    let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(r));
    let barra = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
    h.escrito = if titulo {
        hijo.add(editor).changed()
    } else {
        egui::ScrollArea::vertical().scroll_bar_visibility(barra).show(&mut hijo, |ui| ui.add_sized(r.size(), editor).changed()).inner
    };
}

/// Una tarea hecha lleva delante este carácter, que no se ve ni ocupa.
const HECHA: char = '\u{200B}';

/// Una lista de tareas: cada línea tiene su círculo, y al pulsarlo queda tachada.
fn tareas(ui: &mut Ui, w: &mut Widget, k: f32, familia: Option<FontFamily>, h: &mut Hecho) {
    let (ancho, alto) = w.clase.medida(w.estilo);
    let quedan = w.texto.lines().filter(|l| !l.trim_matches([HECHA, ' ']).is_empty() && !l.starts_with(HECHA)).count();
    let p = Pincel { ui, k, sombra: w.fondo == Fondo::Nada, letra: familia.clone(), propia: w.letra, origen: Vec2::ZERO };
    p.texto_en(20.0, 22.0, Align2::LEFT_CENTER, crate::di("Tareas"), fuerte(14.0), if p.sombra { tinta() } else { segundo() }, 160.0);
    p.texto(280.0, 22.0, Align2::RIGHT_CENTER, &match quedan { 0 => crate::di("Todo hecho").into(), 1 => crate::di("Queda 1").into(), n => crate::frase!("Quedan {n}") }, 12.0, tinta_suave(), 120.0);
    let r = Rect::from_min_max(pos2(16.0, 40.0) * k, pos2(ancho - 14.0, alto - 12.0) * k);
    let letra = FontId::new(14.0 * k, familia.unwrap_or_default());
    let mut tachar = |ui: &Ui, t: &str, ancho: f32| {
        let mut j = egui::text::LayoutJob::default();
        j.wrap.max_width = ancho;
        for l in t.split_inclusive('\n') {
            let hecha = l.starts_with(HECHA);
            let color = if hecha { tinta_suave() } else { tinta() };
            let raya = if hecha { Stroke::new(1.0f32, color) } else { Stroke::NONE };
            let mut f = egui::TextFormat { font_id: letra.clone(), color, strikethrough: raya, ..Default::default() };
            f.line_height = Some(23.0 * k);
            j.append(l, 0.0, f);
        }
        ui.fonts(|f| f.layout_job(j))
    };
    let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(r));
    let barra = egui::scroll_area::ScrollBarVisibility::AlwaysHidden;
    let mut cambia = None;
    egui::ScrollArea::vertical().scroll_bar_visibility(barra).show(&mut hijo, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(28.0 * k);
            let e = egui::TextEdit::multiline(&mut w.texto)
                .id(Id::new("nota"))
                .frame(false)
                .margin(egui::Margin::ZERO)
                .layouter(&mut tachar)
                .hint_text(egui::RichText::new(crate::di("Escribe una tarea por línea")).size(14.0 * k).color(tinta_suave()))
                .char_limit(4000)
                .desired_width(r.width() - 28.0 * k)
                .min_size(vec2(0.0, r.height()))
                .show(ui);
            h.escrito = e.response.changed();
            let (mut linea, mut empieza) = (0, true);
            for fila in &e.galley.rows {
                let texto = w.texto.lines().nth(linea).unwrap_or("");
                if empieza && !texto.trim_matches([HECHA, ' ']).is_empty() {
                    let c = pos2(r.left() + 10.0 * k, e.galley_pos.y + fila.rect.center().y);
                    let b = ui.interact(Rect::from_center_size(c, vec2(22.0, 22.0) * k), Id::new(("tarea", linea)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    let g = ui.painter();
                    if texto.starts_with(HECHA) {
                        g.circle_filled(c, 7.5 * k, acento());
                        g.add(Shape::line([(-3.2, 0.2), (-0.8, 2.6), (3.6, -2.6)].map(|(x, y)| c + vec2(x, y) * k).to_vec(), Stroke::new(1.8 * k, sobre_acento())));
                    } else {
                        g.circle_stroke(c, 7.0 * k, Stroke::new(1.6 * k, if b.hovered() { acento() } else { tinta_suave() }));
                    }
                    if b.clicked() {
                        cambia = Some(linea);
                    }
                }
                empieza = fila.ends_with_newline;
                linea += empieza as usize;
            }
        });
    });
    if let Some(n) = cambia {
        w.texto = marcar(&w.texto, n);
        h.escrito = true;
        ui.ctx().request_repaint();
    }
}

/// Marca como hecha la línea `n`, o le quita la marca.
fn marcar(t: &str, n: usize) -> String {
    let v = t.split('\n').enumerate().map(|(i, l)| match l.strip_prefix(HECHA) {
        Some(l) if i == n => l.to_string(),
        None if i == n => format!("{HECHA}{l}"),
        _ => l.to_string(),
    });
    v.collect::<Vec<_>>().join("\n")
}

/// Un texto libre, centrado. Se arrastra por cualquier parte y se escribe al pulsarlo.
fn rotulo(ui: &mut Ui, w: &mut Widget, k: f32, sombra: bool, familia: Option<FontFamily>, h: &mut Hecho) {
    let (ancho, alto) = w.clase.medida(w.estilo);
    let r = Rect::from_min_size(Pos2::ZERO, vec2(ancho, alto) * k).shrink2(vec2(16.0, 8.0) * k);
    let (tam, de_serie, varias) = match w.estilo {
        0 => (50.0, FontFamily::Name("vorz".into()), false),
        1 => (23.0, FontFamily::Proportional, true),
        3 => (20.0, FontFamily::Proportional, true),
        4 => (17.0, FontFamily::Name("fuerte".into()), false),
        _ => (17.0, FontFamily::Name("fuerte".into()), false),
    };
    let familia = familia.unwrap_or(de_serie);
    let tono = if w.estilo == 4 { sobre_acento() } else if w.color.is_some() && w.estilo != 3 { acento() } else { tinta() };
    let sombra = sombra && w.estilo != 4;
    let mut r = r;
    if w.estilo == 3 {
        // Las comillas y, debajo, la frase.
        let p = Pincel { ui, k, sombra, letra: None, propia: None, origen: Vec2::ZERO };
        p.texto_en(ancho / 2.0, 34.0, Align2::CENTER_CENTER, "“", FontId::new(64.0, FontFamily::Name("fuerte".into())), acento(), 60.0);
        r.min.y += 30.0 * k;
    } else if w.estilo == 4 {
        ui.painter().rect_filled(Rect::from_min_size(Pos2::ZERO, vec2(ancho, alto) * k), CornerRadius::same((22.0 * k) as u8), acento());
    }
    let vacio = w.texto.trim().is_empty();
    let dicho = if vacio { [crate::di("Tu texto"), crate::di("Pulsa aquí y escribe lo que quieras"), crate::di("Tu texto"), crate::di("Pulsa aquí y escribe tu frase favorita"), crate::di("Tu etiqueta")][w.estilo.min(4)] } else { &w.texto };
    let trabajo = |tam: f32, c: Color32| {
        let mut j = egui::text::LayoutJob::simple(dicho.to_string(), FontId::new(tam * k, familia.clone()), c, if varias { r.width() } else { f32::INFINITY });
        j.halign = egui::Align::Center;
        ui.fonts(|f| f.layout_job(j))
    };
    // Si no cabe, más pequeño: el texto entero vale más que el tamaño.
    let mut tam = tam;
    for _ in 0..12 {
        let g = trabajo(tam, tono);
        if (g.size().x <= r.width() && g.size().y <= r.height()) || tam < 9.0 {
            break;
        }
        tam *= if varias { 0.9 } else { (r.width() / g.size().x).clamp(0.5, 0.95) };
    }
    let id = Id::new("nota");
    if !ui.memory(|m| m.has_focus(id)) {
        let poner = |c: Color32, d: f32| {
            let g = trabajo(tam, c);
            ui.painter().galley(pos2(r.center().x, r.center().y - g.size().y / 2.0 + d), g, c);
        };
        if sombra {
            poner(Color32::from_black_alpha(if vacio { 70 } else { 140 }), (1.5 * k).max(1.0));
        }
        poner(if vacio { tono.gamma_multiply(0.6) } else { tono }, 0.0);
        if ui.interact(r, Id::new("rotulo"), Sense::click()).on_hover_cursor(CursorIcon::Text).clicked() {
            ui.memory_mut(|m| m.request_focus(id));
            ui.ctx().request_repaint();
        }
        return;
    }
    let editor = if varias { egui::TextEdit::multiline(&mut w.texto).desired_rows(1) } else { egui::TextEdit::singleline(&mut w.texto) };
    let editor = editor
        .id(id)
        .frame(false)
        .margin(egui::Margin::ZERO)
        .font(FontId::new(tam * k, familia.clone()))
        .text_color(tono)
        .horizontal_align(egui::Align::Center)
        .char_limit(if varias { 400 } else { 120 })
        .desired_width(r.width());
    let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)));
    h.escrito = hijo.add(editor.vertical_align(egui::Align::Center)).changed();
}

/// Los iconos de una caja, de cuatro en cuatro. Si hay más de los que caben, con la rueda.
fn iconos(ui: &mut Ui, w: &Widget, k: f32, sombra: bool, letra: Option<FontFamily>, e: &mut Escritorio, h: &mut Hecho) {
    const COLUMNAS: usize = 4;
    const FILA: f32 = 73.0;
    h.luego = Some(caja::RITMO);
    e.mirar(ui.ctx());
    let (ancho, alto) = w.clase.medida(w.estilo);
    let cuantas = e.cosas(w.estilo).count();
    let p = Pincel { ui, k, sombra, letra: letra.clone(), propia: None, origen: Vec2::ZERO };
    let titulo = if w.estilo == 0 { crate::di("Escritorio") } else { crate::di(w.clase.estilos()[w.estilo]) };
    p.texto_en(20.0, 23.0, Align2::LEFT_CENTER, titulo, fuerte(14.0), if sombra { tinta() } else { segundo() }, 200.0);
    p.texto(280.0, 23.0, Align2::RIGHT_CENTER, &cuantas.to_string(), 12.0, tinta_suave(), 60.0);
    if cuantas == 0 {
        p.texto(ancho / 2.0, alto / 2.0 + 10.0, Align2::CENTER_CENTER, crate::di("No hay nada de este tipo"), 12.5, tinta_suave(), ancho - 30.0);
    }
    let zona = Rect::from_min_max(pos2(10.0, 38.0) * k, pos2(ancho - 10.0, alto - 5.0) * k);
    let mut sobre = None;
    let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(zona));
    hijo.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let zona = egui::ScrollArea::vertical().id_salt(("caja", w.id)).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    zona.show_rows(&mut hijo, FILA * k, cuantas.div_ceil(COLUMNAS), |ui, filas| {
        let primera = filas.start * COLUMNAS;
        let (todo, _) = ui.allocate_exact_size(vec2(ui.available_width(), FILA * k * filas.len() as f32), Sense::hover());
        for (i, c) in e.cosas(w.estilo).enumerate().skip(primera).take(filas.len() * COLUMNAS) {
            let tam = vec2(todo.width() / COLUMNAS as f32, FILA * k);
            let n = i - primera;
            let en = Rect::from_min_size(todo.min + vec2(tam.x * (n % COLUMNAS) as f32, tam.y * (n / COLUMNAS) as f32), tam).shrink(2.0 * k);
            let r = ui.interact(en, Id::new(("cosa", w.id, i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            if r.hovered() {
                ui.painter().rect_filled(en, CornerRadius::same((14.0 * k) as u8), if sombra { blanco(36) } else { capa(2) });
                sobre = Some((w.id, c.ruta.clone()));
            }
            let dibujo = Rect::from_center_size(en.center_top() + vec2(0.0, 26.0 * k), vec2(36.0, 36.0) * k);
            match e.icono(&c.ruta) {
                Some(t) => drop(ui.painter().image(t.id(), dibujo, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE)),
                None => drop(ui.painter().rect_filled(dibujo.shrink(3.0 * k), CornerRadius::same((9.0 * k) as u8), if sombra { blanco(30) } else { capa(3) })),
            }
            let c2 = (en.center().x / k, en.bottom() / k - 11.0);
            Pincel { ui, k, sombra, letra: letra.clone(), propia: None, origen: Vec2::ZERO }.texto(c2.0, c2.1, Align2::CENTER_CENTER, &c.nombre, 11.0, tinta(), en.width() / k - 6.0);
            if r.clicked() {
                h.abre = Some(c.ruta.clone());
            }
        }
    });
    if sobre.is_some() || e.sobre.as_ref().is_some_and(|s| s.0 == w.id) {
        e.sobre = sobre;
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_tareas_se_marcan_y_desmarcan() {
        let t = "pan\nleche\n\nhuevos";
        let u = marcar(t, 1);
        assert_eq!(u.lines().map(|l| l.starts_with(HECHA)).collect::<Vec<_>>(), [false, true, false, false]);
        assert_eq!(marcar(&u, 1), t);
        assert_eq!(marcar(t, 9), t);
    }
}
