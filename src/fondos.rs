//! La sección «Fondos» de la configuración: los que dibuja el programa (`paisajes`) y las imágenes de una carpeta, para poner una en cada pantalla o la misma en
//! todas. Lo lento (leer la carpeta, las miniaturas y ponerlas) lo hace un hilo, y solo se carga lo que se está viendo.

use crate::configuracion::{elegir_de, fila, opcion};
use crate::figura::Figura;
use crate::tono::{acento, capa};
use crate::turno::{self, Turno};
use crate::vista::Vista;
use crate::vivo::{Efecto, Suyo, Vivo};
use crate::{archivos, fuerte, paisajes, pantallas, tinta, tinta_suave, tono};
use eframe::egui::{self, vec2, Align2, Color32, Context, CornerRadius, FontId, Rect, Sense, Stroke, StrokeKind, TextureHandle};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::SystemTime;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{
    DesktopWallpaper, FOLDERID_Pictures, IDesktopWallpaper, DESKTOP_WALLPAPER_POSITION, DWPOS_CENTER, DWPOS_FILL, DWPOS_FIT, DWPOS_SPAN, DWPOS_TILE,
};

/// Las que se enseñan como mucho, empezando por las más nuevas.
const TOPE: usize = 240;
/// Miniaturas que se guardan aunque no se vean.
const GUARDADAS: usize = 60;
/// Más pequeñas suelen ser iconos y recortes.
const MINIMO: u64 = 40 * 1024;
/// Archivos que están en la nube y habría que descargar.
const EN_LA_NUBE: u32 = 0x1000 | 0x0004_0000 | 0x0040_0000;
const LADO: i32 = 300;

#[derive(Clone, Copy, PartialEq)]
enum De {
    Vorz,
    Imagenes,
    Windows,
    Otra,
}

#[derive(Clone, Copy, PartialEq)]
enum Parte {
    Imagenes,
    Movimiento,
    Opciones,
}

/// Una pantalla y lo que tiene puesto.
#[derive(Clone, Debug, PartialEq, Default)]
struct Puesta {
    /// Como la llama Windows.
    id: String,
    /// Como la llamamos nosotros.
    clave: String,
    nombre: String,
    /// Vacío: un color liso.
    ruta: String,
}

enum Pedido {
    Mirar,
    Carpeta(PathBuf, bool),
    Mini(String),
    /// En estas pantallas, estas imágenes.
    Poner(Vec<(String, String)>),
    Ajuste(i32),
    /// Otro cualquiera de esa carpeta o de los nuestros, con esa gama.
    Otro(Option<PathBuf>, usize),
}

enum Llega {
    Estado(Vec<Puesta>, i32),
    Lista(PathBuf, Vec<String>),
    Mini(String, Option<image::RgbaImage>),
    Elegida(PathBuf),
    Video(PathBuf),
    Mal(String),
}

pub struct Fondos {
    pedir: Sender<Pedido>,
    llega: Receiver<Llega>,
    /// Para lo que contesta el cuadro de elegir carpeta.
    contesta: Sender<Llega>,
    parte: Parte,
    de: De,
    /// Los colores de los nuestros, por su sitio en `GAMAS`.
    gama: usize,
    turno: Turno,
    /// La elegida a mano.
    carpeta: Option<PathBuf>,
    leida: Option<PathBuf>,
    lista: Vec<String>,
    /// Los que salen en el lanzador.
    salen: Vec<String>,
    minis: HashMap<String, Option<TextureHandle>>,
    puestas: Vec<Puesta>,
    /// Dónde se pone la que se pulse. Nada: en todas.
    en: Option<usize>,
    ajuste: i32,
    /// Lo que había antes del primer cambio.
    antes: Option<Vec<(String, String)>>,
    /// Se está poniendo esta.
    poniendo: Option<String>,
    fallo: Option<String>,
    /// Las cambia Windows sola: un pase de fotos o su contenido destacado.
    sola: Option<&'static str>,
    vivo: Vivo,
}

fn suelta(p: PWSTR) -> Option<String> {
    unsafe {
        let t = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        t
    }
}

