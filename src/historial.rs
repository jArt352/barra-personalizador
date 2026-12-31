//! El historial: cómo estaba todo, cada vez que se cambia, para volver a cualquier momento. Lo apunta la barra al ver que
//! algo ha cambiado y lleva medio minuto quieto, y se guarda solo en este equipo.

use crate::configuracion::{boton, fila_en};
use crate::escena::{self, tarjeta, MUESTRA};
use crate::fondos;
use crate::tema::{self, Aspecto};
use crate::turno::Turno;
use crate::vivo::Vivo;
use crate::widgets::{self, temas, Clase, Lista};
use crate::{archivo_de, datos, guardar_en, otras, tinta_suave, tono, Ajustes, Borde};
use eframe::egui::{self, Color32, Context, TextureHandle};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, FILETIME, SYSTEMTIME};
use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

/// Los que se guardan.
const CUANTOS: usize = 30;
/// Los retoques de lo mismo, seguidos, son uno solo: en segundos.
const SEGUIDOS: u64 = 300;

#[derive(Serialize, Deserialize, Clone)]
struct Momento {
    /// Segundos desde 1970. No hay dos iguales.
    cuando: u64,
    barra: Ajustes,
    /// Las barras de las demás pantallas.
    #[serde(default)]
    otras: Vec<(String, Ajustes)>,
    aspecto: Aspecto,
    /// Los colores del fondo de pantalla, en todo el kit.
    colores: bool,
    #[serde(default)]
    widgets: Lista,
    /// Cada pantalla y su imagen. Las que dibuja el programa, por su nombre.
    #[serde(default)]
    fondos: Vec<(String, String)>,
    #[serde(default)]
    vivo: Vivo,
    #[serde(default)]
    turno: Turno,
    /// El fondo lo cambiaba Windows.
    #[serde(default)]
    solo: bool,
    /// Se apuntó justo antes o después de volver: no se junta con lo que venga.
    #[serde(default)]
    fijo: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Parte {
    Posicion,
    Aspecto,
    Barra,
    Widgets,
    Fondo,
}

impl Parte {
    fn nombre(self) -> &'static str {
        match self {
            Parte::Posicion => crate::di("la posición"),
            Parte::Aspecto => crate::di("el aspecto"),
            Parte::Barra => crate::di("la barra"),
            Parte::Widgets => crate::di("los widgets"),
            Parte::Fondo => crate::di("el fondo"),
        }
    }
}

/// Lo que cuenta de los ajustes de una barra. Dónde se buscan las imágenes, si se actualiza sola, su idioma y cuánto gasta no es cómo está puesta.
fn de_barra(a: &Ajustes) -> serde_json::Value {
    let mut v = serde_json::to_value(a).unwrap_or_default();
    if let Some(o) = v.as_object_mut() {
        ["carpeta", "actualizar", "gasto", "idioma", "borde", "pantalla", "aspecto"].iter().for_each(|c| drop(o.remove(*c)));
    }
    v
}

