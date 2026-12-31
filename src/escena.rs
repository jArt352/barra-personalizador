//! Plantillas: el escritorio entero de una vez, con el fondo de pantalla, los widgets y la barra a juego. Antes de la
//! primera se guarda lo que había, para poder volver. También se puede guardar el escritorio propio como una más.

use crate::archivos::{self, Que};
use crate::configuracion::{barrita, boton, fila_en, ventana};
use crate::tema::{self, Aspecto, Color, Diseno, Forma, Luz, Material, Variante};
use crate::tono::{acento, capa, sobre_acento};
use crate::vivo::{Efecto, Vivo};
use crate::widgets::{self, Lista, Orden, Widget};
use crate::{compartir, datos, fondos, fuerte, glifo, tinta, tinta_suave, Borde};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind, TextureHandle};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};

/// Un escritorio entero: el fondo, por su clave; los widgets, por el nombre de su tema; y la barra.
pub struct Plantilla {
    pub nombre: &'static str,
    pub dice: &'static str,
    pub fondo: &'static str,
    /// Cómo queda, sin la barra, en WebP. Sale de la prueba `plantillas_en_fotos`.
    muestra: &'static [u8],
    pub tema: &'static str,
    pub aspecto: Aspecto,
}

const BARRA: Aspecto = Aspecto {
    color: Color::Violeta,
    variante: Variante::Equilibrada,
    luz: Luz::Oscuro,
    forma: Forma::Completa,
    material: Material::Solido,
    marco: true,
    diseno: Diseno::Pieza,
    matiz: 220,
    opaco: 50,
    grueso: 7,
    curva: 20,
    esquinas: 100,
};
/// Suelta y de cristal, sin marco.
const SUELTA: Aspecto = Aspecto { forma: Forma::Flotante, material: Material::Cristal, marco: false, diseno: Diseno::Original, grueso: 5, curva: 16, ..BARRA };

/// Cada una con su color y no el del fondo: así salen igual en cualquier equipo.
pub static PLANTILLAS: [Plantilla; 15] = [
    Plantilla { nombre: "Ayaymama", dice: "Morado, con cortes en S y un ave de noche", fondo: "ayaymama", muestra: include_bytes!("../assets/plantillas/ayaymama.webp"), tema: "Ayaymama", aspecto: Aspecto { color: Color::Propio, matiz: tema::MORADO, variante: Variante::Viva, diseno: Diseno::Ayaymama, ..SUELTA } },
    Plantilla { nombre: "Vorz", dice: "La hora en grande y la letra de lo que suena", fondo: "lago", muestra: include_bytes!("../assets/plantillas/lago.webp"), tema: "Vorz", aspecto: BARRA },
    Plantilla { nombre: "Océano", dice: "La hora en contorno y mucho espacio", fondo: "ballena", muestra: include_bytes!("../assets/plantillas/ballena.webp"), tema: "Contorno", aspecto: Aspecto { color: Color::Menta, ..SUELTA } },
    Plantilla { nombre: "Espacio", dice: "Tu música, la hora y el tiempo", fondo: "surfista", muestra: include_bytes!("../assets/plantillas/surfista.webp"), tema: "Póster", aspecto: Aspecto { color: Color::Celeste, variante: Variante::Pura, ..BARRA } },
    Plantilla { nombre: "Atardecer", dice: "Horas y minutos en cifras grandes", fondo: "globo", muestra: include_bytes!("../assets/plantillas/globo.webp"), tema: "Piezas", aspecto: Aspecto { color: Color::Coral, variante: Variante::Profunda, diseno: Diseno::Bloques, ..BARRA } },
    Plantilla { nombre: "Neón", dice: "Barras que siguen la música, con su letra", fondo: "neon", muestra: include_bytes!("../assets/plantillas/neon.webp"), tema: "Concierto", aspecto: Aspecto { color: Color::Rosa, variante: Variante::Viva, forma: Forma::Islas, diseno: Diseno::Bloques, ..SUELTA } },
    Plantilla { nombre: "Selva", dice: "Lo esencial del día en una columna", fondo: "rio", muestra: include_bytes!("../assets/plantillas/rio.webp"), tema: "Esencial", aspecto: Aspecto { color: Color::Verde, variante: Variante::Profunda, material: Material::Solido, forma: Forma::Pegada, ..SUELTA } },
    Plantilla { nombre: "Invierno", dice: "Cristal líquido sobre la nieve", fondo: "zorro", muestra: include_bytes!("../assets/plantillas/zorro.webp"), tema: "Líquido", aspecto: Aspecto { color: Color::Azul, forma: Forma::Islas, ..SUELTA } },
    Plantilla { nombre: "Santuario", dice: "Letra de libro, como una portada", fondo: "santuario", muestra: include_bytes!("../assets/plantillas/santuario.webp"), tema: "Revista", aspecto: Aspecto { color: Color::Coral, variante: Variante::Profunda, ..BARRA } },
    Plantilla { nombre: "Acampada", dice: "Un tocadiscos en tonos cálidos", fondo: "acampada", muestra: include_bytes!("../assets/plantillas/acampada.webp"), tema: "Vinilo", aspecto: Aspecto { color: Color::Ambar, diseno: Diseno::Bloques, marco: false, ..BARRA } },
    Plantilla { nombre: "Mañana", dice: "En claro, con el mes y tus notas", fondo: "isla", muestra: include_bytes!("../assets/plantillas/isla.webp"), tema: "Agenda", aspecto: Aspecto { color: Color::Azul, luz: Luz::Claro, ..SUELTA } },
    Plantilla { nombre: "Ciudad", dice: "Dos columnas para trabajar", fondo: "torres", muestra: include_bytes!("../assets/plantillas/torres.webp"), tema: "Estudio", aspecto: Aspecto { color: Color::Violeta, variante: Variante::Neutra, diseno: Diseno::Bloques, ..BARRA } },
    Plantilla { nombre: "Profundidad", dice: "La hora, detrás del ave", fondo: "ave", muestra: include_bytes!("../assets/plantillas/ave.webp"), tema: "Profundidad", aspecto: Aspecto { variante: Variante::Suave, ..SUELTA } },
    Plantilla { nombre: "Tejado", dice: "La hora arriba y la música abajo", fondo: "gato", muestra: include_bytes!("../assets/plantillas/gato.webp"), tema: "Despejado", aspecto: Aspecto { color: Color::Ambar, variante: Variante::Neutra, forma: Forma::Pegada, ..SUELTA } },
    Plantilla { nombre: "Cerezo", dice: "Solo la fecha, la hora y lo que suena", fondo: "flores", muestra: include_bytes!("../assets/plantillas/flores.webp"), tema: "Mínimo", aspecto: Aspecto { color: Color::Rosa, forma: Forma::Islas, ..SUELTA } },
];