fn estado(d: &IDesktopWallpaper) -> Vec<Puesta> {
    let hay = pantallas::todas();
    let nombres = pantallas::nombres(&hay);
    let mut v: Vec<(usize, Puesta)> = vec![];
    unsafe {
        for i in 0..d.GetMonitorDevicePathCount().unwrap_or(0) {
            // También salen las que ya no están conectadas, sin sitio.
            let Some(id) = d.GetMonitorDevicePathAt(i).ok().and_then(suelta) else { continue };
            let Ok(r) = d.GetMonitorRECT(&HSTRING::from(&id)) else { continue };
            let Some(n) = hay.iter().position(|p| (p.marco.0, p.marco.1) == (r.left, r.top)) else { continue };
            let ruta = d.GetWallpaper(&HSTRING::from(&id)).ok().and_then(suelta).unwrap_or_default();
            v.push((n, Puesta { id, clave: hay[n].clave.clone(), nombre: nombres.get(n).cloned().unwrap_or_default(), ruta }));
        }
    }
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

/// Los nuestros no son archivos hasta que se ponen: se nombran con esto delante, su clave y los colores.
const NUESTRO: &str = "vorz:";

fn nuestros(colores: Option<paisajes::Paleta>) -> Vec<String> {
    let c = colores.map(|c| c.map(|c| format!("{c:06x}")).join("-"));
    paisajes::TODOS.iter().map(|p| format!("{NUESTRO}{}{}", p.clave, c.as_ref().map(|c| format!(":{c}")).unwrap_or_default())).collect()
}

/// Las gamas en las que se dibujan los nuestros. Sin colores: los suyos y los de la barra.
pub const GAMAS: [(&str, Option<paisajes::Paleta>); 7] = [
    ("La suya", None),
    ("La de la barra", None),
    ("Noche", Some([0x060b1e, 0x14265c, 0x3d5fc4, 0x8fb1f2, 0xeef4ff])),
    ("Atardecer", Some([0x2b1030, 0x7a2a55, 0xe8604c, 0xffb36b, 0xfff0d0])),
    ("Bosque", Some([0x0b1f1a, 0x1f4d3a, 0x4d9a5e, 0xb5d99a, 0xf7fbe6])),
    ("Vino", Some([0x1a0710, 0x541a30, 0xc23a4f, 0xf0a08c, 0xffeee4])),
    ("Gris", Some([0x101114, 0x34373d, 0x747981, 0xb9bdc4, 0xf7f7f8])),
];

fn colores_de(gama: usize) -> Option<paisajes::Paleta> {
    if gama == 1 { Some(tono::paisaje()) } else { GAMAS.get(gama).and_then(|g| g.1) }
}

/// Otro fondo de esa carpeta o, sin ella, de los nuestros. Si todas las pantallas tienen el mismo, siguen igual.
pub fn al_azar(carpeta: Option<&Path>, gama: usize) -> bool {
    let hay = carpeta.map_or_else(|| nuestros(colores_de(gama)), |c| leer(c, true));
    let Ok(d) = abrir() else { return false };
    let e = estado(&d);
    let vistos: Vec<usize> = (0..hay.len()).filter(|i| e.iter().any(|p| es_el_puesto(&hay[*i], &p.ruta))).collect();
    let iguales = e.windows(2).all(|p| Path::new(&p[0].ruta).file_name() == Path::new(&p[1].ruta).file_name());
    let semilla = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
    let v = turno::otros(hay.len(), &vistos, if iguales { 1 } else { e.len() }, semilla);
    if v.is_empty() {
        return false;
    }
    let bien = colgar(&d, &e.iter().enumerate().map(|(i, p)| (p.id.clone(), hay[v[i % v.len()]].clone())).collect::<Vec<_>>()).is_ok();
    // Dibujados quedan unos cuantos, para no repetir el trabajo en cada vuelta.
    if std::fs::read_dir(carpeta_nuestra()).is_ok_and(|c| c.count() > 40) {
        limpiar(&estado(&d).into_iter().chain(e).map(|p| p.ruta).collect::<Vec<_>>());
    }
    bien
}

/// El dibujo y los colores que dice ese nombre.
fn cual(ruta: &str) -> Option<(&'static paisajes::Paisaje, paisajes::Paleta)> {
    let mut v = ruta.strip_prefix(NUESTRO)?.split(':');
    let clave = v.next()?;
    let p = paisajes::TODOS.iter().find(|p| p.clave == clave)?;
    let suyos: Option<Vec<u32>> = v.next().map(|c| c.split('-').filter_map(|c| u32::from_str_radix(c, 16).ok()).collect());
    Some((p, suyos.and_then(|c| c.try_into().ok()).unwrap_or(p.suyos)))
}

pub fn carpeta_nuestra() -> PathBuf {
    crate::datos().join("fondos")
}

/// Cómo se llama el archivo de uno de los nuestros, sin el tamaño.
fn archivo(ruta: &str) -> String {
    ruta.trim_start_matches(NUESTRO).replace(':', "-") + "-"
}

/// ¿Es ese nombre el del archivo que hay puesto?
fn es_el_puesto(nombre: &str, puesto: &str) -> bool {
    if !nombre.starts_with(NUESTRO) {
        return puesto.eq_ignore_ascii_case(nombre);
    }
    let a = archivo(nombre);
    Path::new(puesto).parent().and_then(Path::file_name).is_some_and(|c| c.eq_ignore_ascii_case("fondos"))
        && Path::new(puesto).file_stem().is_some_and(|n| n.to_string_lossy().strip_prefix(&a).is_some_and(|t| !t.contains('-') && t.contains('x')))
}

/// Cómo se llama, con sus colores, si es uno de los nuestros: el archivo que se dibujó o el nombre que aún no se ha dibujado.
pub fn de_vorz(ruta: &str) -> Option<String> {
    if cual(ruta).is_some() {
        return ruta.strip_prefix(NUESTRO).map(Into::into);
    }
    let r = Path::new(ruta);
    r.parent().and_then(Path::file_name).filter(|c| c.eq_ignore_ascii_case("fondos"))?;
    let n = r.file_stem()?.to_string_lossy().into_owned();
    let (n, _) = n.rsplit_once('-')?;
    let n = n.replacen('-', ":", 1);
    el_de_vorz(&n).map(|_| n)
}

/// Lo que hay que poner para ese nombre, si es de los nuestros.
pub fn el_de_vorz(nombre: &str) -> Option<String> {
    let (p, colores) = cual(&format!("{NUESTRO}{nombre}"))?;
    let suyos = if colores == p.suyos { String::new() } else { format!(":{}", colores.map(|c| format!("{:06x}", c & 0xff_ffff)).join("-")) };
    Some(format!("{NUESTRO}{}{suyos}", p.clave))
}

/// En vez de una pantalla: en todas las que haya.
pub const TODAS: &str = "*";

fn en_estas(v: &[(String, String)], hay: &[(String, String)]) -> Vec<(String, String)> {
    match v {
        [(t, r)] if t == TODAS => hay.iter().map(|h| (h.0.clone(), r.clone())).collect(),
        _ => v.to_vec(),
    }
}

/// ¿Es eso lo que hay puesto?
pub fn son(v: &[(String, String)], hay: &[(String, String)]) -> bool {
    let v = en_estas(v, hay);
    v.len() == hay.len() && v.iter().zip(hay).all(|(a, b)| a.0 == b.0 && es_el_puesto(&a.1, &b.1))
}

/// Una imagen en pequeño, sea un archivo o de las nuestras.
pub fn en_pequeno(r: &str, lado: i32) -> Option<image::RgbaImage> {
    match cual(r) {
        Some((p, c)) => {
            let (w, h) = (lado as u32, lado as u32 * 9 / 16);
            image::RgbImage::from_raw(w, h, p.dibujar(w, h, &c, true)).map(|i| image::DynamicImage::from(i).to_rgba8())
        }
        None => tono::miniatura(r, lado).ok().and_then(|(w, h, px)| image::RgbaImage::from_raw(w, h, px)),
    }
}

/// De qué dibujo nuestro es ese archivo, si se dibujó para una pantalla de ese tamaño.
fn dibujo_de(puesto: &str, (w, h): (i32, i32)) -> Option<&'static paisajes::Paisaje> {
    let r = Path::new(puesto);
    if !r.parent().and_then(Path::file_name).is_some_and(|c| c.eq_ignore_ascii_case("fondos")) {
        return None;
    }
    let n = r.file_stem()?.to_string_lossy().into_owned();
    let (clave, tam) = (n.split('-').next()?, n.rsplit('-').next()?);
    paisajes::TODOS.iter().find(|p| p.clave == clave && tam == format!("{w}x{h}"))
}

/// ¿Se ve esa imagen llenando la pantalla, sin deformarse? Si no, la figura no cae donde se cree.
fn llena((a, b): (u32, u32), (w, h): (i32, i32), ajuste: DESKTOP_WALLPAPER_POSITION) -> bool {
    let forma = (a as f32 / b.max(1) as f32) / (w as f32 / h.max(1) as f32);
    match ajuste {
        DWPOS_FILL | DWPOS_SPAN => true,
        DWPOS_CENTER | DWPOS_TILE => (a as i32, b as i32) == (w, h),
        _ => (forma - 1.0).abs() < 0.01,
    }
}

/// Lo que hay de fondo en una pantalla.
#[derive(Clone)]
pub struct Puesto {
    /// La clave de la pantalla.
    pub clave: String,
    /// De dónde sale la figura: de un dibujo nuestro o de la imagen que haya.
    pub figura: Option<Figura>,
    pub vista: Vista,
}

/// Lo que se ve de fondo en cada pantalla, si es una imagen quieta. Hace falta un hilo con COM. Nada, si el Explorador aún
/// no contesta.
pub fn lo_puesto() -> Option<Vec<Puesto>> {
    // En las pruebas, como si estuviera puesto ese.
    #[cfg(test)]
    if let Ok(c) = std::env::var("FONDO_FALSO") {
        let f = paisajes::TODOS.iter().find(|p| p.clave == c).map_or(Figura::Suya(c.into()), Figura::Nuestra);
        let imagen = std::env::var("FONDO_IMAGEN").unwrap_or_else(|_| match &f {
            Figura::Suya(f) => f.to_string_lossy().into_owned(),
            _ => String::new(),
        });
        let v = pantallas::todas().into_iter().map(|h| (h.clave, (h.marco.2 - h.marco.0, h.marco.3 - h.marco.1)));
        return Some(v.map(|(clave, tam)| Puesto { clave, figura: Some(f.clone()), vista: Vista::nueva(imagen.clone().into(), 4, [0; 3], tam) }).collect());
    }
    let (d, vivo) = (abrir().ok()?, Vivo::cargar());
    let (hay, v) = (pantallas::todas(), estado(&d));
    if v.is_empty() {
        return None;
    }
    // Una sola imagen a lo largo de varias pantallas no cae igual que en una.
    let ajuste = unsafe { d.GetPosition() }.unwrap_or(DWPOS_FILL);
    if v.len() > 1 && ajuste == DWPOS_SPAN {
        return Some(vec![]);
    }
    let color = unsafe { d.GetBackgroundColor() }.map_or([0; 3], |c| [c.0, c.0 >> 8, c.0 >> 16].map(|c| c as u8));
    let v = v
        .into_iter()
        // Un vídeo o la letra de la canción tapan la imagen.
        .filter(|p| !matches!(vivo.en(&p.clave).efecto, Efecto::Video | Efecto::Cancion))
        .filter_map(|p| {
            let m = hay.iter().find(|h| h.clave == p.clave)?.marco;
            let tam = (m.2 - m.0, m.3 - m.1);
            let suya = PathBuf::from(&p.ruta);
            // Las ilustraciones que no traen silueta se miran como cualquier foto.
            let figura = match dibujo_de(&p.ruta, tam).filter(|d| !d.sin_silueta()) {
                Some(d) => Some(Figura::Nuestra(d)),
                None => crate::figura::medidas(&suya).filter(|m| llena(*m, tam, ajuste)).map(|_| Figura::Suya(suya.clone())),
            };
            Some(Puesto { clave: p.clave, figura, vista: Vista::nueva(suya, ajuste.0, color, tam) })
        })
        .collect();
    Some(v)
}

