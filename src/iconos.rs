//! Qué icono le toca a cada app en la barra: primero el que se le puso con el Personalizador;
//! si no, el de la app de la Tienda (su `.exe` suele traer otro, o ninguno), y si no, el de Windows.

use crate::{datos, nombre_de, solo_letras, win};
use image::RgbaImage;
use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

/// Un icono puesto con el Personalizador.
#[derive(Clone, Debug)]
struct Puesto {
    acceso: String,
    /// `.exe` o identificador de la Tienda al que lleva el acceso, en minúsculas.
    destino: String,
    nombre: String,
    ico: String,
}

static PUESTOS: Mutex<Vec<Puesto>> = Mutex::new(Vec::new());
static TIENDA: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn historial() -> std::path::PathBuf {
    datos().join("historial.json")
}

/// Cambia cada vez que se pone o se quita un icono.
pub fn marca() -> Option<SystemTime> {
    std::fs::metadata(historial()).and_then(|m| m.modified()).ok()
}

/// (acceso directo, icono) de cada app cambiada, del más antiguo al más reciente.
fn leer(json: &str) -> Vec<(String, String)> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    let mut l: Vec<(u64, String, String)> = vec![];
    for c in v["cambios"].as_array().into_iter().flatten() {
        if !c["id"].as_str().is_some_and(|i| i.starts_with("app|")) {
            continue;
        }
        let acceso = c["originales"].as_array().into_iter().flatten().find_map(|o| o["Archivo"]["ruta"].as_str());
        let ico = c["creados"].as_array().into_iter().flatten().filter_map(|x| x.as_str()).rfind(|x| x.to_lowercase().ends_with(".ico"));
        if let (Some(a), Some(i)) = (acceso, ico) {
            l.push((c["fecha"].as_u64().unwrap_or(0), a.into(), i.into()));
        }
    }
    l.sort_by_key(|x| x.0);
    l.into_iter().map(|(_, a, i)| (a, i)).collect()
}

/// Vuelve a leer los iconos puestos. Los accesos borrados ya no cuentan.
pub fn recargar() {
    let t = std::fs::read_to_string(historial()).unwrap_or_default();
    let v = leer(&t)
        .into_iter()
        .filter(|(a, i)| Path::new(a).exists() && Path::new(i).exists())
        .map(|(a, i)| Puesto {
            destino: win::destino_acceso(&a).unwrap_or_default().to_lowercase(),
            nombre: solo_letras(&nombre_de(Path::new(&a))),
            acceso: a.to_lowercase(),
            ico: i,
        })
        .collect();
    *PUESTOS.lock().unwrap() = v;
}

/// Familia del paquete de un `.exe` de la Tienda: `…\WindowsApps\Nombre_1.2_x64__id\…` → `nombre_id`.
fn familia(exe: &str) -> Option<String> {
    let e = exe.to_lowercase();
    let carpeta = e.split_once("\\windowsapps\\")?.1.split('\\').next()?.to_string();
    let partes: Vec<&str> = carpeta.split('_').collect();
    (partes.len() >= 5).then(|| format!("{}_{}", partes[0], partes[partes.len() - 1]))
}

fn elegir(ids: &[String], exe: &str) -> Option<String> {
    let f = familia(exe)?;
    let mut v: Vec<&String> = ids.iter().filter(|i| i.to_lowercase().split('!').next() == Some(f.as_str())).collect();
    v.dedup();
    let tallo = solo_letras(&nombre_de(Path::new(exe)));
    // Un paquete puede traer varias apps: la que se llame como el programa.
    v.iter().find(|i| solo_letras(i.rsplit('!').next().unwrap_or("")) == tallo).or(v.first()).map(|i| i.to_string())
}

/// Identificador de la Tienda (`familia!app`) de un `.exe`, si viene de allí.
pub fn id_tienda(exe: &str) -> Option<String> {
    familia(exe)?;
    let mut t = TIENDA.lock().unwrap();
    if let Some(i) = elegir(&t, exe) {
        return Some(i);
    }
    // Primera vez, o recién instalada.
    *t = win::apps_tienda().into_iter().map(|a| a.1).collect();
    elegir(&t, exe)
}

/// El acceso `shell:AppsFolder\…` y el `.exe` son la misma app de la Tienda.
pub fn misma_app(ruta: &str, exe: &str) -> bool {
    let r = ruta.to_lowercase();
    match (r.strip_prefix("shell:appsfolder\\"), familia(exe)) {
        (Some(id), Some(f)) => id.split('!').next() == Some(f.as_str()),
        _ => false,
    }
}

/// Dirección estable: la carpeta de una app de la Tienda cambia con cada actualización.
pub fn ruta_estable(ruta: &str) -> String {
    id_tienda(ruta).map_or_else(|| ruta.to_string(), |i| format!("shell:AppsFolder\\{i}"))
}

