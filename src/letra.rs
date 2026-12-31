//! La letra de lo que suena, con sus tiempos. Se busca en LRCLIB y en Unison, que son de comunidades abiertas y no piden
//! cuenta, y solo si hay un widget que la enseñe. Lo encontrado se guarda para no volver a pedirlo.

use crate::buscador::llano;
use crate::tablero::{codificar, Musica};
use crate::unison;
use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Foundation::Uri;
use windows::Web::Http::{HttpClient, HttpMethod, HttpRequestMessage};

/// Dónde se busca.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Donde {
    #[default]
    Los2,
    Lrclib,
    Unison,
}

impl Donde {
    pub const TODOS: [(Donde, &str); 3] = [(Donde::Los2, "Los dos"), (Donde::Lrclib, "LRCLIB"), (Donde::Unison, "Unison")];
}

static DONDE: AtomicU8 = AtomicU8::new(0);

/// Lo que se ha elegido, al leer la lista de widgets.
pub fn buscar_en(d: Donde) {
    DONDE.store(d as u8, Ordering::Relaxed);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Linea {
    pub t: f64,
    pub texto: String,
    /// Cuándo empieza cada palabra (segundo, letra en la que empieza), si la letra lo trae.
    pub palabras: Vec<(f64, usize)>,
}

#[derive(Clone, Default)]
pub enum Letra {
    #[default]
    Buscando,
    Hay(Arc<Vec<Linea>>),
    Instrumental,
    NoHay,
    SinRed,
}

/// Lo que se ha encontrado para una canción, y de qué grabación es.
#[derive(Clone, Default)]
struct Encontrado {
    clave: String,
    letra: Letra,
    dura: f64,
    album: String,
}

/// La clave de la canción y lo que ha dicho Unison.
type DeUnison = (String, Letra, Option<unison::Credito>);

pub struct Buscador {
    hallado: Arc<Mutex<Encontrado>>,
    en_unison: Arc<Mutex<DeUnison>>,
    /// La última canción, desde cuándo suena, y si ya se ha preguntado por ella a Unison.
    suena: (String, Instant, bool),
    /// Si las dos letras van a la par, para no compararlas cada vez.
    a_la_par: (usize, usize, bool),
    /// La última canción pedida, cuándo, y si ya se ha buscado otra grabación.
    pedida: (String, Instant, bool),
    sin_letra: Arc<Mutex<HashSet<String>>>,
    /// Donde no se pueden pulsar los enlaces que pide Unison, no se usa.
    sin_unison: bool,
}

impl Default for Buscador {
    fn default() -> Self {
        Self { hallado: Default::default(), en_unison: Default::default(), suena: (String::new(), Instant::now(), false), a_la_par: (0, 0, false), pedida: (String::new(), Instant::now(), false), sin_letra: Default::default(), sin_unison: false }
    }
}

const ASIENTA: Duration = Duration::from_millis(1500);

fn tomar<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Buscador {
    pub fn sin_unison() -> Self {
        Self { sin_unison: true, ..Default::default() }
    }

    /// Lo que se sabe de la letra de esta canción. Si aún no se ha pedido, la pide, y avisa cuando llega.
    pub fn de(&mut self, ctx: &egui::Context, m: &Musica) -> Letra {
        #[cfg(test)]
        if std::env::var_os("CANCION").is_some() {
            let mut v = pruebas::inventada();
            // Con `CREDITO`, se acaba en el segundo 116 y dice de quién es.
            if let Ok(c) = std::env::var("CREDITO") {
                v.truncate(30);
                unison::acreditar(Some(unison::Credito { nombre: c, letra: "https://x".into(), persona: Some("https://y".into()) }));
            }
            return Letra::Hay(Arc::new(v));
        }
        if no_es_cancion(m) {
            return Letra::NoHay;
        }
        let clave = m.clave();
        if self.suena.0 != clave {
            self.suena = (clave.clone(), Instant::now(), false);
        }
        let donde = if self.sin_unison { Donde::Lrclib as u8 } else { DONDE.load(Ordering::Relaxed) };
        let una = if donde == Donde::Unison as u8 { Letra::NoHay } else { self.la_de_lrclib(ctx, m, &clave) };
        let otra = if donde == Donde::Lrclib as u8 || matches!(&una, Letra::Hay(v) if unison::con_palabras(v)) { (Letra::NoHay, None) } else { self.la_de_unison(ctx, m, &clave) };
        let (letra, credito) = match (una, otra) {
            // Con el tiempo de cada palabra es mejor, si es la misma grabación.
            (Letra::Hay(a), (Letra::Hay(b), c)) if unison::con_palabras(&b) && self.van_a_la_par(&a, &b) => (Letra::Hay(b), c),
            (Letra::Hay(a), _) => (Letra::Hay(a), None),
            (Letra::Buscando, _) | (_, (Letra::Buscando, _)) => (Letra::Buscando, None),
            (_, (Letra::Hay(b), c)) => (Letra::Hay(b), c),
            (a, _) => (a, None),
        };
        unison::acreditar(credito);
        letra
    }

    fn van_a_la_par(&mut self, a: &Arc<Vec<Linea>>, b: &Arc<Vec<Linea>>) -> bool {
        let q = (Arc::as_ptr(a) as usize, Arc::as_ptr(b) as usize);
        if (self.a_la_par.0, self.a_la_par.1) != q {
            self.a_la_par = (q.0, q.1, unison::cuadran(a, b));
        }
        self.a_la_par.2
    }

    fn la_de_unison(&mut self, ctx: &egui::Context, m: &Musica, clave: &str) -> (Letra, Option<unison::Credito>) {
        {
            let e = tomar(&self.en_unison);
            if e.0 == clave {
                return (e.1.clone(), e.2.clone());
            }
        }
        let hace = self.suena.1.elapsed();
        // Hasta entonces la duración aún puede ser la de la canción anterior, y sin ella no se sabe si es la misma.
        if !self.suena.2 && hace >= ASIENTA && m.dura >= 1.0 {
            self.suena.2 = true;
            let (en, ctx, m) = (self.en_unison.clone(), ctx.clone(), m.clone());
            let _ = std::thread::Builder::new().name("unison".into()).spawn(move || {
                crate::win::iniciar_com_libre();
                let clave = m.clave();
                let r = unison::buscar(&m, &archivo(&format!("{clave}\u{2}unison")));
                let c = r.as_ref().ok().and_then(|r| r.as_ref()).map(|r| r.1.clone());
                ordenar();
                *tomar(&en) = (clave, unison::letra(&r), c);
                crate::despertar(&ctx);
            });
        }
        // Nunca se queda buscando para siempre.
        (if hace.as_secs() < 15 { Letra::Buscando } else { Letra::NoHay }, None)
    }

    fn la_de_lrclib(&mut self, ctx: &egui::Context, m: &Musica, clave: &str) -> Letra {
        if tomar(&self.sin_letra).contains(clave) {
            return Letra::NoHay;
        }
        let clave = clave.to_string();
        let e = tomar(&self.hallado).clone();
        let hace = self.pedida.1.elapsed();
        if self.pedida.0 != clave {
            self.pedida = (clave, Instant::now(), false);
            self.pedir(ctx, m, false);
            return Letra::Buscando;
        }
        if e.clave != clave {
            // Nunca se queda buscando para siempre.
            if hace.as_secs() >= 40 {
                self.pedida.1 = Instant::now();
                self.pedir(ctx, m, false);
            }
            return Letra::Buscando;
        }
        if matches!(e.letra, Letra::SinRed) && hace.as_secs() >= 20 {
            self.pedida.1 = Instant::now();
            self.pedir(ctx, m, false);
        }
        // Recién cambiada la canción, la duración aún puede ser la de la anterior: se espera un momento.
        if matches!(e.letra, Letra::Hay(_)) && otra_version(m.dura, &m.album, e.dura, &e.album) {
            if hace.as_millis() > 1500 && !std::mem::replace(&mut self.pedida.2, true) {
                self.pedir(ctx, m, true);
            }
            return if self.pedida.2 { Letra::NoHay } else { Letra::Buscando };
        }
        e.letra
    }

    fn pedir(&self, ctx: &egui::Context, m: &Musica, por_duracion: bool) {
        let (hallado, sin, ctx, m) = (self.hallado.clone(), self.sin_letra.clone(), ctx.clone(), m.clone());
        let _ = std::thread::Builder::new().name("letra".into()).spawn(move || {
            let desde = Instant::now();
            crate::win::iniciar_com_libre();
            let clave = m.clave();
            let archivo = if por_duracion { format!("{clave}\u{1}{}", m.dura.round()) } else { clave.clone() };
            let guardada = guardada(&archivo);
            let v = match guardada {
                Some(v) => Ok(Some(v)),
                None if por_duracion => Ok(buscar_por_duracion(&m)),
                None => buscar(&m),
            };
            let letra = match &v {
                Ok(Some(v)) => de_json(v).unwrap_or(Letra::NoHay),
                Ok(None) => Letra::NoHay,
                Err(()) => Letra::SinRed,
            };
            if let Ok(Some(v)) = &v {
                if !matches!(letra, Letra::NoHay) {
                    guardar(&archivo, v);
                }
            }
            if matches!(letra, Letra::NoHay) && !por_duracion {
                tomar(&sin).insert(clave.clone());
            }
            let v = v.ok().flatten().unwrap_or_default();
            let album = v["albumName"].as_str().unwrap_or("").to_string();
            *tomar(&hallado) = Encontrado { clave, letra, dura: v["duration"].as_f64().unwrap_or(0.0), album };
            crate::despertar(&ctx);
            // Para preguntar a Unison aunque falte mucho para la primera línea.
            if let Some(falta) = (ASIENTA + Duration::from_millis(100)).checked_sub(desde.elapsed()).filter(|_| !por_duracion) {
                std::thread::sleep(falta);
                crate::despertar(&ctx);
            }
        });
    }
}

// ---------------------------------------------------------------- qué canción es

pub fn primero(artista: &str) -> &str {
    artista.split([',', ';', '&']).next().unwrap_or("").trim()
}

fn no_es_cancion(m: &Musica) -> bool {
    let (t, a) = (m.titulo.trim().to_lowercase(), m.artista.trim().to_lowercase());
    a.is_empty() || ["advertisement", "anuncio", "publicidad"].contains(&t.as_str()) || (a == "spotify" && t == "spotify")
}

/// Quita del título lo que va entre paréntesis o detrás de un guion: «Canción (feat. Fulano)», «Canción - Remastered».
pub fn limpio(t: &str) -> String {
    let mut s = t.to_string();
    for (abre, cierra) in [('(', ')'), ('[', ']')] {
        while let (Some(a), Some(b)) = (s.find(abre), s.find(cierra)) {
            if b < a {
                break;
            }
            s.replace_range(a..b + cierra.len_utf8(), "");
        }
    }
    let s = s.split(" - ").next().unwrap_or("").trim().to_string();
    if s.is_empty() { t.trim().to_string() } else { s }
}

/// Palabras del añadido del título que dicen que es otra versión, con otros tiempos.
pub fn version(t: &str) -> Vec<&'static str> {
    const MARCAS: [&str; 18] = [
        "live", "vivo", "directo", "acoustic", "acústic", "acustic", "remix", "mix", "rmx", "slowed", "sped", "reverb", "demo", "instrumental", "karaoke",
        "unplugged", "taylor's", "cover",
    ];
    let (t, base) = (t.to_lowercase(), limpio(t).to_lowercase());
    let extra = t.replacen(&base, "", 1);
    MARCAS.into_iter().filter(|m| extra.split(|c: char| !c.is_alphanumeric() && c != '\'').any(|p| p.starts_with(m))).collect()
}

