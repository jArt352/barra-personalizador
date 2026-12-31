//! Qué icono le toca a cada app en la barra: primero el que se le puso con el Personalizador;
//! si no, el de la app de la Tienda (su `.exe` suele traer otro, o ninguno), y si no, el de Windows.

use crate::{datos, nombre_de, solo_letras, win};
use image::RgbaImage;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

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
/// (nombre, identificador) de las apps de la Tienda.
static TIENDA: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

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

fn elegir(apps: &[(String, String)], exe: &str) -> Option<String> {
    let f = familia(exe)?;
    let mut v: Vec<&String> = apps.iter().map(|a| &a.1).filter(|i| i.to_lowercase().split('!').next() == Some(f.as_str())).collect();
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
    *t = win::apps_tienda();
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

/// Lo anclado (una dirección `shell:AppsFolder\…` o un acceso que lleva a `destino`) es la app
/// que declara la ventana.
pub fn es_app(ruta: &str, destino: &str, app: &str) -> bool {
    let r = ruta.to_lowercase();
    let id = r.strip_prefix("shell:appsfolder\\").unwrap_or(destino);
    !app.is_empty() && id.eq_ignore_ascii_case(app)
}

/// Nombre que Windows le da a una app de la Tienda.
pub fn nombre_tienda(id: &str) -> Option<String> {
    // La lista la llena el cargador; mientras tanto, quien llama usa el título de la ventana.
    let t = TIENDA.try_lock().ok()?;
    t.iter().find(|a| a.1.eq_ignore_ascii_case(id)).map(|a| a.0.clone())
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

// ---------------------------------------------------------------- carga en segundo plano

/// Lado de los iconos de la barra, en píxeles.
pub const LADO: i32 = 128;

/// Pide los iconos a Windows en su propio hilo: el primero de una app puede tardar más de un
/// segundo, y la barra no puede quedarse parada esperándolo.
pub struct Cargador {
    pedidos: Sender<(String, i32)>,
    listos: Receiver<(String, i32, RgbaImage)>,
}

impl Cargador {
    pub fn nuevo(avisar: impl Fn() + Send + 'static) -> Self {
        let (pedidos, por_hacer) = channel::<(String, i32)>();
        let (hechos, listos) = channel();
        std::thread::spawn(move || {
            win::iniciar_com();
            let mut primera = true;
            loop {
                // Entre pedido y pedido, la lista de apps de la Tienda.
                let pedido = if primera { por_hacer.recv_timeout(Duration::from_millis(1500)) } else { por_hacer.recv().map_err(|_| RecvTimeoutError::Disconnected) };
                match pedido {
                    Ok((ruta, lado)) => {
                        let Some(i) = imagen(&ruta, lado) else { continue };
                        if lado == LADO {
                            guardar_copia(&ruta, &i);
                        }
                        if hechos.send((ruta, lado, i)).is_err() {
                            return;
                        }
                        avisar();
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        primera = false;
                        let mut t = TIENDA.lock().unwrap();
                        if t.is_empty() {
                            *t = win::apps_tienda();
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Cargador { pedidos, listos }
    }

    pub fn pedir(&self, ruta: &str, lado: i32) {
        let _ = self.pedidos.send((ruta.to_string(), lado));
    }

    pub fn listos(&self) -> Vec<(String, i32, RgbaImage)> {
        self.listos.try_iter().collect()
    }
}

// ---------------------------------------------------------------- un ayudante para las listas largas

/// Carga los iconos de las listas de apps en otro proceso, que dura lo que la lista. Windows se queda en memoria
/// lo que usa para cada icono: con toda la lista, la barra acababa ocupando más del doble.
pub struct Ayudante {
    hijo: Child,
    entrada: ChildStdin,
    listos: Receiver<(String, RgbaImage)>,
}

impl Ayudante {
    pub fn nuevo(avisar: impl Fn() + Send + 'static) -> Option<Self> {
        let mut hijo = Command::new(std::env::current_exe().ok()?)
            .arg("--iconos")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let (entrada, mut salida) = (hijo.stdin.take()?, hijo.stdout.take()?);
        let (hechos, listos) = channel();
        std::thread::spawn(move || {
            while let Some(x) = recibir(&mut salida) {
                if hechos.send(x).is_err() {
                    return;
                }
                avisar();
            }
        });
        Some(Ayudante { hijo, entrada, listos })
    }

    pub fn pedir(&mut self, ruta: &str) {
        let _ = self.entrada.write_all(format!("{ruta}\n").as_bytes());
    }

    pub fn listos(&self) -> Vec<(String, RgbaImage)> {
        self.listos.try_iter().collect()
    }
}

impl Drop for Ayudante {
    fn drop(&mut self) {
        let _ = self.hijo.kill();
        let _ = self.hijo.wait();
    }
}

fn enviar(a: &mut impl Write, ruta: &str, i: &RgbaImage) -> std::io::Result<()> {
    for n in [ruta.len() as u32, i.width(), i.height()] {
        a.write_all(&n.to_le_bytes())?;
    }
    a.write_all(ruta.as_bytes())?;
    a.write_all(i.as_raw())?;
    a.flush()
}

fn recibir(de: &mut impl Read) -> Option<(String, RgbaImage)> {
    let mut n = [0u32; 3];
    for x in &mut n {
        let mut b = [0u8; 4];
        de.read_exact(&mut b).ok()?;
        *x = u32::from_le_bytes(b);
    }
    let [largo, w, h] = n;
    if largo > 70_000 || w > 1024 || h > 1024 {
        return None;
    }
    let (mut ruta, mut datos) = (vec![0; largo as usize], vec![0; (w * h * 4) as usize]);
    de.read_exact(&mut ruta).ok()?;
    de.read_exact(&mut datos).ok()?;
    Some((String::from_utf8(ruta).ok()?, RgbaImage::from_raw(w, h, datos)?))
}

/// Lado de los iconos de las listas, en píxeles.
const LADO_LISTA: i32 = 64;

/// Delante de una ruta, pide su miniatura (la foto o la primera página, si la tiene) en vez del icono. No vale en un nombre.
pub const MINIATURA: char = '*';
pub const LADO_MINIATURA: i32 = 96;

/// El trabajo del ayudante: una ruta por línea, un icono por respuesta. Acaba cuando la barra deja de pedir.
pub fn ayudar() {
    win::iniciar_com();
    recargar();
    let (pedidos, por_hacer) = channel::<String>();
    // Se lee aparte para que la barra no espere nunca al pedir.
    std::thread::spawn(move || {
        for l in std::io::stdin().lines().map_while(Result::ok) {
            if pedidos.send(l).is_err() {
                return;
            }
        }
        std::process::exit(0);
    });
    let mut salida = std::io::stdout().lock();
    for ruta in por_hacer {
        let i = match ruta.strip_prefix(MINIATURA) {
            Some(r) => win::miniatura(r, LADO_MINIATURA),
            None => imagen(&ruta, LADO_LISTA),
        };
        if let Some(i) = i {
            if enviar(&mut salida, &ruta, &i).is_err() {
                return;
            }
        }
    }
}

/// Copias de los iconos ya vistos, para enseñarlos desde el primer instante.
pub fn carpeta_copias() -> PathBuf {
    datos().join("iconos-barra")
}

fn archivo_copia(ruta: &str) -> PathBuf {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ruta.to_lowercase().hash(&mut h);
    carpeta_copias().join(format!("{:016x}.png", h.finish()))
}

pub fn copia(ruta: &str) -> Option<RgbaImage> {
    Some(image::open(archivo_copia(ruta)).ok()?.to_rgba8())
}

fn guardar_copia(ruta: &str, i: &RgbaImage) {
    if copia(ruta).as_ref() != Some(i) {
        let _ = std::fs::create_dir_all(carpeta_copias());
        let _ = i.save(archivo_copia(ruta));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const WA: &str = r"C:\Program Files\WindowsApps\5319275A.WhatsAppDesktop_2.2649.103.0_x64__cv1g1gvanyjgm\WhatsApp.Root.exe";

    #[test]
    fn los_iconos_viajan_enteros() {
        let mut b = vec![];
        let i = RgbaImage::from_fn(5, 3, |x, y| image::Rgba([x as u8, y as u8, 7, 255]));
        enviar(&mut b, r"C:\Menú\ñandú.lnk", &i).unwrap();
        enviar(&mut b, "otra", &i).unwrap();
        let mut l = &b[..];
        assert_eq!(recibir(&mut l), Some((r"C:\Menú\ñandú.lnk".into(), i.clone())));
        assert_eq!(recibir(&mut l), Some(("otra".into(), i)));
        assert_eq!(recibir(&mut l), None);
        assert_eq!(recibir(&mut &b[..20]), None);
        assert_eq!(recibir(&mut &[255u8; 64][..]), None);
    }

    #[test]
    fn reconoce_apps_de_la_tienda() {
        assert_eq!(familia(WA).as_deref(), Some("5319275a.whatsappdesktop_cv1g1gvanyjgm"));
        assert_eq!(familia(r"C:\Windows\explorer.exe"), None);
        let ids = vec![("Otra".to_string(), "Otra_x!App".to_string()), ("WhatsApp".into(), "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App".into())];
        assert_eq!(elegir(&ids, WA).as_deref(), Some("5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App"));
        assert!(misma_app(r"shell:AppsFolder\5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App", WA));
        assert!(!misma_app(r"shell:AppsFolder\Otra_x!App", WA));
    }

    /// Configuración anclada y su ventana son un solo icono, aunque su `.exe` no esté en «WindowsApps».
    #[test]
    fn reconoce_configuracion() {
        const ID: &str = "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
        assert!(es_app(&format!("shell:AppsFolder\\{ID}"), "", ID));
        assert!(es_app(r"C:\x\Configuración.lnk", ID, ID));
        assert!(!es_app(r"shell:AppsFolder\Otra_x!App", "", ID));
        assert!(!es_app(r"C:\x\Brave.lnk", "", ""));
    }

    /// Lo que tarda cada icono en frío y en caliente, y qué app declara cada ventana abierta.
    #[test]
    #[ignore]
    fn medir_en_este_equipo() {
        win::iniciar_com();
        for w in crate::ventanas_abiertas() {
            println!("ventana: {} -> {:?}", w.exe.rsplit('\\').next().unwrap_or(""), w.app);
        }
        let t = std::time::Instant::now();
        for _ in 0..20 {
            crate::ventanas_abiertas();
        }
        println!("mirar ventanas: {:?} cada vez", t.elapsed() / 20);
        let aj = r"shell:AppsFolder\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel";
        for r in [r"C:\Windows\ImmersiveControlPanel\SystemSettings.exe", aj, WA, r"C:\Windows\explorer.exe"] {
            for vez in 1..=2 {
                let t = std::time::Instant::now();
                let i = imagen(r, 128);
                println!("{vez} {:?} {} {}", t.elapsed(), i.is_some(), r.rsplit('\\').next().unwrap_or(""));
            }
        }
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
