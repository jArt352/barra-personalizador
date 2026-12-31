//! Widgets del escritorio: reloj, calendario, tiempo, música, equipo, notas y cajas de iconos.
//! Viven en un solo hilo de la barra (`anfitrion`), detrás de todas las ventanas, y cada uno se pinta solo cuando
//! cambia lo que enseña. Aquí está la lista de los que hay puestos, que se guarda en `widgets.json`.

pub mod ajeno;
pub mod ajustes;
mod anfitrion;
mod caja;
mod cantada;
mod dibujo;
mod estrofas;
mod giro;
mod letras;
mod mas;
mod piezas;
pub mod reparto;
mod sonido;
pub mod temas;
mod vidrio;

pub use anfitrion::{abrir, es_escritorio, pronostico_pedido, HILO};
pub use letras::Letra;

use crate::letra::Donde;
use crate::tema::Color;
use crate::{datos, menu, Accion};
use serde::{Deserialize, Deserializer, Serialize};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, PostMessageW, HWND_MESSAGE, WM_APP};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Clase {
    Reloj,
    Calendario,
    Tiempo,
    Musica,
    Equipo,
    Nota,
    Caja,
    Texto,
    Visualizador,
    Cancion,
    Horas,
    Minutos,
    Fecha,
    /// Hecho por otra persona.
    Ajeno(ajeno::Cual),
}

impl Clase {
    pub const TODAS: [Clase; 13] = [
        Clase::Reloj,
        Clase::Horas,
        Clase::Minutos,
        Clase::Fecha,
        Clase::Calendario,
        Clase::Tiempo,
        Clase::Musica,
        Clase::Cancion,
        Clase::Visualizador,
        Clase::Equipo,
        Clase::Nota,
        Clase::Texto,
        Clase::Caja,
    ];

    /// Las de siempre y las añadidas.
    pub fn las_que_hay() -> Vec<Clase> {
        Self::TODAS.into_iter().chain(ajeno::todos().iter().map(|c| Clase::Ajeno(c.cual))).collect()
    }

    /// Si es de otra persona, el complemento.
    fn ajeno(self) -> Option<std::sync::Arc<ajeno::Complemento>> {
        if let Clase::Ajeno(c) = self { ajeno::de(c) } else { None }
    }

    /// Se escribe en él, así que al pulsarlo coge el teclado.
    fn escribe(self) -> bool {
        matches!(self, Clase::Nota | Clase::Texto)
    }