fn misma(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

impl Momento {
    fn ahora() -> Self {
        let barra = otras::principal();
        let l = Lista::cargar();
        // Por su nombre no hace falta guardar el archivo: se vuelve a dibujar.
        let suyo = |r: String| fondos::de_vorz(&r).and_then(|n| fondos::el_de_vorz(&n)).unwrap_or(r);
        Self {
            cuando: SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
            otras: barra.otras.iter().map(|c| (c.clone(), archivo_de(Some(c)))).collect(),
            barra,
            aspecto: tema::de_la_principal(),
            colores: tono::activo(),
            // Los temas guardados son una lista aparte, que no va y viene.
            widgets: Lista { antes: None, mios: vec![], ..l },
            fondos: fondos::puestos().into_iter().map(|(p, r)| (p, suyo(r))).collect(),
            vivo: Vivo::cargar(),
            turno: Turno { ultimo: 0, ..Turno::cargar() },
            solo: fondos::quien_lo_cambia().is_some(),
            fijo: false,
        }
    }

    /// El fondo cambia sin que nadie lo pida.
    fn cambia_solo(&self) -> bool {
        self.solo || self.turno.cada > 0
    }

    /// Las mismas imágenes en las pantallas que estén en los dos.
    fn mismo_fondo(&self, b: &Self) -> bool {
        self.fondos.iter().all(|f| b.fondos.iter().all(|g| f.0 != g.0 || misma(&f.1, &g.1)))
    }

    fn mismos_widgets(&self, b: &Self) -> bool {
        let (a, b) = (&self.widgets, &b.widgets);
        (a.fijos, a.sin_iconos) == (b.fijos, b.sin_iconos) && temas::sin_notas(&a.puestos) == temas::sin_notas(&b.puestos)
    }

    /// En qué se distinguen. Lo escrito en las notas no cuenta.
    fn distinto(&self, b: &Self) -> Vec<Parte> {
        let suyos = |m: &Self| m.otras.iter().map(|o| (o.0.clone(), o.1.borde, o.1.aspecto)).collect::<Vec<_>>();
        let barras = |m: &Self| std::iter::once(&m.barra).chain(m.otras.iter().map(|o| &o.1)).map(de_barra).collect::<Vec<_>>();
        let (x, y) = (suyos(self), suyos(b));
        let mut v = vec![];
        if self.barra.borde != b.barra.borde || self.barra.pantalla != b.barra.pantalla || !x.iter().map(|o| (&o.0, o.1)).eq(y.iter().map(|o| (&o.0, o.1))) {
            v.push(Parte::Posicion);
        }
        if self.aspecto != b.aspecto || self.colores != b.colores || x.iter().any(|o| y.iter().any(|p| o.0 == p.0 && o.2 != p.2)) {
            v.push(Parte::Aspecto);
        }
        if barras(self) != barras(b) {
            v.push(Parte::Barra);
        }
        if !self.mismos_widgets(b) {
            v.push(Parte::Widgets);
        }
        if self.vivo != b.vivo || self.turno != b.turno || !(self.cambia_solo() && b.cambia_solo()) && !self.mismo_fondo(b) {
            v.push(Parte::Fondo);
        }
        v
    }
}

/// Lo añade al principio de la lista, o pone al día el primero si es el mismo.
fn anadir(v: &mut Vec<Momento>, mut n: Momento) {
    let Some(a) = v.first() else { return v.push(n) };
    let d = a.distinto(&n);
    if d.is_empty() {
        // Lo último que se escribió en las notas y, si cambia solo, el fondo de ahora. De una pantalla desconectada, el suyo.
        let faltan: Vec<_> = a.fondos.iter().filter(|f| n.fondos.iter().all(|g| f.0 != g.0)).cloned().collect();
        n.fondos.extend(faltan);
        n = Momento { cuando: a.cuando, fijo: a.fijo || n.fijo, ..n };
        v[0] = n;
        return;
    }
    let seguidos = n.cuando.checked_sub(a.cuando).is_some_and(|s| s < SEGUIDOS);
    n.cuando = n.cuando.max(a.cuando + 1);
    let sigue = seguidos && !a.fijo && !n.fijo && v.get(1).is_some_and(|b| b.distinto(a) == d);
    if sigue {
        n.cuando = a.cuando;
        v.remove(0);
    }
    // Uno igual más viejo sobra: es este.
    v.retain(|m| !m.distinto(&n).is_empty());
    v.insert(0, n);
    v.truncate(CUANTOS);
}

/// Los iconos cambiados tienen ya su `historial.json`, que es del Personalizador.
fn archivo() -> PathBuf {
    datos().join("barra-historial.json")
}

/// Los que no se entiendan se saltan sin perder los demás.
fn cargar() -> Vec<Momento> {
    fn los_que_valen<'d, D: Deserializer<'d>>(d: D) -> Result<Vec<Momento>, D::Error> {
        Ok(Vec::<serde_json::Value>::deserialize(d)?.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
    }
    let t = std::fs::read_to_string(archivo()).unwrap_or_default();
    let mut v = los_que_valen(&mut serde_json::Deserializer::from_str(&t)).unwrap_or_default();
    v.truncate(CUANTOS);
    v
}

/// Solo escribe si hay algo distinto.
fn guardar(v: &[Momento]) -> Result<(), String> {
    let t = serde_json::to_string(v).map_err(|e| e.to_string())?;
    if std::fs::read_to_string(archivo()).is_ok_and(|h| h == t) {
        return Ok(());
    }
    let nuevo = archivo().with_extension("nuevo");
    std::fs::write(&nuevo, t).and_then(|_| std::fs::rename(&nuevo, archivo())).map_err(|e| crate::frase!("No se ha podido guardar el historial: {e}"))
}

/// La barra y la ventana de configuración no lo escriben a la vez.
fn a_solas<R>(f: impl FnOnce() -> R) -> R {
    unsafe {
        let m = CreateMutexW(None, false, w!("Local\\PersonalizadorHistorial")).ok();
        if let Some(m) = m {
            WaitForSingleObject(m, 3000);
        }
        let r = f();
        if let Some(m) = m {
            let _ = (ReleaseMutex(m), CloseHandle(m));
        }
        r
    }
}

fn apuntar(fijo: bool) -> Result<(), String> {
    let n = Momento { fijo, ..Momento::ahora() };
    a_solas(|| {
        let mut v = cargar();
        anadir(&mut v, n);
        guardar(&v)
    })
}

/// Antes de cambiarlo todo de una vez. Que falle no impide el cambio.
pub fn antes_de_cambiar() {
    let _ = apuntar(true);
}

/// Las imágenes a las que se puede volver, para no borrarlas.
pub fn fondos_guardados() -> Vec<String> {
    cargar().into_iter().flat_map(|m| m.fondos).map(|f| f.1).collect()
}

/// Lleva la cuenta de si algo ha cambiado, mirando solo las fechas de los archivos.
#[derive(Default)]
pub struct Vigia {
    vista: u64,
    apuntada: u64,
}

impl Vigia {
    /// Cada medio minuto.
    pub fn mirar(&mut self) {
        let f = firma();
        if f != self.vista {
            // Puede que aún se esté cambiando.
            self.vista = f;
        } else if f != self.apuntada && apuntar(false).is_ok() {
            self.apuntada = f;
        }
    }
}

fn firma() -> u64 {
    let mut h = DefaultHasher::new();
    let mut de = |a: PathBuf| std::fs::metadata(a).and_then(|m| m.modified()).ok().hash(&mut h);
    ["dock-ajustes.json", "widgets.json", "vivo.json", "fondos-turno.json"].iter().for_each(|a| de(datos().join(a)));
    otras::principal().otras.iter().for_each(|c| de(otras::ajustes_de(c)));
    // Lo que hace Windows con cada imagen que se pone.
    let temas = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Themes");
    ["TranscodedWallpaper", "Transcoded_000", "Transcoded_001", "Transcoded_002", "Transcoded_003"].iter().for_each(|a| de(temas.join(a)));
    let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"Control Panel\Desktop");
    k.and_then(|k| k.get_value::<String, _>("WallPaper")).ok().hash(&mut h);
    (serde_json::to_string(&tema::de_la_principal()).ok(), tono::activo()).hash(&mut h);
    h.finish()
}

/// Las notas que siguen ahí se quedan con lo que dicen ahora.
fn con_sus_notas(mut v: Vec<widgets::Widget>, hay: &[widgets::Widget]) -> Vec<widgets::Widget> {
    for w in v.iter_mut().filter(|w| w.clase == Clase::Nota) {
        if let Some(n) = hay.iter().find(|h| h.id == w.id && h.clase == Clase::Nota && !h.texto.is_empty()) {
            w.texto = n.texto.clone();
        }
    }
    v
}

/// Toca solo lo que es distinto. Dice si el fondo ha podido volver.
fn poner(m: Momento, hay: &Momento) -> bool {
    let como = |a: &Ajustes, hoy: &Ajustes| Ajustes { carpeta: hoy.carpeta.clone(), actualizar: hoy.actualizar, gasto: hoy.gasto, idioma: hoy.idioma.clone(), ..a.clone() };
    let iguales = |a: &Ajustes, b: &Ajustes| serde_json::to_value(a).ok() == serde_json::to_value(b).ok();
    // Antes las demás: al guardar la principal se abren las que falten.
    for (c, a) in &m.otras {
        let hoy = archivo_de(Some(c));
        let a = como(a, &hoy);
        if !iguales(&a, &hoy) || !otras::ajustes_de(c).exists() {
            guardar_en(Some(c), &a);
        }
    }
    let a = como(&m.barra, &hay.barra);
    if !iguales(&a, &hay.barra) {
        guardar_en(None, &a);
    }
    if m.aspecto != hay.aspecto {
        tema::a_la_principal(m.aspecto);
    }
    if m.colores != hay.colores {
        tono::poner(m.colores);
    }
    if !m.mismos_widgets(hay) {
        let mut l = Lista::cargar();
        let v = con_sus_notas(m.widgets.puestos.clone(), &l.puestos);
        // Lo que se quita se queda en «Lo que tenías antes».
        l.antes = Some(std::mem::replace(&mut l.puestos, v));
        (l.fijos, l.sin_iconos) = (m.widgets.fijos, m.widgets.sin_iconos);
        l.sana().guardar();
        widgets::avisar(widgets::Que::Lista);
    }
    if m.turno != hay.turno {
        Turno::poner(m.turno.cada, m.turno.carpeta.clone(), m.turno.gama);
    }
    if m.vivo != hay.vivo {
        m.vivo.poner();
    }
    let bien = m.fondos.is_empty() || m.mismo_fondo(hay) || fondos::devolver(&m.fondos);
    escena::ordenar();
    bien
}

fn volver(a: u64) -> Result<(), String> {
    apuntar(true)?;
    let v = a_solas(cargar);
    let (Some(m), Some(hay)) = (v.iter().find(|m| m.cuando == a), v.first()) else { return Err(crate::di("Ese momento ya no está guardado.").into()) };
    let bien = poner(m.clone(), hay);
    apuntar(true)?;
    if bien { Ok(()) } else { Err(crate::di("Todo ha vuelto menos el fondo: esa imagen ya no está. Elige otra en Fondos.").into()) }
}

/// Se queda solo con lo que hay puesto.
fn vaciar() -> Result<(), String> {
    let n = Momento::ahora();
    a_solas(|| guardar(&[n]))?;
    escena::ordenar();
    Ok(())
}

fn local(s: u64) -> SYSTEMTIME {
    // Windows cuenta desde 1601, de cien en cien nanosegundos.
    let n = (s + 11_644_473_600) * 10_000_000;
    let (f, mut u, mut l) = (FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 }, SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&f, &mut u);
        let _ = SystemTimeToTzSpecificLocalTime(None, &u, &mut l);
    }
    l
}