/// El mismo título y el mismo artista, aunque alguno lleve algo añadido.
pub fn misma_cancion(titulo: &str, artista: &str, v: &Value) -> bool {
    let solo = |t: &str| llano(t).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let de = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let (t, a) = (solo(&limpio(titulo)), solo(artista));
    let (st, sa) = (solo(&limpio(&de("trackName"))), solo(&de("artistName")));
    !t.is_empty() && t == st && a.chars().count().min(sa.chars().count()) >= 3 && (a.contains(&sa) || sa.contains(&a))
}

fn mismo_disco(a: &str, b: &str) -> bool {
    !a.trim().is_empty() && a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// Al mezclar una canción con la siguiente, algunos programas la acortan, pero nunca la alargan: si dura más que la de
/// la letra, no es la misma grabación.
fn otra_version(dura: f64, album: &str, suya: f64, su_album: &str) -> bool {
    let recorte = if mismo_disco(album, su_album) { (suya * 0.4).max(45.0) } else { 45.0 };
    dura >= 1.0 && suya >= 1.0 && (dura > suya + 4.0 || dura < suya - recorte)
}

// ---------------------------------------------------------------- buscarla

pub struct Respuesta {
    pub estado: i32,
    pub cuerpo: String,
    /// Para preguntar luego si ha cambiado.
    pub etiqueta: String,
}

/// 200, 304 (no ha cambiado desde esa etiqueta) o 404 (no la tienen). Lo demás es un fallo del servicio y se reintenta.
pub fn traer(u: &str, etiqueta: Option<&str>) -> Result<Respuesta, ()> {
    // Siempre el mismo: así la conexión queda abierta y la siguiente llega antes.
    static CLIENTE: OnceLock<Option<HttpClient>> = OnceLock::new();
    const YO: &str = concat!("barra-personalizador/", env!("CARGO_PKG_VERSION"), " (https://github.com/jArt352/barra-personalizador)");
    let c = CLIENTE
        .get_or_init(|| {
            let c = HttpClient::new().ok()?;
            let _ = c.DefaultRequestHeaders().and_then(|h| h.UserAgent()).and_then(|a| a.TryParseAdd(&HSTRING::from(YO)));
            Some(c)
        })
        .as_ref()
        .ok_or(())?;
    let ir = || {
        let q = HttpRequestMessage::Create(&HttpMethod::Get()?, &Uri::CreateUri(&HSTRING::from(u))?)?;
        if let Some(e) = etiqueta {
            q.Headers()?.TryAppendWithoutValidation(&HSTRING::from("If-None-Match"), &HSTRING::from(e))?;
        }
        let r = c.SendRequestAsync(&q)?.get()?;
        let estado = r.StatusCode()?.0;
        let cuerpo = if estado == 200 { r.Content()?.ReadAsStringAsync()?.get()?.to_string() } else { String::new() };
        let etiqueta = r.Headers()?.Lookup(&HSTRING::from("ETag")).map(|e| e.to_string()).unwrap_or_default();
        windows::core::Result::Ok(Respuesta { estado, cuerpo, etiqueta })
    };
    ir().ok().filter(|r| [200, 304, 404].contains(&r.estado)).ok_or(())
}

fn pedir(ruta: &str) -> Result<Option<Value>, ()> {
    let r = traer(&format!("https://lrclib.net/api/{ruta}"), None)?;
    Ok(if r.estado == 200 { serde_json::from_str(&r.cuerpo).ok() } else { None })
}

/// Las líneas de LRCLIB, para compararlas.
#[cfg(test)]
pub fn de_lrclib(m: &Musica) -> Option<Arc<Vec<Linea>>> {
    match de_json(&buscar_por_duracion(m)?)? {
        Letra::Hay(v) => Some(v),
        _ => None,
    }
}

/// Aquí solo sirve la que trae tiempos.
fn de_json(v: &Value) -> Option<Letra> {
    if v["instrumental"].as_bool() == Some(true) {
        return Some(Letra::Instrumental);
    }
    v["syncedLyrics"].as_str().map(leer_lrc).filter(|l| !l.is_empty()).map(|l| Letra::Hay(Arc::new(l)))
}

fn buscar(m: &Musica) -> Result<Option<Value>, ()> {
    let marcas = version(&m.titulo);
    // De un remix o un directo no vale la letra de la canción normal.
    let titulo = if marcas.is_empty() { limpio(&m.titulo) } else { m.titulo.trim().to_string() };
    let vale = |v: &Value| de_json(v).is_some() && v["trackName"].as_str().is_some_and(|t| version(t) == marcas);
    let artista = primero(&m.artista).to_string();
    let mut exacta = format!("get?track_name={}&artist_name={}", codificar(&m.titulo), codificar(&artista));
    if !m.album.is_empty() {
        exacta += &format!("&album_name={}", codificar(&m.album));
    }
    let suelta = format!("get?track_name={}&artist_name={}", codificar(&titulo), codificar(&artista));
    let mut rutas = vec![exacta];
    if rutas[0] != suelta {
        rutas.push(suelta);
    }
    // Las dos a la vez. La del disco exacto tiene preferencia, pero solo se la espera un momento.
    let (tx, rx) = channel();
    let n = rutas.len();
    for (i, r) in rutas.into_iter().enumerate() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            crate::win::iniciar_com_libre();
            let _ = tx.send((i, pedir(&r)));
        });
    }
    let (mut mejor, mut fallo): (Option<Value>, bool) = (None, false);
    for _ in 0..n {
        match rx.recv_timeout(if mejor.is_some() { Duration::from_millis(250) } else { Duration::from_secs(20) }) {
            Ok((i, Ok(Some(v)))) if vale(&v) => {
                mejor = Some(v);
                if i == 0 {
                    break;
                }
            }
            Ok((_, Ok(_))) => {}
            Ok((_, Err(()))) => fallo = true,
            Err(_) => {
                fallo |= mejor.is_none();
                break;
            }
        }
    }
    if mejor.is_some() {
        return Ok(mejor);
    }
    if fallo {
        return Err(());
    }
    // Más lento: por parecido y, por si el artista está escrito de otra forma, solo por el título.
    if let Some(Value::Array(v)) = pedir(&format!("search?track_name={}&artist_name={}", codificar(&titulo), codificar(&artista)))? {
        if let Some(x) = v.iter().find(|x| vale(x)) {
            return Ok(Some(x.clone()));
        }
    }
    let r = pedir(&format!("search?track_name={}", codificar(&limpio(&titulo))))?;
    Ok(r.and_then(|r| r.as_array()?.iter().find(|x| vale(x) && misma_cancion(&titulo, &artista, x)).cloned()))
}

