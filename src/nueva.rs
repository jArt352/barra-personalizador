//! El programa se actualiza solo: mira si hay una versión nueva en su página de GitHub, la baja,
//! comprueba que es la que GitHub dice (SHA-256) y la deja lista. La barra la instala cuando nadie
//! está usando el equipo. Solo lo hace la copia instalada, y se apaga desde la configuración.

use crate::{datos, instalar};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{Interface, HSTRING};
use windows::Foundation::Uri;
use windows::Storage::Streams::{Buffer, DataReader, IBuffer, InputStreamOptions};
use windows::Web::Http::Filters::HttpBaseProtocolFilter;
use windows::Web::Http::{HttpClient, HttpCompletionOption};

const REPO: &str = "barra-personalizador";
const ARCHIVO: &str = "Barra-Personalizador.exe";
/// Recién abierto hay cosas más urgentes que hacer.
const AL_ABRIR: Duration = Duration::from_secs(30);
const CADA: Duration = Duration::from_secs(6 * 3600);
/// Sin conexión (al encender el PC tarda en haberla) se reintenta al minuto, y luego cada vez más tarde.
const SI_FALLA: Duration = Duration::from_secs(60);
/// Si una versión no llega a quedar puesta, no se insiste para siempre.
const INTENTOS: u32 = 3;
const MAXIMO: u64 = 100 << 20;

type Version = [u32; 3];

fn reintento(fallos: u32) -> Duration {
    (SI_FALLA * 2u32.pow(fallos.min(12))).min(CADA)
}

/// `v0.2.1`
fn version(t: &str) -> Option<Version> {
    let mut p = t.trim().trim_start_matches('v').split('.').map(|x| x.parse().ok());
    let v = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(v)
}

#[derive(PartialEq, Debug)]
struct Publicada {
    version: String,
    url: String,
    sha: String,
}

fn ultima(repo: &str) -> String {
    format!("https://api.github.com/repos/jArt352/{repo}/releases/latest")
}

fn descargas(repo: &str) -> String {
    format!("https://github.com/jArt352/{repo}/releases/download/")
}

/// La publicada, si trae todo lo necesario para comprobarla.
fn publicada(v: &Value, repo: &str, archivo: &str) -> Option<Publicada> {
    if v["draft"] == true || v["prerelease"] == true {
        return None;
    }
    let etiqueta = v["tag_name"].as_str()?;
    version(etiqueta)?;
    let a = v["assets"].as_array()?.iter().find(|a| a["name"] == archivo)?;
    let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(&descargas(repo)))?;
    let sha = a["digest"].as_str()?.strip_prefix("sha256:").filter(|s| s.len() == 64)?;
    if a["size"].as_u64()? > MAXIMO {
        return None;
    }
    Some(Publicada { version: etiqueta.trim_start_matches('v').into(), url: url.into(), sha: sha.to_lowercase() })
}

fn mas_nueva(v: &Value, mia: &str) -> Option<Publicada> {
    publicada(v, REPO, ARCHIVO).filter(|p| version(&p.version) > version(mia))
}

fn sha256(b: &[u8]) -> Option<String> {
    use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
    let mut h = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, b, &mut h) }.is_ok().then(|| h.iter().map(|x| format!("{x:02x}")).collect())
}

pub fn bajar(url: &str) -> windows::core::Result<Vec<u8>> {
    let c = HttpClient::new()?;
    c.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from("barra-personalizador"))?;
    // Sin comprimir: Windows no sabe abrir lo que manda algún servidor.
    c.DefaultRequestHeaders()?.AcceptEncoding()?.TryParseAdd(&HSTRING::from("identity"))?;
    let r = c.GetAsync(&Uri::CreateUri(&HSTRING::from(url))?)?.get()?;
    r.EnsureSuccessStatusCode()?;
    let b: IBuffer = r.Content()?.ReadAsBufferAsync()?.get()?.cast()?;
    let mut v = vec![0; b.Length()? as usize];
    DataReader::FromBuffer(&b)?.ReadBytes(&mut v)?;
    Ok(v)
}

