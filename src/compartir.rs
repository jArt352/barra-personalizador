//! Una plantilla en un archivo, para pasársela a alguien: el aspecto de la barra, los widgets y el fondo. Nada más de la
//! configuración, y nada que diga de qué equipo sale. Lo que llega de fuera se comprueba y no cambia nada hasta que se pone.

use crate::fondos;
use crate::tema::Aspecto;
use crate::widgets::reparto::{recoger, soltar, Pieza};
use crate::widgets::Widget;
use image::{DynamicImage, ImageDecoder, ImageReader};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};

pub const EXTENSION: &str = "vorztema";
const DE: &str = "Plantilla de Personalizador, de Vorz";
const FORMATO: u64 = 1;
const TOPE: u64 = 24 << 20;
/// Lo que mide como mucho la imagen que se lleva, a lo ancho.
const ANCHO: u32 = 2560;
const NO_ES: &str = "Ese archivo no es una plantilla de Personalizador.";

#[derive(Serialize, Deserialize)]
struct Archivo {
    programa: String,
    formato: u64,
    version: String,
    nombre: String,
    aspecto: Aspecto,
    widgets: Vec<Pieza>,
    #[serde(default)]
    fondo: Fondo,
}

#[derive(Default, Serialize, Deserialize)]
enum Fondo {
    /// El de quien la abre.
    #[default]
    Ninguno,
    /// Uno de los del programa, por su nombre.
    Vorz(String),
    /// Una imagen, en JPEG y base 64.
    Imagen(String),
}

/// Lo que trae una, ya comprobado.
pub struct Traida {
    pub nombre: String,
    pub aspecto: Aspecto,
    pub widgets: Vec<Widget>,
    /// Lo que hay que poner en todas las pantallas.
    pub fondo: Option<String>,
}