/// El día, dicho desde `hoy`, y la hora.
fn dia_y_hora(s: u64, hoy: u64) -> (String, String) {
    let dia = |t: &SYSTEMTIME| (t.wYear, t.wMonth, t.wDay);
    let (t, h) = (local(s), local(hoy));
    let d = if dia(&t) == dia(&h) {
        crate::di("Hoy").into()
    } else if dia(&t) == dia(&local(hoy.saturating_sub(86_400))) {
        crate::di("Ayer").into()
    } else {
        let mes = t.wMonth as usize;
        if t.wYear == h.wYear { crate::idioma::dia_y_mes(t.wDay, crate::idioma::meses_largo()[mes.clamp(1, 12) - 1]) } else { crate::idioma::fecha_con_ano(t.wDay, mes, t.wYear) }
    };
    (d, format!("{}:{:02}", t.wHour, t.wMinute))
}

fn cambio(v: &[Parte]) -> String {
    let n: Vec<_> = v.iter().map(|p| p.nombre()).collect();
    match n.as_slice() {
        [] => crate::di("El primero que se guardó").into(),
        [a] => crate::frase!("Cambió {a}"),
        [a @ .., z] => crate::frase!("Cambió {} y {z}", a.join(", ")),
    }
}

/// Lo que se enseña de cada uno.
struct Vista {
    cuando: u64,
    nombre: String,
    dice: String,
    aspecto: Aspecto,
    borde: Borde,
    fondo: String,
    esbozo: temas::Esbozo,
}

