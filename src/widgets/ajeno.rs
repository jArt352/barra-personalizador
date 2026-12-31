//! Widgets hechos por otras personas. Cada uno es un archivo que dice qué dibujar y con qué datos: no lleva ningún
//! programa dentro, así que añadir uno ajeno no puede tocar nada del equipo. El formato se explica en
//! `docs/complementos.md`; lo que se añade queda en la carpeta `widgets-ajenos`.

pub(super) mod cuenta;
mod pagina;
pub(super) mod pintar;
mod red;

pub use pagina::Pagina;

use crate::nueva;
use cuenta::{Cuenta, Plantilla};
use eframe::egui::Color32;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const EXTENSION: &str = "vorzwidget";
const FORMATO: u64 = 1;
/// Lo que ocupa un archivo como mucho, con sus imágenes.
const TOPE: usize = 768 << 10;
const PIEZAS: usize = 150;
/// Los puntos de todas sus imágenes juntas.
const PUNTOS: u64 = 2_000_000;
const CUANTOS: usize = 60;
const ANCHOS: (f32, f32) = (60.0, 700.0);
const ALTOS: (f32, f32) = (32.0, 500.0);
/// Lo que se puede escribir en uno.
pub const ESCRITO: usize = 120;

type Leido<T> = Result<T, String>;

/// Cuál es, por su nombre corto: lo que se guarda en la lista de widgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cual(&'static str);

/// La misma cadena una sola vez, para siempre: hay tantas como complementos se hayan visto.
fn para_siempre(t: &str) -> &'static str {
    static HAY: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut h = HAY.lock().unwrap_or_else(|e| e.into_inner());
    let h = h.get_or_insert_default();
    if let Some(x) = h.get(t) {
        return x;
    }
    let x: &'static str = Box::leak(t.to_string().into_boxed_str());
    h.insert(x);
    x
}

impl Cual {
    /// Cinco letras o más: así tampoco puede llamarse como los nombres que Windows se reserva.
    fn nuevo(id: &str) -> Option<Self> {
        let bien = (5..=40).contains(&id.len()) && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !id.starts_with('-');
        bien.then(|| Cual(para_siempre(id)))
    }

    pub fn id(self) -> &'static str {
        self.0
    }

    pub fn nombre(self) -> &'static str {
        de(self).map_or(self.0, |c| para_siempre(&c.nombre))
    }

    pub fn detalle(self) -> &'static str {
        de(self).map_or("", |c| para_siempre(&c.detalle))
    }

    pub fn medida(self) -> (f32, f32) {
        de(self).map_or((300.0, 96.0), |c| c.tam)
    }

    pub fn suelto(self) -> bool {
        de(self).is_some_and(|c| c.suelto)
    }

    pub fn icono(self) -> &'static str {
        de(self).map_or("\u{ea86}", |c| para_siempre(&c.icono.to_string()))
    }

    pub fn usa(self) -> Usa {
        de(self).map(|c| c.usa).unwrap_or_default()
    }

    fn archivo(self) -> PathBuf {
        carpeta().join(format!("{}.{EXTENSION}", self.0))
    }
}

impl Serialize for Cual {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.0)
    }
}

impl<'d> Deserialize<'d> for Cual {
    fn deserialize<D: Deserializer<'d>>(d: D) -> Result<Self, D::Error> {
        Cual::nuevo(&String::deserialize(d)?).ok_or_else(|| serde::de::Error::custom("complemento"))
    }
}

/// Lo que mira, para saber cada cuánto hay que volver a dibujarlo y contarlo antes de añadirlo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Usa {
    pub segundos: bool,
    pub minutos: bool,
    pub equipo: bool,
    pub bateria: bool,
    pub musica: bool,
    /// Por dónde va la canción.
    pub avance: bool,
    pub tiempo: bool,
    /// Lo que escriba quien lo tiene.
    pub escrito: bool,
    /// Lo que llega de internet.
    pub datos: bool,
}

// ---------------------------------------------------------------- el archivo

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archivo {
    formato: u64,
    id: String,
    nombre: String,
    #[serde(default)]
    autor: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    detalle: String,
    #[serde(default)]
    web: String,
    #[serde(default)]
    icono: String,
    tam: [f32; 2],
    #[serde(default)]
    suelto: bool,
    #[serde(default)]
    pide: Option<Pide>,
    #[serde(default)]
    datos: Option<Datos>,
    #[serde(default)]
    abre: Option<String>,
    /// Por cada idioma, cada texto y cómo se dice.
    #[serde(default)]
    idiomas: BTreeMap<String, BTreeMap<String, String>>,
    piezas: Vec<Cruda>,
}

/// Lo que puede escribir quien lo tiene puesto.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pide {
    pub nombre: String,
    /// Lo que vale mientras no se escriba nada.
    pub valor: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Datos {
    url: String,
    /// En minutos.
    #[serde(default = "media_hora")]
    cada: u64,
    /// Una respuesta de ejemplo, para verlo antes de añadirlo sin preguntar a nadie.
    #[serde(default)]
    muestra: Value,
}

fn media_hora() -> u64 {
    30
}

#[derive(Clone, Copy, Deserialize)]
#[serde(untagged)]
enum Tam {
    Uno(f32),
    Dos([f32; 2]),
}