const LETRAS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn a_base64(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | *b as u32) << (8 * (3 - c.len()));
        for i in 0..4 {
            s.push(if i <= c.len() { LETRAS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

pub fn de_base64(t: &str) -> Option<Vec<u8>> {
    let t = t.trim_end_matches('=').as_bytes();
    let mut v = Vec::with_capacity(t.len() / 4 * 3 + 3);
    for c in t.chunks(4) {
        let mut n = 0u32;
        for b in c {
            n = n << 6 | LETRAS.iter().position(|l| l == b)? as u32;
        }
        n <<= 6 * (4 - c.len());
        v.extend_from_slice(&n.to_be_bytes()[1..c.len().max(1)]);
    }
    Some(v)
}

/// La abre derecha, sin pasarse de memoria.
fn abrir(b: &[u8]) -> Option<DynamicImage> {
    let mut r = ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?;
    let mut topes = image::Limits::default();
    (topes.max_image_width, topes.max_image_height, topes.max_alloc) = (Some(16_384), Some(16_384), Some(512 << 20));
    r.limits(topes);
    let mut d = r.into_decoder().ok()?;
    let giro = d.orientation().ok()?;
    let mut i = DynamicImage::from_decoder(d).ok()?;
    i.apply_orientation(giro);
    Some(i)
}

/// Vuelta a hacer: así no lleva dónde ni cuándo se hizo la foto.
fn en_jpeg(i: DynamicImage) -> Option<Vec<u8>> {
    let i = if i.width() > ANCHO { i.resize(ANCHO, u32::MAX, image::imageops::FilterType::CatmullRom) } else { i };
    let (mut v, i) = (vec![], i.into_rgb8());
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 90).encode_image(&i).ok()?;
    Some(v)
}

/// Un nombre corto y que se pueda leer.
pub fn nombre_sano(n: &str) -> String {
    n.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(24).collect()
}

/// Cómo proponer que se llame el archivo.
pub fn archivo_de(nombre: &str) -> String {
    let n: String = nombre.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { ' ' } else { c }).collect();
    let n = n.trim().trim_end_matches('.');
    format!("{}.{EXTENSION}", if n.is_empty() { crate::di("Plantilla") } else { n })
}

/// `foto`: con la imagen del fondo, si no es de las del programa.
pub fn exportar(nombre: &str, aspecto: Aspecto, widgets: &[Widget], puestos: &[(String, String)], foto: bool, a: &Path) -> Result<(), String> {
    let (widgets, cual) = soltar(widgets);
    let fondo = match puestos.get(cual).or(puestos.first()).map(|f| f.1.as_str()).filter(|f| !f.is_empty()) {
        Some(f) => match fondos::de_vorz(f) {
            Some(n) => Fondo::Vorz(n),
            None if foto => {
                let b = std::fs::read(f).ok().and_then(|b| en_jpeg(abrir(&b)?));
                Fondo::Imagen(a_base64(&b.ok_or(crate::di("No se ha podido abrir tu imagen de fondo. Prueba sin ella."))?))
            }
            None => Fondo::Ninguno,
        },
        None => Fondo::Ninguno,
    };
    let t = Archivo { programa: DE.into(), formato: FORMATO, version: env!("CARGO_PKG_VERSION").into(), nombre: nombre.into(), aspecto, widgets, fondo };
    let t = serde_json::to_string(&t).map_err(|e| e.to_string())?;
    std::fs::write(a, t).map_err(|e| crate::frase!("No se ha podido guardar ahí: {e}"))
}

pub fn importar(de: &Path) -> Result<Traida, String> {
    if std::fs::metadata(de).is_ok_and(|m| m.len() > TOPE) {
        return Err(crate::di(NO_ES).into());
    }
    leer(&std::fs::read_to_string(de).map_err(|_| crate::di(NO_ES))?, &fondos::carpeta_nuestra())
}

fn leer(t: &str, carpeta: &Path) -> Result<Traida, String> {
    let v: serde_json::Value = serde_json::from_str(t).map_err(|_| crate::di(NO_ES))?;
    if v["programa"] != DE {
        return Err(crate::di(NO_ES).into());
    }
    if v["formato"].as_u64().is_none_or(|f| f > FORMATO) {
        return Err(crate::di("Esa plantilla es de una versión más nueva de Personalizador. Actualízalo para abrirla.").into());
    }
    let a: Archivo = serde_json::from_value(v).map_err(|_| crate::di("Esa plantilla está dañada o es de una versión más nueva."))?;
    let fondo = match a.fondo {
        Fondo::Ninguno => None,
        // Solo si aquí también está.
        Fondo::Vorz(n) => fondos::el_de_vorz(&n),
        Fondo::Imagen(t) => {
            let b = de_base64(&t).and_then(|b| en_jpeg(abrir(&b)?)).ok_or(crate::di("La imagen de esa plantilla está dañada."))?;
            Some(guardar(&b, carpeta).map_err(|e| crate::frase!("No se ha podido guardar su imagen: {e}"))?.to_string_lossy().into_owned())
        }
    };
    Ok(Traida { nombre: nombre_sano(&a.nombre), aspecto: a.aspecto.sano(), widgets: recoger(a.widgets), fondo })
}

/// Con las que dibuja el programa: se borra sola cuando ninguna plantilla la usa.
fn guardar(b: &[u8], c: &Path) -> std::io::Result<PathBuf> {
    // El nombre sale de lo que lleva: la misma no se guarda dos veces.
    let n = b.iter().fold(0xcbf2_9ce4_8422_2325u64, |n, b| (n ^ *b as u64).wrapping_mul(0x0100_0000_01b3));
    std::fs::create_dir_all(c)?;
    let f = c.join(format!("plantilla_{n:016x}.jpg"));
    if !f.is_file() {
        std::fs::write(&f, b)?;
    }
    Ok(f)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::tema::{Forma, TEMAS};

    fn aqui(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("vorz-compartir-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn base64_como_los_demas() {
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!((a_base64(a.as_bytes()), de_base64(b).unwrap()), (b.to_string(), a.as_bytes().to_vec()));
        }
        let v: Vec<u8> = (0..=255).cycle().take(1001).collect();
        assert_eq!(de_base64(&a_base64(&v)).unwrap(), v);
        assert!(de_base64("Zm9*").is_none() && de_base64("ñ").is_none());
    }

    #[test]
    fn va_y_vuelve_con_su_imagen() {
        let d = aqui("ida");
        let foto = d.join("mi foto secreta.png");
        image::RgbImage::from_fn(3000, 1500, |x, y| image::Rgb([(x / 12) as u8, (y / 6) as u8, 90])).save(&foto).unwrap();
        let w: Vec<Widget> = serde_json::from_str(r#"[{"id":3,"clase":"Nota","texto":"secreto"},{"id":4,"clase":"Reloj"}]"#).unwrap();
        let (f, puestos) = (d.join("x.vorztema"), [("PANTALLA".to_string(), foto.to_string_lossy().into_owned())]);
        exportar("Ñandú", TEMAS[4].1, &w, &puestos, true, &f).unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(!t.contains("secret") && !t.contains("PANTALLA") && !t.contains("Users"));
        let v = leer(&t, &d.join("fondos")).unwrap();
        assert_eq!((v.nombre.as_str(), v.aspecto, v.widgets.len()), ("Ñandú", TEMAS[4].1, 2));
        assert_eq!(image::image_dimensions(v.fondo.unwrap()).unwrap(), (2560, 1280));
        // Sin la foto no va, y uno del programa va por su nombre.
        exportar("a", TEMAS[4].1, &w, &puestos, false, &f).unwrap();
        assert!(leer(&std::fs::read_to_string(&f).unwrap(), &d).unwrap().fondo.is_none());
        let lago = [("P".to_string(), r"C:\Users\x\AppData\Local\Personalizador\fondos\lago-1920x1080.jpg".to_string())];
        exportar("a", TEMAS[4].1, &w, &lago, false, &f).unwrap();
        let t = std::fs::read_to_string(&f).unwrap();
        assert!(t.len() < 4000 && !t.contains("Users"));
        assert_eq!(leer(&t, &d).unwrap().fondo.as_deref(), Some("vorz:lago"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn lo_ajeno_y_lo_imposible_no_entra() {
        let d = aqui("mal");
        let f = d.join("x.vorztema");
        exportar("Uno", TEMAS[0].1, &[], &[], false, &f).unwrap();
        let bueno: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        let con = |c: &str, v: serde_json::Value| {
            let mut b = bueno.clone();
            b[c] = v;
            leer(&b.to_string(), &d.join("fondos"))
        };
        assert!(leer("hola", &d).is_err() && leer("{}", &d).is_err() && leer("[1]", &d).is_err());
        assert!(con("programa", "Otro".into()).is_err() && con("aspecto", 3.into()).is_err());
        assert!(con("formato", 2.into()).err().unwrap().contains("más nueva") && con("formato", "x".into()).is_err());
        assert!(con("fondo", serde_json::json!({"Imagen": a_base64(b"MZ no soy una imagen")})).is_err());
        // Una ruta en vez de un nombre no lleva a ninguna parte.
        for malo in [r"\\malo\x.jpg", "vorz:lago", "../../x", "lago:zzz:1", ""] {
            let v = con("fondo", serde_json::json!({ "Vorz": malo })).unwrap().fondo;
            assert!(v.as_deref().is_none_or(|v| v == "vorz:lago"), "{malo} {v:?}");
        }
        let mut a = serde_json::to_value(TEMAS.iter().find(|t| t.0 == "Bloques").unwrap().1).unwrap();
        (a["grueso"], a["curva"], a["opaco"], a["esquinas"], a["matiz"]) = (255.into(), 255.into(), 255.into(), 255.into(), 65_535.into());
        let v = con("aspecto", a).unwrap().aspecto;
        assert!(v.grueso == 14 && v.curva == 32 && v.opaco == 100 && v.esquinas == 150 && v.matiz < 360 && v.forma == Forma::Completa);
        assert_eq!(con("nombre", "\u{7}  Un nombre larguísimo que no cabe en su sitio".into()).unwrap().nombre.chars().count(), 24);
        assert!(!d.join("fondos").exists());
        assert_eq!((archivo_de("A/B: c?").as_str(), archivo_de("..").as_str()), ("A B  c.vorztema", "Plantilla.vorztema"));
        std::fs::remove_dir_all(d).unwrap();
    }
}