/// La de la grabación que dura lo que esta.
fn buscar_por_duracion(m: &Musica) -> Option<Value> {
    let r = pedir(&format!("search?track_name={}&artist_name={}", codificar(&limpio(&m.titulo)), codificar(primero(&m.artista)))).ok()??;
    la_mas_parecida(r.as_array()?, m).cloned()
}

fn la_mas_parecida<'a>(v: &'a [Value], m: &Musica) -> Option<&'a Value> {
    let marcas = version(&m.titulo);
    let lejos = |x: &Value| (x["duration"].as_f64().unwrap_or(0.0) - m.dura).abs();
    v.iter()
        .filter(|x| de_json(x).is_some() && version(x["trackName"].as_str().unwrap_or("")) == marcas && lejos(x) <= 4.0)
        .min_by(|a, b| lejos(a).total_cmp(&lejos(b)))
}

// ---------------------------------------------------------------- guardarla

fn archivo(clave: &str) -> PathBuf {
    // FNV-1a: nombre estable para cada canción.
    let h = clave.to_lowercase().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    crate::datos().join("letras").join(format!("{h:016x}.json"))
}

fn guardada(clave: &str) -> Option<Value> {
    let v = serde_json::from_str(&std::fs::read_to_string(archivo(clave)).ok()?).ok()?;
    de_json(&v).is_some().then_some(v)
}

