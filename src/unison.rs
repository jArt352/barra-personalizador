//! Unison (unison.betterlyrics.org): letras enviadas por su comunidad, con el tiempo de cada palabra. Es de uso libre para
//! proyectos de código abierto, a cambio de decir de dónde sale cada letra y quién la envió, y de no quedarse con las que
//! retiren: por eso las guardadas se vuelven a comprobar.

use crate::letra::{leer_lrc, misma_cancion, traer, version, Letra, Linea};
use crate::tablero::{codificar, Musica};
use serde_json::{json, Value};
use std::fmt::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const RAIZ: &str = "https://unison.betterlyrics.org";
/// Cada cuánto se pregunta si una guardada sigue igual, y si ya hay una que no había.
const COMPROBAR: Duration = Duration::from_secs(7 * 86_400);
const OTRA_VEZ: Duration = Duration::from_secs(14 * 86_400);
const TOPE: usize = 2 << 20;

/// De quién es la letra que se está viendo, con las direcciones de su página y de la de quien la envió.
#[derive(Clone, Debug, PartialEq)]
pub struct Credito {
    pub nombre: String,
    pub letra: String,
    pub persona: Option<String>,
}

static CREDITO: Mutex<Option<Credito>> = Mutex::new(None);

pub fn acreditar(c: Option<Credito>) {
    if let Ok(mut ya) = CREDITO.lock() {
        *ya = c;
    }
}

pub fn credito() -> Option<Credito> {
    CREDITO.lock().ok()?.clone()
}

/// La de esta canción, con su duración: Unison solo da la de una grabación que dure lo mismo.
pub fn buscar(m: &Musica, guardada: &Path) -> Result<Option<(Arc<Vec<Linea>>, Credito)>, ()> {
    let vieja: Option<Value> = std::fs::read_to_string(guardada).ok().and_then(|t| serde_json::from_str(&t).ok()).filter(|v: &Value| (v["dura"].as_f64().unwrap_or(0.0) - m.dura).abs() <= 4.0);
    let hace = std::fs::metadata(guardada).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).unwrap_or_default();
    if let Some(v) = &vieja {
        if hace < if v["lrc"].is_string() { COMPROBAR } else { OTRA_VEZ } {
            return Ok(de_guardada(v, m.dura));
        }
    }
    let marcas = version(&m.titulo);
    let titulo = if marcas.is_empty() { crate::letra::limpio(&m.titulo) } else { m.titulo.trim().to_string() };
    let artista = crate::letra::primero(&m.artista);
    let u = format!("{RAIZ}/lyrics?song={}&artist={}&duration={}", codificar(&titulo), codificar(artista), m.dura.round());
    let etiqueta = vieja.as_ref().filter(|v| v["lrc"].is_string()).and_then(|v| v["etag"].as_str());
    let r = match traer(&u, etiqueta) {
        Ok(r) => r,
        // Sin red, vale la que había.
        Err(()) => return vieja.map(|v| de_guardada(&v, m.dura)).ok_or(()),
    };
    let v = match (r.estado, vieja) {
        (304, Some(v)) => v,
        (200, _) => {
            let d: Value = serde_json::from_str(&r.cuerpo).unwrap_or_default();
            nueva(&d["data"], &r.etiqueta, m).unwrap_or_else(|| json!({ "dura": m.dura }))
        }
        // No la tienen, o la han retirado.
        _ => json!({ "dura": m.dura }),
    };
    if let Some(d) = guardada.parent() {
        let _ = std::fs::create_dir_all(d).and_then(|_| std::fs::write(guardada, v.to_string()));
    }
    Ok(de_guardada(&v, m.dura))
}