/// Lo que hay puesto, para volver a ponerlo.
#[derive(Serialize, Deserialize, Clone)]
struct Antes {
    aspecto: Aspecto,
    widgets: Vec<Widget>,
    /// Cada pantalla y su imagen.
    fondos: Vec<(String, String)>,
    /// El vídeo que tapaba el fondo.
    video: Option<Vivo>,
}

fn archivo() -> PathBuf {
    datos().join("antes-de-la-escena.json")
}

fn antes() -> Option<Antes> {
    serde_json::from_str(&std::fs::read_to_string(archivo()).ok()?).ok()
}

/// Un escritorio propio, guardado con su nombre.
#[derive(Serialize, Deserialize, Clone)]
struct Mia {
    nombre: String,
    todo: Antes,
}

const MIAS: usize = 12;

fn archivo_mias() -> PathBuf {
    datos().join("mis-escritorios.json")
}

fn mias() -> Vec<Mia> {
    let v = std::fs::read_to_string(archivo_mias()).ok().and_then(|t| serde_json::from_str(&t).ok());
    v.map(|mut v: Vec<Mia>| {
        v.truncate(MIAS);
        v
    })
    .unwrap_or_default()
}

fn escribir(a: PathBuf, que: &impl Serialize) -> Result<(), String> {
    let j = serde_json::to_string_pretty(que).map_err(|e| e.to_string())?;
    let nuevo = a.with_extension("nuevo");
    std::fs::write(&nuevo, j).and_then(|_| std::fs::rename(&nuevo, &a)).map_err(|e| crate::frase!("No se ha podido guardar: {e}"))
}