fn vistas(v: &[Momento]) -> Vec<Vista> {
    let hoy = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let una = |(i, m): (usize, &Momento)| {
        let (dia, hora) = dia_y_hora(m.cuando, hoy);
        Vista {
            cuando: m.cuando,
            nombre: format!("{dia}, {hora}"),
            dice: cambio(&v.get(i + 1).map(|a| a.distinto(m)).unwrap_or_default()),
            aspecto: m.aspecto,
            borde: m.barra.borde,
            fondo: m.fondos.iter().map(|f| f.1.clone()).find(|f| !f.is_empty()).unwrap_or_default(),
            esbozo: temas::en_pequeno(&m.widgets.puestos),
        }
    };
    v.iter().enumerate().map(una).collect()
}

enum Llega {
    Lista(Vec<Vista>),
    Mini(String, image::RgbaImage),
    Hecho(Result<&'static str, String>),
}

pub struct Historial {
    dar: Sender<Llega>,
    llega: Receiver<Llega>,
    lista: Option<Vec<Vista>>,
    /// Por su imagen: muchos llevan la misma.
    minis: HashMap<String, TextureHandle>,
    haciendo: Option<&'static str>,
    dicho: Option<Result<&'static str, String>>,
    /// Vaciarlo pide un segundo clic.
    seguro: bool,
}

impl Historial {
    pub fn nuevo(ctx: &Context) -> Self {
        let (dar, llega) = channel();
        let mut s = Self { dar, llega, lista: None, minis: HashMap::new(), haciendo: None, dicho: None, seguro: false };
        // Lo de ahora mismo también sale.
        s.mandar(ctx, crate::di("Leyendo el historial…"), || apuntar(false), "");
        s
    }