/// Lo que se guarda de una respuesta, si es de esa canción y trae tiempos.
fn nueva(d: &Value, etiqueta: &str, m: &Musica) -> Option<Value> {
    let de = |k: &str| d[k].as_str().unwrap_or("");
    let ficha = json!({ "trackName": de("song"), "artistName": de("artist") });
    let texto = d["lyrics"].as_str().filter(|t| t.len() < TOPE)?;
    if !misma_cancion(&m.titulo, crate::letra::primero(&m.artista), &ficha) || version(de("song")) != version(&m.titulo) || d["hidden"].as_bool() == Some(true) {
        return None;
    }
    let lrc = match de("format") {
        "ttml" => a_lrc(&de_ttml(texto)),
        "lrc" => texto.to_string(),
        _ => return None,
    };
    if leer_lrc(&lrc).len() < 2 {
        return None;
    }
    let s = &d["submitter"];
    Some(json!({ "lrc": lrc, "dura": m.dura, "etag": etiqueta, "video": de("videoId"), "quien": s["displayName"], "clave": s["keyId"] }))
}

/// Solo lo que puede ir en una dirección tal cual.
fn clave(v: &Value) -> Option<&str> {
    v.as_str().filter(|c| !c.is_empty() && c.len() < 200 && c.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)))
}

fn de_guardada(v: &Value, dura: f64) -> Option<(Arc<Vec<Linea>>, Credito)> {
    let mut l = leer_lrc(v["lrc"].as_str()?);
    let nombre: String = v["quien"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(40).collect();
    let nombre = if nombre.trim().is_empty() { crate::di("la comunidad").to_string() } else { nombre.trim().to_string() };
    let credito = Credito {
        letra: clave(&v["video"]).map_or(RAIZ.into(), |c| format!("{RAIZ}/song/{c}")),
        persona: clave(&v["clave"]).map(|c| format!("{RAIZ}/curator/{c}")),
        nombre,
    };
    // Al acabar, de dónde sale: lo pide Unison, y es justo. Tiene que verse aunque se cante hasta el final.
    let u = l.last()?;
    let acaba = u.palabras.last().map_or(u.t + 4.0, |p| p.0.max(u.t));
    let t = if dura > 1.0 { (acaba + 2.0).min(dura - 4.0).max(u.t + 0.5) } else { acaba + 2.0 };
    l.push(Linea { t, texto: crate::frase!("Letra de Unison · enviada por {}", credito.nombre), palabras: vec![] });
    Some((Arc::new(l), credito))
}

/// ¿Va con los mismos tiempos que la otra? Con la misma duración puede ser otra mezcla.
pub fn cuadran(a: &[Linea], b: &[Linea]) -> bool {
    let llana = |l: &Linea| crate::buscador::llano(&l.texto).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let b: Vec<(f64, String)> = b.iter().map(|l| (l.t, llana(l))).collect();
    let mut v: Vec<f64> = vec![];
    for l in a {
        let t = llana(l);
        if t.chars().count() >= 6 {
            v.extend(b.iter().filter(|x| x.1 == t).map(|x| (x.0 - l.t).abs()).min_by(f64::total_cmp));
        }
    }
    v.sort_by(f64::total_cmp);
    v.len() >= 3 && v[v.len() / 2] <= 1.0
}

pub fn con_palabras(v: &[Linea]) -> bool {
    v.iter().any(|l| l.palabras.len() > 1)
}

/// El resultado, como lo quiere el buscador.
pub fn letra(r: &Result<Option<(Arc<Vec<Linea>>, Credito)>, ()>) -> Letra {
    match r {
        Ok(Some((v, _))) => Letra::Hay(v.clone()),
        Ok(None) => Letra::NoHay,
        Err(()) => Letra::SinRed,
    }
}

// ---------------------------------------------------------------- TTML

/// «1:02:03.4», «02:03.4» o «3.4s», en segundos.
fn tiempo(t: &str) -> Option<f64> {
    let v = t.trim().trim_end_matches('s').split(':').try_fold(0.0, |a, p| Some(a * 60.0 + p.parse::<f64>().ok()?))?;
    (v.is_finite() && v >= 0.0).then_some(v)
}

fn atributo<'a>(etiqueta: &'a str, nombre: &str) -> Option<&'a str> {
    let mut r = etiqueta;
    while let Some(i) = r.find(nombre) {
        let (antes, tras) = (r[..i].chars().next_back(), &r[i + nombre.len()..]);
        if let (Some(c), Some(v)) = (antes, tras.strip_prefix('=')) {
            let q = v.chars().next().filter(|q| c.is_whitespace() && ['"', '\''].contains(q))?;
            return v[1..].split(q).next();
        }
        r = tras;
    }
    None
}