fn puesto(v: &[Puesto], ruta: &str, destino: &str) -> Option<String> {
    let (r, d) = (ruta.to_lowercase(), destino.to_lowercase());
    let nombre = solo_letras(&nombre_de(Path::new(ruta)));
    v.iter()
        .rev()
        .find(|p| p.acceso == r || (!d.is_empty() && p.destino == d))
        // Algunos accesos llevan a un lanzador («Update.exe») y no al programa.
        .or_else(|| v.iter().rev().find(|p| r.ends_with(".exe") && nombre.len() >= 4 && p.nombre == nombre))
        .map(|p| p.ico.clone())
}

pub fn imagen(ruta: &str, lado: i32) -> Option<RgbaImage> {
    let r = ruta.to_lowercase();
    let id = if r.ends_with(".exe") { id_tienda(ruta) } else { None };
    let destino = match &id {
        Some(i) => i.clone(),
        None if r.ends_with(".lnk") => win::destino_acceso(ruta).unwrap_or_default(),
        None => r.strip_prefix("shell:appsfolder\\").unwrap_or(&r).to_string(),
    };
    let mio = puesto(&PUESTOS.lock().unwrap(), ruta, &destino);
    mio.and_then(|i| win::icono_shell(&i, lado))
        .or_else(|| id.and_then(|i| win::icono_shell(&format!("shell:AppsFolder\\{i}"), lado)))
        .or_else(|| win::icono_shell(ruta, lado))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const WA: &str = r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.2649.103.0_x64__cv1g1gvanyjgm\WhatsApp.Root.exe";

    #[test]
    fn reconoce_apps_de_la_tienda() {
        assert_eq!(familia(WA).as_deref(), Some("5319275a.whatsappdesktop_cv1g1gvanyjgm"));
        assert_eq!(familia(r"C:\Windows\explorer.exe"), None);
        let ids = vec!["Otra_x!App".to_string(), "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App".into()];
        assert_eq!(elegir(&ids, WA).as_deref(), Some("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"));
        assert!(misma_app(r"shell:AppsFolder\5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", WA));
        assert!(!misma_app(r"shell:AppsFolder\Otra_x!App", WA));
    }

    #[test]
    fn el_icono_puesto_gana_y_el_ultimo_tambien() {
        let p = |a: &str, d: &str, n: &str, i: &str| Puesto { acceso: a.into(), destino: d.into(), nombre: n.into(), ico: i.into() };
        let v = vec![p("c:\\a.lnk", "claude_x!claude", "claude", "1.ico"), p("c:\\b.lnk", "claude_x!claude", "claude", "2.ico"), p("c:\\f.lnk", "c:\\update.exe", "figma", "3.ico")];
        assert_eq!(puesto(&v, "c:\\p\\claude.exe", "Claude_x!Claude").as_deref(), Some("2.ico"));
        assert_eq!(puesto(&v, "C:\\p\\Figma.exe", "c:\\p\\figma.exe").as_deref(), Some("3.ico"));
        assert_eq!(puesto(&v, "C:\\p\\Brave.exe", "c:\\p\\brave.exe"), None);
    }

    #[test]
    fn lee_el_historial() {
        let j = r#"{"cambios":[{"id":"app|x","fecha":2,"originales":[{"Archivo":{"ruta":"b.lnk"}}],"creados":["n.ico","o.png"]},
            {"id":"carpeta|y","fecha":3,"originales":[],"creados":["z.ico"]},{"id":"app|w","fecha":1,"originales":[{"Archivo":{"ruta":"a.lnk"}}],"creados":["m.ico"]}]}"#;
        assert_eq!(leer(j), vec![("a.lnk".into(), "m.ico".into()), ("b.lnk".into(), "n.ico".into())]);
        assert!(leer("roto").is_empty());
    }

    /// Con las apps de este equipo: imprime si cada icono sale entero.
    #[test]
    #[ignore]
    fn iconos_de_este_equipo() {
        win::iniciar_com();
        recargar();
        println!("puestos: {:?}", PUESTOS.lock().unwrap().iter().map(|p| (p.nombre.clone(), p.destino.rsplit('\\').next().unwrap_or("").to_string())).collect::<Vec<_>>());
        for (n, id) in win::apps_tienda().into_iter().filter(|a| ["Claude", "Spotify", "WhatsApp"].contains(&a.0.as_str())) {
            let i = imagen(&format!("shell:AppsFolder\\{id}"), 128).unwrap();
            let ultima = i.enumerate_pixels().filter(|p| p.2[3] > 8).map(|p| p.1).max();
            println!("{n}: {:?} última fila {ultima:?} centro-arriba {:?}", i.dimensions(), i.get_pixel(64, 16));
        }
        println!("exe de WhatsApp -> {:?}", id_tienda(WA));
    }
}
