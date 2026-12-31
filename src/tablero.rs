//! Lo que acompaña al calendario: el tiempo, lo que suena y cómo va el equipo.
//! Nada de esto corre con el panel cerrado: se empieza a mirar al abrirlo y se deja al cerrarlo.

use crate::tono::{acento, capa, suave, vivo};
use crate::{abrir, blanco, datos, dia_semana, fuerte, textura, titular, tinta, tinta_suave, tinta_viva};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Painter, Pos2, Rect, Sense, Stroke, TextureHandle, Ui};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::core::HSTRING;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Sesion, GlobalSystemMediaTransportControlsSessionManager as Gestor,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Marcha,
};
use windows::Storage::Streams::DataReader;

pub const ANCHO: f32 = 330.0;
const ALTO_TIEMPO: f32 = 200.0;
const ALTO_MUSICA: f32 = 92.0;
const HUECO: f32 = 10.0;
/// Cada cuánto se vuelve a pedir el tiempo, en segundos.
const FRESCO: u64 = 30 * 60;
/// A partir de aquí ya no se enseña: engañaría.
const CADUCA: u64 = 12 * 3600;

// ---------------------------------------------------------------- el tiempo

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lugar {
    pub nombre: String,
    /// La región y el país, para distinguir ciudades que se llaman igual.
    #[serde(default)]
    pub zona: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dia {
    /// 0 es domingo.
    pub semana: u32,
    pub codigo: u32,
    pub max: i32,
    pub min: i32,
    pub lluvia: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hora {
    pub hora: u32,
    pub codigo: u32,
    pub temp: i32,
    pub lluvia: u32,
    pub de_dia: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tiempo {
    /// Cuándo se pidió, en segundos desde 1970.
    pub de: u64,
    pub temp: i32,
    pub sensacion: i32,
    pub humedad: u32,
    pub viento: u32,
    pub codigo: u32,
    pub de_dia: bool,
    pub dias: Vec<Dia>,
    #[serde(default)]
    pub horas: Vec<Hora>,
    /// A qué hora sale y se pone el sol.
    #[serde(default)]
    pub sol: (String, String),
}

/// Lo que se guarda: la ciudad elegida y lo último que se supo.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Guardado {
    pub lugar: Option<Lugar>,
    pub tiempo: Option<Tiempo>,
}

fn archivo() -> std::path::PathBuf {
    datos().join("clima.json")
}

/// La ciudad elegida, si la hay.
pub fn ciudad() -> Option<String> {
    let g: Guardado = serde_json::from_slice(&std::fs::read(archivo()).ok()?).ok()?;
    g.lugar.map(|l| l.nombre)
}

pub fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn codificar(t: &str) -> String {
    let c = |b: u8| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") };
    t.bytes().map(c).collect()
}

fn pedir(url: &str) -> Option<Value> {
    serde_json::from_slice(&crate::nueva::bajar(url).ok()?).ok()
}

fn buscar_lugares(t: &str) -> Option<Vec<Lugar>> {
    let v = pedir(&format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count=4&language={}", codificar(t.trim()), crate::idioma::codigo()))?;
    Some(leer_lugares(&v))
}

fn leer_lugares(v: &Value) -> Vec<Lugar> {
    let uno = |l: &Value| {
        let t = |k: &str| l[k].as_str().unwrap_or("").to_string();
        let (region, pais) = (t("admin1"), t("country"));
        let zona = if region.is_empty() || region == pais { pais } else { format!("{region}, {pais}") };
        // Dos decimales, un kilómetro: basta para el tiempo y no señala un sitio exacto.
        let corto = |k: &str| l[k].as_f64().map(|x| (x * 100.0).round() / 100.0);
        Some(Lugar { nombre: l["name"].as_str()?.into(), zona, lat: corto("latitude")?, lon: corto("longitude")? })
    };
    v["results"].as_array().map(|a| a.iter().filter_map(uno).collect()).unwrap_or_default()
}

fn pedir_tiempo(l: &Lugar) -> Option<Tiempo> {
    leer_tiempo(&pedir(&format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,apparent_temperature,\
         relative_humidity_2m,weather_code,wind_speed_10m,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min,\
         precipitation_probability_max,sunrise,sunset&hourly=temperature_2m,weather_code,precipitation_probability,is_day\
         &forecast_hours=8&timezone=auto&forecast_days=7",
        l.lat, l.lon
    ))?)
}

fn leer_tiempo(v: &Value) -> Option<Tiempo> {
    let (c, d, h) = (&v["current"], &v["daily"], &v["hourly"]);
    // «2026-12-29T05:45» → «05:45».
    let reloj = |x: &Value| x.as_str().and_then(|t| t.split('T').nth(1)).unwrap_or("").to_string();
    let n = |x: &Value| x.as_f64().map(|x| x.round() as i32);
    let dias = d["time"].as_array()?.iter().enumerate().filter_map(|(i, f)| {
        let mut f = f.as_str()?.split('-').map(|x| x.parse::<i32>().ok());
        let (a, m, dia) = (f.next()??, f.next()??, f.next()??);
        Some(Dia {
            semana: dia_semana(a, m as u32, dia as u32) as u32,
            codigo: n(&d["weather_code"][i])? as u32,
            max: n(&d["temperature_2m_max"][i])?,
            min: n(&d["temperature_2m_min"][i])?,
            lluvia: n(&d["precipitation_probability_max"][i]).unwrap_or(0) as u32,
        })
    });
    Some(Tiempo {
        de: ahora(),
        temp: n(&c["temperature_2m"])?,
        sensacion: n(&c["apparent_temperature"])?,
        humedad: n(&c["relative_humidity_2m"])? as u32,
        viento: n(&c["wind_speed_10m"])? as u32,
        codigo: n(&c["weather_code"])? as u32,
        de_dia: c["is_day"].as_f64() != Some(0.0),
        dias: dias.collect(),
        horas: h["time"].as_array().map(|v| v.iter().enumerate().filter_map(|(i, t)| {
            Some(Hora {
                hora: reloj(t).get(..2)?.parse().ok()?,
                codigo: n(&h["weather_code"][i])? as u32,
                temp: n(&h["temperature_2m"][i])?,
                lluvia: n(&h["precipitation_probability"][i]).unwrap_or(0) as u32,
                de_dia: h["is_day"][i].as_f64() != Some(0.0),
            })
        }).collect()).unwrap_or_default(),
        sol: (reloj(&d["sunrise"][0]), reloj(&d["sunset"][0])),
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cielo {
    Despejado,
    Claros,
    Nublado,
    Niebla,
    Lluvia,
    Nieve,
    Tormenta,
}

/// Los códigos de la Organización Meteorológica Mundial.
pub fn cielo(codigo: u32) -> (Cielo, &'static str) {
    match codigo {
        0 => (Cielo::Despejado, crate::di("Despejado")),
        1 | 2 => (Cielo::Claros, crate::di("Nubes y claros")),
        3 => (Cielo::Nublado, crate::di("Nublado")),
        45 | 48 => (Cielo::Niebla, crate::di("Niebla")),
        51..=57 => (Cielo::Lluvia, crate::di("Llovizna")),
        61..=67 => (Cielo::Lluvia, crate::di("Lluvia")),
        71..=77 | 85 | 86 => (Cielo::Nieve, crate::di("Nieve")),
        80..=82 => (Cielo::Lluvia, crate::di("Chubascos")),
        95.. => (Cielo::Tormenta, crate::di("Tormenta")),
        _ => (Cielo::Nublado, crate::di("Nublado")),
    }
}

/// `r` es la mitad de lo que ocupa.
pub fn dibujar_cielo(p: &Painter, c: Pos2, r: f32, que: Cielo, de_dia: bool) {
    // Sobre fondo claro, los mismos algo más hondos: siguen siendo un sol y una nube.
    let (sol, nube) = if crate::tema::claro() {
        (Color32::from_rgb(240, 160, 28), Color32::from_rgb(142, 156, 182))
    } else {
        (Color32::from_rgb(255, 198, 88), Color32::from_rgb(214, 222, 236))
    };
    let astro = |c: Pos2, r: f32| {
        if de_dia {
            p.circle_filled(c, r * 0.5, sol);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * r * 0.7, c + d * r * 0.95], Stroke::new((r * 0.12).max(1.0), sol));
            }
        } else {
            // La luna creciente: el arco de fuera y, de vuelta, uno más cerrado. El borde se repasa para suavizarlo.
            const N: u32 = 24;
            let (r, a0) = (r * 0.7, 0.95f32);
            let punto = |i: u32, k: f32| {
                let a = a0 + (std::f32::consts::TAU - 2.0 * a0) * i as f32 / N as f32;
                let eje = a0.cos() * r;
                c + vec2(eje + (a.cos() * r - eje) * k, a.sin() * r)
            };
            let mut m = egui::Mesh::default();
            for i in 0..=N {
                m.colored_vertex(punto(i, 1.0), nube);
                m.colored_vertex(punto(i, 0.55), nube);
                if i < N {
                    m.add_triangle(2 * i, 2 * i + 1, 2 * i + 2);
                    m.add_triangle(2 * i + 1, 2 * i + 2, 2 * i + 3);
                }
            }
            p.add(m);
            let borde = |k: f32| egui::Shape::line((0..=N).map(|i| punto(i, k)).collect(), Stroke::new(1.0f32, nube));
            p.extend([borde(1.0), borde(0.55)]);
        }
    };
    let nubes = |c: Pos2, r: f32, tono: Color32| {
        p.circle_filled(c + vec2(-r * 0.42, r * 0.12), r * 0.34, tono);
        p.circle_filled(c + vec2(-r * 0.02, -r * 0.14), r * 0.46, tono);
        p.circle_filled(c + vec2(r * 0.46, r * 0.1), r * 0.36, tono);
        let base = Rect::from_min_max(c + vec2(-r * 0.42, r * 0.05), c + vec2(r * 0.46, r * 0.46));
        p.rect_filled(base, CornerRadius::ZERO, tono);
    };
    let linea = |a: egui::Vec2, b: egui::Vec2, t: Color32| p.line_segment([c + a * r, c + b * r], Stroke::new((r * 0.13).max(1.2), t));
    let agua = vivo(Color32::from_rgb(120, 178, 255));
    match que {
        Cielo::Despejado => {
            astro(c, r);
        }
        Cielo::Claros => {
            astro(c + vec2(r * 0.34, -r * 0.3), r * 0.72);
            nubes(c + vec2(-r * 0.1, r * 0.22), r * 0.85, nube);
        }
        Cielo::Nublado => nubes(c, r, nube),
        Cielo::Niebla => {
            for (y, x) in [(-0.45, 0.6), (-0.1, 0.85), (0.25, 0.7), (0.6, 0.45)] {
                linea(vec2(-x, y), vec2(x, y), nube);
            }
        }
        Cielo::Lluvia => {
            nubes(c + vec2(0.0, -r * 0.24), r * 0.9, nube);
            for x in [-0.4, 0.0, 0.4] {
                linea(vec2(x + 0.06, 0.42), vec2(x - 0.1, 0.84), agua);
            }
        }
        Cielo::Nieve => {
            nubes(c + vec2(0.0, -r * 0.24), r * 0.9, nube);
            for (x, y) in [(-0.4, 0.5), (0.02, 0.76), (0.42, 0.5)] {
                p.circle_filled(c + vec2(x, y) * r, (r * 0.12).max(1.3), tinta_viva());
            }
        }
        Cielo::Tormenta => {
            nubes(c + vec2(0.0, -r * 0.24), r * 0.9, nube);
            for (a, b) in [(vec2(0.14, 0.2), vec2(-0.12, 0.56)), (vec2(-0.12, 0.56), vec2(0.12, 0.56)), (vec2(0.12, 0.56), vec2(-0.1, 0.95))] {
                linea(a, b, sol);
            }
        }
    }
}

// ---------------------------------------------------------------- lo que suena y el equipo

#[derive(Clone, Default, PartialEq)]
pub struct Musica {
    pub titulo: String,
    pub artista: String,
    pub album: String,
    pub sonando: bool,
    /// Por dónde iba y cuándo se miró.
    pub pos: f64,
    pub dura: f64,
    pub en: Option<Instant>,
}

impl Musica {
    /// Distinta para cada canción.
    pub fn clave(&self) -> String {
        format!("{}\u{1}{}", self.titulo, self.artista)
    }

    pub fn segundo(&self) -> f64 {
        let mas = if self.sonando { self.en.map_or(0.0, |t| t.elapsed().as_secs_f64()) } else { 0.0 };
        // Algunos programas tardan en dar la duración: mientras tanto es 0.
        (self.pos + mas).clamp(0.0, if self.dura < 1.0 { f64::MAX } else { self.dura })
    }
}

#[derive(Clone, Copy)]
pub enum Orden {
    Anterior,
    Pausa,
    Siguiente,
    /// Ha cambiado algo: hay que volver a leerlo.
    Mira,
    Fin,
}

/// De 0 a 1.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Equipo {
    pub procesador: f32,
    pub memoria: (u64, u64),
    pub disco: (u64, u64),
}

fn tiempos() -> (u64, u64) {
    use windows::Win32::Foundation::FILETIME;
    let (mut libre, mut nucleo, mut usuario) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    unsafe {
        let _ = windows::Win32::System::Threading::GetSystemTimes(Some(&mut libre), Some(&mut nucleo), Some(&mut usuario));
    }
    // El del núcleo ya incluye el tiempo libre.
    (n(libre), n(nucleo) + n(usuario))
}

fn ocupado(antes: (u64, u64), despues: (u64, u64)) -> f32 {
    let (libre, todo) = (despues.0.saturating_sub(antes.0), despues.1.saturating_sub(antes.1));
    if todo == 0 {
        return 0.0;
    }
    (1.0 - libre as f32 / todo as f32).clamp(0.0, 1.0)
}

fn memoria() -> (u64, u64) {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys)
}