fn sin_entidades(t: &str) -> String {
    let (mut s, mut r) = (String::new(), t);
    while let Some((a, b)) = r.split_once('&') {
        s.push_str(a);
        let c = b.split_once(';').filter(|(n, _)| n.len() <= 8).and_then(|(n, d)| {
            let c = match n {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let n = n.strip_prefix('#')?;
                    char::from_u32(n.strip_prefix(['x', 'X']).map_or_else(|| n.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?)?
                }
            };
            Some((c, d))
        });
        match c {
            Some((c, d)) => {
                s.push(c);
                r = d;
            }
            None => {
                s.push('&');
                r = b;
            }
        }
    }
    s + r
}

/// Las líneas de la canción, sin las voces de fondo, las traducciones ni cómo se pronuncia.
fn de_ttml(t: &str) -> Vec<Linea> {
    let mut r = t.find("<body").map_or("", |i| &t[i..]);
    let (mut v, mut linea): (Vec<Linea>, Option<(Linea, usize)>) = (vec![], None);
    // De cada etiqueta abierta dentro de la línea: si no cuenta, y cuándo acaba.
    let mut abiertas: Vec<(bool, Option<f64>)> = vec![];
    let mut fin = 0.0f64;
    while let Some(i) = r.find('<') {
        if let Some((l, n)) = linea.as_mut().filter(|_| !abiertas.last().is_some_and(|a| a.0)) {
            for c in sin_entidades(&r[..i]).chars() {
                // Los espacios y los saltos seguidos son uno.
                let c = if c.is_whitespace() || c.is_control() { ' ' } else { c };
                if c != ' ' || !l.texto.is_empty() && !l.texto.ends_with(' ') {
                    l.texto.push(c);
                    *n += 1;
                }
            }
        }
        let Some((e, resto)) = r[i + 1..].split_once('>') else { break };
        r = resto;
        let nombre = e.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        let nombre = nombre.rsplit(':').next().unwrap_or("");
        let (cierra, sola) = (e.starts_with('/'), e.ends_with('/'));
        match (nombre, cierra) {
            ("p", false) if !sola => {
                let t = atributo(e, "begin").and_then(tiempo);
                fin = atributo(e, "end").and_then(tiempo).unwrap_or(0.0);
                linea = Some((Linea { t: t.unwrap_or(-1.0), texto: String::new(), palabras: vec![] }, 0));
                abiertas.clear();
            }
            ("p", true) => {
                let Some((mut l, _)) = linea.take() else { continue };
                l.texto.truncate(l.texto.trim_end().len());
                let n = l.texto.chars().count();
                l.palabras.retain(|p| p.1 < n);
                if l.t < 0.0 {
                    l.t = l.palabras.first().map_or(-1.0, |p| p.0);
                }
                if n > 0 && l.t >= 0.0 {
                    // La última palabra también acaba.
                    if l.palabras.last().is_some_and(|p| fin > p.0) {
                        l.palabras.push((fin, n));
                    }
                    v.push(l);
                }
                if v.len() >= 2000 {
                    break;
                }
            }
            (_, false) if !sola => {
                let fuera = abiertas.last().is_some_and(|a| a.0) || atributo(e, "ttm:role").is_some_and(|q| q.starts_with("x-"));
                if let (Some((l, n)), Some(t), false) = (linea.as_mut(), atributo(e, "begin").and_then(tiempo), fuera) {
                    // Si dentro de una hay otras, valen las de dentro.
                    if l.palabras.last().is_some_and(|p| p.1 == *n) {
                        l.palabras.pop();
                    }
                    l.palabras.push((t, *n));
                }
                abiertas.push((fuera, atributo(e, "end").and_then(tiempo)));
            }
            (_, true) => {
                if let Some((false, Some(t))) = abiertas.pop() {
                    fin = if linea.as_ref().is_some_and(|l| l.0.palabras.is_empty()) { fin } else { t };
                }
            }
            _ => {}
        }
    }
    v
}