/// Como `bajar`, para lo que no es nuestro: no sigue a quien mande a otra dirección, no pregunta nada a quien lo usa, y
/// no lee más de `tope`.
pub fn bajar_poco(url: &str, tope: usize) -> windows::core::Result<Vec<u8>> {
    let f = HttpBaseProtocolFilter::new()?;
    f.SetAllowAutoRedirect(false)?;
    f.SetAllowUI(false)?;
    let c = HttpClient::Create(&f)?;
    c.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from("barra-personalizador"))?;
    c.DefaultRequestHeaders()?.AcceptEncoding()?.TryParseAdd(&HSTRING::from("identity"))?;
    let r = c.GetWithOptionAsync(&Uri::CreateUri(&HSTRING::from(url))?, HttpCompletionOption::ResponseHeadersRead)?.get()?;
    r.EnsureSuccessStatusCode()?;
    let s = r.Content()?.ReadAsInputStreamAsync()?.get()?;
    let (b, mut v) = (Buffer::Create(1 << 16)?, vec![]);
    loop {
        let q = s.ReadAsync(&b, 1 << 16, InputStreamOptions::Partial)?.get()?;
        let n = q.Length()? as usize;
        if n == 0 {
            return Ok(v);
        }
        let de = v.len();
        if de + n > tope {
            return Err(windows::Win32::Foundation::E_ABORT.into());
        }
        v.resize(de + n, 0);
        DataReader::FromBuffer(&q)?.ReadBytes(&mut v[de..])?;
    }
}

fn consultar(repo: &str) -> Result<Value, String> {
    serde_json::from_slice(&bajar(&ultima(repo)).map_err(|e| format!("consultar: {e}"))?).map_err(|e| format!("consultar: {e}"))
}

/// El programa publicado, solo si es exactamente el que GitHub dice.
fn bajar_comprobado(p: &Publicada) -> Result<Vec<u8>, String> {
    let b = bajar(&p.url).map_err(|e| format!("descargar: {e}"))?;
    if sha256(&b).as_ref() != Some(&p.sha) {
        return Err("descargar: el archivo no coincide con su huella".into());
    }
    Ok(b)
}

/// La última versión de otro programa de Vorz.
pub fn bajar_programa(repo: &str, archivo: &str) -> Result<Vec<u8>, String> {
    let p = publicada(&consultar(repo)?, repo, archivo).ok_or("consultar: no hay ninguna versión que se pueda comprobar")?;
    bajar_comprobado(&p)
}

fn carpeta() -> PathBuf {
    datos().join("barra-actualizar")
}

fn intentos_de(v: &str) -> u32 {
    let t = std::fs::read_to_string(datos().join("barra-actualizar.txt")).unwrap_or_default();
    t.split_once(' ').filter(|x| x.0 == v).and_then(|x| x.1.trim().parse().ok()).unwrap_or(0)
}

/// Si hay una nueva, la deja bajada y comprobada. Devuelve su versión y dónde está.
fn buscar() -> Result<Option<(String, PathBuf)>, String> {
    let Some(p) = mas_nueva(&consultar(REPO)?, env!("CARGO_PKG_VERSION")).filter(|p| intentos_de(&p.version) < INTENTOS) else {
        return Ok(None);
    };
    let b = bajar_comprobado(&p)?;
    let f = carpeta().join(format!("Barra-{}.exe", p.version));
    std::fs::create_dir_all(carpeta()).and_then(|_| std::fs::write(&f, b)).map_err(|e| format!("guardar: {e}"))?;
    Ok(Some((p.version, f)))
}

pub struct Nueva {
    lista: Arc<Mutex<Option<(String, PathBuf)>>>,
    permitida: Arc<AtomicBool>,
    aviso: Option<Sender<()>>,
}

impl Nueva {
    pub fn vigilar(permitida: bool, avisar: impl Fn() + Send + 'static) -> Self {
        let lista = Arc::new(Mutex::new(None));
        let permitida = Arc::new(AtomicBool::new(permitida));
        if !instalar::es_la_instalada() {
            return Nueva { lista, permitida, aviso: None };
        }
        let (tx, rx) = channel();
        let (l, p) = (lista.clone(), permitida.clone());
        std::thread::spawn(move || hilo(l, p, rx, avisar));
        Nueva { lista, permitida, aviso: Some(tx) }
    }

    /// Al encenderla se busca en el momento.
    pub fn permitir(&self, si: bool) {
        if self.permitida.swap(si, Ordering::Relaxed) != si && si {
            if let Some(a) = &self.aviso {
                let _ = a.send(());
            }
        }
    }