/// El disco donde está Windows.
fn disco() -> (u64, u64) {
    let raiz = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\";
    let (mut libre, mut todo) = (0, 0);
    unsafe {
        let _ = windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&HSTRING::from(raiz), None, Some(&mut todo), Some(&mut libre));
    }
    (todo - libre.min(todo), todo)
}

pub fn encendido() -> String {
    let m = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 60_000;
    match (m / 1440, m / 60 % 24, m % 60) {
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => crate::frase!("{h} h {m} min"),
        (d, h, _) => format!("{d} d {h} h"),
    }
}

fn leer_musica(s: &Sesion) -> Option<Musica> {
    let p = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let titulo = p.Title().ok()?.to_string();
    if titulo.is_empty() {
        return None;
    }
    let sonando = s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|m| m == Marcha::Playing);
    let l = s.GetTimelineProperties().ok()?;
    let seg = |t: windows::core::Result<windows::Foundation::TimeSpan>| t.map_or(0.0, |t| t.Duration as f64 / 1e7);
    // La posición viene con la hora a la que se midió, en la misma cuenta que los archivos.
    let hora = l.LastUpdatedTime().map_or(0, |t| t.UniversalTime);
    let edad = ((ahora_ft() - hora) as f64 / 1e7).clamp(0.0, 86_400.0);
    let pos = seg(l.Position()) + if sonando && hora > 0 { edad } else { 0.0 };
    let artista = p.Artist().map(|a| a.to_string()).unwrap_or_default();
    let album = p.AlbumTitle().map(|a| a.to_string()).unwrap_or_default();
    Some(Musica { titulo, artista, album, sonando, pos, dura: seg(l.EndTime()) - seg(l.StartTime()), en: Some(Instant::now()) })
}