fn guardar(clave: &str, v: &Value) {
    let f = archivo(clave);
    let Some(d) = f.parent().filter(|_| !f.exists()) else { return };
    let _ = std::fs::create_dir_all(d);
    let v = serde_json::json!({ "duration": v["duration"], "albumName": v["albumName"], "instrumental": v["instrumental"], "syncedLyrics": v["syncedLyrics"] });
    let _ = std::fs::write(f, v.to_string());
    ordenar();
}

/// Se quedan las 600 últimas: puede haber dos por canción.
fn ordenar() {
    let d = crate::datos().join("letras");
    let mut viejas: Vec<_> = std::fs::read_dir(d).map(|r| r.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect()).unwrap_or_default();
    viejas.sort();
    for (_, p) in viejas.iter().take(viejas.len().saturating_sub(600)) {
        let _ = std::fs::remove_file(p);
    }
}

// ---------------------------------------------------------------- los tiempos

/// «mm:ss.cc» en segundos.
fn marca(t: &str) -> Option<f64> {
    let (m, s) = t.split_once(':')?;
    let v = m.trim().parse::<f64>().ok()? * 60.0 + s.trim().replace(':', ".").parse::<f64>().ok()?;
    v.is_finite().then_some(v)
}

/// Formato LRC: «[mm:ss.cc] texto», con «<mm:ss.cc>» delante de cada palabra si es ampliado.
pub fn leer_lrc(t: &str) -> Vec<Linea> {
    let mut v = vec![];
    for fila in t.lines() {
        let mut resto = fila.trim();
        let mut tiempos = vec![];
        while let Some((m, r)) = resto.strip_prefix('[').and_then(|r| r.split_once(']')) {
            match marca(m) {
                Some(s) => tiempos.push(s),
                None => break,
            }
            resto = r.trim_start();
        }
        let (mut texto, mut palabras) = (String::new(), vec![]);
        while let Some((antes, r)) = resto.split_once('<') {
            texto.push_str(antes);
            match r.split_once('>').and_then(|(m, r)| Some((marca(m)?, r))) {
                Some((s, r)) => {
                    palabras.push((s, texto.chars().count()));
                    resto = r.trim_start();
                }
                None => {
                    texto.push('<');
                    resto = r;
                }
            }
        }
        texto.push_str(resto);
        let texto = texto.trim_end().to_string();
        v.extend(tiempos.into_iter().map(|t| Linea { t, texto: texto.clone(), palabras: palabras.clone() }));
    }
    v.sort_by(|a, b| a.t.total_cmp(&b.t));
    v
}