/// Lo dibuja al tamaño justo de la pantalla, si no estaba ya, y dice dónde queda.
fn dibujar(ruta: &str, (ancho, alto): (u32, u32)) -> Option<PathBuf> {
    let (p, colores) = cual(ruta)?;
    let c = carpeta_nuestra();
    std::fs::create_dir_all(&c).ok()?;
    let f = c.join(format!("{}{ancho}x{alto}.jpg", archivo(ruta)));
    if !f.is_file() {
        let mut v = vec![];
        let px = p.dibujar(ancho, alto, &colores, true);
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 95).encode(&px, ancho, alto, image::ExtendedColorType::Rgb8).ok()?;
        // Primero aparte: Windows no llega a ver uno a medias.
        let t = f.with_extension("nuevo");
        std::fs::write(&t, v).ok()?;
        std::fs::rename(&t, &f).ok()?;
    }
    Some(f)
}

fn abrir() -> windows::core::Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// En cada pantalla, su imagen. Los nuestros se dibujan antes, si no lo estaban.
fn colgar(d: &IDesktopWallpaper, v: &[(String, String)]) -> windows::core::Result<()> {
    let hecho = v.iter().try_for_each(|(m, r)| unsafe {
        let m = HSTRING::from(m);
        let hecho = if r.starts_with(NUESTRO) {
            let q = d.GetMonitorRECT(&m)?;
            let f = dibujar(r, ((q.right - q.left).max(1) as u32, (q.bottom - q.top).max(1) as u32));
            f.ok_or_else(windows::core::Error::from_win32)?.to_string_lossy().into_owned()
        } else {
            r.clone()
        };
        d.SetWallpaper(&m, &HSTRING::from(&hecho))
    });
    crate::widgets::avisar(crate::widgets::Que::Fondo);
    hecho
}

/// Lo que hay en cada pantalla. Una sin imagen, con un color liso, sale vacía. Hace falta un hilo con COM.
pub fn puestos() -> Vec<(String, String)> {
    abrir().map(|d| estado(&d).into_iter().map(|p| (p.id, p.ruta)).collect()).unwrap_or_default()
}

/// Uno de los nuestros, por su clave, en todas las pantallas.
pub fn en_todas(clave: &str) -> bool {
    let poner = || {
        let d = abrir()?;
        let v: Vec<_> = estado(&d).into_iter().map(|p| (p.id, format!("{NUESTRO}{clave}"))).collect();
        colgar(&d, &v)
    };
    poner().is_ok()
}

/// ¿Es ese el que se ve en todas?
pub fn esta_en_todas(clave: &str, v: &[(String, String)]) -> bool {
    !v.is_empty() && v.iter().all(|p| es_el_puesto(&format!("{NUESTRO}{clave}"), &p.1))
}

/// Otra vez cada uno en su pantalla. Las que ya no están, o cuya imagen se ha borrado, se dejan como estén.
pub fn devolver(v: &[(String, String)]) -> bool {
    let Ok(d) = abrir() else { return false };
    let hay = estado(&d);
    let (mut bien, mut lisas) = (true, 0);
    let v = en_estas(v, &hay.iter().map(|h| (h.id.clone(), String::new())).collect::<Vec<_>>());
    for p in v.iter().filter(|p| hay.iter().any(|h| h.id == p.0)) {
        if p.1.is_empty() {
            lisas += 1;
        } else {
            bien &= (cual(&p.1).is_some() || Path::new(&p.1).is_file()) && colgar(&d, std::slice::from_ref(p)).is_ok();
        }
    }
    // El color liso es de todo el escritorio: solo vuelve si no había ninguna imagen.
    if lisas == hay.len() && lisas > 0 {
        bien &= unsafe { d.Enable(false) }.is_ok();
    }
    bien
}

/// Borra los nuestros que ya no están puestos. `quedan`: lo que se ve ahora y lo que había antes, por si se vuelve.
pub fn limpiar(quedan: &[String]) {
    // Por el nombre, que dice cuál es: la misma ruta se puede escribir de varias maneras.
    let de_antes = [crate::escena::fondos_de_antes(), crate::historial::fondos_guardados()].concat();
    let quedan: Vec<_> = quedan.iter().chain(&de_antes).filter_map(|q| Path::new(q).file_name()).collect();
    for a in std::fs::read_dir(carpeta_nuestra()).into_iter().flatten().flatten() {
        let r = a.path();
        if r.extension().is_some_and(|e| e == "jpg") && !quedan.iter().any(|q| a.file_name().eq_ignore_ascii_case(q)) {
            let _ = std::fs::remove_file(r);
        }
    }
}

fn vale(r: &Path) -> bool {
    r.extension().is_some_and(|e| ["jpg", "jpeg", "jfif", "png", "bmp"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Las imágenes de una carpeta y de las que tiene dentro.
fn leer(c: &Path, pequenas: bool) -> Vec<String> {
    use std::os::windows::fs::MetadataExt;
    fn mirar(c: &Path, hondo: u32, pequenas: bool, v: &mut Vec<(SystemTime, PathBuf)>) {
        for a in std::fs::read_dir(c).into_iter().flatten().flatten().take(6000) {
            let (r, Ok(m)) = (a.path(), a.metadata()) else { continue };
            // Ocultos o del sistema.
            if m.file_attributes() & 6 != 0 {
                continue;
            }
            if m.is_dir() {
                if hondo > 0 {
                    mirar(&r, hondo - 1, pequenas, v);
                }
            } else if vale(&r) && m.file_attributes() & EN_LA_NUBE == 0 && (pequenas || m.len() >= MINIMO) {
                v.push((m.modified().unwrap_or(SystemTime::UNIX_EPOCH), r));
            }
        }
    }
    let mut v = vec![];
    mirar(c, 2, pequenas, &mut v);
    v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    v.truncate(TOPE);
    v.into_iter().map(|x| x.1.to_string_lossy().into_owned()).collect()
}

fn trabajar(pedidos: Receiver<Pedido>, dar: Sender<Llega>, ctx: Context) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let mandar = |l: Llega| {
        let _ = dar.send(l);
        ctx.request_repaint();
    };
    let mut antes: Vec<String> = vec![];
    let contar = |d: &IDesktopWallpaper| mandar(Llega::Estado(estado(d), unsafe { d.GetPosition() }.unwrap_or(DWPOS_FILL).0));
    while let Ok(p) = pedidos.recv() {
        match p {
            Pedido::Mini(r) => {
                let i = en_pequeno(&r, LADO);
                mandar(Llega::Mini(r, i));
            }
            Pedido::Carpeta(c, pequenas) => {
                let v = leer(&c, pequenas);
                mandar(Llega::Lista(c, v));
            }
            otro => {
                let Ok(d) = abrir() else {
                    mandar(Llega::Mal(crate::di("Windows no deja cambiar el fondo ahora.").into()));
                    continue;
                };
                let r = match otro {
                    Pedido::Poner(v) => {
                        if antes.is_empty() {
                            antes = estado(&d).into_iter().map(|p| p.ruta).collect();
                        }
                        let r = colgar(&d, &v);
                        if r.is_ok() {
                            let quedan: Vec<String> = estado(&d).into_iter().map(|p| p.ruta).chain(antes.iter().cloned()).collect();
                            limpiar(&quedan);
                        }
                        r
                    }
                    Pedido::Otro(c, gama) => {
                        if antes.is_empty() {
                            antes = estado(&d).into_iter().map(|p| p.ruta).collect();
                        }
                        al_azar(c.as_deref(), gama);
                        Ok(())
                    }
                    Pedido::Ajuste(a) => unsafe { d.SetPosition(DESKTOP_WALLPAPER_POSITION(a)) },
                    _ => Ok(()),
                };
                if r.is_err() {
                    mandar(Llega::Mal(crate::di("No se ha podido poner. Puede que la imagen ya no esté o que tu organización lo impida.").into()));
                }
                contar(&d);
            }
        }
    }
}

/// Si Windows cambia el fondo por su cuenta, y cómo.
pub fn quien_lo_cambia() -> Option<&'static str> {
    let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers").ok()?;
    match k.get_value::<u32, _>("BackgroundType").ok()? {
        2 => Some(crate::di("una presentación")),
        3 => Some(crate::di("Contenido destacado de Windows")),
        _ => None,
    }
}

fn nombre(ruta: &str) -> String {
    match cual(ruta) {
        Some((p, _)) => crate::di(p.nombre).to_string(),
        None => Path::new(ruta).file_stem().unwrap_or_default().to_string_lossy().into_owned(),
    }
}

/// La imagen, llenando el hueco sin deformarse.
fn pintar(ui: &egui::Ui, r: Rect, t: &TextureHandle, radio: u8) {
    let (a, b) = (t.size_vec2().x / t.size_vec2().y.max(1.0), r.width() / r.height());
    let (w, h) = if a > b { (b / a, 1.0) } else { (1.0, a / b) };
    let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), vec2(w, h));
    egui::Image::new(t).uv(uv).corner_radius(CornerRadius::same(radio)).paint_at(ui, r);
}