    /// Pensado para ir sin caja, sobre el fondo de pantalla.
    fn suelto(self, estilo: usize) -> bool {
        if let Clase::Ajeno(c) = self {
            return c.suelto();
        }
        matches!((self, estilo), (Clase::Horas | Clase::Minutos, _) | (Clase::Fecha, 0 | 1 | 2 | 7 | 9 | 10) | (Clase::Reloj, 14 | 15) | (Clase::Musica, 9) | (Clase::Cancion | Clase::Texto | Clase::Visualizador, _))
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Clase::Reloj => crate::di("Reloj"),
            Clase::Calendario => crate::di("Calendario"),
            Clase::Tiempo => crate::di("El tiempo"),
            Clase::Musica => crate::di("Música"),
            Clase::Equipo => crate::di("Equipo"),
            Clase::Nota => crate::di("Nota"),
            Clase::Caja => crate::di("Caja de iconos"),
            Clase::Texto => crate::di("Texto"),
            Clase::Visualizador => crate::di("Visualizador"),
            Clase::Cancion => crate::di("Letra de canción"),
            Clase::Horas => crate::di("Horas"),
            Clase::Minutos => crate::di("Minutos"),
            Clase::Fecha => crate::di("Fecha"),
            Clase::Ajeno(c) => c.nombre(),
        }
    }

    fn detalle(self) -> &'static str {
        match self {
            Clase::Reloj => crate::di("Hora y fecha"),
            Clase::Calendario => crate::di("El mes o el día"),
            Clase::Tiempo => crate::di("Ahora y estos días"),
            Clase::Musica => crate::di("Lo que suena"),
            Clase::Equipo => crate::di("Procesador y memoria"),
            Clase::Nota => crate::di("Se guarda sola"),
            Clase::Caja => crate::di("Tu escritorio, por tipos"),
            Clase::Texto => crate::di("Un rótulo o una frase"),
            Clase::Visualizador => crate::di("Se mueve con el sonido"),
            Clase::Cancion => crate::di("Se enciende al cantarse"),
            Clase::Horas | Clase::Minutos => crate::di("Sueltos, donde quieras"),
            Clase::Fecha => crate::di("El día, el mes o la luna"),
            Clase::Ajeno(c) => c.detalle(),
        }
    }

    /// Se traducen al pintarlos.
    pub fn estilos(self) -> &'static [&'static str] {
        match self {
            Clase::Reloj => &[
                "Digital", "Vertical", "Agujas", "Palabras", "Fichas", "Anillos", "Matriz", "Números", "Línea", "Gigante", "Día", "Segundos", "Órbita", "Binario", "Torre", "Panorama",
            ],
            Clase::Ajeno(_) => &["Normal"],
            Clase::Calendario => &["Mes", "Hoy"],
            Clase::Tiempo => &["Cinco días", "Ahora", "Breve"],
            Clase::Musica => &["Tarjeta", "Portada", "Vinilo", "Póster", "Onda", "Cápsula", "Cartel", "Aro", "Ecualizador", "Inclinada", "Corte"],
            Clase::Equipo => &["Anillos", "Barras"],
            Clase::Nota => &["Nota", "Título", "Lista", "Papel"],
            Clase::Caja => &["Todo", "Programas", "Carpetas", "Documentos", "Imágenes y vídeos"],
            Clase::Texto => &["Rótulo", "Frase", "Línea", "Cita", "Etiqueta"],
            Clase::Visualizador => &["Barras", "Espejo", "Onda", "Círculo", "Puntos", "Bloques", "Pulso"],
            Clase::Cancion => &["Encendida", "Renglón", "Columna", "Palabra", "Cartel", "Neón", "Máquina", "Cinta", "Mensajes", "Subtítulo"],
            Clase::Horas | Clase::Minutos => &["Grande", "Contorno", "Relleno", "Franjas", "Eco", "Palabra"],
            Clase::Fecha => &["Cartel", "Número", "Renglón", "Hoja", "Semana", "Frase", "Año", "Columna", "Luna", "Sello", "Contorno", "Día"],
        }
    }

    /// Lo que mide, sin escalar. Dos pequeños y su hueco ocupan lo mismo que uno grande.
    fn medida(self, estilo: usize) -> (f32, f32) {
        match (self, estilo) {
            (Clase::Reloj, 0 | 4 | 6 | 13) => (300.0, 118.0),
            (Clase::Reloj, 3) => (300.0, 132.0),
            (Clase::Reloj, 7) => (200.0, 200.0),
            (Clase::Reloj, 8) => (300.0, 56.0),
            (Clase::Reloj, 9) => (420.0, 184.0),
            (Clase::Reloj, 10) => (300.0, 112.0),
            (Clase::Reloj, 1) => (144.0, 196.0),
            (Clase::Reloj, 14) => (400.0, 408.0),
            (Clase::Reloj, 15) => (620.0, 176.0),
            (Clase::Reloj, _) => (144.0, 144.0),
            (Clase::Horas | Clase::Minutos, 5) => (420.0, 70.0),
            (Clase::Horas | Clase::Minutos, _) => (320.0, 150.0),
            (Clase::Fecha, 0) => (420.0, 138.0),
            (Clase::Fecha, 1) => (260.0, 186.0),
            (Clase::Fecha, 2) => (300.0, 48.0),
            (Clase::Fecha, 4) => (300.0, 106.0),
            (Clase::Fecha, 5) => (300.0, 124.0),
            (Clase::Fecha, 6) => (300.0, 112.0),
            (Clase::Fecha, 7) => (96.0, 372.0),
            (Clase::Fecha, 9) => (200.0, 200.0),
            (Clase::Fecha, 10) => (300.0, 188.0),
            (Clase::Fecha, 11) => (196.0, 98.0),
            (Clase::Fecha, _) => (144.0, 148.0),
            (Clase::Ajeno(c), _) => c.medida(),
            (Clase::Calendario, 0) => (300.0, 262.0),
            (Clase::Calendario, _) => (144.0, 144.0),
            (Clase::Tiempo, 0) => (300.0, 158.0),
            (Clase::Tiempo, 2) => (196.0, 98.0),
            (Clase::Tiempo, _) => (144.0, 144.0),
            (Clase::Musica, 0) => (300.0, 108.0),
            (Clase::Musica, 1) => (200.0, 200.0),
            (Clase::Musica, 2) => (200.0, 272.0),
            (Clase::Musica, 3) => (200.0, 292.0),
            (Clase::Musica, 4) => (300.0, 104.0),
            (Clase::Musica, 5) => (300.0, 64.0),
            (Clase::Musica, 6) => (300.0, 150.0),
            (Clase::Musica, 7) => (200.0, 200.0),
            (Clase::Musica, 9) => (400.0, 230.0),
            (Clase::Musica, 10) => (400.0, 140.0),
            (Clase::Musica, _) => (300.0, 130.0),
            (Clase::Cancion, 0) => (620.0, 170.0),
            (Clase::Cancion, 1) => (620.0, 56.0),
            (Clase::Cancion, 3) => (520.0, 150.0),
            (Clase::Cancion, 4) => (400.0, 380.0),
            (Clase::Cancion, 5) => (620.0, 150.0),
            (Clase::Cancion, 6) => (560.0, 124.0),
            (Clase::Cancion, 7) => (620.0, 84.0),
            (Clase::Cancion, 8) => (380.0, 350.0),
            (Clase::Cancion, 9) => (640.0, 100.0),
            (Clase::Cancion, _) => (380.0, 330.0),
            (Clase::Visualizador, 3) => (200.0, 200.0),
            (Clase::Visualizador, 6) => (144.0, 144.0),
            (Clase::Visualizador, _) => (300.0, 110.0),
            (Clase::Equipo, 0) => (300.0, 118.0),
            (Clase::Equipo, _) => (300.0, 132.0),
            (Clase::Caja, _) => (300.0, 262.0),
            (Clase::Nota, 1) => (300.0, 66.0),
            (Clase::Nota, 3) => (200.0, 200.0),
            (Clase::Nota, _) => (300.0, 190.0),
            (Clase::Texto, 0) => (420.0, 84.0),
            (Clase::Texto, 1) => (360.0, 128.0),
            (Clase::Texto, 3) => (360.0, 140.0),
            (Clase::Texto, 4) => (240.0, 44.0),
            (Clase::Texto, _) => (300.0, 44.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Fondo {
    #[default]
    Cristal,
    /// Como un vidrio grueso: dobla lo que hay detrás.
    Liquido,
    Solido,
    Nada,
}

const FONDOS: [(Fondo, &str); 4] = [(Fondo::Cristal, "Cristal"), (Fondo::Liquido, "Cristal líquido"), (Fondo::Solido, "Sólido"), (Fondo::Nada, "Sin fondo")];
const TAMANOS: [(f32, &str, &str); 4] = [(0.8, "Pequeño", "S"), (1.0, "Mediano", "M"), (1.25, "Grande", "L"), (1.6, "Muy grande", "XL")];

fn uno() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Widget {
    pub id: u32,
    pub clase: Clase,
    #[serde(default)]
    pub estilo: usize,
    #[serde(default = "uno")]
    pub tam: f32,
    #[serde(default)]
    pub fondo: Fondo,
    /// La pantalla en la que está; vacío, la principal.
    #[serde(default)]
    pub pantalla: String,
    /// Dónde, en píxeles desde la esquina de esa pantalla. Sin nada, se le busca un hueco.
    #[serde(default)]
    pub sitio: Option<(i32, i32)>,
    #[serde(default)]
    pub texto: String,
    /// Una letra propia. Sin nada, las de siempre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letra: Option<Letra>,
    /// Un color propio. Sin nada, el de la barra.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Color>,
    /// Siempre por delante de la figura del fondo. Si no, los que van sin caja quedan detrás.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delante: bool,
    /// Detrás de la figura del fondo aunque lleve caja: solo si se ha pedido.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub detras: bool,
    /// Los grados que está inclinado: arriba o abajo, a los lados, y de giro.
    #[serde(default, skip_serializing_if = "giro::plano")]
    pub inclina: [f32; 3],
    /// Cómo se mueve un visualizador.
    #[serde(default, skip_serializing_if = "sonido::Sonido::de_origen")]
    pub sonido: sonido::Sonido,
    /// Irá a la figura en cuanto se encuentre: la imagen aún no se había mirado.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub a_la_figura: bool,
}

impl Widget {
    /// Queda detrás de la figura del fondo: si se ha pedido o, sin pedirlo, las letras grandes sin caja.
    pub fn por_detras(&self) -> bool {
        !self.delante && (self.detras || self.suelto())
    }

    /// Hasta qué parte puede taparle la figura, de cien. Con más, se queda por delante.
    pub fn tope_tapado(&self) -> u64 {
        if self.detras { 92 } else { 50 }
    }

    fn suelto(&self) -> bool {
        self.fondo == Fondo::Nada && matches!(self.clase, Clase::Reloj | Clase::Texto | Clase::Horas | Clase::Minutos | Clase::Fecha)
    }

    /// Lleva algo escrito a mano, que no se puede perder al cambiar de tema.
    fn escrito(&self) -> bool {
        !self.texto.trim().is_empty() && !matches!(self.clase, Clase::Ajeno(_))
    }

    /// Lo que se dibuja con esa escala, y cómo se ve si está inclinado.
    fn medidas(&self, k: f32) -> ((i32, i32), Option<giro::Postura>) {
        let (a, b) = self.clase.medida(self.estilo);
        let t = ((a * k).round() as i32, (b * k).round() as i32);
        (t, giro::postura(t, self.inclina))
    }
}

/// Los que no se entiendan (de una versión más nueva, o tocados a mano) se saltan sin perder los demás.
fn los_que_valen<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<Widget>, D::Error> {
    Ok(Vec::<serde_json::Value>::deserialize(d)?.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lista {
    #[serde(deserialize_with = "los_que_valen")]
    pub puestos: Vec<Widget>,
    /// No se mueven al arrastrarlos.
    pub fijos: bool,
    /// Con cajas puestas, los iconos de Windows no se ven.
    pub sin_iconos: bool,
    /// Dónde se buscan las letras de las canciones.
    #[serde(skip_serializing_if = "es_de_siempre")]
    pub buscar_letras: Donde,
    /// Los que había antes de poner el último tema.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub antes: Option<Vec<Widget>>,
    /// Los temas de escritorio guardados por quien lo usa.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub mios: Vec<Mio>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mio {
    pub nombre: String,
    #[serde(deserialize_with = "los_que_valen")]
    pub widgets: Vec<Widget>,
}

fn es_de_siempre(d: &Donde) -> bool {
    *d == Donde::default()
}

/// Cuántos temas propios se guardan.
pub const MIOS: usize = 12;

fn sanos(v: &mut Vec<Widget>) {
    v.truncate(40);
    let mut vistos = vec![];
    for w in v {
        while vistos.contains(&w.id) {
            w.id = w.id.wrapping_add(1);
        }
        vistos.push(w.id);
        w.tam = if w.tam.is_finite() { w.tam.clamp(0.6, 2.5) } else { 1.0 };
        for (g, t) in w.inclina.iter_mut().zip(giro::TOPES) {
            *g = if g.is_finite() { g.clamp(-t, t) } else { 0.0 };
        }
        w.sonido = w.sonido.sano();
        w.estilo = w.estilo.min(w.clase.estilos().len() - 1);
        if w.letra.is_some_and(|l| !l.esta()) {
            w.letra = None;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Orden {
    Poner(Clase),
    Quitar(u32),
    Estilo(u32, usize),
    Tamano(u32, f32),
    Fondo(u32, Fondo),
    /// El mismo en todos los que tienen caja.
    FondoEnTodos(Fondo),
    Letra(u32, Option<Letra>),
    Color(u32, Option<Color>),
    /// Por delante de la figura del fondo.
    Delante(u32, bool),
    /// A donde mejor queda detrás de la figura del fondo de su pantalla.
    ALaFigura(u32),
    /// Corregir a mano qué queda delante, en su pantalla.
    Figura(u32),
    /// Cambiarlo ahí mismo, en el escritorio.
    Editar(u32),
    /// Un reloj, en tres piezas: horas, minutos y fecha.
    Separar(u32),
    Sonido(u32, sonido::Sonido),
    /// Recto otra vez.
    Recto(u32),
    Fijar(bool),
    SinIconos(bool),
    LetrasDe(Donde),
    /// Unos cuantos para empezar.
    Conjunto,
    /// Un tema de escritorio entero.
    Tema(usize),
    /// Uno de los guardados, y quitarlo de la lista.
    Mio(usize),
    OlvidarMio(usize),
    /// Lo que había antes del tema y, otra vez, el tema.
    Volver,
}

impl Lista {
    pub fn hay(&self, c: Clase) -> bool {
        self.puestos.iter().any(|w| w.clase == c)
    }

    fn archivo() -> std::path::PathBuf {
        datos().join("widgets.json")
    }

    pub fn cargar() -> Self {
        let t = std::fs::read_to_string(Self::archivo()).unwrap_or_default();
        let l = serde_json::from_str::<Self>(&t).unwrap_or_default().sana();
        crate::letra::buscar_en(l.buscar_letras);
        l
    }

    pub fn guardar(&self) {
        crate::letra::buscar_en(self.buscar_letras);
        // Primero aparte: si se corta a medias, las notas no se pierden.
        let (f, t) = (Self::archivo(), Self::archivo().with_extension("nuevo"));
        if let Ok(j) = serde_json::to_string_pretty(self) {
            if std::fs::write(&t, j).is_ok() {
                let _ = std::fs::rename(&t, &f);
            }
        }
    }

    /// Sin valores imposibles, venga de donde venga el archivo.
    pub fn sana(mut self) -> Self {
        sanos(&mut self.puestos);
        self.mios.truncate(MIOS);
        self.mios.iter_mut().for_each(|m| sanos(&mut m.widgets));
        self
    }

    pub fn cumplir(&mut self, o: Orden) {
        let nuevo = |v: &[Widget]| v.iter().map(|w| w.id).max().unwrap_or(0) + 1;
        let poner = |v: &mut Vec<Widget>, clase, estilo, fondo| {
            let id = nuevo(v);
            v.push(Widget { id, clase, estilo, tam: 1.0, fondo, pantalla: String::new(), sitio: None, texto: String::new(), letra: None, color: None, delante: false, detras: false, inclina: [0.0; 3], sonido: Default::default(), a_la_figura: false });
        };
        let mut en = |id: u32, f: &dyn Fn(&mut Widget)| self.puestos.iter_mut().filter(|w| w.id == id).for_each(f);
        match o {
            Orden::Poner(c) => poner(&mut self.puestos, c, 0, if c.suelto(0) { Fondo::Nada } else { Fondo::Cristal }),
            Orden::Quitar(id) => self.puestos.retain(|w| w.id != id),
            Orden::Estilo(id, e) => en(id, &|w| {
                match (w.clase.suelto(w.estilo), w.clase.suelto(e)) {
                    (false, true) => w.fondo = Fondo::Nada,
                    (true, false) => w.fondo = Fondo::Cristal,
                    _ => {}
                }
                w.estilo = e
            }),
            Orden::Tamano(id, t) => en(id, &|w| w.tam = t),
            Orden::Fondo(id, f) => en(id, &|w| w.fondo = f),
            Orden::FondoEnTodos(f) => self.puestos.iter_mut().filter(|w| w.fondo != Fondo::Nada).for_each(|w| w.fondo = f),
            Orden::Letra(id, l) => en(id, &|w| w.letra = l),
            Orden::Color(id, c) => en(id, &|w| w.color = c),
            Orden::Delante(id, si) => en(id, &|w| (w.delante, w.detras) = (si, !si)),
            Orden::Sonido(id, s) => en(id, &|w| w.sonido = s),
            Orden::Recto(id) => en(id, &|w| w.inclina = [0.0; 3]),
            Orden::Figura(id) => {
                let hay = crate::pantallas::todas();
                let suya = self.puestos.iter().find(|w| w.id == id).and_then(|w| hay.iter().position(|p| p.clave == w.pantalla));
                crate::modo::abrir_pincel(suya.unwrap_or(0));
            }
            // Solo lo entiende el hilo de los widgets.
            Orden::Editar(_) => {}
            Orden::Separar(id) => temas::separar(self, id),
            Orden::ALaFigura(id) => temas::a_la_figura(self, id),
            Orden::Tema(i) => temas::aplicar(self, i),
            Orden::Mio(i) => temas::aplicar_mio(self, i),
            Orden::OlvidarMio(i) if i < self.mios.len() => drop(self.mios.remove(i)),
            Orden::OlvidarMio(_) => {}
            Orden::Volver => {
                if let Some(a) = &mut self.antes {
                    std::mem::swap(a, &mut self.puestos);
                }
            }
            Orden::Fijar(si) => self.fijos = si,
            Orden::SinIconos(si) => self.sin_iconos = si,
            Orden::LetrasDe(d) => self.buscar_letras = d,
            Orden::Conjunto => {
                for c in [Clase::Reloj, Clase::Tiempo, Clase::Musica, Clase::Equipo] {
                    if !self.puestos.iter().any(|w| w.clase == c) {
                        poner(&mut self.puestos, c, 0, Fondo::Cristal);
                    }
                }
            }
        }
        *self = std::mem::take(self).sana();
    }
}

/// Cambia la lista desde fuera del hilo de los widgets, también desde la ventana de configuración.
pub fn cambiar(o: Orden) {
    let mut l = Lista::cargar();
    l.cumplir(o);
    l.guardar();
    avisar(Que::Lista);
}

/// Lo que se escribe en un complemento.
pub fn escribir(id: u32, t: &str) {
    let mut l = Lista::cargar();
    l.puestos.iter_mut().filter(|w| w.id == id).for_each(|w| w.texto = t.trim().chars().take(ajeno::ESCRITO).collect());
    l.guardar();
    avisar(Que::Lista);
}

/// Pone los de una plantilla propia.
pub fn poner_estos(v: Vec<Widget>) {
    let mut l = Lista::cargar();
    temas::aplicar_estos(&mut l, v);
    l.sana().guardar();
    avisar(Que::Lista);
}

/// Guarda lo que hay puesto como un tema más. Con un nombre que ya estaba, lo cambia por esto.
pub fn guardar_tema(nombre: &str) {
    let mut l = Lista::cargar();
    temas::guardar(&mut l, nombre);
    l.guardar();
    avisar(Que::Lista);
}

/// Los que van detrás de la figura en esa pantalla: cómo se llaman y dónde están, desde su esquina.
pub fn los_de_detras(p: &crate::pantallas::Pantalla) -> Vec<(String, (i32, i32, i32, i32))> {
    let e = crate::pantallas::escala(p.marco).unwrap_or(1.0);
    let de = |w: &Widget| {
        let ((a, b), postura) = w.medidas(w.tam * e);
        let (a, b) = postura.map_or((a, b), |p| p.tam);
        w.sitio.map(|(x, y)| (w.clase.nombre().to_string(), (x, y, x + a, y + b)))
    };
    Lista::cargar().puestos.iter().filter(|w| w.por_detras() && w.pantalla == p.clave).filter_map(de).collect()
}

const CLASE_ANFITRION: PCWSTR = if cfg!(test) { w!("PersonalizadorWidgetsDePrueba") } else { w!("PersonalizadorWidgets") };

#[derive(Clone, Copy, PartialEq)]
pub enum Que {
    /// Se ha tocado `widgets.json`.
    Lista = 1,
    Tiempo = 2,
    Color = 3,
    Dibujar = 4,
    /// Ha cambiado el fondo de pantalla.
    Fondo = 5,
    /// Ya se sabe cuál es.
    Figuras = 6,
    /// Cambiar uno en el escritorio.
    Editar = 7,
}

/// Avisa a los widgets, si la barra está en marcha.
pub fn avisar(q: Que) {
    avisar_de(q, 0);
}

/// Enseña el escritorio y abre ahí el editor de ese.
pub fn editar(id: u32) {
    std::thread::spawn(move || {
        crate::win::ver_escritorio();
        std::thread::sleep(std::time::Duration::from_millis(500));
        avisar_de(Que::Editar, id);
    });
}

fn avisar_de(q: Que, id: u32) {
    unsafe {
        if let Ok(h) = FindWindowExW(Some(HWND_MESSAGE), None, CLASE_ANFITRION, None) {
            let _ = PostMessageW(Some(h), WM_APP, WPARAM(q as usize), LPARAM(id as isize));
        }
    }
}

fn menu_de(w: &Widget, l: &Lista, sobre: Option<String>) -> Vec<menu::Nodo> {
    let o = |t: &str, si: bool, o: Orden| if si { menu::Nodo::Marcada(t.into(), Accion::Widget(o)) } else { menu::orden(t, Accion::Widget(o)) };
    let id = w.id;
    let caja = w.clase == Clase::Caja;
    let otra = w.letra.filter(|l| matches!(l, Letra::Otra(_))).map(Some);
    let mut v = vec![];
    if let Some(r) = sobre {
        v.extend([menu::orden(crate::di("Abrir"), Accion::AbrirRuta(r.clone())), menu::orden(crate::di("Mostrar en su carpeta"), Accion::MostrarEnCarpeta(r)), menu::Nodo::Raya]);
    }
    v.push(o(crate::di("Editar aquí"), false, Orden::Editar(id)));
    if let Some(p) = w.clase.ajeno().as_ref().and_then(|c| c.pide.as_ref()) {
        v.push(menu::orden(&crate::frase!("Cambiar «{}»", p.nombre), Accion::ConfigurarWidgets));
    }
    if w.clase.estilos().len() > 1 {
        v.push(menu::Nodo::Grupo(if caja { crate::di("Contenido") } else { crate::di("Estilo") }.into(), w.clase.estilos().iter().enumerate().map(|(i, t)| o(crate::di(t), w.estilo == i, Orden::Estilo(id, i))).collect()));
    }
    if caja {
        v.push(o(crate::di("Ocultar los iconos de Windows"), l.sin_iconos, Orden::SinIconos(!l.sin_iconos)));
    }
    if w.clase == Clase::Cancion {
        v.push(menu::Nodo::Grupo(crate::di("Buscar la letra en").into(), Donde::TODOS.iter().map(|(d, t)| o(crate::di(t), l.buscar_letras == *d, Orden::LetrasDe(*d))).collect()));
        if let Some(c) = crate::unison::credito() {
            let mut suyo = vec![menu::orden(crate::di("Ver esta letra en Unison"), Accion::AbrirWeb(c.letra))];
            suyo.extend(c.persona.map(|p| menu::orden(&crate::frase!("Enviada por {}", c.nombre), Accion::AbrirWeb(p))));
            v.push(menu::Nodo::Grupo(crate::di("Letra de Unison").into(), suyo));
        }
    }
    if w.clase == Clase::Reloj {
        v.push(o(crate::di("Separar horas y minutos"), false, Orden::Separar(id)));
    }
    let detras = w.por_detras();
    v.push(menu::Nodo::Grupo(
        crate::di("Profundidad").into(),
        vec![
            o(crate::di("Detrás de la figura del fondo"), detras, Orden::Delante(id, detras)),
            o(crate::di("Llevarlo a la figura"), false, Orden::ALaFigura(id)),
            menu::Nodo::Raya,
            o(crate::di("Corregir la figura con un pincel…"), false, Orden::Figura(id)),
        ],
    ));
    v.extend([
        menu::Nodo::Grupo(crate::di("Tamaño").into(), TAMANOS.iter().map(|(v, t, _)| o(crate::di(t), w.tam == *v, Orden::Tamano(id, *v))).collect()),
        menu::Nodo::Grupo(crate::di("Fondo").into(), FONDOS.iter().map(|(v, t)| o(crate::di(t), w.fondo == *v, Orden::Fondo(id, *v))).collect()),
        menu::Nodo::Grupo(crate::di("Color").into(), colores().map(|c| o(c.map_or(crate::di("El de la barra"), Color::nombre), w.color == c, Orden::Color(id, c))).collect()),
        menu::Nodo::Grupo(crate::di("Letra").into(), letras_que_hay().chain(otra).map(|l| o(&como_se_llama(l), w.letra == l, Orden::Letra(id, l))).collect()),
        menu::Nodo::Raya,
        menu_poner(),
        o(crate::di("Fijar en su sitio"), l.fijos, Orden::Fijar(!l.fijos)),
        menu::orden(crate::di("Personalizar los widgets"), Accion::ConfigurarWidgets),
        menu::Nodo::Raya,
        o(crate::di("Quitar"), false, Orden::Quitar(id)),
    ]);
    v
}

/// El de la barra y los que se pueden elegir.
fn colores() -> impl Iterator<Item = Option<Color>> {
    std::iter::once(None).chain(Color::TODOS.into_iter().filter(|c| *c != Color::Fondo).map(Some))
}

fn letras_que_hay() -> impl Iterator<Item = Option<Letra>> {
    std::iter::once(None).chain(Letra::TODAS.into_iter().filter(|l| l.esta()).map(Some))
}

fn como_se_llama(l: Option<Letra>) -> String {
    l.map_or_else(|| crate::di("La de siempre").into(), Letra::se_llama)
}

pub fn menu_poner() -> menu::Nodo {
    menu::Nodo::Grupo(crate::di("Añadir un widget").into(), Clase::las_que_hay().into_iter().map(|c| menu::orden(c.nombre(), Accion::Widget(Orden::Poner(c)))).collect())
}

// ---------------------------------------------------------------- colocarlos

/// Izquierda, arriba, derecha y abajo, en píxeles.
type Caja = (i32, i32, i32, i32);

fn pisa(a: Caja, b: Caja, aire: i32) -> bool {
    a.0 < b.2 + aire && b.0 < a.2 + aire && a.1 < b.3 + aire && b.1 < a.3 + aire
}

/// Un hueco libre alineado con los demás, empezando por arriba a la derecha: los iconos suelen estar a la izquierda.
fn hueco(puestos: &[Caja], (w, h): (i32, i32), libre: Caja, aire: i32) -> Option<(i32, i32)> {
    let (mut xs, mut ys) = lineas(puestos, (w, h), libre, aire);
    xs.sort_by_key(|x| -x);
    ys.sort();
    xs.iter().flat_map(|x| ys.iter().map(move |y| (*x, *y))).find(|s| cabe(*s, (w, h), puestos, libre, aire))
}

/// Donde se ha soltado o, si ahí pisa a otro, el sitio libre más cercano.
fn apartar(s: (i32, i32), tam: (i32, i32), puestos: &[Caja], libre: Caja, aire: i32) -> Option<(i32, i32)> {
    if cabe(s, tam, puestos, libre, 0) {
        return Some(s);
    }
    let (mut xs, mut ys) = lineas(puestos, tam, libre, aire);
    xs.push(s.0);
    ys.push(s.1);
    xs.iter().flat_map(|x| ys.iter().map(move |y| (*x, *y))).filter(|c| cabe(*c, tam, puestos, libre, aire)).min_by_key(|c| (c.0 - s.0).pow(2) + (c.1 - s.1).pow(2))
}

/// Las líneas en las que quedaría alineado con los demás o con los bordes.
fn lineas(puestos: &[Caja], (w, h): (i32, i32), libre: Caja, aire: i32) -> (Vec<i32>, Vec<i32>) {
    let mut xs = vec![libre.2 - aire - w, libre.0 + aire];
    let mut ys = vec![libre.1 + aire, libre.3 - aire - h];
    for p in puestos {
        xs.extend([p.0 - aire - w, p.2 - w, p.0, p.2 + aire]);
        ys.extend([p.3 + aire, p.1, p.3 - h, p.1 - aire - h]);
    }
    (xs, ys)
}

fn cabe((x, y): (i32, i32), (w, h): (i32, i32), puestos: &[Caja], libre: Caja, aire: i32) -> bool {
    let c = (x, y, x + w, y + h);
    x >= libre.0 && y >= libre.1 && c.2 <= libre.2 && c.3 <= libre.3 && !puestos.iter().any(|p| pisa(c, *p, aire))
}

/// Dentro de la pantalla y con el mismo aire en los bordes, si hay sitio para él.
fn con_aire(s: (i32, i32), tam: (i32, i32), libre: Caja, aire: i32) -> (i32, i32) {
    let a = (libre.0 + aire, libre.1 + aire, libre.2 - aire, libre.3 - aire);
    dentro(dentro(s, tam, a), tam, libre)
}

fn dentro((x, y): (i32, i32), (w, h): (i32, i32), libre: Caja) -> (i32, i32) {
    (x.min(libre.2 - w).max(libre.0), y.min(libre.3 - h).max(libre.1))
}

/// Al arrastrarlo se alinea con los bordes de la pantalla y con los demás, si pasa cerca.
fn iman((x, y): (i32, i32), (w, h): (i32, i32), puestos: &[Caja], libre: Caja, aire: i32, fuerza: i32) -> (i32, i32) {
    let (x, y) = con_aire((x, y), (w, h), libre, aire);
    let (xs, ys) = lineas(puestos, (w, h), libre, aire);
    let cerca = |v: i32, c: &[i32]| c.iter().copied().filter(|c| (c - v).abs() <= fuerza).min_by_key(|c| (c - v).abs()).unwrap_or(v);
    con_aire((cerca(x, &xs), cerca(y, &ys)), (w, h), libre, aire)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const LIBRE: Caja = (84, 0, 1920, 1080);

    #[test]
    fn se_ponen_en_columna_sin_pisarse() {
        let mut v: Vec<Caja> = vec![];
        for (w, h) in [(338, 148), (375, 198), (400, 135), (375, 148), (315, 312), (288, 238)] {
            let (x, y) = hueco(&v, (w, h), LIBRE, 16).unwrap();
            let c = (x, y, x + w, y + h);
            assert!(v.iter().all(|p| !pisa(c, *p, 16)) && x >= 84 && c.2 <= 1904 && c.3 <= 1080, "{c:?} {v:?}");
            v.push(c);
        }
        assert_eq!(v[0], (1566, 16, 1904, 164));
        assert_eq!((v[1].2, v[1].1), (1904, 180));
    }

    #[test]
    fn si_no_cabe_no_se_sale() {
        let lleno = [(84, 0, 1920, 1080)];
        assert_eq!((hueco(&lleno, (300, 200), LIBRE, 16), apartar((500, 500), (300, 200), &lleno, LIBRE, 16)), (None, None));
        // Más grande que la pantalla: se ve su esquina.
        assert_eq!(dentro((500, 500), (3000, 2000), LIBRE), (84, 0));
    }

    #[test]
    fn al_soltarlo_encima_de_otro_se_aparta() {
        // Dos relojes casi en el mismo sitio, con otros debajo y al lado.
        let v = [(1530, 15, 1905, 163), (1072, 15, 1447, 211), (1530, 226, 1905, 361)];
        let s = apartar(con_aire((1545, 12), (375, 148), LIBRE, 15), (375, 148), &v, LIBRE, 15).unwrap();
        let c = (s.0, s.1, s.0 + 375, s.1 + 148);
        assert!(v.iter().all(|p| !pisa(c, *p, 15)), "{c:?}");
        assert_eq!(s, (1530, 376));
        // Donde no molesta se queda, aunque esté pegado a otro.
        assert_eq!(apartar((1530, 163), (100, 50), &v, LIBRE, 15), Some((1530, 163)));
        // Muchos, soltados todos en el mismo punto.
        let mut v: Vec<Caja> = vec![];
        for _ in 0..12 {
            let s = apartar((900, 500), (375, 198), &v, LIBRE, 15).unwrap();
            let c = (s.0, s.1, s.0 + 375, s.1 + 198);
            assert!(v.iter().all(|p| !pisa(c, *p, 0)));
            v.push(c);
        }
    }

    #[test]
    fn se_alinea_si_pasa_cerca() {
        let otro = [(1000, 300, 1200, 500)];
        let m = |x, y| iman((x, y), (200, 100), &otro, LIBRE, 16, 12);
        assert_eq!(m(1005, 510), (1000, 516));
        assert_eq!(m(1210, 396), (1216, 400));
        assert_eq!(m(700, 700), (700, 700));
        // En los bordes, siempre el mismo aire.
        assert_eq!(m(-50, 2000), (100, 964));
        assert_eq!(m(95, 8), (100, 16));
    }

    #[test]
    fn la_lista_aguanta_lo_que_le_echen() {
        let mut l: Lista = serde_json::from_str(r#"{"puestos":[{"id":3,"clase":"Nota","tam":99,"estilo":40,"texto":"ñ"},{"id":3,"clase":"Reloj"}]}"#).unwrap();
        l = l.sana();
        assert_eq!((l.puestos[0].tam, l.puestos[0].estilo, l.puestos[1].id), (2.5, 3, 4));
        l.cumplir(Orden::Poner(Clase::Musica));
        assert_eq!((l.puestos[2].id, l.puestos[2].sitio), (5, None));
        l.cumplir(Orden::Quitar(3));
        l.cumplir(Orden::Tamano(4, 1.25));
        // La hora gigante va sin caja, y al volver a otro estilo la recupera.
        l.cumplir(Orden::Estilo(4, 14));
        assert_eq!(l.puestos[0].fondo, Fondo::Nada);
        l.cumplir(Orden::Estilo(4, 2));
        assert_eq!(l.puestos[0].fondo, Fondo::Cristal);
        l.cumplir(Orden::Conjunto);
        // Los que ya estaban no se repiten.
        let c: Vec<Clase> = l.puestos.iter().map(|w| w.clase).collect();
        assert_eq!(c, [Clase::Reloj, Clase::Musica, Clase::Tiempo, Clase::Equipo]);
        assert_eq!(l.puestos[0].tam, 1.25);
        let j = serde_json::to_string(&l).unwrap();
        assert_eq!(serde_json::from_str::<Lista>(&j).unwrap(), l);
    }

    #[test]
    fn lo_que_no_se_entiende_se_salta() {
        let l: Lista = serde_json::from_str(r#"{"puestos":[{"id":1,"clase":"Holograma"},{"id":2,"clase":"Texto","letra":"Libro","color":"Rosa"},{"id":3,"clase":"Nota","letra":"Rara"}],"nuevo":1}"#).unwrap();
        assert_eq!(l.puestos.len(), 1);
        assert_eq!((l.puestos[0].letra, l.puestos[0].color), (Some(Letra::Libro), Some(Color::Rosa)));
        // Lo que no se ha elegido no se escribe: el archivo de siempre sigue igual.
        let j = serde_json::to_string(&Widget { letra: None, color: None, ..l.puestos[0].clone() }).unwrap();
        assert!(!j.contains("letra") && !j.contains("color"));
    }

    #[test]
    fn detras_solo_si_se_pide() {
        let mut l: Lista = serde_json::from_str(r#"{"puestos":[{"id":1,"clase":"Reloj","fondo":"Nada"},{"id":2,"clase":"Reloj"},{"id":3,"clase":"Musica","fondo":"Nada"}]}"#).unwrap();
        let si: Vec<bool> = l.puestos.iter().map(Widget::por_detras).collect();
        assert_eq!(si, [true, false, false]);
        // Lo de siempre no se escribe; lo elegido, sí, y vuelve igual.
        assert!(!serde_json::to_string(&l).unwrap().contains("delante"));
        l.cumplir(Orden::Delante(1, true));
        assert!(serde_json::from_str::<Lista>(&serde_json::to_string(&l).unwrap()).unwrap().puestos[0].delante);
        // Cualquiera puede ir detrás si se le dice, y volver, también al cambiarle el fondo.
        l.cumplir(Orden::Delante(2, false));
        l.cumplir(Orden::Delante(3, false));
        l.cumplir(Orden::Fondo(3, Fondo::Cristal));
        assert!(l.puestos.iter().map(Widget::por_detras).eq([false, true, true]));
        let mut l: Lista = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        l.cumplir(Orden::Delante(2, true));
        assert!(l.puestos.iter().map(Widget::por_detras).eq([false, false, true]));
        assert!((l.puestos[0].tope_tapado(), l.puestos[2].tope_tapado()) == (50, 92));
    }

    /// El tema «Profundidad» sobre cada ilustración con figura, en una pantalla de 1920×1080 al 125 %.
    #[test]
    #[ignore]
    fn detras_en_fotos() {
        let (ancho, alto) = (1920, 1080);
        let tema = temas::TEMAS.iter().find(|t| t.0 == "Profundidad").unwrap().1;
        let (libre, medida) = ((90, 0, ancho, alto), tema[0].clase.medida(tema[0].estilo));
        let k = 1.25 * tema[0].tam;
        let tam = ((medida.0 * k).round() as i32, (medida.1 * k).round() as i32);
        let mut t = eframe::Taller::default();
        crate::poner_estilo(&t.ctx);
        let mut d = dibujo::Datos::default();
        let base = r#"{"id":1,"clase":"Reloj","fondo":"Nada"}"#;
        for (i, p) in crate::paisajes::TODOS.iter().filter(|p| p.silueta().is_some()).enumerate() {
            let mut w = Widget { estilo: tema[0].estilo, tam: tema[0].tam, ..serde_json::from_str(base).unwrap() };
            let mut l = eframe::Lamina::nueva(0, i as u64).unwrap();
            let ya = std::time::Instant::now();
            let s = p.silueta().unwrap();
            let sitio = s.mejor_sitio((ancho, alto), libre, tam, 15, &[]).unwrap();
            let buscar = ya.elapsed();
            let m = s.trozo((ancho, alto), sitio, tam);
            let abrir = ya.elapsed() - buscar;
            l.tapar(m, 50);
            let mut gasto = std::time::Duration::ZERO;
            for _ in 0..3 {
                let ya = std::time::Instant::now();
                t.dibujar(&mut l, sitio, tam, Default::default(), |ctx| {
                    eframe::egui::CentralPanel::default().frame(eframe::egui::Frame::NONE).show(ctx, |ui| dibujo::pintar(ui, &mut w, &mut d, k, medida));
                });
                gasto = gasto.max(ya.elapsed());
            }
            let mut f = image::RgbImage::from_raw(ancho as u32, alto as u32, p.dibujar(ancho as u32, alto as u32, &p.suyos, true)).unwrap();
            let ((a, _), px) = l.copia();
            for (n, q) in px.iter().enumerate() {
                let [b, g, r, al] = q.to_le_bytes();
                let s = f.get_pixel_mut((sitio.0 + n as i32 % a) as u32, (sitio.1 + n as i32 / a) as u32);
                for (v, c) in s.0.iter_mut().zip([r, g, b]) {
                    *v = (c as u32 + *v as u32 * (255 - al as u32) / 255).min(255) as u8;
                }
            }
            println!("{}: en {sitio:?}; buscarlo {:.1} ms, recortar {:.1} ms, dibujar {:.1} ms", p.clave, buscar.as_secs_f64() * 1e3, abrir.as_secs_f64() * 1e3, gasto.as_secs_f64() * 1e3);
            f.save(std::path::Path::new(&std::env::var("DONDE").unwrap()).join(format!("hondo-{}.jpg", p.clave))).unwrap();
        }
    }

    #[test]
    fn el_mismo_fondo_en_todos() {
        let mut l: Lista = serde_json::from_str(r#"{"puestos":[{"id":1,"clase":"Reloj","fondo":"Nada"},{"id":2,"clase":"Musica"},{"id":3,"clase":"Nota","fondo":"Solido"}]}"#).unwrap();
        l.cumplir(Orden::FondoEnTodos(Fondo::Liquido));
        assert!(l.puestos.iter().map(|w| w.fondo).eq([Fondo::Nada, Fondo::Liquido, Fondo::Liquido]));
    }

    /// El cristal líquido sobre varias ilustraciones, en una pantalla de 1920×1080 al 125 %.
    #[test]
    #[ignore]
    fn liquido_en_fotos() {
        let v = std::env::var("FOTOS").ok();
        let v: Vec<Widget> = serde_json::from_str(v.as_deref().unwrap_or(
            r#"[{"id":1,"clase":"Musica","estilo":3,"tam":1.25,"fondo":"Liquido","sitio":[1577,282]},{"id":2,"clase":"Reloj","estilo":1,"fondo":"Liquido","sitio":[1382,282]},
                {"id":3,"clase":"Tiempo","estilo":1,"fondo":"Liquido","sitio":[1383,550]},{"id":4,"clase":"Calendario","fondo":"Liquido","sitio":[60,60]},
                {"id":5,"clase":"Equipo","estilo":1,"fondo":"Liquido","sitio":[60,420]},{"id":6,"clase":"Reloj","fondo":"Liquido","tam":1.25,"sitio":[640,60]},
                {"id":7,"clase":"Nota","fondo":"Liquido","texto":"Comprar pan","sitio":[60,700]},{"id":8,"clase":"Musica","fondo":"Liquido","sitio":[700,800]}]"#,
        ))
        .unwrap();
        for c in std::env::var("CUALES").unwrap().split(',') {
            let p = crate::paisajes::TODOS.iter().find(|p| p.clave == c).unwrap();
            let mut f = image::RgbImage::from_raw(1920, 1080, p.dibujar(1920, 1080, &p.suyos, true)).unwrap();
            println!("{c}: el cristal más lento, {:.1} ms", componer(&mut f, &v, None));
            f.save(std::path::Path::new(&std::env::var("DONDE").unwrap()).join(format!("liq-{c}.png"))).unwrap();
        }
    }

    /// Dibuja los widgets sobre el fondo de una pantalla de 1920×1080 al 125 %, y dice lo que tarda el cristal más lento.
    fn componer(f: &mut image::RgbImage, v: &[Widget], figura: Option<&crate::paisajes::Silueta>) -> f64 {
        let mut t = eframe::Taller::default();
        crate::poner_letras(&t.ctx, v.iter().filter_map(|w| w.letra?.abrir()).collect());
        let (mut d, mut hacerlo) = (dibujo::Datos { equipo: dibujo::Datos::default().tablero.equipo(), ..Default::default() }, 0.0f64);
        for w in v {
            let (mut w, m, k) = (w.clone(), w.clase.medida(w.estilo), 1.25 * w.tam);
            let (s, (dentro, postura)) = (w.sitio.unwrap(), w.medidas(k));
            let tam = postura.as_ref().map_or(dentro, |p| p.tam);
            let g = vidrio::margen(k);
            let mas = if postura.is_some() { 2 * g } else { g };
            let i = image::RgbImage::from_fn((tam.0 + 2 * mas) as u32, (tam.1 + 2 * mas) as u32, |x, y| *f.get_pixel((s.0 - mas + x as i32).clamp(0, 1919) as u32, (s.1 - mas + y as i32).clamp(0, 1079) as u32));
            let mut l = eframe::Lamina::nueva(0, w.id as u64).unwrap();
            d.vidrio = None;
            if w.fondo == Fondo::Liquido {
                let ya = std::time::Instant::now();
                let i = postura.as_ref().map_or(i.clone(), |p| p.lo_de_detras(&i, dentro, g));
                let q = vidrio::hacer(&i, dentro, k, 24.0 * k, [22, 24, 34], None).unwrap();
                hacerlo = hacerlo.max(ya.elapsed().as_secs_f64() * 1e3);
                d.vidrio = Some(q.claro);
                l.debajo(Some(q.px));
            }
            l.inclinar(postura.as_ref().map(giro::Postura::para_la_lamina));
            if w.por_detras() {
                l.tapar(figura.and_then(|q| q.trozo((1920, 1080), s, tam)), w.tope_tapado());
            }
            for _ in 0..3 {
                t.dibujar(&mut l, s, dentro, Default::default(), |ctx| {
                    eframe::egui::CentralPanel::default().frame(eframe::egui::Frame::NONE).show(ctx, |ui| dibujo::pintar(ui, &mut w, &mut d, k, m));
                });
            }
            // El cristal difumina lo que tiene detrás.
            let turbio = (w.fondo == Fondo::Cristal).then(|| image::imageops::blur(&i, 14.0));
            for (n, q) in l.copia().1.iter().enumerate() {
                let ([b, g, r, al], (x, y)) = (q.to_le_bytes(), (n as i32 % tam.0, n as i32 / tam.0));
                if !(0..1920).contains(&(s.0 + x)) || !(0..1080).contains(&(s.1 + y)) {
                    continue;
                }
                let o = f.get_pixel_mut((s.0 + x) as u32, (s.1 + y) as u32);
                if let Some(t) = &turbio {
                    let (cubre, de) = ((al as f32 / 200.0).min(1.0), t.get_pixel((x + mas) as u32, (y + mas) as u32));
                    o.0 = std::array::from_fn(|c| (o.0[c] as f32 * (1.0 - cubre) + de.0[c] as f32 * cubre) as u8);
                }
                for (v, c) in o.0.iter_mut().zip([r, g, b]) {
                    *v = (c as u32 + *v as u32 * (255 - al as u32) / 255).min(255) as u8;
                }
            }
        }
        hacerlo
    }

    /// Cada plantilla sin la barra, en `DONDE`: de aquí salen las muestras de la galería. `UNA`: solo esa.
    #[test]
    #[ignore]
    fn plantillas_en_fotos() {
        let una = std::env::var("UNA").ok().and_then(|u| u.parse::<usize>().ok());
        for (n, q) in crate::escena::PLANTILLAS.iter().enumerate().filter(|q| una.is_none_or(|u| u == q.0)) {
            crate::tema::fijar(q.aspecto);
            let p = crate::paisajes::TODOS.iter().find(|p| p.clave == q.fondo).unwrap();
            let mut f = image::RgbImage::from_raw(1920, 1080, p.dibujar(1920, 1080, &p.suyos, true)).unwrap();
            let mut l = Lista::default();
            // La barra, que se dibuja luego encima, está casi siempre abajo.
            let piezas = temas::TEMAS.iter().find(|t| t.0 == q.tema).unwrap().1;
            temas::poner(&mut l, piezas, String::new(), (0, 0, 1920, 1080), (40, 40, 1880, 950), 1.25);
            for w in &mut l.puestos {
                match w.clase {
                    Clase::Nota => w.texto = "Regar las plantas\nLlamar a casa\nTerminar el dibujo".into(),
                    Clase::Texto => w.texto = "Aquí, la frase que quieras".into(),
                    _ => {}
                }
            }
            let figura = p.silueta().filter(|_| q.tema == temas::HONDO);
            if let Some(s) = &figura {
                let w = l.puestos.iter_mut().find(|w| w.clase == Clase::Reloj).unwrap();
                let tam = w.medidas(w.tam * 1.25).0;
                w.sitio = s.mejor_sitio((1920, 1080), (40, 40, 1880, 950), tam, 15, &[]).or(w.sitio);
            }
            componer(&mut f, &l.puestos, figura.as_ref());
            f.save(std::path::Path::new(&std::env::var("DONDE").unwrap()).join(format!("plantilla-{}.png", n))).unwrap();
        }
    }

    /// Guarda en `DONDE` una foto con transparencia de cada widget de `FOTOS`, sin enseñar ninguna ventana.
    #[test]
    #[ignore]
    fn en_fotos() {
        let v: Vec<Widget> = serde_json::from_str(&std::env::var("FOTOS").unwrap()).unwrap();
        let raton: Option<(f32, f32)> = std::env::var("RATON").ok().and_then(|r| serde_json::from_str(&r).ok());
        let mut t = eframe::Taller::default();
        crate::poner_estilo(&t.ctx);
        let letras = v.iter().filter_map(|w| w.letra?.abrir()).collect();
        crate::poner_letras(&t.ctx, letras);
        let mut d = dibujo::Datos::default();
        for (i, mut w) in v.into_iter().enumerate() {
            let (k, m) = (1.25 * w.tam, w.clase.medida(w.estilo));
            let tam = ((m.0 * k).round() as i32, (m.1 * k).round() as i32);
            let mut l = eframe::Lamina::nueva(0, i as u64).unwrap();
            let mut gasto = std::time::Duration::ZERO;
            let mut web = None;
            for n in 0..12 {
                let mut events: Vec<_> = raton.map(|(x, y)| eframe::egui::Event::PointerMoved(eframe::egui::pos2(x * k, y * k))).into_iter().collect();
                // Con `PULSA`, además un clic.
                if let (Some((x, y)), 6 | 7, true) = (raton, n, std::env::var_os("PULSA").is_some()) {
                    events.push(eframe::egui::Event::PointerButton { pos: eframe::egui::pos2(x * k, y * k), button: eframe::egui::PointerButton::Primary, pressed: n == 6, modifiers: Default::default() });
                }
                let ya = std::time::Instant::now();
                t.dibujar(&mut l, (0, 0), tam, eframe::egui::RawInput { events, ..Default::default() }, |ctx| {
                    eframe::egui::CentralPanel::default().frame(eframe::egui::Frame::NONE).show(ctx, |ui| web = dibujo::pintar(ui, &mut w, &mut d, k, m).web.or(web.take()));
                    if n == 11 {
                        crate::revisa(ctx, &format!("{:?} {}", w.clase, w.estilo));
                    }
                });
                gasto = ya.elapsed();
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
            if let Some(u) = web {
                println!("enlace {u} ms");
            }
            crate::foto(&l, &format!("w{i}"));
            let (a, b) = tam;
            println!("{:?} {} {a}x{b}: {:.2} ms", w.clase, w.estilo, gasto.as_secs_f64() * 1e3);
        }
    }

    /// Lo que cuesta cada widget de `FOTOS` durante `SEGUNDOS`, redibujándolo cuando él lo pide, en una ventana oculta.
    #[test]
    #[ignore]
    fn cuanto_gastan() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WS_EX_LAYERED, WS_POPUP};
        let v: Vec<Widget> = serde_json::from_str(&std::env::var("FOTOS").unwrap()).unwrap();
        let dura = std::env::var("SEGUNDOS").ok().and_then(|s| s.parse().ok()).unwrap_or(8.0);
        for (i, mut w) in v.into_iter().enumerate() {
            let (dentro, postura) = w.medidas(1.25 * w.tam);
            println!("inclinado: {:?}", postura.as_ref().map(|p| p.tam));
            let mut t = eframe::Taller::default();
            crate::poner_estilo(&t.ctx);
            let mut d = dibujo::Datos::default();
            let (k, m) = (1.25 * w.tam, w.clase.medida(w.estilo));
            let tam = dentro;
            let h = unsafe { CreateWindowExW(WS_EX_LAYERED, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 10, 10, None, None, None, None) }.unwrap();
            let mut l = eframe::Lamina::nueva(h.0 as isize, i as u64).unwrap();
            l.inclinar(postura.as_ref().map(giro::Postura::para_la_lamina));
            let (ya, mut gasto, mut veces) = (std::time::Instant::now(), 0.0, 0);
            while ya.elapsed().as_secs_f64() < dura {
                let (q, mut luego) = (std::time::Instant::now(), None);
                t.dibujar(&mut l, (0, 0), tam, Default::default(), |ctx| {
                    eframe::egui::CentralPanel::default().frame(eframe::egui::Frame::NONE).show(ctx, |ui| luego = dibujo::pintar(ui, &mut w, &mut d, k, m).luego);
                });
                // La primera carga las letras: no cuenta.
                gasto += if veces > 0 { q.elapsed().as_secs_f64() } else { 0.0 };
                veces += 1;
                std::thread::sleep(luego.unwrap_or(std::time::Duration::from_secs(1)));
            }
            println!("{:?} {}: {:.2} % de un núcleo, {:.1} veces por segundo", w.clase, w.estilo, gasto / dura * 100.0, veces as f64 / dura);
        }
    }

    fn preparar_ventana(l: &str) {
        #[link(name = "user32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn SetProcessDpiAwarenessContext(c: isize) -> i32;
        }
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa") && std::env::var("FONDO_FALSO").is_ok());
        unsafe { SetProcessDpiAwarenessContext(-4) };
        std::fs::create_dir_all(datos()).unwrap();
        serde_json::from_str::<Lista>(l).unwrap().guardar();
        abrir(|| {});
    }

    /// Espera, y dice dónde está la ventana del widget de este proceso y qué se ve en ella. La deja también en `DONDE`.
    fn mirar_ventana(n: &str, espera: u64) -> ((i32, i32), Vec<u32>) {
        use windows::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW;
        unsafe {
            std::thread::sleep(std::time::Duration::from_millis(espera));
            let mut h = windows::Win32::Foundation::HWND::default();
            // La de este proceso, no la de la barra instalada.
            loop {
                h = FindWindowExW(None, Some(h), w!("PersonalizadorWidget"), None).unwrap();
                let mut p = 0;
                windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(h, Some(&mut p));
                if p == std::process::id() && GetWindowTextLengthW(h) != "Editar widget".len() as i32 {
                    break;
                }
            }
            mirar_ventana_de(h.0 as isize, n, 0)
        }
    }

    fn mirar_ventana_de(h: isize, n: &str, espera: u64) -> ((i32, i32), Vec<u32>) {
        use windows::Win32::Graphics::Gdi::*;
        #[link(name = "user32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn PrintWindow(h: isize, dc: isize, como: u32) -> i32;
        }
        unsafe {
            std::thread::sleep(std::time::Duration::from_millis(espera));
            let h = windows::Win32::Foundation::HWND(h as *mut _);
            let mut r = Default::default();
            windows::Win32::UI::WindowsAndMessaging::GetWindowRect(h, &mut r).unwrap();
            let (a, b) = (r.right - r.left, r.bottom - r.top);
            let dc = CreateCompatibleDC(None);
            let cab = BITMAPINFOHEADER { biSize: 40, biWidth: a, biHeight: -b, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut p = std::ptr::null_mut();
            let mapa = CreateDIBSection(None, &BITMAPINFO { bmiHeader: cab, ..Default::default() }, DIB_RGB_COLORS, &mut p, None, 0).unwrap();
            SelectObject(dc, mapa.into());
            let bien = PrintWindow(h.0 as isize, dc.0 as isize, 2) != 0;
            let px = std::slice::from_raw_parts(p as *const u32, (a * b) as usize).to_vec();
            let claros = px.iter().filter(|p| **p >> 16 & 255 > 150).count();
            let rgb = px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect();
            image::RgbImage::from_raw(a as u32, b as u32, rgb).unwrap().save(std::path::Path::new(&std::env::var("DONDE").unwrap()).join(format!("ventana-{n}.png"))).unwrap();
            println!("{n}: {bien} en {},{} de {a}x{b}, {claros} claros", r.left, r.top);
            ((r.left, r.top), px)
        }
    }

    /// De verdad, en una ventana detrás de todas: se entera del fondo, recorta el reloj, lo lleva a la figura y, al cambiar a
    /// un fondo sin figura, lo deja entero. Con `FONDO_FALSO` y una carpeta de datos aparte.
    #[test]
    #[ignore]
    fn detras_en_una_ventana() {
        // Se compara cuánto ocupa la hora: que no cambie de minuto a medias.
        let va = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() % 60;
        if va > 38 {
            std::thread::sleep(std::time::Duration::from_secs(61 - va));
        }
        preparar_ventana(r#"{"puestos":[{"id":1,"clase":"Reloj","estilo":15,"fondo":"Nada","tam":1.0,"sitio":[900,60]}]}"#);
        let espera = std::env::var("ESPERA").ok().and_then(|e| e.parse().ok()).unwrap_or(1500);
        let mirar = |n: &str| {
            let (s, px) = mirar_ventana(n, if n == "entero" { 1500 } else { espera });
            (s, px.iter().filter(|p| **p >> 16 & 255 > 150).count())
        };
        let (s0, entero) = mirar("entero");
        cambiar(Orden::ALaFigura(1));
        let (s1, tapado) = mirar("a-la-figura");
        cambiar(Orden::Delante(1, true));
        let (s2, delante) = mirar("delante");
        cambiar(Orden::Delante(1, false));
        let (_, otra) = mirar("detras-otra-vez");
        // Un fondo sin figura.
        unsafe { std::env::set_var("FONDO_FALSO", "valle") };
        avisar(Que::Fondo);
        let (s4, sin) = mirar("sin-figura");
        assert!(s1 != s0 && s2 == s1 && s4 == s1);
        assert!(tapado * 20 < entero * 19 && otra * 20 < entero * 19 && delante * 20 > entero * 19 && sin * 20 > entero * 19);
    }

    /// Uno con caja, por delante y por detrás de la figura; y al corregirla con el pincel cambia sin volver a abrir nada.
    #[test]
    #[ignore]
    fn figura_corregida_en_una_ventana() {
        use crate::figura::Figura;
        let f = Figura::Nuestra(crate::paisajes::TODOS.iter().find(|p| p.clave == "surfista").unwrap());
        assert_eq!(std::env::var("FONDO_FALSO").unwrap(), "surfista");
        f.olvidar_lo_corregido();
        preparar_ventana(r#"{"puestos":[{"id":1,"clase":"Calendario","fondo":"Solido","sitio":[900,420]}]}"#);
        let distintos = |a: &[u32], b: &[u32]| a.iter().zip(b).filter(|(a, b)| (*a ^ *b) & 0x00ff_ffff != 0).count();
        let (_, entero) = mirar_ventana("fig-delante", 2500);
        cambiar(Orden::Delante(1, false));
        let (_, detras) = mirar_ventana("fig-detras", 2500);
        // Sin figura: como si se hubiera borrado toda.
        assert!(f.corregir(&image::GrayImage::new(1920, 1080)));
        avisar(Que::Fondo);
        let (_, borrada) = mirar_ventana("fig-borrada", 2500);
        // Y con ella en todo menos en una franja.
        assert!(f.corregir(&image::GrayImage::from_fn(1920, 1080, |_, y| image::Luma([if y > 520 { 255 } else { 0 }]))));
        avisar(Que::Fondo);
        let (_, pintada) = mirar_ventana("fig-pintada", 2500);
        f.olvidar_lo_corregido();
        avisar(Que::Fondo);
        let (_, otra) = mirar_ventana("fig-otra", 2500);
        let v = [&detras, &borrada, &pintada, &otra].map(|p| distintos(&entero, p));
        println!("cambian {v:?} de {}", entero.len());
        assert!(v[0] > entero.len() / 20 && v[1] < 200 && v[2] > entero.len() / 4 && v[3].abs_diff(v[0]) < 200);
    }

    /// Lo que trabaja el procesador con un visualizador en marcha, en cada perfil. Con `SUENA=0`, que imita una canción.
    #[test]
    #[ignore]
    fn consumo_en_una_ventana() {
        use crate::gasto::{self, Perfil};
        #[link(name = "kernel32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn QueryProcessCycleTime(p: isize, c: *mut u64) -> i32;
        }
        // Los ciclos cuentan el trabajo exacto; el tiempo de procesador va a saltos de 15 ms.
        let gastado = || {
            let mut c = 0u64;
            unsafe { QueryProcessCycleTime(-1, &mut c) };
            c as f64
        };
        let (a, t) = (gastado(), std::time::Instant::now());
        while t.elapsed().as_millis() < 500 {
            std::hint::spin_loop();
        }
        let nucleo = (gastado() - a) / t.elapsed().as_secs_f64();
        let estilo = std::env::var("ESTILO").unwrap_or("0".into());
        preparar_ventana(&format!(r#"{{"puestos":[{{"id":1,"clase":"Visualizador","estilo":{estilo},"fondo":"Nada","tam":1.0,"sitio":[500,300]}}]}}"#));
        std::thread::sleep(std::time::Duration::from_secs(3));
        for p in [Perfil::Minimo, Perfil::Normal, Perfil::Completo, Perfil::Minimo, Perfil::Normal, Perfil::Completo] {
            gasto::poner(p);
            std::thread::sleep(std::time::Duration::from_millis(700));
            let (a, t) = (gastado(), std::time::Instant::now());
            std::thread::sleep(std::time::Duration::from_secs(4));
            println!("{p:?}: {:.2} % de un núcleo", (gastado() - a) / t.elapsed().as_secs_f64() / nucleo * 100.0);
        }
    }

    /// Los complementos de muestra puestos de verdad, preguntando por internet: cuánto gastan quietos, y que al quitar uno
    /// se va también del escritorio.
    #[test]
    #[ignore]
    fn ajenos_en_una_ventana() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        #[link(name = "kernel32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn QueryProcessCycleTime(p: isize, c: *mut u64) -> i32;
        }
        let gastado = || {
            let mut c = 0u64;
            unsafe { QueryProcessCycleTime(-1, &mut c) };
            c as f64
        };
        let (a, t) = (gastado(), std::time::Instant::now());
        while t.elapsed().as_millis() < 500 {
            std::hint::spin_loop();
        }
        let nucleo = (gastado() - a) / t.elapsed().as_secs_f64();
        let v = ajeno::muestras();
        v.iter().for_each(|c| ajeno::instalar(c).unwrap());
        let puestos: Vec<_> = v.iter().enumerate().map(|(i, c)| serde_json::json!({"id": i + 1, "clase": {"Ajeno": c.cual.id()}, "sitio": [400 + 420 * (i % 3), 200 + 200 * (i / 3)]})).collect();
        preparar_ventana(&serde_json::json!({ "puestos": puestos }).to_string());
        std::thread::sleep(std::time::Duration::from_secs(6));
        let ventanas = || {
            let (mut h, mut v): (_, Vec<isize>) = (Default::default(), vec![]);
            while let Ok(q) = unsafe { FindWindowExW(None, Some(h), w!("PersonalizadorWidget"), None) } {
                h = q;
                let mut p = 0;
                unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
                v.extend((p == std::process::id()).then_some(h.0 as isize));
            }
            v
        };
        assert_eq!(ventanas().len(), 5);
        // Lo que ha llegado de internet se ve sin que nada más los despierte.
        if std::env::var_os("VIVO").is_some() {
            for i in 1..3 {
                let claros = mirar_ventana_de(ventanas()[i], &format!("ajeno-{i}"), 0).1.iter().filter(|p| **p >> 16 & 255 > 150).count();
                assert!(claros > 1500, "{i}: {claros}");
            }
        }
        let (a, t) = (gastado(), std::time::Instant::now());
        std::thread::sleep(std::time::Duration::from_secs(12));
        println!("los cinco: {:.2} % de un núcleo", (gastado() - a) / t.elapsed().as_secs_f64() / nucleo * 100.0);
        for (i, h) in ventanas().into_iter().enumerate() {
            mirar_ventana_de(h, &format!("ajeno-{i}"), 0);
        }
        ajeno::quitar(v[1].cual);
        std::thread::sleep(std::time::Duration::from_millis(1200));
        assert_eq!((ventanas().len(), Lista::cargar().puestos.len()), (4, 4));
    }

    /// Lo mismo con el cristal líquido: cambia con el fondo y con el sitio, y al quitarlo no queda nada de él.
    #[test]
    #[ignore]
    fn liquido_en_una_ventana() {
        let en = |fondo: &str, x: i32| format!(r#"{{"puestos":[{{"id":1,"clase":"Calendario","fondo":"{fondo}","sitio":[{x},60]}}]}}"#);
        preparar_ventana(&en("Liquido", 900));
        let (_, uno) = mirar_ventana("liq-uno", 2500);
        let otro = std::env::var("FONDO_OTRO").unwrap();
        unsafe { std::env::set_var("FONDO_FALSO", otro) };
        avisar(Que::Fondo);
        let (s, dos) = mirar_ventana("liq-dos", 2000);
        let poner = |l: String| {
            serde_json::from_str::<Lista>(&l).unwrap().guardar();
            avisar(Que::Lista);
        };
        poner(en("Liquido", 300));
        let (q, tres) = mirar_ventana("liq-tres", 800);
        poner(en("Cristal", 300));
        let (_, sin) = mirar_ventana("liq-sin", 800);
        let distintos = |a: &[u32], b: &[u32]| a.iter().zip(b).filter(|(a, b)| (0..3).any(|c| (**a >> (8 * c) & 255).abs_diff(**b >> (8 * c) & 255) > 6)).count() * 100 / a.len();
        let v = [distintos(&uno, &dos), distintos(&dos, &tres), distintos(&tres, &sin)];
        println!("cambia: {v:?} %");
        assert!(s.0 != q.0 && v.iter().all(|v| *v > 30));
    }

    /// El editor, con mensajes como los del ratón: agrandar por una esquina, girar, elegir en el panel y salir.
    #[test]
    #[ignore]
    fn editar_en_una_ventana() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let espera = |ms: u64| std::thread::sleep(std::time::Duration::from_millis(ms));
        // El primero, el marco: es más ancho o más bajo que el panel.
        let ventanas = || unsafe {
            let (mut h, mut v) = (Default::default(), vec![]);
            while let Ok(q) = FindWindowExW(None, Some(h), w!("PersonalizadorWidget"), w!("Editar widget")) {
                h = q;
                let (mut p, mut r) = (0, Default::default());
                GetWindowThreadProcessId(h, Some(&mut p));
                if p == std::process::id() {
                    GetWindowRect(h, &mut r).unwrap();
                    v.push((h.0 as isize, r));
                }
            }
            v
        };
        let uno = || Lista::cargar().puestos[0].clone();
        preparar_ventana(r#"{"puestos":[{"id":1,"clase":"Calendario","sitio":[700,300]}]}"#);
        let ((x, y), _) = mirar_ventana("ed-antes", 1500);
        avisar_de(Que::Editar, 1);
        espera(1500);
        let v = ventanas();
        assert_eq!(v.len(), 2);
        let e = pantallas_escala();
        let alto = |i: usize| v[i].1.bottom - v[i].1.top;
        let (marco, panel) = if v[0].1.left < x { (v[0].0, v[1].0) } else { (v[1].0, v[0].0) };
        println!("ventanas de {} y {} de alto, escala {e}", alto(0), alto(1));
        let toca = |h: isize, m: u32, x: i32, y: i32| unsafe {
            let _ = PostMessageW(Some(windows::Win32::Foundation::HWND(h as *mut _)), m, WPARAM(0), LPARAM((y as isize & 0xffff) << 16 | x as isize & 0xffff));
        };
        let en_el_panel = |x: f32, y: f32| {
            let (x, y) = ((x * e) as i32, (y * e) as i32);
            toca(panel, WM_MOUSEMOVE, x, y);
            espera(80);
            toca(panel, WM_LBUTTONDOWN, x, y);
            espera(80);
            toca(panel, WM_LBUTTONUP, x, y);
            espera(400);
        };
        // La esquina de abajo a la derecha, hacia fuera: la de arriba a la izquierda no se mueve.
        let f = (46.0 * e).round() as i32;
        let caja = unsafe {
            let mut r = Default::default();
            GetWindowRect(windows::Win32::Foundation::HWND(marco as *mut _), &mut r).unwrap();
            r
        };
        let (a, b) = (caja.right - caja.left - f, caja.bottom - caja.top - f);
        toca(marco, WM_LBUTTONDOWN, a, b);
        for i in 1..=20 {
            toca(marco, WM_MOUSEMOVE, a + 6 * i, b + 6 * i);
            espera(20);
        }
        toca(marco, WM_LBUTTONUP, a + 120, b + 120);
        espera(600);
        let w = uno();
        let (q, _) = mirar_ventana_de(marco, "ed-marco", 0);
        println!("tamaño {}, el marco en {q:?} y antes en {},{}", w.tam, caja.left, caja.top);
        assert!(w.tam > 1.2 && (q.0 - caja.left).abs() < 3 && (q.1 - caja.top).abs() < 3);
        // Inclinarlo en el panel, y el estilo siguiente.
        en_el_panel(125.0, 185.0);
        let w = uno();
        println!("inclina {:?}", w.inclina);
        mirar_ventana("ed-inclinado", 0);
        assert!(w.inclina[1] < -5.0 && w.inclina[2] == 0.0);
        en_el_panel(296.0, 62.0);
        assert_eq!(uno().estilo, 1);
        // La cuarta letra de la lista.
        en_el_panel(100.0, 560.0);
        println!("letra {:?}", uno().letra);
        assert!(uno().letra.is_some());
        mirar_ventana_de(marco, "ed-marco2", 0);
        mirar_ventana_de(panel, "ed-panel", 0);
        // Como estaba.
        en_el_panel(150.0, 740.0 - 30.0);
        let w = uno();
        assert!(w.tam == 1.0 && w.inclina == [0.0; 3] && w.estilo == 0 && w.letra.is_none(), "{w:?}");
        unsafe {
            let _ = PostMessageW(Some(windows::Win32::Foundation::HWND(panel as *mut _)), WM_KEYDOWN, WPARAM(0x1b), LPARAM(0));
        }
        espera(400);
        assert!(ventanas().is_empty());
        let (z, _) = mirar_ventana("ed-despues", 100);
        assert_eq!(z, (x, y));
    }

    /// Un reloj con otros al lado, partido en piezas más grandes: ninguna se queda encima de otra ni fuera.
    #[test]
    #[ignore]
    fn separar_en_ventanas() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let l = r#"{"puestos":[{"id":1,"clase":"Musica","estilo":3,"tam":1.25,"sitio":[1577,282]},{"id":2,"clase":"Reloj","estilo":1,"sitio":[1382,282]},{"id":3,"clase":"Tiempo","estilo":1,"sitio":[1383,550]}]}"#;
        preparar_ventana(l);
        std::thread::sleep(std::time::Duration::from_millis(1200));
        cambiar(Orden::Separar(2));
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let (mut h, mut v): (_, Vec<Caja>) = (Default::default(), vec![]);
        while let Ok(q) = unsafe { FindWindowExW(None, Some(h), w!("PersonalizadorWidget"), None) } {
            h = q;
            let (mut p, mut r) = (0, Default::default());
            unsafe {
                GetWindowThreadProcessId(h, Some(&mut p));
                GetWindowRect(h, &mut r).unwrap();
            }
            if p == std::process::id() {
                v.push((r.left, r.top, r.right, r.bottom));
            }
        }
        println!("{v:?}");
        assert_eq!(v.len(), 5);
        let m = crate::pantallas::en(700, 300).marco;
        for (i, a) in v.iter().enumerate() {
            assert!(a.0 >= m.0 && a.1 >= m.1 && a.2 <= m.2 && a.3 <= m.3 && v[..i].iter().all(|b| !pisa(*a, *b, 0)), "{a:?}");
        }
    }

    fn pantallas_escala() -> f32 {
        crate::pantallas::escala(crate::pantallas::en(700, 300).marco).unwrap_or(1.0)
    }

    /// Enseña `widgets.json` de la carpeta de datos durante `SEGUNDOS`, sin la barra.
    #[test]
    #[ignore]
    fn en_pantalla() {
        #[link(name = "user32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn SetProcessDpiAwarenessContext(c: isize) -> i32;
        }
        unsafe { SetProcessDpiAwarenessContext(-4) };
        abrir(|| println!("la barra"));
        std::thread::sleep(std::time::Duration::from_secs(std::env::var("SEGUNDOS").ok().and_then(|s| s.parse().ok()).unwrap_or(10)));
    }
}