/// Cuántas letras de la línea se llevan cantadas. Con marcas por palabra es exacto; si no, se calcula: se canta a ritmo
/// normal y se espera a la línea siguiente.
pub fn cantado(l: &Linea, siguiente: f64, s: f64) -> f32 {
    let n = l.texto.chars().count() as f64;
    if n == 0.0 || s <= l.t {
        return 0.0;
    }
    if l.palabras.len() > 1 {
        let mut hecho = 0.0;
        for (i, (t, c)) in l.palabras.iter().enumerate() {
            let (t2, c2) = l.palabras.get(i + 1).map(|p| (p.0, p.1 as f64)).unwrap_or((siguiente.min(t + 1.2), n));
            if s >= *t {
                hecho = *c as f64 + (c2 - *c as f64) * ((s - t) / (t2 - t).max(0.05)).min(1.0);
            }
        }
        return hecho as f32;
    }
    let dura = ((siguiente - l.t) * 0.94).min(0.7 + n * 0.125).max(0.2);
    (n * ((s - l.t) / dura).min(1.0)) as f32
}

/// Línea que toca en ese segundo (None: aún no empieza).
pub fn actual(v: &[Linea], s: f64) -> Option<usize> {
    v.partition_point(|l| l.t <= s).checked_sub(1)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Una canción que no existe, para ver el widget. Se repite cada 24 segundos.
    pub(super) fn inventada() -> Vec<Linea> {
        const V: [&str; 6] = [
            "La pantalla se despierta con la luz de la mañana",
            "Cada icono en su lugar y la hora en la ventana",
            "Sube el volumen, que empieza el día",
            "Todo se mueve con esta melodía",
            "",
            "Y el escritorio respira despacio, sin prisa y sin ruido, hasta que cae la noche",
        ];
        (0..60).map(|i| Linea { t: 4.0 * i as f64, texto: V[i % 6].into(), palabras: vec![] }).collect()
    }

    #[test]
    fn lee_los_tiempos_de_cada_palabra() {
        let v = leer_lrc("[ar: Nadie]\n[00:12.50] <00:12.50> uno <00:13.00> dos\n[00:05.00][01:05.00]se repite\nsin marca\n[nan:00.0]x");
        assert_eq!(v.iter().map(|l| (l.t, l.texto.as_str())).collect::<Vec<_>>(), [(5.0, "se repite"), (12.5, "uno dos"), (65.0, "se repite")]);
        assert_eq!(v[1].palabras, [(12.5, 0), (13.0, 4)]);
        assert_eq!((cantado(&v[1], 20.0, 13.0), cantado(&v[1], 20.0, 12.4), cantado(&v[1], 20.0, 19.0)), (4.0, 0.0, 7.0));
        assert_eq!((actual(&v, 4.0), actual(&v, 13.0)), (None, Some(1)));
        // Sin marcas se calcula, y termina antes de la siguiente.
        let l = Linea { t: 10.0, texto: "una línea cualquiera".into(), palabras: vec![] };
        assert!(cantado(&l, 12.0, 11.0) > 5.0 && cantado(&l, 12.0, 11.95) == 20.0);
    }

    /// Dice cuántas líneas llegan y cuánto tardan, no lo que ponen.
    #[test]
    #[ignore]
    fn en_red() {
        crate::win::iniciar_com_libre();
        for (titulo, artista) in std::env::var("CANCIONES").unwrap().split('|').filter_map(|c| c.split_once('/')) {
            let ya = Instant::now();
            let r = buscar(&Musica { titulo: titulo.into(), artista: artista.into(), ..Default::default() });
            let n = match r.as_ref().map(|v| v.as_ref().and_then(de_json)) {
                Ok(Some(Letra::Hay(l))) => format!("{} líneas, {} con palabras", l.len(), l.iter().filter(|l| l.palabras.len() > 1).count()),
                Ok(Some(_)) => "instrumental".into(),
                Ok(None) => "no hay".into(),
                Err(()) => "sin red".to_string(),
            };
            println!("{titulo}: {n}, {} ms", ya.elapsed().as_millis());
        }
    }

    #[test]
    fn no_vale_la_de_otra_version() {
        assert_eq!((limpio("Tema (feat. Alguien) - Remastered 2011"), version("Tema - Live at X"), version("Live Forever")), ("Tema".into(), vec!["live"], vec![]));
        assert!(otra_version(300.0, "", 200.0, "") && !otra_version(170.0, "", 200.0, "") && !otra_version(0.0, "", 200.0, ""));
        assert!(otra_version(130.0, "", 200.0, "") && !otra_version(130.0, "Disco", 200.0, " disco"));
        let v = serde_json::json!({"trackName": "Téma", "artistName": "Los Nadie"});
        assert!(misma_cancion("Tema (En vivo)", "Nadie", &v) && !misma_cancion("Otro", "Nadie", &v) && !misma_cancion("Tema", "Alguien", &v));
        let c = |t: &str, d: f64| serde_json::json!({"trackName": t, "duration": d, "syncedLyrics": "[00:01.00]a"});
        let lista = [c("Tema", 240.0), c("Tema (Live)", 200.0), c("Tema", 203.0), c("Tema", 201.0)];
        let m = Musica { titulo: "Tema".into(), dura: 200.0, ..Default::default() };
        assert_eq!(la_mas_parecida(&lista, &m).unwrap()["duration"], 201.0);
    }
}