    pub fn ocupado(&self) -> bool {
        self.haciendo.is_some()
    }

    fn mandar(&mut self, ctx: &Context, diciendo: &'static str, f: impl FnOnce() -> Result<(), String> + Send + 'static, bien: &'static str) {
        (self.haciendo, self.dicho, self.seguro) = (Some(diciendo), None, false);
        let (dar, ctx, tengo) = (self.dar.clone(), ctx.clone(), self.minis.keys().cloned().collect::<Vec<_>>());
        std::thread::spawn(move || {
            crate::win::iniciar_com();
            let r = f().map(|_| bien);
            let v = vistas(&cargar());
            let mut faltan: Vec<String> = vec![];
            for f in v.iter().map(|v| &v.fondo) {
                if !f.is_empty() && !tengo.contains(f) && !faltan.contains(f) {
                    faltan.push(f.clone());
                }
            }
            let _ = (dar.send(Llega::Lista(v)), dar.send(Llega::Hecho(r)));
            ctx.request_repaint();
            for f in faltan {
                if let Some(i) = fondos::en_pequeno(&f, MUESTRA.x as i32 * 2) {
                    // Si ya no hay nadie mirando, no se sigue.
                    if dar.send(Llega::Mini(f, i)).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
            }
        });
    }

    /// Dice si ha cambiado lo que hay puesto.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut cambia = false;
        while let Ok(l) = self.llega.try_recv() {
            match l {
                Llega::Lista(v) => {
                    self.minis.retain(|f, _| v.iter().any(|v| v.fondo == *f));
                    self.lista = Some(v);
                }
                Llega::Mini(f, i) => {
                    let t = crate::textura(ui.ctx(), &f, 0, &i);
                    self.minis.insert(f, t);
                }
                Llega::Hecho(r) => {
                    (self.haciendo, self.dicho) = (None, Some(r).filter(|r| *r != Ok("")));
                    cambia = true;
                }
            }
        }
        if self.haciendo.is_some() {
            ui.disable();
        }
        let v = self.lista.as_deref().unwrap_or_default();
        let (t, mal) = match (self.haciendo, &self.dicho) {
            (Some(t), _) => (t, false),
            (_, Some(Ok(t))) => (*t, false),
            (_, Some(Err(t))) => (t.as_str(), true),
            _ => (crate::di("Se guarda solo, en este equipo. Volver a uno no borra los demás"), false),
        };
        let (mut vacia, mut elegido) = (false, None);
        fila_en(ui, 0.0, crate::di("Últimos 30 cambios"), t, if mal { Color32::from_rgb(235, 130, 110) } else { tinta_suave() }, |ui| {
            vacia = v.len() > 1 && boton(ui, if self.seguro { crate::di("¿Seguro?") } else { crate::di("Vaciar") }, false);
        });
        for (n, f) in v.chunks(2).enumerate() {
            ui.horizontal(|ui| {
                for (i, m) in f.iter().enumerate() {
                    let ahora = n + i == 0;
                    let nombre = if ahora { crate::di("Ahora") } else { &m.nombre };
                    if tarjeta(ui, nombre, &m.dice, self.minis.get(&m.fondo), Some(&m.esbozo), &m.aspecto, m.borde, ahora).clicked() && !ahora {
                        elegido = Some(m.cuando);
                    }
                }
            });
        }
        if v.len() == 1 {
            ui.label(egui::RichText::new(crate::di("Cuando cambies algo, aquí saldrá cómo estaba antes.")).size(13.0).color(tinta_suave()));
        }
        ui.label(egui::RichText::new(crate::di("Tus programas anclados y lo escrito en tus notas se quedan como estén.")).size(12.0).color(tinta_suave()));
        if self.haciendo.is_none() {
            let ctx = ui.ctx().clone();
            if let Some(c) = elegido {
                self.mandar(&ctx, crate::di("Volviendo a ese momento…"), move || volver(c), crate::di("Está como entonces. Lo que tenías sigue en la lista"));
            } else if vacia && self.seguro {
                self.mandar(&ctx, crate::di("Vaciando…"), vaciar, crate::di("Vacío. Tu escritorio sigue igual"));
            } else if vacia {
                self.seguro = true;
            }
        }
        cambia
    }
}

/// Cada cuánto se mira.
pub const CADA: Duration = Duration::from_secs(30);

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::tema::TEMAS;
    use eframe::egui::vec2;