/// Las casillas de las imágenes: tres por fila.
const POR_FILA: usize = 3;
const CASILLA: (f32, f32) = (176.0, 99.0);

/// Un dibujo pequeño de cada efecto, para saber cómo es sin ponerlo.
fn muestra(p: &egui::Painter, r: Rect, e: Efecto) {
    let c = |h: u32| Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8);
    let en = |x: f32, y: f32| r.min + vec2(r.width() * x, (r.height() - 26.0) * y);
    // Siempre los mismos sitios, repartidos sin que se note la cuadrícula.
    let sitios = |n: usize| (0..n).map(move |i| (en(0.05 + 0.90 * (i as f32 * 0.618).fract(), 0.10 + 0.82 * (i as f32 * 0.381 + 0.2 * (i % 3) as f32).fract()), i));
    let liso = |h: u32| p.rect_filled(r, CornerRadius::same(14), c(h));
    let halo = |q: egui::Pos2, t: f32, k: Color32| {
        for i in 0..12 {
            p.circle_filled(q, t * (1.0 - i as f32 / 12.0), k.gamma_multiply(0.075));
        }
    };
    match e {
        // Lo normal es que lleve la imagen puesta.
        Efecto::Nada => {
            liso(0x3b3f6b);
        }
        Efecto::Nieve => {
            liso(0x2a3f63);
            for (q, i) in sitios(22) {
                p.circle_filled(q, 1.0 + (i % 4) as f32 * 0.6, Color32::from_white_alpha(130 + (i % 3) as u8 * 50));
            }
        }
        Efecto::Lluvia => {
            liso(0x23303f);
            for (q, i) in sitios(18) {
                p.line_segment([q, q + vec2(0.0, 8.0 + (i % 3) as f32 * 4.0)], Stroke::new(1.2f32, c(0xa9c8f0).gamma_multiply(0.4 + 0.2 * (i % 3) as f32)));
            }
        }
        Efecto::Estrellas => {
            liso(0x0d1030);
            for (q, i) in sitios(26) {
                p.circle_filled(q, 0.7 + (i % 5 == 0) as u8 as f32, Color32::from_white_alpha(120 + (i % 4) as u8 * 40));
            }
            p.line_segment([en(0.30, 0.24), en(0.52, 0.52)], Stroke::new(1.4f32, Color32::from_white_alpha(170)));
        }
        Efecto::Aurora => {
            liso(0x14142e);
            for (x, y, k) in [(0.24, 0.50, acento()), (0.50, 0.52, tono::segundo()), (0.76, 0.48, acento())] {
                halo(en(x, y), 27.0, k);
            }
        }
        Efecto::Luciernagas => {
            liso(0x16281f);
            for (q, i) in sitios(9) {
                halo(q, 6.0 + (i % 3) as f32 * 1.5, c(0xffe282));
                p.circle_filled(q, 1.4, c(0xfff3c4));
            }
        }
        Efecto::Burbujas => {
            liso(0x1c3a55);
            for (q, i) in sitios(9) {
                let t = 3.5 + (i % 4) as f32 * 2.2;
                p.circle_filled(q, t, Color32::from_white_alpha(34));
                p.circle_stroke(q, t, Stroke::new(1.0f32, Color32::from_white_alpha(110)));
            }
        }
        Efecto::Petalos => {
            liso(0x4a2c48);
            for (q, i) in sitios(14) {
                let (a, d) = (i as f32 * 1.7, 2.6 + (i % 3) as f32 * 0.7);
                p.add(egui::Shape::convex_polygon((0..10).map(|k| {
                    let t = k as f32 * std::f32::consts::TAU / 10.0;
                    let v = vec2(t.cos() * d * 1.7, t.sin() * d);
                    q + vec2(v.x * a.cos() - v.y * a.sin(), v.x * a.sin() + v.y * a.cos())
                }).collect(), c(0xffb0cb), Stroke::NONE));
            }
        }
        Efecto::Cancion => {
            liso(0x8e1f38);
            p.text(en(0.5, 0.52), Align2::CENTER_CENTER, "CANTA", FontId::new(34.0, fuerte(34.0).family), Color32::from_white_alpha(238));
        }
        Efecto::Video => {
            p.rect_filled(r, CornerRadius::same(14), capa(2));
            let q = en(0.5, 0.52);
            p.circle_filled(q, 16.0, acento());
            p.add(egui::Shape::convex_polygon([(-4.5, -7.0), (7.5, 0.0), (-4.5, 7.0)].map(|v| q + vec2(v.0, v.1)).to_vec(), tono::sobre_acento(), Stroke::NONE));
        }
    }
}

impl Fondos {
    pub fn nuevo(ctx: &Context, carpeta: &str) -> Self {
        let (pedir, pedidos) = channel();
        let (contesta, llega) = channel();
        let (dar, ctx) = (contesta.clone(), ctx.clone());
        std::thread::spawn(move || trabajar(pedidos, dar, ctx));
        let _ = pedir.send(Pedido::Mirar);
        let (carpeta, turno) = (Some(PathBuf::from(carpeta)).filter(|c| c.is_dir()), Turno::cargar());
        Self {
            pedir,
            llega,
            contesta,
            parte: Parte::Imagenes,
            de: if carpeta.is_some() { De::Otra } else { De::Vorz },
            gama: turno.gama.min(GAMAS.len() - 1),
            turno,
            carpeta,
            leida: None,
            lista: vec![],
            salen: vec![],
            minis: HashMap::new(),
            puestas: vec![],
            en: None,
            ajuste: DWPOS_FILL.0,
            antes: None,
            poniendo: None,
            fallo: None,
            sola: quien_lo_cambia(),
            vivo: Vivo::cargar(),
        }
    }

    fn mini(&mut self, ruta: &str) -> Option<TextureHandle> {
        match self.minis.get(ruta) {
            Some(t) => t.clone(),
            None => {
                self.minis.insert(ruta.into(), None);
                let _ = self.pedir.send(Pedido::Mini(ruta.into()));
                None
            }
        }
    }

    fn recordar_antes(&mut self) {
        if self.antes.is_none() {
            self.antes = Some(self.puestas.iter().filter(|p| !p.ruta.is_empty()).map(|p| (p.id.clone(), p.ruta.clone())).collect());
        }
    }