/// Los fondos a los que se puede volver, para no borrarlos.
pub fn fondos_de_antes() -> Vec<String> {
    let de = |a: Antes| a.fondos.into_iter().map(|f| f.1);
    antes().into_iter().chain(mias().into_iter().map(|m| m.todo)).flat_map(de).collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cual {
    /// De las que trae el programa.
    Hecha(usize),
    Mia(usize),
}

/// La que parece puesta, por la barra y el fondo. Los widgets no se miran: se pueden haber movido.
fn puesta(mias: &[Mia]) -> Option<Cual> {
    let (a, hay) = (tema::de_la_principal(), fondos::puestos());
    let hecha = PLANTILLAS.iter().position(|p| p.aspecto == a && fondos::esta_en_todas(p.fondo, &hay));
    hecha.map(Cual::Hecha).or_else(|| mias.iter().position(|m| m.todo.aspecto == a && (m.todo.fondos.is_empty() || fondos::son(&m.todo.fondos, &hay))).map(Cual::Mia))
}

fn lo_de_ahora(hay: Vec<(String, String)>) -> Antes {
    let vivo = Vivo::cargar();
    Antes { aspecto: tema::de_la_principal(), widgets: Lista::cargar().puestos, fondos: hay, video: (vivo.efecto == Efecto::Video).then_some(vivo) }
}

/// Los fondos que se dibujaron y ya no están puestos no hacen falta.
pub fn ordenar() {
    let hay = fondos::puestos();
    if !hay.is_empty() {
        fondos::limpiar(&hay.into_iter().map(|p| p.1).collect::<Vec<_>>());
    }
}

fn poner(cual: Cual) -> Result<(), String> {
    let (hay, mias) = (fondos::puestos(), mias());
    if hay.is_empty() {
        return Err(crate::di("Windows no deja cambiar el fondo ahora. No se ha tocado nada.").into());
    }
    // Al pasar de una a otra no se pierde lo que había antes de la primera.
    if antes().is_none() || puesta(&mias).is_none() {
        escribir(archivo(), &lo_de_ahora(hay.clone()))?;
        crate::historial::antes_de_cambiar();
    }
    let vivo = Vivo::cargar();
    let bien = match cual {
        Cual::Hecha(i) => {
            let Some(p) = PLANTILLAS.get(i) else { return Err(crate::di("Esa plantilla ya no está.").into()) };
            if !fondos::en_todas(p.fondo) {
                // Puede que una pantalla sí lo haya cogido.
                fondos::devolver(&hay);
                return Err(crate::di("No se ha podido cambiar el fondo. Puede que tu organización lo impida.").into());
            }
            if vivo.efecto == Efecto::Video {
                Vivo { efecto: Efecto::Nada, ..vivo }.poner();
            }
            tema::a_la_principal(p.aspecto);
            if let Some(i) = widgets::temas::TEMAS.iter().position(|t| t.0 == p.tema) {
                widgets::cambiar(Orden::Tema(i));
            }
            true
        }
        Cual::Mia(i) => {
            let Some(m) = mias.get(i) else { return Err(crate::di("Esa plantilla ya no está.").into()) };
            tema::a_la_principal(m.todo.aspecto);
            widgets::poner_estos(m.todo.widgets.clone());
            match &m.todo.video {
                Some(v) => Vivo { efecto: v.efecto, video: v.video.clone(), ..vivo }.poner(),
                None if vivo.efecto == Efecto::Video => Vivo { efecto: Efecto::Nada, ..vivo }.poner(),
                None => {}
            }
            // Las que llegan sin fondo dejan el que haya.
            m.todo.fondos.is_empty() || fondos::devolver(&m.todo.fondos)
        }
    };
    ordenar();
    if bien { Ok(()) } else { Err(crate::di("Puesta, menos el fondo: esa imagen ya no está. Elige otra en Fondos.").into()) }
}

/// Guarda lo que hay puesto con ese nombre. Lo escrito en las notas no: es de quien escribe.
fn guardar(nombre: &str) -> Result<(), String> {
    let (hay, mut v) = (fondos::puestos(), mias());
    let nombre: String = nombre.trim().chars().take(24).collect();
    let nombre = if nombre.is_empty() { (1..).map(|i| crate::frase!("Mi escritorio {i}")).find(|n| v.iter().all(|m| m.nombre != *n)).unwrap_or_default() } else { nombre };
    let mut todo = lo_de_ahora(hay);
    todo.widgets = widgets::temas::sin_notas(&todo.widgets);
    let m = Mia { nombre, todo };
    match v.iter().position(|x| x.nombre == m.nombre) {
        Some(i) => v[i] = m,
        None if v.len() < MIAS => v.push(m),
        None => return Err(crate::frase!("Ya tienes {MIAS}: borra alguna, o usa su nombre para cambiarla.")),
    }
    escribir(archivo_mias(), &v)
}

/// Trae una de un archivo. No cambia nada de lo que hay puesto.
fn anadir(de: &std::path::Path) -> Result<(), String> {
    let mut v = mias();
    if v.len() >= MIAS {
        return Err(crate::frase!("Ya tienes {MIAS}: borra alguna antes de añadir otra."));
    }
    let t = compartir::importar(de)?;
    let nombre = if t.nombre.is_empty() { crate::di("Plantilla").to_string() } else { t.nombre };
    // La que ya se llame así se queda.
    let libre = |n: &String| v.iter().all(|m| m.nombre != *n);
    let nombre = Some(nombre.clone()).filter(libre).or_else(|| (2..).map(|i| format!("{} {i}", nombre.chars().take(21).collect::<String>())).find(libre)).unwrap_or_default();
    let fondos = t.fondo.map(|f| (fondos::TODAS.to_string(), f)).into_iter().collect();
    v.push(Mia { nombre, todo: Antes { aspecto: t.aspecto, widgets: t.widgets, fondos, video: None } });
    escribir(archivo_mias(), &v)
}

/// El fondo es una imagen suya, y no una de las del programa.
fn con_foto(m: &Mia) -> bool {
    m.todo.fondos.iter().any(|f| !f.1.is_empty() && fondos::de_vorz(&f.1).is_none())
}

fn volver() -> Result<(), String> {
    let Some(a) = antes() else { return Err(crate::di("Ya no está guardado lo que tenías antes.").into()) };
    tema::a_la_principal(a.aspecto);
    let mut l = Lista::cargar();
    // Lo escrito mientras tanto no se pierde: se queda en «Lo que tenías antes».
    l.antes = Some(std::mem::replace(&mut l.puestos, a.widgets));
    l.sana().guardar();
    widgets::avisar(widgets::Que::Lista);
    if let Some(v) = a.video {
        Vivo { efecto: v.efecto, video: v.video, ..Vivo::cargar() }.poner();
    }
    let bien = fondos::devolver(&a.fondos);
    let _ = std::fs::remove_file(archivo());
    ordenar();
    if bien { Ok(()) } else { Err(crate::di("Todo ha vuelto menos el fondo: esa imagen ya no está. Elige otra en Fondos.").into()) }
}

enum Llega {
    Mini(Cual, image::RgbaImage),
    Puesta(Option<Cual>),
    Hecho(Result<&'static str, String>),
}

pub struct Escena {
    dar: Sender<Llega>,
    llega: Receiver<Llega>,
    minis: Vec<Option<TextureHandle>>,
    mias: Vec<Mia>,
    mias_minis: Vec<Option<TextureHandle>>,
    puesta: Option<Cual>,
    haciendo: Option<&'static str>,
    dicho: Option<Result<&'static str, String>>,
    se_puede: bool,
    solo: Option<&'static str>,
    nombre: String,
    /// La propia que se va a borrar si se pulsa otra vez.
    borrar: Option<usize>,
    /// La que se va a compartir, mientras se elige si va con su imagen.
    compartir: Option<usize>,
}

/// Lo que mide una tarjeta, y su imagen dentro.
const TARJETA: egui::Vec2 = vec2(270.0, 202.0);
pub const MUESTRA: egui::Vec2 = vec2(254.0, 143.0);

fn con_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

impl Escena {
    pub fn nueva(ctx: &Context) -> Self {
        let (dar, llega) = channel();
        let (d, ctx) = (dar.clone(), ctx.clone());
        let mias = mias();
        let las = mias.clone();
        std::thread::spawn(move || {
            con_com();
            let _ = d.send(Llega::Puesta(puesta(&las)));
            for (i, p) in PLANTILLAS.iter().enumerate() {
                if let Ok(q) = image::load_from_memory_with_format(p.muestra, image::ImageFormat::WebP) {
                    // Si ya no hay nadie mirando, no se sigue.
                    if d.send(Llega::Mini(Cual::Hecha(i), q.into_rgba8())).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
            mandar_mias(&las, &d, &ctx);
        });
        Self {
            dar,
            llega,
            minis: vec![None; PLANTILLAS.len()],
            mias_minis: vec![None; mias.len()],
            mias,
            puesta: None,
            haciendo: None,
            dicho: None,
            se_puede: antes().is_some(),
            solo: fondos::quien_lo_cambia(),
            nombre: String::new(),
            borrar: None,
            compartir: None,
        }
    }

    /// Mientras cambia algo, no se puede dejar a medias.
    pub fn ocupada(&self) -> bool {
        self.haciendo.is_some()
    }

    fn mandar(&mut self, ctx: &Context, diciendo: &'static str, f: impl FnOnce() -> Result<(), String> + Send + 'static, bien: &'static str) {
        (self.haciendo, self.dicho, self.borrar, self.compartir) = (Some(diciendo), None, None, None);
        let (dar, ctx) = (self.dar.clone(), ctx.clone());
        std::thread::spawn(move || {
            con_com();
            let r = f().map(|_| bien);
            let las = mias();
            let _ = dar.send(Llega::Puesta(puesta(&las)));
            let _ = dar.send(Llega::Hecho(r));
            ctx.request_repaint();
            mandar_mias(&las, &dar, &ctx);
        });
    }

    /// Dice si ha cambiado lo que hay puesto.
    pub fn ui(&mut self, ui: &mut egui::Ui, borde: Borde) -> bool {
        let mut cambia = false;
        while let Ok(l) = self.llega.try_recv() {
            match l {
                Llega::Mini(c, i) => {
                    let (n, v) = match c {
                        Cual::Hecha(n) => (n, &mut self.minis),
                        Cual::Mia(n) => (n, &mut self.mias_minis),
                    };
                    if let Some(h) = v.get_mut(n) {
                        *h = Some(crate::textura(ui.ctx(), &format!("{c:?}"), 0, &i));
                    }
                }
                Llega::Puesta(p) => self.puesta = p,
                Llega::Hecho(r) => {
                    // Sin nada que decir: se ha cerrado el cuadro sin elegir.
                    let r = Some(r).filter(|r| r.as_ref().err().is_none_or(|e| !e.is_empty()));
                    (self.haciendo, self.dicho, self.se_puede, self.solo) = (None, r, antes().is_some(), fondos::quien_lo_cambia());
                    self.mias = mias();
                    self.mias_minis.resize(self.mias.len(), None);
                    cambia = true;
                }
            }
        }
        let quieta = self.haciendo.is_none();
        let (mut elegida, mut atras, mut guarda, mut quita) = (None, false, false, None);
        let (mut trae, mut lleva) = (false, None);
        if !quieta {
            ui.disable();
        }
        let (t, mal) = match (self.haciendo, &self.dicho) {
            (Some(t), _) => (t.to_string(), false),
            (_, Some(Ok(t))) => (t.to_string(), false),
            (_, Some(Err(t))) => (t.clone(), true),
            _ if self.se_puede => (crate::di("Se guardó antes de poner la primera plantilla").into(), false),
            _ => (String::new(), false),
        };
        if !t.is_empty() {
            let titulo = if self.haciendo.is_some() { crate::di("Un momento") } else if self.se_puede { crate::di("Tu escritorio de antes") } else { crate::di("Listo") };
            fila_en(ui, 0.0, titulo, &t, if mal { Color32::from_rgb(235, 130, 110) } else { tinta_suave() }, |ui| {
                atras = self.se_puede && boton(ui, crate::di("Volver"), true);
            });
        }
        if let (Some(q), true) = (self.solo, quieta) {
            ui.label(egui::RichText::new(crate::frase!("El fondo lo cambia ahora {q}: al volver queda solo la última imagen.")).size(12.0).color(tinta_suave()));
        }
        let lleno = self.mias.len() >= MIAS;
        let sub = if lleno { crate::di("Ya tienes 12: borra alguna o usa su nombre") } else { crate::di("El fondo, los widgets y la barra que tienes ahora") };
        fila_en(ui, 0.0, crate::di("Guardar tu escritorio"), sub, tinta_suave(), |ui| {
            // De derecha a izquierda.
            guarda = boton(ui, crate::di("Guardar"), false);
            let c = egui::TextEdit::singleline(&mut self.nombre).desired_width(130.0).char_limit(24).hint_text(egui::RichText::new(crate::di("Nombre")).color(tinta_suave()));
            let r = ui.add(c.background_color(capa(2)).text_color(tinta()).margin(egui::Margin::symmetric(10, 7)));
            guarda |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        });
        fila_en(ui, 0.0, crate::di("Añadir una plantilla"), crate::di("De un archivo que te hayan pasado. No cambia nada hasta que la pongas"), tinta_suave(), |ui| trae = boton(ui, crate::di("Abrir"), false));
        let titulo = |ui: &mut egui::Ui, t: &str| {
            ui.add_space(4.0);
            ui.label(egui::RichText::new(t).font(fuerte(13.5)).color(tinta()));
        };
        if !self.mias.is_empty() {
            titulo(ui, crate::di("Tus plantillas"));
            for (n, f) in self.mias.chunks(2).enumerate() {
                ui.horizontal(|ui| {
                    for (i, m) in f.iter().enumerate() {
                        let i = n * 2 + i;
                        let esbozo = widgets::temas::en_pequeno(&m.todo.widgets);
                        let r = tarjeta(ui, &m.nombre, crate::di("Guardada en este equipo"), self.mias_minis[i].as_ref(), Some(&esbozo), &m.todo.aspecto, borde, self.puesta == Some(Cual::Mia(i)));
                        let pide = self.borrar == Some(i);
                        let redondo = |de: f32, ancho: f32, que: &str| {
                            let x = Rect::from_min_size(r.rect.right_bottom() + vec2(-de - ancho, -42.0), vec2(ancho, 28.0));
                            let q = ui.interact(x, egui::Id::new((que, i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                            ui.painter().rect_filled(x, CornerRadius::same(14), capa(if q.hovered() { 3 } else { 2 }));
                            (q, x.center())
                        };
                        let (rx, c) = redondo(12.0, if pide { 72.0 } else { 28.0 }, "borrar-plantilla");
                        ui.painter().text(c, Align2::CENTER_CENTER, if pide { crate::di("¿Borrar?") } else { "×" }, fuerte(if pide { 11.5 } else { 15.0 }), tinta());
                        let rx = if pide { rx } else { rx.on_hover_text(crate::di("Borrar")) };
                        let comparte = !pide && {
                            let (q, c) = redondo(46.0, 28.0, "compartir-plantilla");
                            glifo(ui.painter(), c, '\u{E72D}', 12.5, tinta());
                            q.on_hover_text(crate::di("Compartir en un archivo")).clicked()
                        };
                        // Con una imagen suya, antes se elige si va o no.
                        let mut elige = None;
                        if self.compartir == Some(i) {
                            let z = Rect::from_min_size(r.rect.min + vec2(8.0, 8.0), MUESTRA);
                            ui.interact(z, egui::Id::new(("velo", i)), Sense::click());
                            ui.painter().rect_filled(z, CornerRadius::same(11), Color32::from_black_alpha(190));
                            ui.painter().text(z.center_top() + vec2(0.0, 24.0), Align2::CENTER_CENTER, crate::di("¿Con tu imagen de fondo?"), fuerte(13.0), Color32::WHITE);
                            for (n, t) in [crate::di("Con la imagen"), crate::di("Sin ella")].into_iter().enumerate() {
                                let b = Rect::from_center_size(z.center() + vec2(0.0, -8.0 + 38.0 * n as f32), vec2(150.0, 30.0));
                                let q = ui.interact(b, egui::Id::new(("con-foto", i, n)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                                ui.painter().rect_filled(b, CornerRadius::same(15), if n == 0 { acento() } else { capa(if q.hovered() { 3 } else { 2 }) });
                                ui.painter().text(b.center(), Align2::CENTER_CENTER, t, fuerte(12.5), if n == 0 { sobre_acento() } else { tinta() });
                                if q.clicked() {
                                    elige = Some(n == 0);
                                }
                            }
                        }
                        if rx.clicked() {
                            // Hace falta un segundo clic.
                            (self.borrar, self.compartir) = ((!pide).then_some(i), None);
                            if pide {
                                quita = Some(i);
                            }
                        } else if let Some(foto) = elige {
                            lleva = Some((i, foto));
                        } else if comparte {
                            self.borrar = None;
                            if con_foto(m) {
                                self.compartir = if self.compartir == Some(i) { None } else { Some(i) };
                            } else {
                                lleva = Some((i, false));
                            }
                        } else if r.clicked() && self.compartir != Some(i) {
                            elegida = Some(Cual::Mia(i));
                        }
                    }
                });
            }
        }
        titulo(ui, crate::di("Plantillas de Vorz"));
        for (n, f) in PLANTILLAS.chunks(2).enumerate() {
            ui.horizontal(|ui| {
                for (i, p) in f.iter().enumerate() {
                    let i = n * 2 + i;
                    if tarjeta(ui, crate::di(p.nombre), crate::di(p.dice), self.minis[i].as_ref(), None, &p.aspecto, borde, self.puesta == Some(Cual::Hecha(i))).clicked() {
                        elegida = Some(Cual::Hecha(i));
                    }
                }
            });
        }
        ui.label(egui::RichText::new(crate::di("La letra de las canciones se busca en lrclib.net y en Unison. El tiempo es el de tu ciudad: se elige con un clic en el reloj.")).size(12.0).color(tinta_suave()));
        if quieta {
            let ctx = ui.ctx().clone();
            if let Some(c) = elegida {
                let t = if matches!(c, Cual::Hecha(_)) { crate::di("Dibujando el fondo a la medida de tus pantallas…") } else { crate::di("Poniendo tu escritorio…") };
                self.mandar(&ctx, t, move || poner(c), crate::di("Puesta. Con Volver lo dejas como estaba"));
            } else if atras {
                self.mandar(&ctx, crate::di("Volviendo a lo de antes…"), volver, crate::di("Está como antes"));
            } else if guarda {
                let n = std::mem::take(&mut self.nombre);
                self.mandar(&ctx, crate::di("Guardando…"), move || guardar(&n), crate::di("Guardada con tus plantillas"));
            } else if trae {
                let v = ventana();
                let traer = move || anadir(&archivos::elegir(Que::Plantilla, v).ok_or("")?);
                self.mandar(&ctx, crate::di("Elige el archivo…"), traer, crate::di("Añadida con tus plantillas. Púlsala para ponerla"));
            } else if let Some((i, foto)) = lleva {
                let (m, v) = (self.mias[i].clone(), ventana());
                let llevar = move || {
                    let a = archivos::elegir(Que::Guardar(compartir::archivo_de(&m.nombre)), v).ok_or("")?;
                    compartir::exportar(&m.nombre, m.todo.aspecto, &m.todo.widgets, &m.todo.fondos, foto, &a)
                };
                self.mandar(&ctx, crate::di("Elige dónde guardarla…"), llevar, crate::di("Guardada en el archivo. No lleva el texto de tus notas"));
            } else if let Some(i) = quita {
                self.mias_minis.clear();
                let quitar = move || {
                    let mut v = mias();
                    if i < v.len() {
                        v.remove(i);
                    }
                    escribir(archivo_mias(), &v)
                };
                self.mandar(&ctx, crate::di("Borrando…"), quitar, crate::di("Borrada. Tu escritorio sigue igual"));
                self.mias.clear();
            }
        }
        cambia
    }
}

/// El fondo de cada una propia, en pequeño.
fn mandar_mias(v: &[Mia], dar: &Sender<Llega>, ctx: &Context) {
    for (i, m) in v.iter().enumerate() {
        let Some(r) = m.todo.fondos.iter().map(|f| &f.1).find(|r| !r.is_empty()) else { continue };
        let Some(q) = fondos::en_pequeno(r, MUESTRA.x as i32 * 2) else { continue };
        if dar.send(Llega::Mini(Cual::Mia(i), q)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// Un escritorio en pequeño, con la barra en el borde en el que está. `esbozo`: los widgets, si la imagen no los lleva.
#[allow(clippy::too_many_arguments)]
pub fn tarjeta(ui: &mut egui::Ui, nombre: &str, dice: &str, mini: Option<&TextureHandle>, esbozo: Option<&widgets::temas::Esbozo>, a: &Aspecto, borde: Borde, puesta: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(TARJETA, Sense::click());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(18), capa(if resp.hovered() { 2 } else { 1 }));
    let m = Rect::from_min_size(r.min + vec2(8.0, 8.0), MUESTRA);
    match mini {
        Some(t) => {
            // Como lo pone Windows: llena el hueco y corta lo que sobra.
            let (q, h) = (t.size_vec2(), MUESTRA);
            let parte = h * (q.x / h.x).min(q.y / h.y) / q;
            let uv = Rect::from_center_size(pos2(0.5, 0.5), parte);
            egui::Image::new(t).uv(uv).corner_radius(CornerRadius::same(11)).paint_at(ui, m);
        }
        None => drop(p.rect_filled(m, CornerRadius::same(11), Color32::from_rgb(40, 44, 66))),
    }
    let dentro = p.with_clip_rect(m.intersect(p.clip_rect()));
    if let Some(v) = esbozo {
        widgets::ajustes::esbozo(&dentro, m, v);
    }
    barrita(&dentro, m, a, borde);
    if puesta {
        p.rect_stroke(r, CornerRadius::same(18), Stroke::new(2.0f32, acento()), StrokeKind::Inside);
        let c = Rect::from_min_size(m.min + vec2(8.0, 8.0), vec2(58.0, 22.0));
        p.rect_filled(c, CornerRadius::same(11), acento());
        p.text(c.center(), Align2::CENTER_CENTER, crate::di("Puesta"), fuerte(11.5), sobre_acento());
    }
    p.text(pos2(m.left() + 6.0, r.bottom() - 34.0), Align2::LEFT_CENTER, nombre, fuerte(13.5), tinta());
    p.text(pos2(m.left() + 6.0, r.bottom() - 16.0), Align2::LEFT_CENTER, dice, FontId::proportional(11.5), tinta_suave());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_que_ponen_existe_y_lo_guardado_se_lee() {
        for (i, p) in PLANTILLAS.iter().enumerate() {
            assert!(widgets::temas::TEMAS.iter().any(|t| t.0 == p.tema) && crate::paisajes::TODOS.iter().any(|f| f.clave == p.fondo), "{}", p.nombre);
            let m = image::load_from_memory(p.muestra).unwrap();
            assert_eq!((m.width(), m.height()), (540, 304), "{}", p.nombre);
            // Cada una se distingue de las demás: si no, no se sabría cuál está puesta.
            assert!(PLANTILLAS[..i].iter().all(|q| q.nombre != p.nombre && q.fondo != p.fondo && q.tema != p.tema), "{}", p.nombre);
        }
        let w: Vec<Widget> = serde_json::from_str(r#"[{"id":3,"clase":"Nota","texto":"ñandú"}]"#).unwrap();
        let a = Antes { aspecto: BARRA, widgets: w.clone(), fondos: vec![("uno".into(), r"C:\a.jpg".into())], video: None };
        let v: Vec<Mia> = serde_json::from_str(&serde_json::to_string(&[Mia { nombre: "Casa".into(), todo: a.clone() }]).unwrap()).unwrap();
        assert_eq!((v[0].todo.aspecto, &v[0].todo.widgets, &v[0].todo.fondos), (BARRA, &w, &a.fondos));
        // Lo que guardó la versión anterior, sin nada más, también vale.
        assert!(serde_json::from_str::<Antes>(&serde_json::to_string(&a).unwrap()).is_ok());
    }

    /// Pasa por todas y vuelve, de verdad: cambia el fondo unos segundos. Con `LOCALAPPDATA` en otra parte.
    #[test]
    #[ignore]
    fn ida_y_vuelta() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa") && fondos::quien_lo_cambia().is_none());
        std::fs::create_dir_all(datos()).unwrap();
        let _ = (std::fs::remove_file(archivo()), std::fs::remove_file(archivo_mias()));
        con_com();
        let (hay, aspecto) = (fondos::puestos(), tema::de_la_principal());
        assert!(!hay.is_empty() && hay.iter().all(|h| std::path::Path::new(&h.1).is_file()));
        let r = std::panic::catch_unwind(|| {
            guardar(" Casa ").unwrap();
            guardar("").unwrap();
            assert_eq!(mias().iter().map(|m| m.nombre.clone()).collect::<Vec<_>>(), ["Casa", "Mi escritorio 1"]);
            assert_eq!(puesta(&mias()), Some(Cual::Mia(0)));
            for i in 0..PLANTILLAS.len() {
                let t = std::time::Instant::now();
                poner(Cual::Hecha(i)).unwrap();
                println!("{}: {:?}", PLANTILLAS[i].nombre, t.elapsed());
                assert_eq!(puesta(&mias()), Some(Cual::Hecha(i)));
                let cuantos = widgets::temas::TEMAS.iter().find(|t| t.0 == PLANTILLAS[i].tema).unwrap().1.len();
                assert_eq!(Lista::cargar().puestos.len(), cuantos);
                // Siempre lo de antes de la primera.
                assert_eq!(antes().unwrap().fondos, hay);
            }
            poner(Cual::Mia(0)).unwrap();
            assert_eq!((fondos::puestos(), tema::de_la_principal()), (hay.clone(), aspecto));
            assert_eq!(antes().unwrap().fondos, hay);
            let nuestros = std::fs::read_dir(datos().join("fondos")).map_or(0, |d| d.count());
            println!("quedan {nuestros} fondos dibujados");
            poner(Cual::Hecha(1)).unwrap();
            // Una compartida, traída de vuelta y puesta: con un fondo de los nuestros y con una imagen.
            let f = datos().join("x.vorztema");
            for (con, foto) in [(false, false), (true, true)] {
                let (w, de) = (Lista::cargar().puestos, if con { vec![("P".into(), datos().join("foto.png").to_string_lossy().into_owned())] } else { fondos::puestos() });
                if con {
                    image::RgbImage::from_fn(1280, 720, |x, y| image::Rgb([(x / 5) as u8, (y / 3) as u8, 120])).save(&de[0].1).unwrap();
                }
                compartir::exportar("Casa", SUELTA, &w, &de, foto, &f).unwrap();
                anadir(&f).unwrap();
                let v = mias();
                assert_eq!(v.last().unwrap().nombre, if con { "Casa 3" } else { "Casa 2" });
                poner(Cual::Mia(v.len() - 1)).unwrap();
                assert_eq!(puesta(&v), Some(Cual::Mia(v.len() - 1)));
                assert_eq!(Lista::cargar().puestos.iter().map(|w| (w.clase, w.sitio)).collect::<Vec<_>>(), w.iter().map(|w| (w.clase, w.sitio)).collect::<Vec<_>>());
                assert_eq!(antes().unwrap().fondos, hay);
            }
            escribir(archivo_mias(), &Vec::<Mia>::new()).unwrap();
        });
        let v = volver();
        let despues = fondos::puestos();
        if despues != hay {
            fondos::devolver(&hay);
        }
        tema::a_la_principal(aspecto);
        r.unwrap();
        assert!(v.is_ok() && antes().is_none(), "{v:?}");
        assert_eq!(despues, hay);
        // Sin plantillas que las usen no queda ninguna imagen, salvo la que se llame como la que hay puesta.
        let sobra = |a: std::fs::DirEntry| hay.iter().all(|h| std::path::Path::new(&h.1).file_name() != Some(&a.file_name()));
        assert!(!std::fs::read_dir(fondos::carpeta_nuestra()).unwrap().flatten().any(sobra));
    }

    /// La página, en `DONDE`, con una propia. No enseña ninguna ventana.
    #[test]
    #[ignore]
    fn galeria_en_foto() {
        let mut t = eframe::Taller::default();
        crate::poner_estilo(&t.ctx);
        let mut l = eframe::Lamina::nueva(0, 1).unwrap();
        let mut e = Escena::nueva(&t.ctx);
        let widgets = serde_json::from_str(r#"[{"id":3,"clase":"Reloj","sitio":[1100,40]},{"id":4,"clase":"Musica","fondo":"Nada","sitio":[1100,600]}]"#).unwrap();
        let una = Mia { nombre: "Trabajo".into(), todo: Antes { aspecto: SUELTA, widgets, fondos: vec![], video: None } };
        e.mias = vec![una.clone(), Mia { nombre: "Un nombre de veinticuatro".into(), ..una.clone() }, Mia { nombre: "Clase".into(), ..una }];
        (e.mias_minis, e.se_puede, e.compartir, e.borrar) = (vec![None; 3], true, Some(1), Some(2));
        std::thread::sleep(std::time::Duration::from_millis(1500));
        for _ in 0..3 {
            t.dibujar(&mut l, (0, 0), (750, 2200), Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                    e.puesta = Some(Cual::Hecha(1));
                    e.ui(ui, Borde::Abajo);
                });
            });
        }
        crate::foto(&l, "plantillas-galeria");
    }
}