fn ahora_ft() -> i64 {
    let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64
}

fn leer_portada(s: &Sesion, lado: u32) -> Option<image::RgbaImage> {
    let f = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
    let r = DataReader::CreateDataReader(&f).ok()?;
    let n = r.LoadAsync(f.Size().ok()?.min(12_000_000) as u32).ok()?.get().ok()?;
    let mut b = vec![0u8; n as usize];
    r.ReadBytes(&mut b).ok()?;
    let i = image::load_from_memory(&b).ok()?;
    let l = i.width().min(i.height()).max(1);
    let i = i.crop_imm((i.width() - l) / 2, (i.height() - l) / 2, l, l);
    Some(image::imageops::resize(&i.to_rgba8(), lado, lado, image::imageops::FilterType::Triangle))
}

/// Quien quiere saber lo que suena. Al soltarlo, deja de mirarse.
struct Mando(Sender<Orden>);

impl Drop for Mando {
    fn drop(&mut self) {
        let _ = self.0.send(Orden::Fin);
    }
}

/// Windows avisa cuando cambia la canción, se para o se salta: así no hay que preguntarlo cada poco.
struct Escucha {
    gestor: Gestor,
    cambio: i64,
    sesion: Option<(Sesion, [windows::core::Result<i64>; 3])>,
    tx: Sender<Orden>,
}

impl Escucha {
    fn nueva(tx: &Sender<Orden>) -> Option<Self> {
        let gestor = Gestor::RequestAsync().ok()?.get().ok()?;
        let t = tx.clone();
        let cambio = gestor.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Orden::Mira);
            Ok(())
        }));
        Some(Self { cambio: cambio.ok()?, gestor, sesion: None, tx: tx.clone() })
    }

    /// La sesión de ahora, ya escuchada.
    fn ahora(&mut self) -> Option<Sesion> {
        let s = self.gestor.GetCurrentSession().ok();
        if s != self.sesion.as_ref().map(|x| x.0.clone()) {
            self.soltar();
            self.sesion = s.clone().map(|s| {
                let (a, b, c) = (self.tx.clone(), self.tx.clone(), self.tx.clone());
                let v = [
                    s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = a.send(Orden::Mira); Ok(()) })),
                    s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| { let _ = b.send(Orden::Mira); Ok(()) })),
                    s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| { let _ = c.send(Orden::Mira); Ok(()) })),
                ];
                (s, v)
            });
        }
        s
    }

    fn soltar(&mut self) {
        if let Some((s, [a, b, c])) = self.sesion.take() {
            let _ = a.and_then(|t| s.RemoveMediaPropertiesChanged(t));
            let _ = b.and_then(|t| s.RemovePlaybackInfoChanged(t));
            let _ = c.and_then(|t| s.RemoveTimelinePropertiesChanged(t));
        }
    }
}

impl Drop for Escucha {
    fn drop(&mut self) {
        self.soltar();
        let _ = self.gestor.RemoveCurrentSessionChanged(self.cambio);
    }
}

/// Mide cuánto trabaja el procesador entre una vez y la siguiente.
pub struct Medidor {
    antes: Option<(u64, u64)>,
    disco: ((u64, u64), Instant),
}

impl Default for Medidor {
    fn default() -> Self {
        Self { antes: None, disco: (disco(), Instant::now()) }
    }
}

impl Medidor {
    pub fn medir(&mut self) -> Equipo {
        let t = tiempos();
        if self.disco.1.elapsed().as_secs() > 120 {
            self.disco = (disco(), Instant::now());
        }
        Equipo { procesador: self.antes.replace(t).map_or(0.0, |a| ocupado(a, t)), memoria: memoria(), disco: self.disco.0 }
    }
}

