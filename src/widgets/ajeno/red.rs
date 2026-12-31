//! Los datos de internet de un complemento. Solo se pide la dirección que enseña antes de añadirlo, siempre cifrada, sin
//! nada de quien lo usa salvo lo que haya escrito en él, y sin dejarse mandar a otro sitio.

use crate::nueva;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Lo más que se lee de una respuesta.
const TOPE: usize = 1 << 20;
/// Cada cuánto, como mucho, se pregunta a un sitio, y cada cuánto como poco.
pub const CADA: (u64, u64) = (60, 24 * 3600);
/// Tras un fallo se espera esto, y luego el doble cada vez.
const SI_FALLA: u64 = 60;
/// Cuántas respuestas se recuerdan.
const CUANTAS: usize = 60;

#[derive(Default)]
struct Consulta {
    valor: Option<(Arc<Value>, Instant)>,
    /// Cuándo toca volver a preguntar.
    toca: Option<Instant>,
    fallos: u32,
    pidiendo: bool,
    /// La última vez que alguien la enseñó.
    vista: Option<Instant>,
}

static TODAS: Mutex<Option<HashMap<String, Consulta>>> = Mutex::new(None);

/// El sitio al que se pregunta. Nada si no es una dirección pública y cifrada: ni la red de casa, ni este equipo.
pub fn sitio(url: &str) -> Option<&str> {
    let resto = url.strip_prefix("https://")?;
    let n = resto.find(['/', '?', '#']).unwrap_or(resto.len());
    let s = &resto[..n];
    let limpia = url.chars().all(|c| !c.is_control() && !c.is_whitespace() && c != '\\') && url.len() <= 2000;
    let trozos: Vec<&str> = s.split('.').collect();
    let bien = |t: &&str| !t.is_empty() && t.len() < 64 && !t.starts_with('-') && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    let ultimo = trozos.last()?.to_lowercase();
    let publica = trozos.len() > 1 && ultimo.len() > 1 && ultimo.starts_with(|c: char| c.is_ascii_alphabetic()) && !["local", "localhost", "internal", "lan", "home", "intranet", "corp", "test", "invalid"].contains(&ultimo.as_str());
    (limpia && publica && trozos.iter().all(|t| bien(&t))).then_some(s)
}

fn espera(cada: u64, fallos: u32) -> Duration {
    let cada = cada.clamp(CADA.0, CADA.1);
    Duration::from_secs(if fallos == 0 { cada } else { (SI_FALLA << (fallos - 1).min(10)).min(cada.max(3600)) })
}

/// Lo último que se sabe y cuándo hay que volver a mirar. Si toca, lo pide en otro hilo y `avisar` cuando llega.
pub fn datos(url: &str, cada: u64, avisar: impl FnOnce() + Send + 'static) -> (Option<Arc<Value>>, Duration) {
    let ya = Instant::now();
    let mut t = TODAS.lock().unwrap_or_else(|e| e.into_inner());
    let t = t.get_or_insert_default();
    if t.len() >= CUANTAS && !t.contains_key(url) {
        if let Some(k) = t.iter().filter(|c| !c.1.pidiendo).min_by_key(|c| c.1.vista).map(|c| c.0.clone()) {
            t.remove(&k);
        }
    }
    let c = t.entry(url.into()).or_default();
    c.vista = Some(ya);
    // Un dato muy viejo engañaría más que ninguno.
    if c.valor.as_ref().is_some_and(|v| v.1.elapsed().as_secs() > (6 * cada).max(6 * 3600)) {
        c.valor = None;
    }
    if !c.pidiendo && c.toca.is_none_or(|t| t <= ya) {
        c.pidiendo = true;
        let url = url.to_string();
        std::thread::spawn(move || {
            let r = sitio(&url).and_then(|_| nueva::bajar_poco(&url, TOPE).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            let mut t = TODAS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(c) = t.as_mut().and_then(|t| t.get_mut(&url)) {
                c.pidiendo = false;
                c.fallos = if r.is_some() { 0 } else { c.fallos.saturating_add(1) };
                c.toca = Some(Instant::now() + espera(cada, c.fallos));
                c.valor = r.map(|v| (Arc::new(v), Instant::now())).or(c.valor.take());
            }
            drop(t);
            avisar();
        });
    }
    let falta = if c.pidiendo { espera(cada, 0) } else { c.toca.map_or(Duration::ZERO, |t| t.saturating_duration_since(ya)) };
    (c.valor.as_ref().map(|v| v.0.clone()), falta.max(Duration::from_millis(500)))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_sitios_publicos_y_cifrados() {
        assert_eq!(sitio("https://api.vorz.dev/a/b?c=1"), Some("api.vorz.dev"));
        assert_eq!(sitio("https://x.io?a"), Some("x.io"));
        for u in [
            "http://api.vorz.dev/", "https://localhost/", "https://127.0.0.1/", "https://192.168.1.1/admin", "https://2130706433/", "https://[::1]/", "https://router.local/", "https://nas.lan/x", "https://yo:clave@x.dev/",
            "https://x.dev@malo.com/", "https://x.dev:8443/", "https://x.dev\\@malo.com/", "https://x.dev/a b", "https:///x", "https://.dev/", "file:///c:/x", "javascript:alert(1)", "https://x..dev/", "https://ñandú.dev/", "https://0x7f.1/", "https://x.dev/\n",
        ] {
            assert_eq!(sitio(u), None, "{u}");
        }
    }

    #[test]
    fn insiste_cada_vez_menos() {
        assert_eq!([0, 1, 2, 3, 20].map(|f| espera(1800, f).as_secs()), [1800, 60, 120, 240, 3600]);
        assert_eq!((espera(1, 0).as_secs(), espera(u64::MAX, 0).as_secs()), (60, 86_400));
    }
}