/// LRC ampliado: con «<mm:ss.ccc>» delante de cada palabra, y al final cuándo acaba la última.
fn a_lrc(v: &[Linea]) -> String {
    let m = |t: f64| format!("{:02}:{:06.3}", (t / 60.0).floor(), t % 60.0);
    let mut s = String::new();
    for l in v {
        let _ = write!(s, "[{}]", m(l.t));
        let mut p = l.palabras.iter().peekable();
        // Las marcas que caen en un espacio pasan a la letra siguiente.
        for (i, c) in l.texto.chars().enumerate() {
            while c != ' ' && p.peek().is_some_and(|p| p.1 <= i) {
                let _ = p.next().map(|p| write!(s, "<{}>", m(p.0)));
            }
            s.push(match c {
                '<' => '‹',
                '>' => '›',
                c => c,
            });
        }
        for p in p {
            let _ = write!(s, "<{}>", m(p.0));
        }
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const T: &str = r#"<tt><head><ttm:title>No</ttm:title><p begin="1s">tampoco</p></head><body dur="0:30.0"><div>
      <p begin="0:02.500" end="0:05.000" ttm:agent="v1"><span begin="0:02.500" end="0:03.000">Uno</span> <span begin="0:03.000" end="0:03.400">do</span><span begin="0:03.400" end="0:04.750">s &amp; tres</span><span ttm:role="x-bg"> <span begin="0:04.000" end="0:06.000">(fondo)</span></span><span ttm:role="x-translation" xml:lang="en">One</span></p>
      <p begin="00:01:06.0" end="1:08.000">Sin
         palabras &#x3c;así&#62;</p>
      <p><span begin='10.5s' end='11s'>Suelta</span></p><p begin="12s"><span ttm:role="x-bg"><span begin="12s">(solo fondo)</span></span></p>
    </div></body></tt>"#;

    #[test]
    fn lee_cada_palabra_y_deja_lo_que_no_se_canta() {
        let v = de_ttml(T);
        assert_eq!(v.iter().map(|l| (l.t, l.texto.as_str())).collect::<Vec<_>>(), [(2.5, "Uno dos & tres"), (66.0, "Sin palabras <así>"), (10.5, "Suelta")]);
        assert_eq!(v[0].palabras, [(2.5, 0), (3.0, 4), (3.4, 6), (4.75, 14)]);
        // Como se guarda, se lee igual.
        let w = leer_lrc(&a_lrc(&v));
        assert_eq!(w[0], v[0]);
        assert_eq!((w[1].texto.as_str(), w[2].texto.as_str(), w[2].palabras.len()), ("Suelta", "Sin palabras ‹así›", 0));
        let c = |s| crate::letra::cantado(&w[0], 20.0, s);
        assert_eq!((c(3.0), c(3.4), c(4.75), c(19.0)), (4.0, 6.0, 14.0, 14.0));
        // Lo roto no hace daño.
        for malo in ["", "<body", "<body><p begin=", "<body><p begin=\"x\">a</p>", "<body></p></span><span></body>", "<body><p begin='1s'>ñ<span"] {
            assert!(de_ttml(malo).is_empty(), "{malo}");
        }
    }

    fn m() -> Musica {
        Musica { titulo: "Téma - Remastered 2011".into(), artista: "Los Nadie, Otro".into(), dura: 80.0, ..Default::default() }
    }

    fn dato() -> Value {
        json!({ "song": "Tema", "artist": "Los Nadie", "format": "ttml", "lyrics": T, "videoId": "ab-C_1", "submitter": { "displayName": "Ana\u{7}", "keyId": "f0f0" } })
    }

    #[test]
    fn dice_de_quien_es() {
        let v = nueva(&dato(), "\"e1\"", &m()).unwrap();
        let (l, c) = de_guardada(&v, 80.0).unwrap();
        assert_eq!(c, Credito { nombre: "Ana".into(), letra: format!("{RAIZ}/song/ab-C_1"), persona: Some(format!("{RAIZ}/curator/f0f0")) });
        let u = l.last().unwrap();
        assert!(u.texto == "Letra de Unison · enviada por Ana" && u.t > l[l.len() - 2].t + 1.9 && u.t < 80.0, "{u:?}");
        // Una dirección no se construye con cualquier cosa.
        let mut raro = v;
        (raro["video"], raro["clave"], raro["quien"]) = ("../x?y".into(), "a b".into(), "".into());
        let c = de_guardada(&raro, 80.0).unwrap().1;
        assert_eq!((c.letra.as_str(), c.persona, c.nombre.as_str()), (RAIZ, None, "la comunidad"));
        assert!(de_guardada(&json!({ "dura": 80.0 }), 80.0).is_none());
    }

    #[test]
    fn no_vale_la_de_otra() {
        let con = |k: &str, x: Value| {
            let mut d = dato();
            d[k] = x;
            nueva(&d, "", &m()).is_some()
        };
        assert!(con("album", "x".into()) && con("song", "Tema (with Alguien)".into()));
        assert!(!con("song", "Otro".into()) && !con("song", "Tema (Live)".into()) && !con("artist", "Alguien".into()));
        assert!(!con("format", "plain".into()) && !con("lyrics", "<body></body>".into()) && !con("hidden", true.into()));
        let l = |t: f64, x: &str| Linea { t, texto: x.into(), palabras: vec![] };
        let a = [l(1.0, "primera línea"), l(5.0, "segunda línea"), l(9.0, "tercera línea"), l(13.0, "primera línea")];
        let con = |d: f64| a.iter().map(|x| Linea { t: x.t + d, ..x.clone() }).collect::<Vec<_>>();
        assert!(cuadran(&a, &con(0.4)) && !cuadran(&a, &con(2.0)) && !cuadran(&a, &a[..0]));
    }

    /// Con `CANCIONES` («título/artista/segundos|…»): cuántas líneas y si cuadran con las de LRCLIB, no lo que ponen.
    #[test]
    #[ignore]
    fn unison_en_red() {
        crate::win::iniciar_com_libre();
        let d = std::env::temp_dir().join(format!("vorz-unison-{}", std::process::id()));
        for c in std::env::var("CANCIONES").unwrap().split('|') {
            let p: Vec<&str> = c.split('/').collect();
            let m = Musica { titulo: p[0].into(), artista: p[1].into(), dura: p[2].parse().unwrap(), ..Default::default() };
            let f = d.join(format!("{}.json", p[0].len()));
            let ya = std::time::Instant::now();
            let r = buscar(&m, &f);
            let tarda = ya.elapsed().as_millis();
            let que = match &r {
                Ok(Some((v, c))) => {
                    let otra = crate::letra::de_lrclib(&m);
                    format!("{} líneas, {} con palabras, cuadra {:?}, página {}, persona {}", v.len(), v.iter().filter(|l| l.palabras.len() > 1).count(), otra.map(|o| cuadran(&o, v)), c.letra.contains("/song/"), c.persona.is_some())
                }
                Ok(None) => "no hay".into(),
                Err(()) => "sin red".into(),
            };
            // La segunda vez sale de la guardada y, caducada, solo se pregunta si ha cambiado.
            let ya = std::time::Instant::now();
            let _ = buscar(&m, &f);
            let otra = ya.elapsed().as_micros();
            let e = serde_json::from_str::<Value>(&std::fs::read_to_string(&f).unwrap_or_default()).unwrap_or_default();
            let u = format!("{RAIZ}/lyrics?song={}&artist={}&duration={}", codificar(p[0]), codificar(p[1]), p[2]);
            let igual = e["etag"].as_str().map(|e| traer(&u, Some(e)).map(|r| r.estado));
            println!("{}: {que}; {tarda} ms, otra vez {otra} µs, sin cambios {igual:?}", p[0]);
            let _ = std::fs::remove_file(&f);
        }
        let _ = std::fs::remove_dir(d);
    }
}