    fn poner(&mut self, ruta: &str) {
        let v: Vec<_> = self.puestas.iter().enumerate().filter(|(i, _)| self.en.is_none_or(|e| e == *i)).map(|(_, p)| (p.id.clone(), ruta.to_string())).collect();
        if v.is_empty() {
            return;
        }
        self.recordar_antes();
        (self.poniendo, self.fallo) = (Some(ruta.into()), None);
        let _ = self.pedir.send(Pedido::Poner(v));
    }

    /// En la pantalla elegida, o en todas.
    fn mover(&mut self, s: Suyo) {
        self.vivo = Vivo::cargar();
        let clave = self.en.and_then(|i| self.puestas.get(i)).map(|p| p.clave.clone());
        self.vivo.cambiar(clave.as_deref(), s);
        self.vivo.poner();
    }

    /// De dónde salen los que cambian solos: de lo que se está viendo.
    fn turnar(&mut self, cada: u32) {
        let carpeta = self.quiere().filter(|_| self.de != De::Vorz);
        Turno::poner(cada, carpeta, self.gama);
        self.turno = Turno::cargar();
    }

    fn quiere(&self) -> Option<PathBuf> {
        match self.de {
            De::Vorz => Some(carpeta_nuestra()),
            De::Imagenes => crate::win::carpeta_conocida(&FOLDERID_Pictures),
            De::Windows => Some(PathBuf::from(std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into())).join("Web")),
            De::Otra => self.carpeta.clone(),
        }
    }

    /// Cada cuánto cambian solos y cómo ocupan la pantalla. `de_ahora`: lo que se ve en «Imágenes».
    fn opciones(&mut self, ui: &mut egui::Ui, varias: bool, de_ahora: (Option<PathBuf>, usize)) {
        let mut cada = self.turno.cada;
        let sub = match &self.turno.carpeta {
            _ if cada == 0 => crate::di("Uno al azar cada vez").into(),
            Some(c) => crate::frase!("Salen de «{}»", crate::corto(&c.file_name().unwrap_or_default().to_string_lossy(), 26)),
            None => crate::di("Salen de los fondos de Vorz").into(),
        };
        fila(ui, crate::di("Cambiar solo"), &sub, |ui| {
            elegir_de(ui, &mut cada, &turno::CADA, 84.0);
        });
        ui.horizontal(|ui| {
            // Ha cambiado lo que se ve abajo: se puede pasar a eso.
            if self.turno.cada > 0 && (&self.turno.carpeta, self.turno.gama) != (&de_ahora.0, de_ahora.1) && de_ahora.0.as_ref().is_none_or(|c| c.is_dir()) && crate::pildora(ui, crate::di("Usar los de «Imágenes»"), None).clicked() {
                self.turnar(self.turno.cada);
            }
        });
        if cada != self.turno.cada {
            self.turnar(cada);
        }
        fila(ui, crate::di("Ajuste"), crate::di("Cómo ocupa la pantalla"), |ui| {
            let mut a = self.ajuste;
            let mut v = vec![(DWPOS_FILL.0, crate::di("Rellenar")), (DWPOS_FIT.0, crate::di("Ajustar")), (DWPOS_CENTER.0, crate::di("Centrar")), (DWPOS_TILE.0, crate::di("Mosaico"))];
            if varias {
                v.push((DWPOS_SPAN.0, crate::di("Extender")));
            }
            if elegir_de(ui, &mut a, &v, if varias { 76.0 } else { 86.0 }) {
                self.ajuste = a;
                let _ = self.pedir.send(Pedido::Ajuste(a));
            }
        });
        fila(ui, crate::di("Figura del fondo"), crate::di("Lo que queda delante de los widgets que van por detrás"), |ui| {
            if crate::configuracion::boton(ui, crate::di("Corregir con un pincel"), false) {
                let clave = self.en.and_then(|i| self.puestas.get(i)).map(|p| p.clave.as_str()).unwrap_or_default();
                crate::modo::abrir_pincel(pantallas::todas().iter().position(|p| p.clave == clave).unwrap_or(0));
            }
        });
    }

    fn movimiento(&mut self, ui: &mut egui::Ui) {
        let clave = self.en.and_then(|i| self.puestas.get(i)).map(|p| p.clave.clone());
        // En todas, pero cada una con lo suyo: no se marca ninguno.
        let mezcla = clave.is_none() && !self.vivo.pantallas.is_empty();
        let ya = self.vivo.en(clave.as_deref().unwrap_or_default());
        let sub = match ya.video.as_ref().filter(|_| ya.efecto == Efecto::Video && !mezcla) {
            _ if mezcla => crate::di("Cada pantalla tiene el suyo. Aquí se pone el mismo en todas").into(),
            None if ya.efecto == Efecto::Cancion => crate::di("La palabra que se canta, en grande. La letra se busca en lrclib.net").into(),
            Some(v) => crate::corto(&Path::new(v).file_name().unwrap_or_default().to_string_lossy(), 40),
            None => crate::di("Lo mueve la tarjeta gráfica, y se para cuando las ventanas lo tapan").into(),
        };
        fila(ui, crate::di("Fondo con movimiento"), &sub, |_| {});
        let mut elegido = None;
        let video = ya.video.clone().filter(|_| !mezcla).and_then(|v| self.mini(&v));
        let quieta = self.puestas.first().map(|p| p.ruta.clone()).filter(|r| !r.is_empty()).and_then(|r| self.mini(&r));
        for f in Efecto::TODOS.chunks(POR_FILA) {
            ui.horizontal(|ui| {
                for (e, t) in f {
                    let (r, resp) = ui.allocate_exact_size(vec2(CASILLA.0, 84.0), Sense::click());
                    let puesto = !mezcla && ya.efecto == *e;
                    let imagen = match e {
                        Efecto::Video => &video,
                        Efecto::Nada => &quieta,
                        _ => &None,
                    };
                    match imagen {
                        Some(v) => pintar(ui, r, v, 14),
                        None => muestra(&ui.painter().with_clip_rect(r.intersect(ui.clip_rect())), r, *e),
                    }
                    ui.painter().rect_filled(Rect::from_min_max(egui::pos2(r.left(), r.bottom() - 26.0), r.max), CornerRadius { sw: 14, se: 14, ..Default::default() }, Color32::from_black_alpha(130));
                    ui.painter().text(egui::pos2(r.left() + 11.0, r.bottom() - 13.0), Align2::LEFT_CENTER, crate::di(t), fuerte(12.5), Color32::WHITE);
                    if puesto || resp.hovered() {
                        ui.painter().rect_stroke(r, CornerRadius::same(14), Stroke::new(2.5f32, if puesto { acento() } else { tinta() }), StrokeKind::Inside);
                    }
                    // Antes de ponerlo se sabe a dónde se pregunta.
                    let resp = if *e == Efecto::Cancion { resp.on_hover_text(crate::di("La letra se busca en lrclib.net")) } else { resp };
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        elegido = Some(*e);
                    }
                }
            });
        }
        match elegido {
            Some(Efecto::Video) => {
                let (dar, ctx, v) = (self.contesta.clone(), ui.ctx().clone(), crate::configuracion::ventana());
                std::thread::spawn(move || {
                    if let Some(c) = archivos::elegir(archivos::Que::Video, v) {
                        let _ = dar.send(Llega::Video(c));
                        ctx.request_repaint();
                    }
                });
            }
            Some(e) if mezcla || e != ya.efecto => self.mover(Suyo { efecto: e, video: None }),
            _ => {}
        }
        ui.add_space(4.0);
        if self.vivo.en(clave.as_deref().unwrap_or_default()).efecto == Efecto::Cancion {
            let mut b = self.vivo.de_la_barra;
            fila(ui, crate::di("Colores de la letra"), crate::di("El degradado que va detrás"), |ui| {
                if elegir_de(ui, &mut b, &[(false, crate::di("De la portada")), (true, crate::di("De la barra"))], 118.0) {
                    self.vivo = Vivo { de_la_barra: b, ..Vivo::cargar() };
                    self.vivo.poner();
                }
            });
        }
    }

    /// Lo que ha contestado el hilo. Dice qué carpeta hay que recordar, si se ha elegido otra.
    fn recibir(&mut self, ctx: &Context) -> Option<String> {
        let mut recordar = None;
        while let Ok(l) = self.llega.try_recv() {
            match l {
                Llega::Estado(p, a) => {
                    (self.puestas, self.ajuste, self.poniendo) = (p, a, None);
                    self.en = self.en.filter(|e| *e < self.puestas.len());
                    self.sola = quien_lo_cambia();
                }
                Llega::Lista(c, v) if self.leida.as_ref() == Some(&c) => self.lista = v,
                Llega::Lista(..) => {}
                Llega::Mini(r, i) => {
                    let t = i.map(|i| crate::textura(ctx, &r, LADO, &i));
                    self.minis.insert(r, t);
                }
                Llega::Elegida(c) => {
                    recordar = Some(c.to_string_lossy().into_owned());
                    (self.carpeta, self.de) = (Some(c), De::Otra);
                }
                Llega::Video(v) => self.mover(Suyo { efecto: Efecto::Video, video: Some(v.to_string_lossy().into_owned()) }),
                Llega::Mal(t) => (self.fallo, self.poniendo) = (Some(t), None),
            }
        }
        recordar
    }

    /// Los que salen en el lanzador: los nuestros y los de la carpeta elegida o la de imágenes, con ese nombre.
    pub fn galeria(&mut self, ctx: &Context, busca: &str) -> usize {
        self.recibir(ctx);
        if self.leida.is_none() {
            let c = self.carpeta.clone().or_else(|| crate::win::carpeta_conocida(&FOLDERID_Pictures)).unwrap_or_default();
            self.leida = Some(c.clone());
            let _ = self.pedir.send(Pedido::Carpeta(c, self.carpeta.is_some()));
        }
        // Pocas miniaturas a la vez: las que ya no salen se sueltan.
        if self.minis.len() > 2 * GUARDADAS {
            self.minis.retain(|_, t| t.is_none());
        }
        self.salen = nuestros(colores_de(self.gama)).into_iter().chain(self.lista.iter().cloned()).filter(|r| busca.is_empty() || crate::buscador::llano(&nombre(r)).contains(busca)).collect();
        self.salen.len()
    }

    /// Una casilla de la galería.
    pub fn casilla(&mut self, ui: &egui::Ui, r: Rect, i: usize, marcada: bool) {
        let Some(ruta) = self.salen.get(i).cloned() else { return };
        ui.painter().rect_filled(r, CornerRadius::same(14), capa(1));
        if let Some(t) = self.mini(&ruta) {
            pintar(ui, r, &t, 12);
        }
        let puesta = self.puestas.iter().any(|p| es_el_puesto(&ruta, &p.ruta));
        let esta = self.poniendo.as_ref() == Some(&ruta);
        if esta || marcada {
            // El nombre, solo en la marcada: en las demás taparía el dibujo.
            ui.painter().rect_filled(Rect::from_min_max(egui::pos2(r.left(), r.bottom() - 24.0), r.max), CornerRadius { sw: 12, se: 12, ..Default::default() }, Color32::from_black_alpha(150));
            let t = if esta { crate::di("Poniendo…").into() } else { nombre(&ruta) };
            let g = crate::tablero::recortado(ui, &t, 12.0, Color32::WHITE, r.width() - 14.0);
            ui.painter().galley(egui::pos2(r.left() + 8.0, r.bottom() - 12.0 - g.size().y / 2.0), g, Color32::WHITE);
        }
        if marcada || puesta {
            ui.painter().rect_stroke(r, CornerRadius::same(14), Stroke::new(2.5f32, if marcada { acento() } else { tinta_suave() }), StrokeKind::Inside);
        }
    }

    /// Lo pone en todas las pantallas.
    pub fn elegir(&mut self, i: usize) {
        if let Some(r) = self.salen.get(i).cloned().filter(|_| self.poniendo.is_none()) {
            self.poner(&r);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<String> {
        let recordar = self.recibir(ui.ctx());

        let varias = self.puestas.len() > 1;
        let puestas = self.puestas.clone();
        let (mut otro, mut volver, se_puede) = (false, false, self.antes.is_some());
        let mut botones = |ui: &mut egui::Ui| {
            otro |= crate::pildora(ui, crate::di("Siguiente fondo"), None).on_hover_text(crate::di("Otro de los que se ven abajo")).clicked();
            volver |= se_puede && crate::pildora(ui, crate::di("Volver al que tenías"), None).clicked();
        };
        if varias {
            ui.horizontal(&mut botones);
        }
        ui.horizontal(|ui| {
            let n = puestas.len().max(1) as f32;
            let ancho = ((552.0 - 12.0 * (n - 1.0)) / n).min(262.0);
            for (i, p) in puestas.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(vec2(ancho, ancho * 0.5625 + 30.0), Sense::click());
                let m = Rect::from_min_size(r.min, vec2(ancho, ancho * 0.5625));
                ui.painter().rect_filled(m, CornerRadius::same(14), capa(2));
                if !p.ruta.is_empty() {
                    if let Some(t) = self.mini(&p.ruta) {
                        pintar(ui, m, &t, 14);
                    }
                }
                let elegida = self.en.is_none_or(|e| e == i);
                if varias && (elegida || resp.hovered()) {
                    ui.painter().rect_stroke(m, CornerRadius::same(14), Stroke::new(2.5f32, if elegida { acento() } else { capa(3) }), StrokeKind::Inside);
                }
                let t = if varias { p.nombre.as_str() } else { crate::di("Lo que tienes puesto") };
                ui.painter().text(m.center_bottom() + vec2(0.0, 16.0), Align2::CENTER_CENTER, t, fuerte(12.5), if elegida { tinta() } else { tinta_suave() });
                if varias && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.en = Some(i);
                }
            }
            if !varias {
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    botones(ui);
                });
            }
        });
        if varias {
            fila(ui, crate::di("Dónde se pone"), crate::di("Pulsa arriba una pantalla para cambiar solo esa"), |ui| {
                if opcion(ui, crate::di("En todas"), 96.0, self.en.is_none()) {
                    self.en = None;
                }
            });
        }
        if volver {
            if let Some(v) = self.antes.take().filter(|v| !v.is_empty()) {
                let _ = self.pedir.send(Pedido::Poner(v));
            }
        }
        let de_ahora = (self.quiere().filter(|_| self.de != De::Vorz), self.gama);
        if otro && self.poniendo.is_none() {
            self.recordar_antes();
            self.poniendo = Some(String::new());
            let _ = self.pedir.send(Pedido::Otro(de_ahora.0.clone(), self.gama));
        }
        // Buscando una opción se llega a donde está.
        if let Some(t) = crate::configuracion::lo_buscado(ui.ctx()) {
            self.parte = match t.as_str() {
                "Fondo con movimiento" | "Colores de la letra" => Parte::Movimiento,
                "Ajuste" | "Cambiar solo" | "Figura del fondo" => Parte::Opciones,
                "Imágenes" | "Fondos de Vorz" => Parte::Imagenes,
                _ => self.parte,
            };
        }
        elegir_de(ui, &mut self.parte, &[(Parte::Imagenes, crate::di("Elegir imagen")), (Parte::Movimiento, crate::di("Con movimiento")), (Parte::Opciones, crate::di("Cambio y ajuste"))], 182.0);
        ui.add_space(2.0);
        if let Some(t) = &self.fallo {
            ui.label(egui::RichText::new(t).size(12.5).color(tinta()));
        }
        match self.parte {
            Parte::Imagenes => {}
            Parte::Movimiento => {
                self.movimiento(ui);
                return recordar;
            }
            Parte::Opciones => {
                self.opciones(ui, varias, de_ahora);
                return recordar;
            }
        }
        let sub = match self.carpeta.as_ref().filter(|_| self.de == De::Otra) {
            Some(c) => crate::corto(&c.to_string_lossy(), 34),
            None if self.de == De::Vorz => crate::di("Hechas para el escritorio").into(),
            None => crate::di("También las carpetas de dentro").into(),
        };
        let mut preguntar = false;
        fila(ui, crate::di("Imágenes"), &sub, |ui| {
            let mut de = self.de;
            if elegir_de(ui, &mut de, &[(De::Vorz, crate::di("De Vorz")), (De::Imagenes, crate::di("Tus imágenes")), (De::Windows, crate::di("De Windows")), (De::Otra, crate::di("Una carpeta"))], 92.0) {
                preguntar = de == De::Otra && self.carpeta.is_none();
                if !preguntar {
                    self.de = de;
                }
            }
        });
        if self.de == De::Vorz {
            fila(ui, crate::di("Fondos de Vorz"), crate::di("Al tamaño justo de cada pantalla"), |_| {});
            let antes = self.gama;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (i, (t, _)) in GAMAS.iter().enumerate() {
                    let t = crate::di(t);
                    let ancho = ui.painter().layout_no_wrap(t.into(), fuerte(12.5), tinta()).size().x + 24.0;
                    if opcion(ui, t, ancho, self.gama == i) {
                        self.gama = i;
                    }
                }
            });
            ui.add_space(4.0);
            if self.gama != antes {
                self.minis.retain(|r, _| !r.starts_with(NUESTRO));
            }
        }
        if self.de == De::Otra && crate::pildora(ui, crate::di("Elegir otra carpeta"), None).clicked() {
            preguntar = true;
        }
        if preguntar {
            let (dar, ctx) = (self.contesta.clone(), ui.ctx().clone());
            let de = self.carpeta.clone().or_else(|| crate::win::carpeta_conocida(&FOLDERID_Pictures)).unwrap_or_default();
            let v = crate::configuracion::ventana();
            std::thread::spawn(move || {
                if let Some(c) = archivos::elegir(archivos::Que::Carpeta(de), v) {
                    let _ = dar.send(Llega::Elegida(c));
                    ctx.request_repaint();
                }
            });
        }

        let quiere = self.quiere();
        let primera = self.leida.is_none();
        if quiere != self.leida {
            (self.leida, self.lista) = (quiere.clone(), vec![]);
            self.minis.retain(|r, _| puestas.iter().any(|p| p.ruta == *r));
            if let Some(c) = quiere.filter(|_| self.de != De::Vorz) {
                let _ = self.pedir.send(Pedido::Carpeta(c, self.de == De::Otra));
            }
        }
        if self.de == De::Vorz {
            let v = nuestros(colores_de(self.gama));
            if v != self.lista {
                self.lista = v;
            }
        }
        if let Some(q) = self.sola {
            ui.label(egui::RichText::new(crate::frase!("Ahora lo cambia solo {q}. Al elegir una imagen, deja de hacerlo.")).size(12.5).color(tinta_suave()));
        }
        if self.lista.is_empty() {
            if !primera {
                ui.label(egui::RichText::new(crate::di("Aquí no hay imágenes que sirvan de fondo.")).size(13.0).color(tinta_suave()));
            }
            return recordar;
        }
        let mut pulsada = None;
        let mut vistas = vec![];
        let lista = std::mem::take(&mut self.lista);
        for f in lista.chunks(POR_FILA) {
            ui.horizontal(|ui| {
                for ruta in f {
                    let (r, resp) = ui.allocate_exact_size(vec2(CASILLA.0, CASILLA.1), Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    vistas.push(ruta.clone());
                    ui.painter().rect_filled(r, CornerRadius::same(14), capa(1));
                    if let Some(t) = self.mini(ruta) {
                        pintar(ui, r, &t, 12);
                    }
                    let puesta = puestas.iter().enumerate().any(|(i, p)| self.en.is_none_or(|e| e == i) && es_el_puesto(ruta, &p.ruta));
                    let esta = self.poniendo.as_ref() == Some(ruta);
                    if puesta || esta || resp.hovered() {
                        ui.painter().rect_stroke(r, CornerRadius::same(14), Stroke::new(2.5f32, if puesta || esta { acento() } else { tinta() }), StrokeKind::Inside);
                    }
                    if esta {
                        ui.painter().rect_filled(r, CornerRadius::same(14), Color32::from_black_alpha(120));
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, crate::di("Poniendo…"), FontId::proportional(12.0), Color32::WHITE);
                    }
                    if resp.on_hover_text(nombre(ruta)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !puesta {
                        pulsada = Some(ruta.clone());
                    }
                }
            });
        }
        self.lista = lista;
        if self.minis.len() > GUARDADAS + vistas.len() {
            self.minis.retain(|r, t| t.is_none() || vistas.contains(r) || puestas.iter().any(|p| p.ruta == *r));
        }
        if let Some(r) = pulsada.filter(|_| self.poniendo.is_none()) {
            self.poner(&r);
        }
        recordar
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_nuestros_van_por_su_nombre() {
        let n = |r: &str| de_vorz(r);
        assert_eq!(n(r"C:\x\fondos\lago-1920x1080.jpg").as_deref(), Some("lago"));
        let noche = n(r"C:\x\fondos\lago-060b1e-14265c-3d5fc4-8fb1f2-eef4ff-1920x1080.jpg").unwrap();
        assert_eq!((noche.as_str(), el_de_vorz(&noche).as_deref()), ("lago:060b1e-14265c-3d5fc4-8fb1f2-eef4ff", Some("vorz:lago:060b1e-14265c-3d5fc4-8fb1f2-eef4ff")));
        assert_eq!((n("vorz:zorro").as_deref(), n(r"C:\x\fotos\lago-1920x1080.jpg"), n(r"C:\x\fondos\plantilla_0a.jpg"), n("")), (Some("zorro"), None, None, None));
        // Lo que se guardó para todas vale con las pantallas que haya.
        let par = |a: &str, b: &str| (a.to_string(), b.to_string());
        let hay = [par("1", r"C:\x\fondos\lago-1920x1080.jpg"), par("2", r"C:\x\fondos\lago-2560x1440.jpg")];
        assert!(son(&[par(TODAS, "vorz:lago")], &hay) && son(&hay, &hay) && !son(&[par(TODAS, "vorz:zorro")], &hay) && !son(&hay[..1], &hay));
    }

    #[test]
    fn se_sabe_que_ilustracion_hay_puesta() {
        let p = |f: &str, t| dibujo_de(f, t).map(|p| p.clave);
        let noche = dibujo_de(r"C:\x\fondos\lago-060b1e-14265c-3d5fc4-8fb1f2-eef4ff-1920x1080.jpg", (1920, 1080)).unwrap();
        assert!(noche.clave == "lago" && noche.silueta().is_some());
        assert_eq!(p(r"C:\x\Fondos\lago-1920x1080.jpg", (1920, 1080)), Some("lago"));
        // De otro tamaño, de otra carpeta, o uno que ya no existe.
        assert_eq!(p(r"C:\x\fondos\lago-1920x1080.jpg", (2560, 1440)), None);
        assert_eq!(p(r"C:\x\fotos\lago-1920x1080.jpg", (1920, 1080)), None);
        assert_eq!((p(r"C:\x\fondos\cumbres-1920x1080.jpg", (1920, 1080)), p("", (1, 1)), p("lago", (1, 1))), (None, None, None));
    }

    #[test]
    fn la_silueta_cae_donde_la_figura() {
        let p = paisajes::TODOS.iter().find(|p| p.clave == "globo").unwrap();
        let s = p.silueta().unwrap();
        for t in [(1920, 1080), (2560, 1440), (1080, 1920), (3440, 1440)] {
            let toda = s.trozo(t, (0, 0), t).unwrap();
            // Donde la silueta es blanca hay globo, que es más claro o más rojizo que el cielo de su misma altura.
            let px = p.dibujar(t.0 as u32, t.1 as u32, &p.suyos, true);
            let n = (0..toda.len()).filter(|i| toda[*i] > 250).collect::<Vec<_>>();
            let otro = |i: usize| (0..3).map(|k| px[i * 3 + k].abs_diff(px[(i / t.0 as usize * t.0 as usize + 3) * 3 + k])).max().unwrap() > 12;
            assert!(!n.is_empty() && n.iter().filter(|i| otro(**i)).count() * 10 > n.len() * 9, "{t:?} {}", n.len());
            // Un trozo es igual que esa parte de la entera, también si se sale por un lado.
            let (x, y) = ((n[0] % t.0 as usize) as i32, (n[0] / t.0 as usize) as i32);
            let q = s.trozo(t, (x - 20, y), (40, 30)).unwrap();
            assert_eq!(q[20], toda[n[0]]);
            assert!(s.trozo(t, (-30, y), (60, 10)).is_none());
        }
        // El mejor sitio no pisa los iconos si puede; si lo llenan todo, los pisa.
        let ave = paisajes::TODOS.iter().find(|p| p.clave == "ave").unwrap().silueta().unwrap();
        let en = |v: &[(i32, i32, i32, i32)]| ave.mejor_sitio((1920, 1080), (0, 0, 1920, 1019), (969, 275), 15, v).unwrap();
        let columnas = [(0, 0, 360, 1019)];
        assert!(en(&[]).0 < 360 && en(&columnas).0 >= 360);
        assert_eq!(en(&[(0, 0, 1920, 1080)]), en(&[]));
        assert!(paisajes::TODOS.iter().filter(|p| p.silueta().is_some()).count() == 19);
    }

    #[test]
    fn solo_salen_imagenes_y_las_nuevas_delante() {
        let d = std::env::temp_dir().join(format!("vorz-fondos-{}", std::process::id()));
        std::fs::create_dir_all(d.join("dentro")).unwrap();
        let grande = vec![0u8; MINIMO as usize];
        for (n, b) in [("a.JPG", &grande[..]), ("b.txt", &grande), ("icono.png", &[0u8; 9]), ("dentro/c.png", &grande)] {
            std::fs::write(d.join(n), b).unwrap();
        }
        let viejo = std::fs::File::options().write(true).open(d.join("a.JPG")).unwrap();
        viejo.set_modified(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(9)).unwrap();
        drop(viejo);
        let n = |p| leer(&d, p).iter().map(|r| Path::new(r).file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!(n(false), ["c.png", "a.JPG"]);
        assert!(n(true).contains(&"icono.png".to_string()) && n(true).len() == 3);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn los_nuestros_se_dibujan_y_se_reconocen() {
        let v = nuestros(None);
        assert_eq!(v.len(), paisajes::TODOS.len());
        let con = nuestros(Some([1, 2, 3, 4, 0xffffff]));
        assert_eq!(cual(&con[0]).unwrap().1, [1, 2, 3, 4, 0xffffff]);
        assert!(colores_de(0).is_none() && (1..GAMAS.len()).all(|g| colores_de(g).is_some()) && colores_de(99).is_none());
        assert!(cual("vorz:nada").is_none() && cual(r"C:\foto.jpg").is_none());
        for (a, b) in v.iter().zip(&con) {
            let (p, c) = cual(a).unwrap();
            assert_eq!(c, p.suyos);
            let px = p.dibujar(64, 36, &c, true);
            assert_eq!(px.len(), 64 * 36 * 3);
            // Un dibujo de verdad: ni liso ni todo negro.
            let (min, max) = (px.iter().min().unwrap(), px.iter().max().unwrap());
            assert!(max - min > 60, "{} {min} {max}", p.nombre);
            assert_ne!(px, cual(b).unwrap().0.dibujar(64, 36, &cual(b).unwrap().1, true));
            let f = |r: &str| carpeta_nuestra().join(archivo(r) + "1920x1080.jpg").to_string_lossy().into_owned();
            assert!(es_el_puesto(a, &f(a)) && es_el_puesto(b, &f(b)) && !es_el_puesto(a, &f(b)) && !es_el_puesto(b, &f(a)));
        }
    }

    /// Cada uno de los nuestros en la gama `GAMA`, en `DONDE`, y lo que se tarda.
    #[test]
    #[ignore]
    fn los_nuestros_en_fotos() {
        let g: usize = std::env::var("GAMA").ok().and_then(|g| g.parse().ok()).unwrap_or(0);
        let d = std::path::PathBuf::from(std::env::var("DONDE").unwrap());
        for (i, r) in nuestros(colores_de(g)).iter().enumerate() {
            let (p, c) = cual(r).unwrap();
            let ya = std::time::Instant::now();
            let px = p.dibujar(1920, 1080, &c, true);
            let grande = ya.elapsed();
            let ya = std::time::Instant::now();
            p.dibujar(LADO as u32, LADO as u32 * 9 / 16, &c, true);
            println!("{:12} grande {:4} ms, pequeño {:4} ms", p.nombre, grande.as_millis(), ya.elapsed().as_millis());
            image::RgbImage::from_raw(1920, 1080, px).unwrap().save(d.join(format!("n{g}-{i:02}.jpg"))).unwrap();
        }
        // De pie también se llena, sin deformarse.
        let (p, c) = cual(&nuestros(None)[2]).unwrap();
        image::RgbImage::from_raw(540, 960, p.dibujar(540, 960, &c, true)).unwrap().save(d.join("n-de-pie.jpg")).unwrap();
    }

    /// La página en cada una de sus partes, y con dos pantallas, en `DONDE`. No cambia nada.
    #[test]
    #[ignore]
    fn la_pagina_en_fotos() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        let mut t = eframe::Taller::default();
        crate::poner_estilo(&t.ctx);
        crate::colores(&t.ctx);
        let mut f = Fondos::nuevo(&t.ctx, "");
        let quieto = f.vivo.clone();
        for (n, parte, dos) in [("imagenes", Parte::Imagenes, false), ("movimiento", Parte::Movimiento, false), ("opciones", Parte::Opciones, false), ("dos", Parte::Movimiento, true)] {
            f.parte = parte;
            f.vivo = quieto.clone();
            let mut l = eframe::Lamina::nueva(0, 1).unwrap();
            for i in 0..40 {
                if dos && f.puestas.len() == 1 {
                    let p = Puesta { clave: "otra".into(), nombre: "De arriba".into(), ruta: String::new(), id: "b".into() };
                    f.puestas.push(p);
                    f.vivo.efecto = Efecto::Cancion;
                    f.vivo.pantallas.insert("otra".into(), Suyo { efecto: Efecto::Nieve, video: None });
                }
                let events = if i > 30 && n == "imagenes" { vec![egui::Event::PointerMoved(egui::pos2(300.0, 500.0)), egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, -60.0), modifiers: Default::default() }] } else { vec![] };
                t.dibujar(&mut l, (0, 0), (600, 700), egui::RawInput { events, ..Default::default() }, |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(capa(0)).inner_margin(egui::Margin::symmetric(24, 20))).show(ctx, |ui| {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                            f.ui(ui);
                        });
                    });
                });
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            crate::foto(&l, &format!("fon-{n}"));
        }
    }

    /// Las pantallas de este equipo y lo que tienen puesto, sin cambiar nada.
    #[test]
    #[ignore]
    fn lo_que_hay_puesto() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).unwrap();
            let e = estado(&d);
            println!("{} pantallas, con imagen: {}, ajuste {:?}, sola {:?}", e.len(), e.iter().filter(|p| !p.ruta.is_empty()).count(), d.GetPosition(), quien_lo_cambia());
            // Si lo cambia Windows solo, ponerlo a mano se lo quitaría.
            if quien_lo_cambia().is_some() {
                return;
            }
            // Poner la misma que ya hay no se nota y prueba el camino entero.
            for p in e.iter().filter(|p| !p.ruta.is_empty()) {
                println!("poner la misma: {:?}", d.SetWallpaper(&HSTRING::from(&p.id), &HSTRING::from(&p.ruta)));
            }
            assert_eq!(e, estado(&d));
        }
    }
}