    fn uno(cuando: u64, tema: usize) -> Momento {
        let barra = serde_json::from_str(r#"{"borde":"Abajo"}"#).unwrap();
        Momento { cuando, barra, otras: vec![], aspecto: TEMAS[tema].1, colores: true, widgets: Lista::default(), fondos: vec![("A".into(), "vorz:lago".into())], vivo: Vivo::default(), turno: Turno::default(), solo: false, fijo: false }
    }

    fn nota(id: u32, t: &str) -> widgets::Widget {
        serde_json::from_value(serde_json::json!({"id": id, "clase": "Nota", "texto": t})).unwrap()
    }

    fn cuando(v: &[Momento]) -> Vec<u64> {
        v.iter().map(|m| m.cuando).collect()
    }

    #[test]
    fn cada_cambio_se_apunta_una_vez() {
        let mut v = vec![];
        anadir(&mut v, uno(1000, 0));
        anadir(&mut v, uno(2000, 0));
        assert_eq!(cuando(&v), [1000]);
        anadir(&mut v, uno(3000, 1));
        anadir(&mut v, uno(4000, 2));
        assert_eq!(cuando(&v), [4000, 3000, 1000]);
        // Volver a uno lo sube, sin repetirlo ni perder los demás.
        anadir(&mut v, uno(5000, 0));
        assert_eq!(cuando(&v), [5000, 4000, 3000]);
        // Con el reloj atrasado no hay dos con la misma hora.
        anadir(&mut v, uno(10, 3));
        assert_eq!(cuando(&v), [5001, 5000, 4000, 3000]);
        for i in 0..80 {
            anadir(&mut v, Momento { barra: Ajustes { zoom: 0.5 + i as f32 * 0.01, ..uno(0, 0).barra }, ..uno(10_000 + i * 1000, 0) });
        }
        assert_eq!(v.len(), CUANTOS);
        assert_eq!(v[0].cuando, 89_000);
    }

    #[test]
    fn los_retoques_seguidos_son_uno() {
        let z = |c, z| Momento { barra: Ajustes { zoom: z, ..uno(0, 0).barra }, ..uno(c, 0) };
        let mut v = vec![];
        [z(1000, 1.0), z(2000, 1.1), z(2060, 1.2), z(2120, 1.3)].into_iter().for_each(|m| anadir(&mut v, m));
        assert_eq!((cuando(&v), v[0].barra.zoom), (vec![2000, 1000], 1.3));
        // Otra cosa, o pasado un rato, es otro.
        anadir(&mut v, Momento { aspecto: TEMAS[2].1, ..z(2130, 1.3) });
        anadir(&mut v, Momento { aspecto: TEMAS[2].1, ..z(2140, 1.0) });
        assert_eq!(cuando(&v), [2140, 2130, 2000, 1000]);
        // Lo apuntado al volver no se pierde aunque se retoque enseguida.
        anadir(&mut v, Momento { fijo: true, ..z(9000, 0.8) });
        anadir(&mut v, z(9010, 0.9));
        assert_eq!(cuando(&v)[..2], [9010, 9000]);
    }

    #[test]
    fn se_sabe_que_ha_cambiado() {
        let a = uno(1, 0);
        let con = |f: &dyn Fn(&mut Momento)| {
            let mut b = a.clone();
            f(&mut b);
            a.distinto(&b)
        };
        assert_eq!(con(&|m| m.barra.borde = Borde::Arriba), [Parte::Posicion]);
        assert_eq!(con(&|m| m.barra.zoom = 0.7), [Parte::Barra]);
        assert_eq!(con(&|m| m.fondos[0].1 = "vorz:zorro".into()), [Parte::Fondo]);
        assert_eq!(con(&|m| m.widgets.puestos.push(nota(1, ""))), [Parte::Widgets]);
        assert_eq!(con(&|m| (m.aspecto, m.colores) = (TEMAS[3].1, false)), [Parte::Aspecto]);
        // Ni la carpeta de imágenes, ni otra pantalla que se conecta, ni las mayúsculas de una ruta.
        assert!(con(&|m| (m.barra.carpeta, m.barra.actualizar) = ("C:\\x".into(), false)).is_empty());
        assert!(con(&|m| m.barra.gasto.completa = false).is_empty());
        assert!(con(&|m| m.fondos.push(("B".into(), "x".into()))).is_empty() && con(&|m| m.fondos[0].1 = "VORZ:lago".into()).is_empty());
        // Si cambia solo, cada imagen nueva no es un cambio.
        let t = |f: &str| Momento { turno: Turno { cada: 30, ..Default::default() }, fondos: vec![("A".into(), f.into())], ..uno(1, 0) };
        assert!(t("vorz:lago").distinto(&t("vorz:zorro")).is_empty() && !a.distinto(&t("vorz:lago")).is_empty());
        assert_eq!(cambio(&[Parte::Aspecto, Parte::Widgets, Parte::Fondo]), "Cambió el aspecto, los widgets y el fondo");
        assert_eq!(cambio(&[Parte::Barra]), "Cambió la barra");
    }

    #[test]
    fn las_notas_no_se_pierden() {
        let con = |c, t: &str| Momento { widgets: Lista { puestos: vec![nota(4, t)], ..Default::default() }, ..uno(c, 0) };
        let mut v = vec![];
        anadir(&mut v, con(1000, "uno"));
        // Escribir no es un cambio, pero queda lo último; y lo de una pantalla desconectada, también.
        v[0].fondos.push(("B".into(), "vorz:zorro".into()));
        anadir(&mut v, con(2000, "dos"));
        assert_eq!((v.len(), v[0].widgets.puestos[0].texto.as_str(), v[0].fondos.len()), (1, "dos", 2));
        let r = con_sus_notas(vec![nota(4, "vieja"), nota(5, "borrada")], &[nota(4, "nueva"), nota(9, "otra")]);
        assert_eq!(r.iter().map(|w| w.texto.as_str()).collect::<Vec<_>>(), ["nueva", "borrada"]);
    }

    #[test]
    fn el_dia_se_dice_desde_hoy() {
        // Mediodía en cualquier huso de Europa o América, el 15 de marzo de 2026.
        let h = 1_773_590_400;
        assert_eq!((dia_y_hora(h, h).0.as_str(), dia_y_hora(h - 86_400, h).0.as_str()), ("Hoy", "Ayer"));
        assert_eq!(dia_y_hora(h - 5 * 86_400, h).0, "10 de marzo");
        assert_eq!(dia_y_hora(h - 365 * 86_400, h).0, "15 de marzo de 2025");
        assert!(dia_y_hora(h, h).1.ends_with(":00"));
    }

    /// Cambia de verdad el aspecto, los widgets y el fondo unos segundos, y vuelve. Con `LOCALAPPDATA` en otra parte.
    #[test]
    #[ignore]
    fn ida_y_vuelta() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa") && fondos::quien_lo_cambia().is_none());
        let _ = std::fs::remove_file(archivo());
        crate::win::iniciar_com();
        let (hay, aspecto) = (fondos::puestos(), tema::de_la_principal());
        assert!(!hay.is_empty() && hay.iter().all(|h| std::path::Path::new(&h.1).is_file()));
        Lista { puestos: vec![nota(1, "hola")], ..Default::default() }.guardar();
        let r = std::panic::catch_unwind(|| {
            let mut w = Vigia::default();
            w.mirar();
            assert!(cargar().is_empty());
            let t = std::time::Instant::now();
            w.mirar();
            println!("apuntar: {:?}", t.elapsed());
            assert_eq!(cargar().len(), 1);
            let t = std::time::Instant::now();
            (0..20).for_each(|_| w.mirar());
            println!("mirar sin cambios: {:?}", t.elapsed() / 20);
            // Otro fondo, otro aspecto, otros widgets y otra posición.
            assert!(fondos::en_todas("zorro"));
            tema::a_la_principal(TEMAS[3].1);
            guardar_en(None, &Ajustes { borde: Borde::Arriba, zoom: 0.8, ..otras::principal() });
            Lista { puestos: vec![nota(1, "adiós"), nota(2, "x")], ..Lista::cargar() }.guardar();
            w.mirar();
            w.mirar();
            let v = cargar();
            assert_eq!(v.len(), 2);
            assert_eq!(v[0].distinto(&v[1]), [Parte::Posicion, Parte::Aspecto, Parte::Barra, Parte::Widgets, Parte::Fondo]);
            println!("{}", serde_json::to_string(&v[0].fondos).unwrap());
            volver(v[1].cuando).unwrap();
            // Aquí el dibujado está en otra carpeta: se compara cuál es, y no la ruta.
            assert!(cargar()[0].mismo_fondo(&v[1]));
            assert_eq!((tema::de_la_principal(), otras::principal().zoom), (aspecto, v[1].barra.zoom));
            let l = Lista::cargar();
            assert_eq!((l.puestos.len(), l.puestos[0].texto.as_str(), l.antes.unwrap().len()), (1, "adiós", 2));
            // El dibujado ya no está en el disco, y aun así se puede volver a él.
            assert!(!fondos::carpeta_nuestra().join("zorro-1920x1080.jpg").exists());
            let v = cargar();
            assert_eq!(v.len(), 2);
            volver(v[1].cuando).unwrap();
            assert!(fondos::son(&[(fondos::TODAS.into(), "vorz:zorro".into())], &fondos::puestos()) && otras::principal().borde == Borde::Arriba);
            // Una imagen que ya no está no impide que vuelva lo demás.
            let mut v = cargar();
            v[1].fondos.iter_mut().for_each(|f| f.1 = r"C:\no\hay.jpg".into());
            guardar(&v).unwrap();
            assert!(volver(v[1].cuando).unwrap_err().contains("menos el fondo"));
            assert_eq!(tema::de_la_principal(), aspecto);
            vaciar().unwrap();
            assert_eq!(cargar().len(), 1);
        });
        fondos::devolver(&hay);
        tema::a_la_principal(aspecto);
        assert_eq!(fondos::puestos(), hay);
        r.unwrap();
    }