    pub fn hay(&self) -> bool {
        self.permitida.load(Ordering::Relaxed) && self.lista.lock().unwrap().is_some()
    }

    /// Abre la nueva, que cierra esta, se pone en su sitio y vuelve a abrirse como estaba.
    pub fn poner(&self) {
        let Some((v, f)) = self.lista.lock().unwrap().take() else { return };
        let _ = std::fs::write(datos().join("barra-actualizar.txt"), format!("{v} {}", intentos_de(&v) + 1));
        let _ = std::process::Command::new(f).arg("--instalar").spawn();
    }
}

fn hilo(lista: Arc<Mutex<Option<(String, PathBuf)>>>, permitida: Arc<AtomicBool>, rx: Receiver<()>, avisar: impl Fn()) {
    let (mut espera, mut limpia, mut fallos) = (AL_ABRIR, false, 0);
    loop {
        if let Err(RecvTimeoutError::Disconnected) = rx.recv_timeout(espera) {
            return;
        }
        if !limpia {
            limpia = true;
            // Lo que quedara de la vez anterior.
            let _ = std::fs::remove_dir_all(carpeta());
        }
        espera = CADA;
        if permitida.load(Ordering::Relaxed) && lista.lock().unwrap().is_none() {
            match buscar() {
                Ok(n) => {
                    fallos = 0;
                    if n.is_some() {
                        *lista.lock().unwrap() = n;
                        avisar();
                    }
                }
                Err(e) => {
                    let _ = std::fs::write(datos().join("dock-error.txt"), e);
                    espera = reintento(fallos);
                    fallos += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn respuesta(tag: &str, url: &str, digest: &str) -> Value {
        serde_json::json!({"tag_name": tag, "draft": false, "prerelease": false,
            "assets": [{"name": "otro.txt"}, {"name": ARCHIVO, "size": 5_000_000, "digest": digest, "browser_download_url": url}]})
    }

    #[test]
    fn versiones() {
        assert_eq!(version("v0.10.2"), Some([0, 10, 2]));
        assert!(version("v0.10.0") > version("0.9.9"));
        assert_eq!((version("v1.2"), version("1.2.3.4"), version("1.2.x"), version("")), (None, None, None, None));
    }

    #[test]
    fn solo_una_mas_nueva_y_comprobable() {
        let (url, sha) = (format!("{}v0.4.0/{ARCHIVO}", descargas(REPO)), format!("sha256:{}", "a".repeat(64)));
        let v = respuesta("v0.4.0", &url, &sha);
        assert_eq!(mas_nueva(&v, "0.3.9").map(|p| p.version), Some("0.4.0".into()));
        assert_eq!((mas_nueva(&v, "0.4.0"), mas_nueva(&v, "0.10.0")), (None, None));
        // Sin huella, o desde otro sitio, no.
        assert_eq!(mas_nueva(&respuesta("v0.4.0", &url, ""), "0.3.0"), None);
        assert_eq!(mas_nueva(&respuesta("v0.4.0", "https://example.com/Barra-Personalizador.exe", &sha), "0.3.0"), None);
        // Ni la de otro programa.
        assert_eq!(publicada(&v, "vorzletras", ARCHIVO), None);
        let mut b = v.clone();
        b["prerelease"] = true.into();
        assert_eq!((mas_nueva(&b, "0.3.0"), mas_nueva(&Value::Null, "0.3.0")), (None, None));
    }

    #[test]
    fn sin_conexion_se_reintenta() {
        assert_eq!([0, 1, 2].map(|n| reintento(n).as_secs()), [60, 120, 240]);
        assert_eq!((reintento(9), reintento(u32::MAX)), (CADA, CADA));
    }

    #[test]
    fn huella() {
        assert_eq!(sha256(b"abc").as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }

    /// Con la página de verdad: baja la última y comprueba su huella.
    #[test]
    #[ignore]
    fn en_github() {
        let p = mas_nueva(&consultar(REPO).unwrap(), "0.0.1").unwrap();
        let b = bajar(&p.url).unwrap();
        println!("{p:?} {} bytes", b.len());
        assert_eq!(sha256(&b).unwrap(), p.sha);
    }
}