/// Mira lo que suena y, si se pide, el equipo cada segundo. Termina con `Orden::Fin`.
fn mirar(d: &Mutex<Datos>, tx: Sender<Orden>, rx: Receiver<Orden>, equipo: bool, lado: u32, avisar: impl Fn()) {
    crate::win::iniciar_com_libre();
    let mut medidor = equipo.then(Medidor::default);
    let mut medido: Option<Instant> = None;
    let mut escucha: Option<Escucha> = None;
    // De qué canción es la portada, y cuántas veces más se intenta: algunos programas la publican tarde.
    let mut portada = (String::new(), 0);
    let mut leido: Option<Instant> = None;
    loop {
        // Por si algún programa no avisa, se mira de todas formas de vez en cuando.
        if portada.1 > 0 || leido.is_none_or(|t| t.elapsed().as_secs() >= 10) {
            leido = Some(Instant::now());
            if escucha.is_none() {
                escucha = Escucha::nueva(&tx);
            }
            let s = escucha.as_mut().and_then(Escucha::ahora);
            let musica = s.as_ref().and_then(leer_musica);
            let clave = musica.as_ref().map_or(String::new(), |m| m.clave());
            if clave != portada.0 {
                portada = (clave.clone(), 6);
                tomar(d).portada = None;
            }
            tomar(d).musica = musica;
            if portada.1 > 0 && !clave.is_empty() {
                portada.1 -= 1;
                if let Some(i) = s.as_ref().and_then(|s| leer_portada(s, lado)) {
                    portada.1 = 0;
                    tomar(d).portada = Some((clave, i));
                }
            } else {
                portada.1 = 0;
            }
            if medidor.is_none() {
                avisar();
            }
        }
        if let Some(m) = medidor.as_mut().filter(|_| medido.is_none_or(|t| t.elapsed().as_millis() > 900)) {
            medido = Some(Instant::now());
            tomar(d).equipo = m.medir();
            avisar();
        }
        match rx.recv_timeout(Duration::from_millis(if equipo || portada.1 > 0 { 1000 } else { 10_000 })) {
            Ok(Orden::Fin) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(Orden::Mira) => {
                // Al cambiar de canción llegan varios avisos seguidos: con leer una vez basta.
                std::thread::sleep(Duration::from_millis(60));
                loop {
                    match rx.try_recv() {
                        Ok(Orden::Mira) => {}
                        Ok(Orden::Fin) => return,
                        Ok(o) => ordenar(&escucha, o),
                        Err(_) => break,
                    }
                }
                leido = None;
            }
            Ok(o) => {
                ordenar(&escucha, o);
                leido = None;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn ordenar(e: &Option<Escucha>, o: Orden) {
    let Some((s, _)) = e.as_ref().and_then(|e| e.sesion.as_ref()) else { return };
    let _ = match o {
        Orden::Pausa => s.TryTogglePlayPauseAsync(),
        Orden::Siguiente => s.TrySkipNextAsync(),
        Orden::Anterior => s.TrySkipPreviousAsync(),
        Orden::Mira | Orden::Fin => return,
    }
    .and_then(|h| h.get());
    std::thread::sleep(Duration::from_millis(120));
}

// ---------------------------------------------------------------- el panel

#[derive(Default)]
struct Datos {
    guardado: Guardado,
    leido: bool,
    /// Se está pidiendo algo a la red.
    pidiendo: bool,
    fallo: bool,
    /// Ciudades que se llaman como lo escrito.
    lugares: Option<Vec<Lugar>>,
    musica: Option<Musica>,
    portada: Option<(String, image::RgbaImage)>,
    equipo: Equipo,
}

fn tomar(d: &Mutex<Datos>) -> MutexGuard<'_, Datos> {
    d.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Default)]
pub struct Tablero {
    datos: Arc<Mutex<Datos>>,
    /// Mientras esté, hay alguien mirando.
    mando: Option<Mando>,
    portada: Option<(String, TextureHandle)>,
    ciudad: String,
    escribiendo: bool,
    /// Se ve el pronóstico entero, en toda la columna.
    entero: bool,
    pedido: Option<Instant>,
    guardado_de: Option<std::time::SystemTime>,
}

impl Tablero {
    pub fn cerrar(&mut self) {
        if self.mando.take().is_some() {
            *self = Self::default();
        }
    }

    pub fn empezar(&mut self, ctx: &egui::Context) {
        if self.mando.is_some() {
            return;
        }
        self.leer_guardado(false);
        self.escuchar(ctx, true, 128);
    }

    fn escuchar(&mut self, ctx: &egui::Context, equipo: bool, lado: u32) {
        let (tx, rx) = channel();
        self.mando = Some(Mando(tx.clone()));
        let (d, ctx) = (self.datos.clone(), ctx.clone());
        std::thread::spawn(move || mirar(&d, tx, rx, equipo, lado, || crate::despertar(&ctx)));
    }

    /// Hace algo con la red en otro hilo y guarda el resultado.
    fn en_red(&mut self, ctx: &egui::Context, f: impl FnOnce(&Mutex<Datos>) -> bool + Send + 'static) {
        self.pedido = Some(Instant::now());
        tomar(&self.datos).pidiendo = true;
        let (d, ctx) = (self.datos.clone(), ctx.clone());
        std::thread::spawn(move || {
            let bien = f(&d);
            let mut g = tomar(&d);
            (g.pidiendo, g.fallo) = (false, !bien);
            drop(g);
            crate::despertar(&ctx);
        });
    }

    fn poner_al_dia(&mut self, ctx: &egui::Context, l: Lugar) {
        self.en_red(ctx, move |d| {
            let Some(t) = pedir_tiempo(&l) else { return false };
            let g = Guardado { lugar: Some(l), tiempo: Some(t) };
            if let Ok(t) = serde_json::to_string(&g) {
                let _ = std::fs::write(archivo(), t);
                crate::widgets::avisar(crate::widgets::Que::Tiempo);
            }
            tomar(d).guardado = g;
            true
        });
    }

    // ---- lo que usan los widgets del escritorio, que no enseñan el panel

    /// El tiempo guardado. Con `otra_vez`, aunque ya se haya leído.
    pub fn leer_guardado(&mut self, otra_vez: bool) {
        let mut d = tomar(&self.datos);
        if !std::mem::replace(&mut d.leido, true) || otra_vez {
            d.guardado = std::fs::read(archivo()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        }
    }

    /// La ciudad elegida está al sur del ecuador.
    pub fn al_sur(&mut self) -> bool {
        self.leer_guardado(false);
        tomar(&self.datos).guardado.lugar.as_ref().is_some_and(|l| l.lat < 0.0)
    }

    /// Solo lo que suena, con la portada de `lado` píxeles.
    pub fn solo_musica(&mut self, ctx: &egui::Context, si: bool, lado: u32) {
        if !si {
            self.mando = None;
        } else if self.mando.is_none() {
            self.escuchar(ctx, false, lado);
        }
    }

    pub fn clima(&mut self, ctx: &egui::Context) -> (Option<String>, Option<Tiempo>) {
        self.leer_guardado(false);
        self.refrescar(ctx);
        let g = tomar(&self.datos).guardado.clone();
        (g.lugar.map(|l| l.nombre), g.tiempo.filter(|t| ahora().abs_diff(t.de) < CADUCA))
    }

    /// El tiempo, teniendo en cuenta lo que hayan guardado los widgets o el panel.
    pub fn clima_al_dia(&mut self, ctx: &egui::Context) -> Option<Tiempo> {
        let de = std::fs::metadata(archivo()).and_then(|m| m.modified()).ok();
        if self.guardado_de != de {
            self.guardado_de = de;
            self.leer_guardado(true);
        }
        self.clima(ctx).1
    }

    /// Lo que suena, y su portada una sola vez, cuando llega.
    pub fn suena(&mut self, ctx: &egui::Context) -> (Option<Musica>, Option<(String, image::RgbaImage)>) {
        #[cfg(test)]
        if std::env::var_os("CANCION").is_some() {
            let (m, i) = (self.inventada(ctx).0, image::RgbaImage::from_pixel(4, 4, image::Rgba([214, 60, 90, 255])));
            return (m.clone(), m.map(|m| (m.clave(), i)));
        }
        let _ = ctx;
        let mut d = tomar(&self.datos);
        (d.musica.clone(), d.portada.take())
    }

    /// Lo que suena y su portada, si ya ha llegado.
    pub fn musica(&mut self, ctx: &egui::Context) -> (Option<Musica>, Option<TextureHandle>) {
        #[cfg(test)]
        if std::env::var_os("CANCION").is_some() {
            return self.inventada(ctx);
        }
        let mut d = tomar(&self.datos);
        if let Some((k, i)) = d.portada.take() {
            self.portada = Some((k, textura(ctx, "portada", i.width() as i32, &i)));
        }
        let m = d.musica.clone();
        let clave = m.as_ref().map(|m| m.clave());
        (m, self.portada.as_ref().filter(|p| Some(&p.0) == clave.as_ref()).map(|p| p.1.clone()))
    }

    /// Una canción que no existe, con una portada dibujada aquí, para ver los widgets.
    #[cfg(test)]
    fn inventada(&mut self, ctx: &egui::Context) -> (Option<Musica>, Option<TextureHandle>) {
        static INICIO: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let i = image::RgbaImage::from_fn(320, 320, |x, y| {
            let d = ((x as f32 - 210.0).powi(2) + (y as f32 - 120.0).powi(2)).sqrt();
            if d < 62.0 { image::Rgba([255, 214, 150, 255]) } else { image::Rgba([(230 - y / 2) as u8, (90 + x / 8) as u8, (110 + y / 3) as u8, 255]) }
        });
        let t = self.portada.get_or_insert_with(|| ("prueba".into(), textura(ctx, "prueba", 320, &i))).1.clone();
        let m = Musica { titulo: std::env::var("NOMBRE").unwrap_or_else(|_| "Canción de prueba con nombre largo".into()), artista: "Vorz".into(), sonando: true, pos: std::env::var("CANCION").ok().and_then(|s| s.parse().ok()).filter(|s| *s > 9.0).unwrap_or(96.0), dura: 214.0, en: Some(*INICIO.get_or_init(Instant::now)), ..Default::default() };
        (Some(m), Some(t))
    }

    pub fn equipo(&self) -> Equipo {
        #[cfg(test)]
        if std::env::var_os("CANCION").is_some() {
            let gb = |n: u64| n << 30;
            return Equipo { procesador: 0.18, memoria: (gb(7), gb(16)), disco: (gb(240), gb(512)) };
        }
        tomar(&self.datos).equipo
    }

    pub fn mandar(&mut self, o: Orden) {
        if let Some(t) = &self.mando {
            let _ = t.0.send(o);
        }
        if let (Orden::Pausa, Some(q)) = (o, &mut tomar(&self.datos).musica) {
            (q.pos, q.en, q.sonando) = (q.segundo(), Some(Instant::now()), !q.sonando);
        }
    }

    /// Enseña directamente el pronóstico, o el campo de la ciudad si aún no hay.
    pub fn con_pronostico(&mut self) {
        self.leer_guardado(false);
        self.entero = tomar(&self.datos).guardado.tiempo.is_some();
    }

    fn refrescar(&mut self, ctx: &egui::Context) {
        let (lugar, viejo, pidiendo) = {
            let d = tomar(&self.datos);
            (d.guardado.lugar.clone(), d.guardado.tiempo.as_ref().is_none_or(|t| ahora().abs_diff(t.de) > FRESCO), d.pidiendo)
        };
        if let Some(l) = lugar.filter(|_| viejo && !pidiendo && self.pedido.is_none_or(|t| t.elapsed().as_secs() > 120)) {
            self.poner_al_dia(ctx, l);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, r: Rect, cerrar: &mut bool) {
        self.empezar(ui.ctx());
        let corte = |y: f32, alto: f32| Rect::from_min_size(pos2(r.left(), r.top() + y), vec2(r.width(), alto));
        let (a, b) = (ALTO_TIEMPO + HUECO, ALTO_TIEMPO + ALTO_MUSICA + 2.0 * HUECO);
        if self.entero {
            ui.painter().rect_filled(r, crate::pluma::hoja(18), capa(1));
            return self.pronostico_ui(ui, r.shrink(14.0), cerrar);
        }
        let tarjetas = [corte(0.0, ALTO_TIEMPO), corte(a, ALTO_MUSICA), corte(b, r.height() - b)];
        for t in tarjetas {
            ui.painter().rect_filled(t, crate::pluma::hoja(18), capa(1));
        }
        self.tiempo_ui(ui, tarjetas[0].shrink(14.0), cerrar);
        self.musica_ui(ui, tarjetas[1].shrink(14.0));
        self.equipo_ui(ui, tarjetas[2].shrink2(vec2(14.0, 12.0)));
    }

    fn tiempo_ui(&mut self, ui: &mut Ui, r: Rect, cerrar: &mut bool) {
        let (lugar, tiempo, pidiendo, fallo) = {
            let d = tomar(&self.datos);
            (d.guardado.lugar.clone(), d.guardado.tiempo.clone(), d.pidiendo, d.fallo)
        };
        let Some(lugar) = lugar.filter(|_| !self.escribiendo) else { return self.elegir_ciudad(ui, r, pidiendo, fallo) };
        self.refrescar(ui.ctx());
        let p = ui.painter().clone();
        // La ciudad, que se cambia pulsándola.
        let nombre = recortado(ui, &lugar.nombre, 13.0, tinta(), 130.0);
        let caja = Align2::RIGHT_TOP.anchor_size(r.right_top(), nombre.size());
        let resp = ui.interact(caja.expand(5.0), Id::new("ciudad"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            p.rect_filled(caja.expand(5.0), CornerRadius::same(7), blanco(22));
        }
        p.galley(caja.min, nombre, tinta());
        if resp.clicked() {
            (self.escribiendo, self.ciudad) = (true, String::new());
        }
        let Some(t) = tiempo.filter(|t| ahora().abs_diff(t.de) < CADUCA) else {
            let q = if pidiendo || !fallo { crate::di("Consultando el tiempo…") } else { crate::di("Sin conexión. Se volverá a intentar.") };
            p.text(r.center(), Align2::CENTER_CENTER, q, FontId::proportional(13.0), tinta_suave());
            return;
        };
        let (que, dicho) = cielo(t.codigo);
        dibujar_cielo(&p, r.left_top() + vec2(24.0, 28.0), 24.0, que, t.de_dia);
        p.text(r.left_top() + vec2(60.0, 8.0), Align2::LEFT_CENTER, format!("{}°", t.temp), titular(27.0), tinta());
        p.text(r.left_top() + vec2(60.0, 38.0), Align2::LEFT_CENTER, dicho, FontId::proportional(13.0), tinta_suave());
        for (i, q) in [crate::frase!("Sensación {}°", t.sensacion), crate::frase!("Humedad {} %", t.humedad), crate::frase!("Viento {} km/h", t.viento)].into_iter().enumerate() {
            p.text(r.right_top() + vec2(0.0, 29.0 + 15.5 * i as f32), Align2::RIGHT_CENTER, q, FontId::proportional(11.5), tinta_suave());
        }
        // Pulsar en cualquier otro sitio de la tarjeta abre el pronóstico entero.
        let resto = Rect::from_min_max(r.min + vec2(-6.0, if caja.width() > 0.0 { 24.0 } else { 0.0 }), r.max - vec2(-6.0, 12.0));
        let izq = Rect::from_min_max(r.min - vec2(6.0, 6.0), pos2(r.left() + 150.0, resto.top()));
        let abre = |k: &str, z: Rect| ui.interact(z, Id::new(("pronostico", k)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        let (x, y) = (abre("a", resto), abre("b", izq));
        if x.hovered() || y.hovered() {
            p.rect_stroke(r.expand(13.0), CornerRadius::same(17), Stroke::new(1.5f32, suave()), egui::StrokeKind::Inside);
        }
        self.entero = x.clicked() || y.clicked();
        let dias = &t.dias[..t.dias.len().min(5)];
        let paso = r.width() / dias.len().max(1) as f32;
        for (i, d) in dias.iter().enumerate() {
            let c = pos2(r.left() + paso * (i as f32 + 0.5), r.top() + 84.0);
            let n = nombre_dia(i, d);
            let texto = |y: f32, q: String, m: f32, t: Color32| p.text(c + vec2(0.0, y), Align2::CENTER_CENTER, q, FontId::proportional(m), t);
            texto(0.0, n.into(), 11.5, tinta_suave());
            dibujar_cielo(&p, c + vec2(0.0, 22.0), 11.0, cielo(d.codigo).0, true);
            texto(45.0, format!("{}° {}°", d.max, d.min), 12.0, tinta());
            if d.lluvia >= 10 {
                texto(60.0, format!("{} %", d.lluvia), 10.5, vivo(Color32::from_rgb(140, 190, 255)));
            }
        }
        origen(ui, r, cerrar);
    }

    /// El pronóstico entero: ahora, las próximas horas y siete días.
    fn pronostico_ui(&mut self, ui: &mut Ui, r: Rect, cerrar: &mut bool) {
        let (lugar, tiempo) = {
            let d = tomar(&self.datos);
            (d.guardado.lugar.clone(), d.guardado.tiempo.clone())
        };
        let (Some(l), Some(t)) = (lugar, tiempo) else {
            self.entero = false;
            return;
        };
        let p = ui.painter().clone();
        let texto = |x: f32, y: f32, a: Align2, q: &str, m: f32, c: Color32| p.text(r.min + vec2(x, y), a, q, FontId::proportional(m), c);
        // Volver.
        let titulo = recortado_en(ui, &l.nombre, fuerte(14.5), tinta(), 220.0);
        let zona = Rect::from_min_size(r.min - vec2(6.0, 5.0), vec2(titulo.size().x + 32.0, 28.0));
        let resp = ui.interact(zona, Id::new("volver-tiempo"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.hovered() {
            p.rect_filled(zona, CornerRadius::same(8), blanco(22));
        }
        let c = r.min + vec2(4.0, 9.0);
        for d in [-5.0, 5.0] {
            p.line_segment([c + vec2(-3.0, 0.0), c + vec2(2.0, d)], Stroke::new(1.7f32, tinta()));
        }
        p.galley(r.min + vec2(18.0, -1.0), titulo, tinta());
        self.entero = !resp.clicked();
        let (que, dicho) = cielo(t.codigo);
        dibujar_cielo(&p, r.min + vec2(24.0, 54.0), 24.0, que, t.de_dia);
        texto(60.0, 46.0, Align2::LEFT_CENTER, &format!("{}°", t.temp), 32.0, tinta());
        texto(60.0, 72.0, Align2::LEFT_CENTER, dicho, 13.0, tinta_suave());
        let hoy = t.dias.first();
        let detalles = [
            (crate::di("Sensación"), format!("{}°", t.sensacion)),
            (crate::di("Humedad"), format!("{} %", t.humedad)),
            (crate::di("Viento"), format!("{} km/h", t.viento)),
            (crate::di("Lluvia hoy"), format!("{} %", hoy.map_or(0, |d| d.lluvia))),
            (crate::di("Amanece"), t.sol.0.clone()),
            (crate::di("Anochece"), t.sol.1.clone()),
        ];
        for (i, (n, v)) in detalles.iter().enumerate() {
            let (x, y) = ((i % 3) as f32 * r.width() / 3.0, 98.0 + (i / 3) as f32 * 36.0);
            texto(x, y, Align2::LEFT_CENTER, n, 11.5, tinta_suave());
            texto(x, y + 15.0, Align2::LEFT_CENTER, if v.is_empty() { "—" } else { v }, 13.5, tinta());
        }
        let agua = vivo(Color32::from_rgb(140, 190, 255));
        let raya = |y: f32| p.line_segment([r.min + vec2(0.0, y), pos2(r.right(), r.top() + y)], Stroke::new(1.0f32, blanco(18)));
        raya(168.0);
        let paso = r.width() / t.horas.len().max(1) as f32;
        for (i, h) in t.horas.iter().enumerate() {
            let x = paso * (i as f32 + 0.5);
            texto(x, 181.0, Align2::CENTER_CENTER, &if i == 0 { crate::di("ahora").into() } else { format!("{:02}", h.hora) }, 11.5, tinta_suave());
            dibujar_cielo(&p, r.min + vec2(x, 200.0), 9.5, cielo(h.codigo).0, h.de_dia);
            texto(x, 220.0, Align2::CENTER_CENTER, &format!("{}°", h.temp), 12.5, tinta());
            if h.lluvia >= 10 {
                texto(x, 234.0, Align2::CENTER_CENTER, &format!("{} %", h.lluvia), 10.0, agua);
            }
        }
        raya(246.0);
        // La raya de cada día va de su mínima a su máxima, dentro de las de toda la semana.
        let (min, max) = t.dias.iter().fold((i32::MAX, i32::MIN), |(a, b), d| (a.min(d.min), b.max(d.max)));
        for (i, d) in t.dias.iter().enumerate() {
            let y = 259.0 + 20.5 * i as f32;
            texto(0.0, y, Align2::LEFT_CENTER, nombre_dia(i, d), 12.5, tinta());
            dibujar_cielo(&p, r.min + vec2(48.0, y), 9.0, cielo(d.codigo).0, true);
            if d.lluvia >= 10 {
                texto(98.0, y, Align2::RIGHT_CENTER, &format!("{} %", d.lluvia), 11.0, agua);
            }
            texto(130.0, y, Align2::RIGHT_CENTER, &format!("{}°", d.min), 12.5, tinta_suave());
            texto(r.width(), y, Align2::RIGHT_CENTER, &format!("{}°", d.max), 12.5, tinta());
            let (x0, ancho) = (140.0, r.width() - 140.0 - 36.0);
            let en = |g: i32| r.left() + x0 + ancho * (g - min) as f32 / (max - min).max(1) as f32;
            let y = r.top() + y;
            p.rect_filled(Rect::from_min_max(pos2(r.left() + x0, y - 2.0), pos2(r.left() + x0 + ancho, y + 2.0)), CornerRadius::same(2), capa(3));
            p.rect_filled(Rect::from_min_max(pos2(en(d.min), y - 2.0), pos2(en(d.max).max(en(d.min) + 4.0), y + 2.0)), CornerRadius::same(2), acento());
        }
        origen(ui, r, cerrar);
    }

    fn elegir_ciudad(&mut self, ui: &mut Ui, r: Rect, pidiendo: bool, fallo: bool) {
        let p = ui.painter().clone();
        p.text(r.left_top() + vec2(0.0, 6.0), Align2::LEFT_CENTER, crate::di("¿De qué ciudad quieres el tiempo?"), FontId::proportional(13.5), tinta());
        let campo = Rect::from_min_size(r.left_top() + vec2(0.0, 22.0), vec2(r.width(), 32.0));
        p.rect_filled(campo, CornerRadius::same(9), Color32::from_black_alpha(if crate::tema::claro() { 16 } else { 70 }));
        let e = egui::TextEdit::singleline(&mut self.ciudad)
            .frame(false)
            .hint_text(crate::di("Escríbela y pulsa Intro"))
            .font(FontId::proportional(13.5))
            .text_color(tinta())
            .desired_width(campo.width() - 20.0);
        let resp = ui.put(campo.shrink2(vec2(10.0, 6.0)), e);
        if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && self.ciudad.trim().chars().count() > 1 && !pidiendo {
            let t = self.ciudad.clone();
            tomar(&self.datos).lugares = None;
            self.en_red(ui.ctx(), move |d| {
                let l = buscar_lugares(&t);
                let bien = l.is_some();
                tomar(d).lugares = l;
                bien
            });
        }
        let lugares = tomar(&self.datos).lugares.clone();
        let aviso = match &lugares {
            _ if pidiendo => crate::di("Buscando…"),
            Some(l) if l.is_empty() => crate::di("No la encuentro. Prueba a escribirla de otra forma."),
            Some(_) => "",
            None if fallo => crate::di("Sin conexión. Vuelve a intentarlo."),
            None => crate::di("Se envía a Open-Meteo.com, sin tu nombre ni tu cuenta."),
        };
        if !aviso.is_empty() {
            p.text(r.left_top() + vec2(0.0, 72.0), Align2::LEFT_CENTER, aviso, FontId::proportional(12.0), tinta_suave());
            return;
        }
        for (i, l) in lugares.unwrap_or_default().into_iter().enumerate() {
            let f = Rect::from_min_size(r.left_top() + vec2(0.0, 60.0 + 28.0 * i as f32), vec2(r.width(), 27.0));
            let resp = ui.interact(f, Id::new(("lugar", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.hovered() {
                p.rect_filled(f, CornerRadius::same(8), blanco(22));
            }
            let n = recortado(ui, &l.nombre, 13.0, tinta(), 120.0);
            let ancho = n.size().x;
            p.galley(f.left_top() + vec2(8.0, 5.0), n, tinta());
            let z = recortado(ui, &l.zona, 11.5, tinta_suave(), f.width() - ancho - 26.0);
            p.galley(f.left_top() + vec2(17.0 + ancho, 6.5), z, tinta_suave());
            if resp.clicked() {
                self.escribiendo = false;
                {
                    let mut d = tomar(&self.datos);
                    d.lugares = None;
                    d.guardado = Guardado { lugar: Some(l.clone()), tiempo: None };
                }
                self.poner_al_dia(ui.ctx(), l);
            }
        }
    }

    fn musica_ui(&mut self, ui: &mut Ui, r: Rect) {
        let (m, portada) = self.musica(ui.ctx());
        let p = ui.painter().clone();
        let Some(m) = m else {
            self.portada = None;
            p.text(r.center(), Align2::CENTER_CENTER, crate::di("No suena nada"), FontId::proportional(13.0), tinta_suave());
            return;
        };
        let foto = Rect::from_min_size(r.min, vec2(r.height(), r.height()));
        match &portada {
            Some(t) => egui::Image::new(t).corner_radius(10).paint_at(ui, foto),
            None => {
                p.rect_filled(foto, CornerRadius::same(10), blanco(18));
                p.text(foto.center(), Align2::CENTER_CENTER, "♪", FontId::proportional(24.0), tinta_suave());
            }
        }
        let x = foto.right() + 12.0;
        let botones = 96.0;
        let ancho = r.right() - x - botones - 8.0;
        p.galley(pos2(x, r.top() + 4.0), recortado_en(ui, &m.titulo, fuerte(13.5), tinta(), ancho), tinta());
        p.galley(pos2(x, r.top() + 23.0), recortado(ui, &m.artista, 12.0, tinta_suave(), ancho), tinta_suave());
        for (i, o) in [Orden::Anterior, Orden::Pausa, Orden::Siguiente].into_iter().enumerate() {
            let c = pos2(r.right() - botones + 32.0 * (i as f32 + 0.5), r.top() + 20.0);
            let resp = ui.interact(Rect::from_center_size(c, vec2(30.0, 30.0)), Id::new(("mando", i)), Sense::click());
            if resp.hovered() {
                p.circle_filled(c, 15.0, blanco(26));
            }
            boton_de_musica(&p, c, o, m.sonando, 1.0);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.mandar(o);
            }
        }
        if m.dura > 1.0 {
            let y = r.bottom() - 9.0;
            let hora = |s: f64| format!("{}:{:02}", s as u64 / 60, s as u64 % 60);
            let s = m.segundo();
            barra(&p, Rect::from_min_max(pos2(x, y - 2.0), pos2(r.right() - 74.0, y + 2.0)), (s / m.dura) as f32, acento());
            p.text(pos2(r.right(), y), Align2::RIGHT_CENTER, format!("{} / {}", hora(s), hora(m.dura)), FontId::proportional(11.0), tinta_suave());
        }
    }

    fn equipo_ui(&mut self, ui: &mut Ui, r: Rect) {
        let e = tomar(&self.datos).equipo;
        let p = ui.painter();
        let gb = |b: u64| b as f64 / (1u64 << 30) as f64;
        let parte = |(a, b): (u64, u64)| if b == 0 { 0.0 } else { a as f32 / b as f32 };
        let filas = [
            (crate::di("Procesador"), e.procesador, format!("{:.0} %", e.procesador * 100.0)),
            (crate::di("Memoria"), parte(e.memoria), crate::idioma::con_coma(crate::frase!("{:.1} de {:.0} GB", gb(e.memoria.0), gb(e.memoria.1)))),
            (crate::di("Disco"), parte(e.disco), crate::frase!("{:.0} de {:.0} GB", gb(e.disco.0), gb(e.disco.1))),
        ];
        let paso = r.height() / 4.0;
        for (i, (n, v, t)) in filas.into_iter().enumerate() {
            let y = r.top() + paso * (i as f32 + 0.5);
            p.text(pos2(r.left(), y), Align2::LEFT_CENTER, n, fuerte(12.0), tinta());
            let tono = if v > 0.9 { vivo(Color32::from_rgb(255, 140, 120)) } else { acento() };
            barra(p, Rect::from_min_max(pos2(r.left() + 84.0, y - 2.5), pos2(r.right() - 104.0, y + 2.5)), v, tono);
            p.text(pos2(r.right(), y), Align2::RIGHT_CENTER, t, FontId::proportional(12.0), tinta_suave());
        }
        let y = r.top() + paso * 3.5;
        p.text(pos2(r.left(), y), Align2::LEFT_CENTER, crate::di("Encendido"), FontId::proportional(12.5), tinta());
        p.text(pos2(r.right(), y), Align2::RIGHT_CENTER, encendido(), FontId::proportional(12.0), tinta_suave());
    }
}

pub fn nombre_dia(i: usize, d: &Dia) -> &'static str {
    if i == 0 { crate::di("hoy") } else { crate::idioma::dias()[d.semana as usize % 7] }
}

/// De dónde salen los datos: lo pide su licencia, y con enlace.
fn origen(ui: &Ui, r: Rect, cerrar: &mut bool) {
    let q = ui.painter().text(pos2(r.right(), r.bottom() + 5.0), Align2::RIGHT_CENTER, crate::di("Datos de Open-Meteo.com"), FontId::proportional(9.5), blanco(110));
    if ui.interact(q.expand(3.0), Id::new("open-meteo"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        abrir("https://open-meteo.com/");
        *cerrar = true;
    }
}

pub fn barra(p: &Painter, r: Rect, v: f32, tono: Color32) {
    p.rect_filled(r, CornerRadius::same(3), capa(3));
    let v = v.clamp(0.0, 1.0);
    if v > 0.0 {
        p.rect_filled(Rect::from_min_size(r.min, vec2((r.width() * v).max(r.height()), r.height())), CornerRadius::same(3), tono);
    }
}

pub fn boton_de_musica(p: &Painter, c: Pos2, o: Orden, sonando: bool, k: f32) {
    let flecha = |d: f32, dx: f32| {
        let q = |x: f32, y: f32| c + vec2(dx + x * d, y) * k;
        p.add(egui::Shape::convex_polygon(vec![q(-4.0, -5.5), q(5.0, 0.0), q(-4.0, 5.5)], tinta(), Stroke::NONE));
    };
    let palo = |x: f32, y: f32, ancho: f32| p.rect_filled(Rect::from_center_size(c + vec2(x, 0.0) * k, vec2(ancho, 2.0 * y) * k), CornerRadius::same(1), tinta());
    match o {
        Orden::Pausa if sonando => {
            palo(-3.2, 6.0, 3.0);
            palo(3.2, 6.0, 3.0);
        }
        Orden::Pausa => flecha(1.2, 0.5),
        Orden::Siguiente => {
            flecha(1.0, -1.5);
            palo(5.0, 5.5, 2.0);
        }
        Orden::Anterior => {
            flecha(-1.0, 1.5);
            palo(-5.0, 5.5, 2.0);
        }
        Orden::Mira | Orden::Fin => {}
    }
}

/// Una línea; si no cabe, termina en puntos suspensivos.
pub fn recortado(ui: &Ui, t: &str, tam: f32, tono: Color32, ancho: f32) -> Arc<egui::Galley> {
    recortado_en(ui, t, FontId::proportional(tam), tono, ancho)
}

pub fn recortado_en(ui: &Ui, t: &str, letra: FontId, tono: Color32, ancho: f32) -> Arc<egui::Galley> {
    let mut j = egui::text::LayoutJob::simple_singleline(t.into(), letra, tono);
    j.wrap = egui::text::TextWrapping::truncate_at_width(ancho.max(10.0));
    ui.fonts(|f| f.layout_job(j))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_el_tiempo() {
        let v = serde_json::json!({
            "current": {"temperature_2m": 26.3, "apparent_temperature": 28.6, "relative_humidity_2m": 77, "weather_code": 3, "wind_speed_10m": 19.4, "is_day": 0},
            "daily": {"time": ["2026-12-29", "2026-12-30"], "weather_code": [51, 95], "temperature_2m_max": [27.9, -0.4],
                      "temperature_2m_min": [24.9, -3.6], "precipitation_probability_max": [75, null],
                      "sunrise": ["2026-12-29T05:45"], "sunset": ["2026-12-29T18:35"]},
            "hourly": {"time": ["2026-12-29T18:00", "2026-12-29T19:00"], "temperature_2m": [26.1, 25.4], "weather_code": [3, 61],
                       "precipitation_probability": [22, null], "is_day": [1, 0]}
        });
        let t = leer_tiempo(&v).unwrap();
        assert_eq!((t.temp, t.sensacion, t.humedad, t.viento, t.codigo, t.de_dia), (26, 29, 77, 19, 3, false));
        assert_eq!(t.dias, [Dia { semana: 2, codigo: 51, max: 28, min: 25, lluvia: 75 }, Dia { semana: 3, codigo: 95, max: 0, min: -4, lluvia: 0 }]);
        assert_eq!(t.horas, [Hora { hora: 18, codigo: 3, temp: 26, lluvia: 22, de_dia: true }, Hora { hora: 19, codigo: 61, temp: 25, lluvia: 0, de_dia: false }]);
        assert_eq!(t.sol, ("05:45".into(), "18:35".into()));
        assert!(leer_tiempo(&serde_json::json!({"error": true})).is_none());
    }

    #[test]
    fn lee_las_ciudades_sin_su_sitio_exacto() {
        let v = serde_json::json!({"results": [
            {"name": "Trujillo", "latitude": -8.11599, "longitude": -79.02998, "admin1": "La Libertad", "country": "Perú"},
            {"name": "Mónaco", "latitude": 43.73718, "longitude": 7.42145, "country": "Mónaco"}, {"name": "sin sitio"}]});
        let l = leer_lugares(&v);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].zona.as_str(), l[0].lat, l[0].lon), ("La Libertad, Perú", -8.12, -79.03));
        assert_eq!(l[1].zona, "Mónaco");
        assert!(leer_lugares(&serde_json::json!({"generationtime_ms": 0.5})).is_empty());
        assert_eq!(codificar("São Paulo&x=1"), "S%C3%A3o%20Paulo%26x%3D1");
    }

    #[test]
    fn mide_el_procesador() {
        assert_eq!(ocupado((0, 0), (75, 100)), 0.25);
        assert_eq!(ocupado((5, 5), (5, 5)), 0.0);
        assert_eq!(ocupado((0, 0), (120, 100)), 0.0);
        let (m, d) = (memoria(), disco());
        assert!(m.0 > 0 && m.0 <= m.1 && d.0 > 0 && d.0 <= d.1);
    }

    #[test]
    fn la_cancion_no_se_pasa_del_final() {
        let m = Musica { sonando: true, pos: 199.0, dura: 200.0, en: Instant::now().checked_sub(Duration::from_secs(5)), ..Default::default() };
        assert_eq!(m.segundo(), 200.0);
        assert_eq!(Musica { sonando: false, ..m }.segundo(), 199.0);
    }

    #[test]
    #[ignore]
    fn tiempo_en_red() {
        let l = buscar_lugares("Lima").unwrap();
        let t = pedir_tiempo(&l[0]).unwrap();
        assert!(t.dias.len() == 7 && t.horas.len() == 8 && (-60..60).contains(&t.temp), "{t:?}");
    }
}