    /// La página, en `DONDE`. No enseña ninguna ventana.
    #[test]
    #[ignore]
    fn historial_en_foto() {
        let mut t = eframe::Taller::default();
        crate::poner_estilo(&t.ctx);
        let mut l = eframe::Lamina::nueva(0, 1).unwrap();
        let (dar, llega) = channel();
        let hoy = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let w: Vec<widgets::Widget> = serde_json::from_str(r#"[{"id":3,"clase":"Reloj","sitio":[1100,40]},{"id":4,"clase":"Musica","fondo":"Nada","sitio":[1100,600]}]"#).unwrap();
        let m = |hace: u64, tema: usize, fondo: &str, borde, w: &[widgets::Widget]| Momento {
            barra: Ajustes { borde, ..uno(0, 0).barra },
            fondos: vec![("A".into(), format!("vorz:{fondo}"))],
            widgets: Lista { puestos: w.to_vec(), ..Default::default() },
            ..uno(hoy - hace, tema)
        };
        let v = [
            m(600, 2, "surfista", Borde::Abajo, &w),
            m(7200, 5, "zorro", Borde::Abajo, &w[..1]),
            m(9000, 5, "zorro", Borde::Izquierda, &w[..1]),
            m(90_000, 1, "globo", Borde::Izquierda, &w[..1]),
            m(400_000, 1, "globo", Borde::Izquierda, &[]),
            m(500_000, 0, "lago", Borde::Izquierda, &[]),
        ];
        let v = vistas(&v);
        for f in ["surfista", "zorro", "globo", "lago"] {
            let f = format!("vorz:{f}");
            let i = fondos::en_pequeno(&f, 508).unwrap();
            dar.send(Llega::Mini(f, i)).unwrap();
        }
        let mut e = Historial { dar, llega, lista: Some(v), minis: HashMap::new(), haciendo: None, dicho: None, seguro: false };
        for _ in 0..3 {
            t.dibujar(&mut l, (0, 0), (750, 1500), Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                    e.ui(ui);
                });
            });
        }
        crate::foto(&l, "historial");
    }
}