#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Tipo {
    Texto,
    Barra,
    Anillo,
    Grafica,
    Caja,
    Circulo,
    Raya,
    Icono,
    Imagen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alinea {
    #[default]
    Izquierda,
    Centro,
    Derecha,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Letra {
    #[default]
    Normal,
    Fuerte,
    Titular,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Forma {
    #[default]
    Linea,
    Barras,
}

/// Lo que puede hacer un clic, además de abrir una página.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hace {
    Pausa,
    Siguiente,
    Anterior,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cruda {
    tipo: Tipo,
    en: [f32; 2],
    tam: Option<Tam>,
    hasta: Option<[f32; 2]>,
    radio: Option<f32>,
    grosor: Option<f32>,
    texto: Option<String>,
    valor: Option<String>,
    valores: Option<String>,
    icono: Option<String>,
    imagen: Option<String>,
    color: Option<String>,
    fondo: Option<String>,
    opacidad: Option<f32>,
    ancho: Option<f32>,
    #[serde(default)]
    alinea: Alinea,
    #[serde(default)]
    letra: Letra,
    #[serde(default)]
    forma: Forma,
    lineas: Option<usize>,
    #[serde(default)]
    encoge: bool,
    si: Option<String>,
    abre: Option<String>,
    hace: Option<Hace>,
}

// ---------------------------------------------------------------- lo ya comprobado

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tono {
    Tinta,
    Suave,
    Acento,
    SobreAcento,
    Capa,
    Fijo(Color32),
}

impl Tono {
    fn leer(t: &str) -> Leido<Self> {
        Ok(match t {
            "texto" => Tono::Tinta,
            "suave" => Tono::Suave,
            "acento" => Tono::Acento,
            "sobre acento" => Tono::SobreAcento,
            "capa" => Tono::Capa,
            t => {
                let n = t.strip_prefix('#').filter(|n| n.len() == 6 && n.is_ascii()).and_then(|n| u32::from_str_radix(n, 16).ok());
                let n = n.ok_or_else(|| crate::frase!("No existe el color «{t}»"))?.to_be_bytes();
                Tono::Fijo(Color32::from_rgb(n[1], n[2], n[3]))
            }
        })
    }
}

#[derive(Debug)]
pub enum Imagen {
    /// La de la canción que suena.
    Portada,
    /// El dibujo del tiempo que hace.
    Cielo,
    /// Una del archivo, por su número.
    Suya(usize),
}

#[derive(Debug)]
pub enum Dibujo {
    Texto { texto: Plantilla, tam: f32, ancho: f32, alinea: Alinea, letra: Letra, lineas: usize, encoge: bool },
    Barra { tam: (f32, f32), valor: Cuenta, fondo: Tono, radio: f32 },
    Anillo { radio: f32, grosor: f32, valor: Cuenta, fondo: Tono },
    Grafica { tam: (f32, f32), valores: Cuenta, forma: Forma, grosor: f32 },
    Caja { tam: (f32, f32), radio: f32 },
    Circulo { radio: f32 },
    Raya { hasta: (f32, f32), grosor: f32 },
    Icono { icono: char, tam: f32 },
    Imagen { tam: (f32, f32), radio: f32, imagen: Imagen },
}

#[derive(Debug)]
pub struct Pieza {
    pub en: (f32, f32),
    pub dibujo: Dibujo,
    pub color: Tono,
    pub opacidad: f32,
    pub si: Option<Cuenta>,
    pub abre: Option<Plantilla>,
    pub hace: Option<Hace>,
}

#[derive(Debug)]
pub struct Complemento {
    pub cual: Cual,
    pub nombre: String,
    pub autor: String,
    pub version: String,
    pub detalle: String,
    pub web: Option<String>,
    pub icono: char,
    pub tam: (f32, f32),
    pub suelto: bool,
    pub pide: Option<Pide>,
    /// A qué dirección pregunta y cada cuántos segundos.
    pub red: Option<(Plantilla, u64)>,
    pub muestra: Arc<Value>,
    pub abre: Option<Plantilla>,
    pub piezas: Vec<Pieza>,
    /// Cada una con su huella, para no prepararla dos veces.
    pub imagenes: Vec<(u64, Vec<u8>)>,
    pub usa: Usa,
    /// El archivo tal cual: se guarda lo mismo que se ha comprobado.
    crudo: String,
}

/// Cada dato, y qué hace falta mirar para saberlo.
fn mira(p: &[String], u: &mut Usa) -> Leido<()> {
    let no = || Err(crate::frase!("No existe «{}»", p.join(".")));
    let v: Vec<&str> = p.iter().map(String::as_str).collect();
    match v[..] {
        ["segundo"] => u.segundos = true,
        ["hora" | "hora12" | "minuto" | "dia" | "mes" | "ano" | "dia_semana" | "nombre_mes" | "avance_dia" | "avance_mes" | "avance_ano"] => u.minutos = true,
        ["idioma"] => {}
        ["texto"] => u.escrito = true,
        ["procesador" | "memoria" | "disco" | "memoria_gb" | "memoria_total" | "disco_gb" | "disco_total"] => u.equipo = true,
        ["bateria"] => u.bateria = true,
        ["musica", "titulo" | "artista" | "album" | "sonando" | "duracion"] => u.musica = true,
        ["musica", "avance" | "segundos"] => (u.musica, u.avance) = (true, true),
        ["tiempo", "grados" | "sensacion" | "humedad" | "viento" | "max" | "min" | "lluvia" | "estado" | "ciudad"] => u.tiempo = true,
        ["datos", _, ..] => u.datos = true,
        _ => return no(),
    }
    Ok(())
}

fn limpio(t: &str, max: usize) -> String {
    crate::corto(&t.chars().filter(|c| !c.is_control()).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "), max)
}

fn huella(b: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut h = DefaultHasher::new();
    h.write(b);
    h.finish()
}

fn glifo_de(t: &str) -> Option<char> {
    // Los dibujos de la letra de iconos de Windows.
    u32::from_str_radix(t.trim(), 16).ok().filter(|n| (0xe700..=0xf8ff).contains(n)).and_then(char::from_u32)
}

impl Complemento {
    pub fn leer(b: &[u8]) -> Leido<Self> {
        if b.len() > TOPE {
            return Err(crate::di("El archivo es demasiado grande").into());
        }
        let crudo = std::str::from_utf8(b).map_err(|_| crate::di("Ese archivo no es un complemento"))?.trim_start_matches('\u{feff}');
        let v: Value = serde_json::from_str(crudo).map_err(|e| crate::frase!("No se puede leer: línea {}, columna {}", e.line(), e.column()))?;
        match v["formato"].as_u64() {
            Some(FORMATO) => {}
            Some(n) if n > FORMATO => return Err(crate::di("Es para una versión más nueva de Personalizador").into()),
            _ => return Err(crate::di("Ese archivo no es un complemento").into()),
        }
        // Lo que dice de más: el campo que sobra o el que falta, y en qué línea.
        let a: Archivo = serde_json::from_str(crudo).map_err(|e| crate::frase!("Tiene un fallo: {e}"))?;
        Self::comprobar(a, crudo)
    }

    fn comprobar(a: Archivo, crudo: &str) -> Leido<Self> {
        let cual = Cual::nuevo(&a.id).ok_or_else(|| crate::di("El «id» lleva de 5 a 40 letras minúsculas, números o guiones").to_string())?;
        let suyo = a.idiomas.get(crate::idioma::codigo());
        let di = |t: &str| suyo.and_then(|d| d.get(t)).cloned().unwrap_or_else(|| t.to_string());
        let nombre = limpio(&di(&a.nombre), 32);
        if nombre.is_empty() {
            return Err(crate::di("Falta el nombre").into());
        }
        let [w, h] = a.tam;
        if !(ANCHOS.0..=ANCHOS.1).contains(&w) || !(ALTOS.0..=ALTOS.1).contains(&h) {
            return Err(crate::frase!("El tamaño va de {} × {} a {} × {}", ANCHOS.0, ALTOS.0, ANCHOS.1, ALTOS.1));
        }
        if a.piezas.is_empty() || a.piezas.len() > PIEZAS {
            return Err(crate::frase!("Lleva de 1 a {PIEZAS} piezas"));
        }
        let mut usa = Usa::default();
        let mut c = Complemento {
            cual,
            nombre,
            autor: limpio(&a.autor, 32),
            version: limpio(&a.version, 12),
            detalle: limpio(&di(&a.detalle), 90),
            web: red::sitio(&a.web).map(|_| a.web.clone()),
            icono: glifo_de(&a.icono).unwrap_or('\u{ea86}'),
            tam: (w, h),
            suelto: a.suelto,
            pide: a.pide.map(|p| Pide { nombre: limpio(&di(&p.nombre), 24), valor: limpio(&p.valor, ESCRITO) }),
            red: None,
            muestra: Default::default(),
            abre: a.abre.as_deref().map(|t| enlace(t, &mut usa)).transpose()?,
            piezas: vec![],
            imagenes: vec![],
            usa,
            crudo: crudo.into(),
        };
        if let Some(d) = a.datos {
            let u = Plantilla::leer(&d.url)?;
            // El sitio va escrito entero, para poder decir cuál es; y solo se le manda lo que se escriba y la fecha.
            let fijo = u.empieza();
            if red::sitio(fijo).is_none() || !fijo["https://".len()..].contains(['/', '?']) && u != Plantilla::leer(fijo)? {
                return Err(crate::di("La dirección de los datos empieza por https:// y el nombre completo del sitio").into());
            }
            let mut mal = None;
            u.rutas(&mut |p| {
                if !matches!(p[0].as_str(), "texto" | "idioma" | "dia" | "mes" | "ano") {
                    mal = Some(p.join("."));
                }
                c.usa.escrito |= p[0] == "texto";
            });
            if let Some(p) = mal {
                return Err(crate::frase!("«{p}» no se puede mandar por internet"));
            }
            c.red = Some((u, d.cada.saturating_mul(60).clamp(red::CADA.0, red::CADA.1)));
            c.muestra = Arc::new(d.muestra);
        }
        let mut puntos = 0;
        for (i, p) in a.piezas.into_iter().enumerate() {
            let p = c.pieza(p, &di, &mut puntos).map_err(|e| crate::frase!("Pieza {}: {e}", i + 1))?;
            c.piezas.push(p);
        }
        if c.red.is_none() && c.usa.datos {
            return Err(crate::di("Usa «datos» sin decir de dónde salen").into());
        }
        if c.usa.escrito && c.pide.is_none() {
            return Err(crate::di("Usa «texto» sin decir qué se pide").into());
        }
        Ok(c)
    }

    fn pieza(&mut self, p: Cruda, di: &dyn Fn(&str) -> String, puntos: &mut u64) -> Leido<Pieza> {
        let (w, h) = self.tam;
        let falta = |q: &str| crate::frase!("Falta «{q}»");
        let sano = |n: f32, a: f32, b: f32| if n.is_finite() { n.clamp(a, b) } else { a };
        let en = (sano(p.en[0], -w, w * 2.0), sano(p.en[1], -h, h * 2.0));
        let uno = |de: f32| match p.tam {
            Some(Tam::Uno(n)) => sano(n, 6.0, 300.0),
            Some(Tam::Dos(v)) => sano(v[1], 6.0, 300.0),
            None => de,
        };
        let dos = || match p.tam {
            Some(Tam::Uno(n)) => Ok((sano(n, 1.0, w * 2.0), sano(n, 1.0, h * 2.0))),
            Some(Tam::Dos(v)) => Ok((sano(v[0], 1.0, w * 2.0), sano(v[1], 1.0, h * 2.0))),
            None => Err(falta("tam")),
        };
        let tono = |t: &Option<String>, de: Tono| t.as_deref().map_or(Ok(de), Tono::leer);
        let radio = |de: f32| sano(p.radio.unwrap_or(de), 0.0, 400.0);
        let grosor = |de: f32| sano(p.grosor.unwrap_or(de), 0.5, 60.0);
        let mut usa = self.usa;
        let mut cuenta = |t: &str| {
            let c = Cuenta::leer(t)?;
            revisar(&mut |f| c.rutas(f), &mut usa)?;
            Ok::<_, String>(c)
        };
        let si = p.si.as_deref().map(&mut cuenta).transpose()?;
        let valor = p.valor.as_deref().map(&mut cuenta).transpose()?;
        let valores = p.valores.as_deref().map(&mut cuenta).transpose()?;
        let mut color = Tono::Tinta;
        let dibujo = match p.tipo {
            Tipo::Texto => {
                let t = Plantilla::leer(&di(p.texto.as_deref().ok_or_else(|| falta("texto"))?))?;
                revisar(&mut |f| t.rutas(f), &mut usa)?;
                let libre = match p.alinea {
                    Alinea::Izquierda => w - en.0 - 12.0,
                    Alinea::Derecha => en.0 - 12.0,
                    Alinea::Centro => 2.0 * en.0.min(w - en.0) - 16.0,
                };
                Dibujo::Texto { texto: t, tam: uno(14.0), ancho: sano(p.ancho.unwrap_or(libre), 10.0, w * 2.0), alinea: p.alinea, letra: p.letra, lineas: p.lineas.unwrap_or(1).clamp(1, 20), encoge: p.encoge }
            }
            Tipo::Barra => {
                color = Tono::Acento;
                let tam = dos()?;
                Dibujo::Barra { tam, valor: valor.ok_or_else(|| falta("valor"))?, fondo: tono(&p.fondo, Tono::Capa)?, radio: radio(tam.0.min(tam.1) / 2.0) }
            }
            Tipo::Anillo => {
                color = Tono::Acento;
                Dibujo::Anillo { radio: radio(28.0).max(2.0), grosor: grosor(6.0), valor: valor.ok_or_else(|| falta("valor"))?, fondo: tono(&p.fondo, Tono::Capa)? }
            }
            Tipo::Grafica => {
                color = Tono::Acento;
                Dibujo::Grafica { tam: dos()?, valores: valores.ok_or_else(|| falta("valores"))?, forma: p.forma, grosor: grosor(2.0) }
            }
            Tipo::Caja => {
                color = Tono::Capa;
                Dibujo::Caja { tam: dos()?, radio: radio(12.0) }
            }
            Tipo::Circulo => Dibujo::Circulo { radio: radio(4.0) },
            Tipo::Raya => {
                color = Tono::Capa;
                let v = p.hasta.ok_or_else(|| falta("hasta"))?;
                Dibujo::Raya { hasta: (sano(v[0], -w, w * 2.0), sano(v[1], -h, h * 2.0)), grosor: grosor(1.0) }
            }
            Tipo::Icono => {
                let t = p.icono.as_deref().ok_or_else(|| falta("icono"))?;
                Dibujo::Icono { icono: glifo_de(t).ok_or_else(|| crate::frase!("No existe el icono «{t}»"))?, tam: uno(20.0) }
            }
            Tipo::Imagen => {
                let imagen = match p.imagen.as_deref().ok_or_else(|| falta("imagen"))? {
                    "portada" => {
                        usa.musica = true;
                        Imagen::Portada
                    }
                    "cielo" => {
                        usa.tiempo = true;
                        Imagen::Cielo
                    }
                    t => {
                        let b = crate::compartir::de_base64(t).ok_or_else(|| crate::di("La imagen no se entiende").to_string())?;
                        let (a, l) = image::ImageReader::new(std::io::Cursor::new(&b)).with_guessed_format().ok().and_then(|r| r.into_dimensions().ok()).ok_or_else(|| crate::di("La imagen no se entiende").to_string())?;
                        *puntos += a as u64 * l as u64;
                        if *puntos > PUNTOS {
                            return Err(crate::di("Las imágenes son demasiado grandes").into());
                        }
                        self.imagenes.push((huella(&b), b));
                        Imagen::Suya(self.imagenes.len() - 1)
                    }
                };
                Dibujo::Imagen { tam: dos()?, radio: radio(0.0), imagen }
            }
        };
        let abre = p.abre.as_deref().map(|t| enlace(t, &mut usa)).transpose()?;
        self.usa = usa;
        Ok(Pieza { en, dibujo, color: tono(&p.color, color)?, opacidad: sano(p.opacidad.unwrap_or(1.0), 0.0, 1.0), si, abre, hace: p.hace })
    }

    /// El sitio al que pregunta.
    pub fn sitio(&self) -> Option<&str> {
        self.red.as_ref().and_then(|r| red::sitio(r.0.empieza()))
    }

    /// Si a ese sitio le llega lo que se escriba.
    pub fn manda(&self) -> bool {
        let mut si = false;
        if let Some((u, _)) = &self.red {
            u.rutas(&mut |p| si |= p[0] == "texto");
        }
        si
    }
}

/// Que todo lo que mira exista.
fn revisar(rutas: &mut dyn FnMut(&mut dyn FnMut(&[String])), u: &mut Usa) -> Leido<()> {
    let mut r = Ok(());
    rutas(&mut |p| {
        if r.is_ok() {
            r = mira(p, u);
        }
    });
    r
}

fn enlace(t: &str, u: &mut Usa) -> Leido<Plantilla> {
    let p = Plantilla::leer(t)?;
    revisar(&mut |f| p.rutas(f), u)?;
    // Lo que suena o el equipo no sale en un enlace.
    let mut mal = None;
    p.rutas(&mut |q| {
        if !matches!(q[0].as_str(), "datos" | "texto" | "idioma" | "dia" | "mes" | "ano") {
            mal = Some(q.join("."));
        }
    });
    match mal {
        Some(q) => Err(crate::frase!("«{q}» no se puede mandar por internet")),
        None if p.empieza().is_empty() || red::sitio(p.empieza()).is_some() => Ok(p),
        None => Err(crate::di("Los enlaces empiezan por https://").into()),
    }
}

// ---------------------------------------------------------------- los que hay

fn carpeta() -> PathBuf {
    crate::datos().join("widgets-ajenos")
}

/// Los leídos, y en qué idioma.
static LEIDOS: Mutex<Option<(&'static str, Vec<Arc<Complemento>>)>> = Mutex::new(None);

pub fn todos() -> Vec<Arc<Complemento>> {
    let mut l = LEIDOS.lock().unwrap_or_else(|e| e.into_inner());
    let idioma = crate::idioma::codigo();
    if let Some((i, v)) = l.as_ref() {
        if *i == idioma {
            return v.clone();
        }
    }
    let nuestro = |f: &Path| f.extension().is_some_and(|e| e == EXTENSION);
    let mut v: Vec<_> = std::fs::read_dir(carpeta())
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|f| nuestro(f))
        .take(CUANTOS)
        .filter_map(|f| {
            let c = Complemento::leer(&leer_poco(&f)?).ok()?;
            // Solo con su nombre: dos no pueden ser el mismo.
            (f.file_stem()?.to_str()? == c.cual.id()).then(|| Arc::new(c))
        })
        .collect();
    v.sort_by_key(|c| c.nombre.to_lowercase());
    *l = Some((idioma, v.clone()));
    v
}

pub fn de(c: Cual) -> Option<Arc<Complemento>> {
    todos().into_iter().find(|x| x.cual == c)
}

/// La próxima vez se leen otra vez.
pub fn olvidar() {
    *LEIDOS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn leer_poco(f: &Path) -> Option<Vec<u8>> {
    std::fs::metadata(f).ok().filter(|m| m.len() <= TOPE as u64)?;
    std::fs::read(f).ok()
}

pub fn abrir(f: &Path) -> Leido<Complemento> {
    let b = std::fs::metadata(f).map_err(|_| crate::di("No se puede abrir ese archivo"))?;
    if b.len() > TOPE as u64 {
        return Err(crate::di("El archivo es demasiado grande").into());
    }
    Complemento::leer(&std::fs::read(f).map_err(|_| crate::di("No se puede abrir ese archivo"))?)
}

/// La página de un archivo en GitHub, a la dirección en la que está el archivo.
fn directo(t: &str) -> String {
    let t = t.trim();
    let v: Vec<&str> = t.strip_prefix("https://github.com/").unwrap_or("").splitn(4, '/').collect();
    match v[..] {
        [quien, que, "blob" | "raw", resto] => format!("https://raw.githubusercontent.com/{quien}/{que}/{resto}"),
        _ => t.into(),
    }
}

/// Lo baja de una dirección, sin añadirlo todavía.
pub fn traer(t: &str) -> Leido<Complemento> {
    let u = directo(t);
    if red::sitio(&u).is_none() {
        return Err(crate::di("Eso no es un enlace que empiece por https://").into());
    }
    let b = nueva::bajar_poco(&u, TOPE).map_err(|_| crate::di("No se ha podido descargar. Comprueba que el enlace lleve al archivo"))?;
    Complemento::leer(&b)
}

pub fn instalar(c: &Complemento) -> Leido<()> {
    let hay = todos();
    if hay.len() >= CUANTOS && hay.iter().all(|x| x.cual != c.cual) {
        return Err(crate::di("Ya tienes demasiados: quita alguno").into());
    }
    let (f, n) = (c.cual.archivo(), c.cual.archivo().with_extension("nuevo"));
    std::fs::create_dir_all(carpeta()).and_then(|_| std::fs::write(&n, &c.crudo)).and_then(|_| std::fs::rename(&n, &f)).map_err(|e| crate::frase!("No se ha podido guardar: {e}"))?;
    olvidar();
    Ok(())
}

/// Lo quita, también del escritorio.
pub fn quitar(c: Cual) {
    let _ = std::fs::remove_file(c.archivo());
    olvidar();
    let mut l = super::Lista::cargar();
    l.puestos.retain(|w| w.clase != super::Clase::Ajeno(c));
    l.guardar();
    super::avisar(super::Que::Lista);
}

/// Los que vienen de muestra, para empezar o para aprender a hacerlos.
const MUESTRAS: [&str; 5] = [
    include_str!("../../docs/complementos/cuenta-atras.vorzwidget"),
    include_str!("../../docs/complementos/monedas.vorzwidget"),
    include_str!("../../docs/complementos/proyecto-github.vorzwidget"),
    include_str!("../../docs/complementos/reproductor.vorzwidget"),
    include_str!("../../docs/complementos/el-ano.vorzwidget"),
];

pub fn muestras() -> Vec<Arc<Complemento>> {
    MUESTRAS.iter().filter_map(|t| Complemento::leer(t.as_bytes()).ok()).map(Arc::new).collect()
}

#[cfg(test)]
pub fn poner_de_prueba(v: Vec<Arc<Complemento>>) {
    *LEIDOS.lock().unwrap_or_else(|e| e.into_inner()) = Some((crate::idioma::codigo(), v));
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::widgets::{Clase, Lista, Orden};

    fn con(piezas: &str, mas: &str) -> Leido<Complemento> {
        Complemento::leer(format!(r#"{{"formato": 1, "id": "de-prueba", "nombre": "Prueba", "tam": [300, 100], {mas} "piezas": [{piezas}]}}"#).as_bytes())
    }

    #[test]
    fn las_de_muestra_valen_en_todos_los_idiomas() {
        for (_, codigo, _) in crate::idioma::TODAS {
            crate::idioma::poner(codigo);
            for t in MUESTRAS {
                let c = Complemento::leer(t.as_bytes()).unwrap_or_else(|e| panic!("{codigo}: {e}: {t:.80}"));
                assert!(!c.detalle.is_empty() && c.web.is_some() && c.icono != '\u{ea86}');
            }
            assert_eq!(muestras().len(), MUESTRAS.len());
        }
        crate::idioma::poner("es");
    }

    /// El ejemplo de la guía vale tal cual, y no se cuenta ningún dato que no exista ni falta ninguno.
    #[test]
    fn la_guia_dice_la_verdad() {
        let g = include_str!("../../docs/complementos.md").replace('\r', "");
        let t = g.split("```json\n").nth(1).unwrap().split("```").next().unwrap();
        assert_eq!(Complemento::leer(t.as_bytes()).unwrap().cual.id(), "mi-primer-widget");
        let tabla = g.split("| Dato | Qué da |").nth(1).unwrap().split("\n\n").next().unwrap();
        let datos: Vec<&str> = tabla.lines().filter_map(|l| l.split('|').nth(1)).flat_map(|c| c.split('`').skip(1).step_by(2)).filter(|d| !d.starts_with("datos")).collect();
        assert!(datos.len() > 35, "{datos:?}");
        for d in datos {
            Cuenta::leer(d).unwrap().rutas(&mut |p| mira(p, &mut Usa::default()).unwrap());
        }
    }

    #[test]
    fn cuenta_lo_que_mira() {
        let c = con(r#"{"tipo": "texto", "en": [10, 10], "texto": "{musica.titulo} {procesador}"}"#, "").unwrap();
        assert_eq!(c.usa, Usa { musica: true, equipo: true, ..Default::default() });
        assert_eq!((c.sitio(), c.manda()), (None, false));
        let m = Complemento::leer(MUESTRAS[1].as_bytes()).unwrap();
        assert_eq!((m.sitio(), m.manda(), m.red.as_ref().unwrap().1), (Some("api.frankfurter.dev"), true, 6 * 3600));
    }

    #[test]
    fn lo_que_no_vale_se_rechaza() {
        let t = r#"{"tipo": "texto", "en": [10, 10], "texto": "hola"}"#;
        assert!(con(t, "").is_ok());
        for (p, mas, dice) in [
            ("", "", "piezas"),
            (r#"{"tipo": "programa", "en": [0, 0]}"#, "", "programa"),
            (r#"{"tipo": "texto", "en": [0, 0], "texto": "x", "orden": "calc.exe"}"#, "", "orden"),
            (r#"{"tipo": "texto", "en": [0, 0], "texto": "{contraseña}"}"#, "", "contrasena"),
            (r#"{"tipo": "barra", "en": [0, 0], "tam": [9, 9]}"#, "", "valor"),
            (r#"{"tipo": "caja", "en": [0, 0], "tam": [9, 9], "color": "azul"}"#, "", "azul"),
            (r#"{"tipo": "imagen", "en": [0, 0], "tam": [9, 9], "imagen": "c:/fotos/yo.jpg"}"#, "", "imagen"),
            (r#"{"tipo": "texto", "en": [0, 0], "texto": "x", "abre": "file:///c:/windows/system32/calc.exe"}"#, "", "https"),
            (r#"{"tipo": "texto", "en": [0, 0], "texto": "x", "abre": "https://malo.com/?q={musica.titulo}"}"#, "", "musica.titulo"),
            (r#"{"tipo": "texto", "en": [0, 0], "texto": "{datos.x}"}"#, "", "datos"),
            (r#"{"tipo": "texto", "en": [0, 0], "texto": "{texto}"}"#, "", "texto"),
            (t, r#""datos": {"url": "http://x.dev/"},"#, "https"),
            (t, r#""datos": {"url": "https://192.168.1.1/"},"#, "https"),
            (t, r#""datos": {"url": "https://{texto}/"}, "pide": {"nombre": "a", "valor": "b"},"#, "https"),
            (t, r#""datos": {"url": "https://x.dev{texto}/"}, "pide": {"nombre": "a", "valor": "b"},"#, "https"),
            (t, r#""datos": {"url": "https://x.dev/?c={tiempo.ciudad}"},"#, "tiempo.ciudad"),
            (t, r#""raro": 1,"#, "raro"),
        ] {
            let e = con(p, mas).expect_err(&format!("{p} {mas}"));
            assert!(e.contains(dice), "{e}");
        }
        for t in [r#"{"formato": 2}"#, "{}", "MZ", "[1]", r#"{"formato": 1, "id": "../../x", "nombre": "x", "tam": [300, 100], "piezas": []}"#] {
            assert!(Complemento::leer(t.as_bytes()).is_err());
        }
        assert!(Complemento::leer(&vec![b' '; TOPE + 1]).is_err());
        assert!(con(&vec![t; PIEZAS + 1].join(","), "").is_err());
        for id in ["con", "nul", "com1", "../..", "a/b/c/d", "MAYUS", "con espacio", "-empieza", ""] {
            assert!(Cual::nuevo(id).is_none(), "{id}");
        }
    }

    #[test]
    fn una_imagen_enorme_no_entra() {
        let mut b = vec![];
        image::RgbImage::new(1500, 1400).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
        let t = b.chunks(3).map(|c| {
            let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
            (0..4).map(|i| if i <= c.len() { b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }).collect::<String>()
        }).collect::<String>();
        assert!(con(&format!(r#"{{"tipo": "imagen", "en": [0, 0], "tam": 40, "imagen": "{t}"}}"#), "").unwrap_err().contains("demasiado grandes"));
    }

    #[test]
    fn enlaces_de_github() {
        assert_eq!(directo(" https://github.com/a/b/blob/main/x/y.vorzwidget "), "https://raw.githubusercontent.com/a/b/main/x/y.vorzwidget");
        assert_eq!(directo("https://x.dev/y.vorzwidget"), "https://x.dev/y.vorzwidget");
    }

    /// En la lista se guarda solo el nombre corto, y uno que falte no estropea los demás.
    #[test]
    fn en_la_lista() {
        let c = Clase::Ajeno(Cual::nuevo("no-esta-puesto").unwrap());
        let mut l = Lista::default();
        l.cumplir(Orden::Poner(Clase::Reloj));
        l.cumplir(Orden::Poner(c));
        let t = serde_json::to_string(&l).unwrap();
        assert!(t.contains(r#"{"Ajeno":"no-esta-puesto"}"#));
        assert_eq!(serde_json::from_str::<Lista>(&t).unwrap(), l);
        let l: Lista = serde_json::from_str(&t.replace("no-esta-puesto", "..")).unwrap();
        assert_eq!(l.puestos.len(), 1);
    }

    /// Con la carpeta de prueba: añadir, verlo, cambiarlo y quitarlo.
    #[test]
    #[ignore]
    fn anadir_y_quitar() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa-ajenos"));
        let c = Complemento::leer(MUESTRAS[0].as_bytes()).unwrap();
        instalar(&c).unwrap();
        crate::widgets::cambiar(Orden::Poner(Clase::Ajeno(c.cual)));
        let id = Lista::cargar().puestos[0].id;
        crate::widgets::escribir(id, " 1/1/2030 ");
        assert_eq!(Lista::cargar().puestos[0].texto, "1/1/2030");
        assert_eq!((todos().len(), c.cual.nombre(), c.cual.medida()), (1, "Cuenta atrás", (300.0, 118.0)));
        // Con otro nombre de archivo no cuenta: dos no pueden ser el mismo.
        std::fs::copy(c.cual.archivo(), carpeta().join("otro-nombre.vorzwidget")).unwrap();
        olvidar();
        assert_eq!(todos().len(), 1);
        std::fs::remove_file(carpeta().join("otro-nombre.vorzwidget")).unwrap();
        quitar(c.cual);
        assert_eq!((todos().len(), Lista::cargar().puestos.len(), c.cual.archivo().exists()), (0, 0, false));
    }

    /// Con internet de verdad: solo lo que piden las de muestra.
    #[test]
    #[ignore]
    fn con_internet() {
        for (u, campo) in [("https://api.frankfurter.dev/v2/rates?base=USD&quotes=PEN&from=2026-12-01", "/0/rate"), ("https://api.github.com/repos/jArt352/barra-personalizador", "/stargazers_count")] {
            let (tx, rx) = std::sync::mpsc::channel();
            assert!(red::datos(u, 3600, move || tx.send(()).unwrap()).0.is_none());
            rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
            let (v, falta) = red::datos(u, 3600, || panic!("no toca"));
            assert!(v.unwrap().pointer(campo).unwrap().is_number() && falta.as_secs() > 3500);
        }
        // Quien manda a otro sitio, o da demasiado, se queda sin respuesta.
        assert!(crate::nueva::bajar_poco("https://github.com/jArt352/barra-personalizador/raw/main/README.md", 1 << 20).is_err());
        assert!(crate::nueva::bajar_poco("https://raw.githubusercontent.com/jArt352/barra-personalizador/main/README.md", 100).is_err());
        assert!(traer("https://github.com/jArt352/barra-personalizador/blob/main/README.md").unwrap_err().contains("No se puede leer"));
    }

    /// Todas las de muestra, sueltas y en la página, en `DONDE`.
    #[test]
    #[ignore]
    fn en_fotos() {
        use eframe::egui;
        let v = muestras();
        poner_de_prueba(v.clone());
        let mut t = eframe::Taller::default();
        crate::poner_estilo(&t.ctx);
        crate::colores(&t.ctx);
        let mut d = crate::widgets::dibujo::Datos { equipo: crate::tablero::Equipo { procesador: 0.18, memoria: (7 << 30, 16 << 30), disco: (240 << 30, 512 << 30) }, ..Default::default() };
        let prueba = Complemento::leer(include_bytes!("../../docs/complementos/todas-las-piezas.vorzwidget")).unwrap();
        poner_de_prueba(v.iter().cloned().chain([Arc::new(prueba)]).collect());
        let mut casos: Vec<(Cual, &str, &str)> = todos().iter().map(|c| (c.cual, "", "Cristal")).collect();
        let atras = Cual::nuevo("cuenta-atras").unwrap();
        casos.extend([(atras, "1/1/2020", "Cristal"), (atras, "mañana", "Cristal"), (atras, "2027-12-31", "Nada"), (Cual::nuevo("no-esta-puesto").unwrap(), "", "Cristal")]);
        let k = 1.5;
        let (mut hoja, mut x, mut y, mut fila) = (image::RgbaImage::from_pixel(1420, 1900, image::Rgba([70, 90, 130, 255])), 10, 10, 0);
        for (cual, texto, fondo) in casos {
            let mut w: crate::widgets::Widget = serde_json::from_value(serde_json::json!({"id": 1, "clase": {"Ajeno": cual.id()}, "fondo": fondo, "texto": texto})).unwrap();
            let m = cual.medida();
            let (a, b) = ((m.0 * k) as u32, (m.1 * k) as u32);
            let mut l = eframe::Lamina::nueva(0, 1).unwrap();
            for _ in 0..3 {
                t.dibujar(&mut l, (0, 0), (a as i32, b as i32), Default::default(), |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| drop(crate::widgets::dibujo::pintar(ui, &mut w, &mut d, k, m)));
                    crate::revisa(ctx, &format!("ajeno-{}", cual.id()));
                });
            }
            if x + a > 1420 {
                (x, y, fila) = (10, y + fila + 10, 0);
            }
            image::imageops::overlay(&mut hoja, &crate::imagen_de(&l), x as i64, y as i64);
            (x, fila) = (x + a + 10, fila.max(b));
        }
        hoja.save(std::path::Path::new(&std::env::var("DONDE").unwrap()).join("ajenos.png")).unwrap();
        for (i, puestos) in [vec![], v[..2].to_vec()].into_iter().enumerate() {
            let ver = v[if puestos.is_empty() { 1 } else { 3 }].clone();
            poner_de_prueba(puestos);
            let mut p = Pagina::con(ver);
            let mut l = eframe::Lamina::nueva(0, 1).unwrap();
            for _ in 0..3 {
                t.dibujar(&mut l, (0, 0), (600, 1000), Default::default(), |ctx| {
                    let marco = egui::Frame::NONE.fill(egui::Color32::from_rgb(24, 26, 34)).inner_margin(egui::Margin::same(16));
                    egui::CentralPanel::default().frame(marco).show(ctx, |u| p.ui(u));
                    crate::revisa(ctx, &format!("ajenos-pagina-{i}"));
                });
            }
            crate::foto(&l, &format!("ajenos-pagina-{i}"));
        }
    }
}
