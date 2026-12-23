//! Posiciones de los iconos del escritorio: leerlas y volver a ponerlas.

use windows::core::Interface;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::{
    CoCreateInstance, CoTaskMemFree, IDispatch, IServiceProvider, CLSCTX_ALL,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    IFolderView2, IShellBrowser, IShellItem, IShellWindows, SID_STopLevelBrowser, ShellWindows,
    CSIDL_DESKTOP, FWF_SNAPTOGRID, SIGDN_DESKTOPABSOLUTEPARSING, SVGIO_ALLVIEW, SVSI_POSITIONITEM, SWC_DESKTOP,
    SWFO_NEEDDISPATCH,
};

/// Un icono: quién es y dónde está.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Icono {
    id: String,
    x: i32,
    y: i32,
}

fn vista() -> Option<IFolderView2> {
    unsafe {
        let v: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        let mut h = 0;
        let d: IDispatch = v
            .FindWindowSW(
                &VARIANT::from(CSIDL_DESKTOP as i32),
                &VARIANT::default(),
                SWC_DESKTOP,
                &mut h,
                SWFO_NEEDDISPATCH,
            )
            .ok()?;
        let s: IServiceProvider = d.cast().ok()?;
        let b: IShellBrowser = s.QueryService(&SID_STopLevelBrowser).ok()?;
        b.QueryActiveShellView().ok()?.cast().ok()
    }
}

fn nombre(v: &IFolderView2, i: i32) -> Option<String> {
    unsafe {
        let s = v.GetItem::<IShellItem>(i).ok()?;
        let t = s.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?;
        let r = t.to_string().ok();
        CoTaskMemFree(Some(t.0 as *const _));
        r
    }
}

fn recorrer(v: &IFolderView2, mut con: impl FnMut(*const ITEMIDLIST, String, POINT)) {
    unsafe {
        let n = v.ItemCount(SVGIO_ALLVIEW).unwrap_or(0);
        for i in 0..n {
            let Ok(p) = v.Item(i) else { continue };
            if let (Some(id), Ok(pos)) = (nombre(v, i), v.GetItemPosition(p)) {
                con(p, id, pos);
            }
            CoTaskMemFree(Some(p as *const _));
        }
    }
}

/// Dónde está cada icono ahora. Vacío si Explorer no responde.
fn leer() -> Vec<Icono> {
    let mut r = vec![];
    if let Some(v) = vista() {
        recorrer(&v, |_, id, p| r.push(Icono { id, x: p.x, y: p.y }));
    }
    r
}

/// La colocación ya preparada: se vigila y se aplica en milisegundos.
struct Preparada {
    v: IFolderView2,
    ids: Vec<*const ITEMIDLIST>,
    puntos: Vec<POINT>,
}

impl Preparada {
    fn nueva(sitios: &[Icono]) -> Option<Self> {
        let v = vista()?;
        let (mut ids, mut puntos) = (vec![], vec![]);
        unsafe {
            for i in 0..v.ItemCount(SVGIO_ALLVIEW).unwrap_or(0) {
                let Ok(p) = v.Item(i) else { continue };
                match nombre(&v, i).and_then(|id| sitios.iter().find(|s| s.id == id)) {
                    Some(s) => {
                        ids.push(p as *const ITEMIDLIST);
                        puntos.push(POINT { x: s.x, y: s.y });
                    }
                    None => CoTaskMemFree(Some(p as *const _)),
                }
            }
        }
        (!ids.is_empty()).then_some(Self { v, ids, puntos })
    }

    /// ¿Hay alguno fuera de su sitio?
    fn fuera(&self) -> bool {
        self.ids.iter().zip(&self.puntos).any(|(id, p)| unsafe {
            self.v.GetItemPosition(*id).is_ok_and(|q| (q.x, q.y) != (p.x, p.y))
        })
    }

    /// Los coloca todos de una vez, con «Alinear a la cuadrícula» apagado (si no, Explorer los
    /// reparte a su manera). Devuelve si estaba encendido.
    fn aplicar(&self) -> bool {
        let c = FWF_SNAPTOGRID.0 as u32;
        unsafe {
            let tenia = self.v.GetCurrentFolderFlags().unwrap_or(0) & c != 0;
            if tenia {
                let _ = self.v.SetCurrentFolderFlags(c, 0);
            }
            let _ = self.v.SelectAndPositionItems(
                self.ids.len() as u32,
                self.ids.as_ptr(),
                Some(self.puntos.as_ptr()),
                SVSI_POSITIONITEM.0 as u32,
            );
            tenia
        }
    }
}

impl Drop for Preparada {
    fn drop(&mut self) {
        for p in &self.ids {
            unsafe { CoTaskMemFree(Some(*p as *const _)) };
        }
    }
}

/// Dice si «Alinear a la cuadrícula» está puesto; con `Some`, lo cambia.
fn cuadricula(poner: Option<bool>) -> bool {
    let Some(v) = vista() else { return false };
    let c = FWF_SNAPTOGRID.0 as u32;
    unsafe {
        if let Some(si) = poner {
            let _ = v.SetCurrentFolderFlags(c, if si { c } else { 0 });
        }
        v.GetCurrentFolderFlags().unwrap_or(0) & c != 0
    }
}

// ---------------------------------------------------------------- conservar el orden

type Area = (i32, i32, i32, i32);

/// Lo que se recuerda entre cambios de borde (y entre sesiones).
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
struct Memoria {
    pantalla: (i32, i32),
    /// El orden de quien usa el equipo, y el área de trabajo en la que lo dejó así.
    casa: Vec<Icono>,
    area_casa: Area,
    /// Dónde se pusieron la última vez, y en qué área.
    puesto: Vec<Icono>,
    area: Area,
    /// Cómo se pasó de `casa` a lo puesto.
    #[serde(default)]
    ajuste: (Ajuste, Ajuste),
    /// La barra apagó «Alinear a la cuadrícula» (y tiene que volver a encenderla).
    apagada: bool,
}

fn archivo() -> std::path::PathBuf {
    crate::datos().join("escritorio.json")
}

fn cargar() -> Memoria {
    std::fs::read_to_string(archivo()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn guardar(m: &Memoria) {
    if let Ok(t) = serde_json::to_string(m) {
        let _ = std::fs::write(archivo(), t);
    }
}

fn pantalla() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn area_de_trabajo() -> Area {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut r = RECT::default();
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut r as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    (r.left, r.top, r.right, r.bottom)
}

/// Separación entre columnas (o filas): la menor distancia entre dos valores distintos.
fn paso(v: impl Iterator<Item = i32>, normal: i32) -> i32 {
    let mut v: Vec<i32> = v.collect();
    v.sort_unstable();
    v.windows(2).map(|p| p[1] - p[0]).filter(|d| *d >= normal / 2).min().unwrap_or(normal).min(normal * 2)
}

/// Cómo se pasa de `casa` a otra área en un eje: sumar y, si falta sitio, juntar un poco.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Ajuste {
    suma: f32,
    por: f32,
}

impl Default for Ajuste {
    fn default() -> Self {
        Self { suma: 0.0, por: 1.0 }
    }
}

impl Ajuste {
    fn ida(self, v: i32) -> i32 {
        (v as f32 * self.por + self.suma).round() as i32
    }
    fn vuelta(self, v: i32) -> i32 {
        ((v as f32 - self.suma) / self.por).round() as i32
    }
    /// `antes` y `tras`: lo que ocupa la celda a cada lado del punto del icono.
    fn nuevo(v: &[i32], de: (i32, i32), a: (i32, i32), antes: i32, tras: i32) -> Self {
        let fuera = |d: i32| v.iter().filter(|x| **x + d - antes < a.0 || **x + d + tras > a.1).count();
        let d = [0, a.0 - de.0, a.1 - de.1].into_iter().min_by_key(|d| (fuera(*d), d.abs())).unwrap_or(0);
        let normal = Self { suma: d as f32, por: 1.0 };
        let (Some(min), Some(max)) = (v.iter().min(), v.iter().max()) else { return normal };
        if fuera(d) == 0 || max == min {
            return normal;
        }
        // No caben: el primero junto al borde y los demás, un poco más juntos.
        let primero = a.0 + (min - de.0).clamp(antes, antes + tras);
        let por = (a.1 - tras - primero) as f32 / (max - min) as f32;
        if (0.78..1.0).contains(&por) {
            Self { suma: primero as f32 - *min as f32 * por, por }
        } else {
            normal
        }
    }
}

/// El mismo orden dentro de otra área: no se mueve nada si cabe; si no, se desplaza todo junto, y
/// si aun así falta sitio se juntan un poco las filas. Solo cuando ni eso basta (barra muy gruesa)
/// los que quedarían bajo la barra pasan al hueco libre más cercano.
///
/// Tiene que caber la celda entera: si no, Explorer los recoloca en cuanto se toca un icono.
fn encajar(casa: &[Icono], de: Area, a: Area) -> (Vec<Icono>, (Ajuste, Ajuste)) {
    let (px, py) = (paso(casa.iter().map(|i| i.x), 100), paso(casa.iter().map(|i| i.y), 110));
    // Medido: abajo Explorer pide algo más que una celda (136 px con filas cada 130).
    let (ax, tx, ay, ty) = (px / 3, px - px / 3, 2, py + 8);
    let dentro_x = |x: i32| x - ax >= a.0 && x + tx <= a.2;
    let dentro_y = |y: i32| y - ay >= a.1 && y + ty <= a.3;
    let xs: Vec<i32> = casa.iter().map(|i| i.x).collect();
    let ys: Vec<i32> = casa.iter().map(|i| i.y).collect();
    let mx = Ajuste::nuevo(&xs, (de.0, de.2), (a.0, a.2), ax, tx);
    let my = Ajuste::nuevo(&ys, (de.1, de.3), (a.1, a.3), ay, ty);
    let mut r: Vec<Icono> =
        casa.iter().map(|i| Icono { id: i.id.clone(), x: mx.ida(i.x), y: my.ida(i.y) }).collect();
    let (x0, y0) = match (r.iter().map(|i| i.x).min(), r.iter().map(|i| i.y).min()) {
        (Some(x), Some(y)) => (x, y),
        _ => return (r, (mx, my)),
    };
    // Celdas alineadas con los iconos que ya hay.
    let linea = |cero: i32, p: i32, dentro: &dyn Fn(i32) -> bool| -> Vec<i32> {
        (-40..80).map(|k| cero + k * p).filter(|v| dentro(*v)).collect()
    };
    let (cols, filas) = (linea(x0, px, &dentro_x), linea(y0, py, &dentro_y));
    for k in 0..r.len() {
        if dentro_x(r[k].x) && dentro_y(r[k].y) {
            continue;
        }
        let libre = cols
            .iter()
            .flat_map(|x| filas.iter().map(move |y| (*x, *y)))
            .filter(|(x, y)| {
                !r.iter().enumerate().any(|(j, o)| j != k && (o.x - x).abs() < px * 7 / 10 && (o.y - y).abs() < py * 7 / 10)
            })
            .min_by_key(|(x, y)| (x - r[k].x).pow(2) + (y - r[k].y).pow(2));
        if let Some((x, y)) = libre {
            (r[k].x, r[k].y) = (x, y);
        }
    }
    (r, (mx, my))
}

impl Memoria {
    /// Apunta lo que se haya movido a mano (o es nuevo) desde la última vez.
    fn anotar(&mut self, ahora: &[Icono], area: Area) -> bool {
        if ahora.is_empty() {
            return false;
        }
        if self.casa.is_empty() || self.pantalla != pantalla() || area == self.area_casa {
            let cambia = self.casa != ahora || self.area_casa != area;
            self.pantalla = pantalla();
            self.casa = ahora.to_vec();
            self.area_casa = area;
            self.puesto = ahora.to_vec();
            self.area = area;
            self.ajuste = Default::default();
            return cambia;
        }
        if area != self.area || self.puesto == ahora {
            return false;
        }
        for i in ahora {
            if !self.puesto.contains(i) {
                // Se movió estando la barra en otro borde: ese es ahora su sitio.
                let i = Icono { id: i.id.clone(), x: self.ajuste.0.vuelta(i.x), y: self.ajuste.1.vuelta(i.y) };
                match self.casa.iter_mut().find(|c| c.id == i.id) {
                    Some(c) => *c = i,
                    None => self.casa.push(i),
                }
            }
        }
        self.casa.retain(|c| ahora.iter().any(|i| i.id == c.id));
        self.puesto = ahora.to_vec();
        true
    }
}

enum Aviso {
    Antes(std::sync::mpsc::Sender<()>),
    Despues { primera: bool },
    Salir(std::sync::mpsc::Sender<()>),
}

static CANAL: std::sync::OnceLock<std::sync::mpsc::Sender<Aviso>> = std::sync::OnceLock::new();

fn canal() -> &'static std::sync::mpsc::Sender<Aviso> {
    CANAL.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            crate::win::iniciar_com();
            hilo(rx);
        });
        tx
    })
}

/// Llamar justo antes de cambiar el espacio reservado: apunta el orden y congela los iconos.
pub fn antes() {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = canal().send(Aviso::Antes(tx));
    let _ = rx.recv_timeout(std::time::Duration::from_millis(500));
}

/// Llamar justo después: repone el orden en cuanto Explorer termine de recolocar.
pub fn despues(primera: bool) {
    let _ = canal().send(Aviso::Despues { primera });
}

/// Al cerrar la barra: la cuadrícula vuelve a estar como estaba.
pub fn salir() {
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = canal().send(Aviso::Salir(tx));
    let _ = rx.recv_timeout(std::time::Duration::from_millis(1200));
}

fn hilo(rx: std::sync::mpsc::Receiver<Aviso>) {
    use std::sync::mpsc::RecvTimeoutError;
    use std::time::{Duration, Instant};
    let mut m = cargar();
    let mut pendiente: Option<(Instant, u64)> = None; // desde cuándo y cuánto se vigila
    let mut lista_para: Option<Preparada> = None;
    let mut preparada_en = Instant::now();
    let mut congelado = false;
    let mut intentos = 0;
    // Se puede apuntar: ya se colocó una vez y no hay un cambio a medias.
    let mut lista = false;
    loop {
        let espera = if pendiente.is_some() { 8 } else { 15_000 };
        match rx.recv_timeout(Duration::from_millis(espera)) {
            Ok(Aviso::Antes(ok)) => {
                if lista && pendiente.is_none() && m.anotar(&leer(), area_de_trabajo()) {
                    guardar(&m);
                }
                crate::congelar_iconos(true);
                congelado = true;
                if m.apagada {
                    cuadricula(Some(true));
                    m.apagada = false;
                }
                // Desde aquí Explorer los mueve: no apuntar nada hasta reponerlos.
                lista = false;
                let _ = ok.send(());
            }
            Ok(Aviso::Despues { primera }) => {
                if primera && m.pantalla != pantalla() {
                    m = Memoria { apagada: m.apagada, ..Default::default() };
                }
                pendiente = Some((Instant::now(), if primera { 6000 } else { 2600 }));
                lista_para = None;
                intentos = 0;
                lista = true;
            }
            Ok(Aviso::Salir(ok)) => {
                if lista && pendiente.is_none() {
                    m.anotar(&leer(), area_de_trabajo());
                }
                if m.apagada {
                    cuadricula(Some(true));
                    m.apagada = false;
                }
                guardar(&m);
                crate::congelar_iconos(false);
                let _ = ok.send(());
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some((t, cuanto)) = pendiente else {
            if lista && m.anotar(&leer(), area_de_trabajo()) {
                guardar(&m);
            }
            continue;
        };
        let pasado = t.elapsed().as_millis() as u64;
        let area = area_de_trabajo();
        // Al encender, Explorer va añadiendo iconos: se vuelve a preparar cada segundo.
        if !m.casa.is_empty()
            && (m.area != area || lista_para.is_none() || (cuanto > 3000 && preparada_en.elapsed().as_secs() >= 1))
        {
            let (sitios, ajuste) = encajar(&m.casa, m.area_casa, area);
            m.ajuste = ajuste;
            m.puesto = sitios.clone();
            m.area = area;
            lista_para = Preparada::nueva(&sitios);
            preparada_en = Instant::now();
        }
        if let Some(l) = &lista_para {
            // En un área del mismo tamaño la cuadrícula es la misma y se deja encendida; si Explorer
            // insiste en alinear alguno que se soltó fuera de ella, se respeta.
            let igual = area.2 - area.0 == m.area_casa.2 - m.area_casa.0
                && area.3 - area.1 == m.area_casa.3 - m.area_casa.1;
            if !(igual && intentos >= 3) && l.fuera() {
                m.apagada |= l.aplicar();
                intentos += 1;
                if m.apagada && igual {
                    cuadricula(Some(true));
                    m.apagada = false;
                }
            }
        }
        if congelado && pasado > 2100 {
            crate::congelar_iconos(false);
            congelado = false;
        }
        // Alguien está arrastrando iconos: desde ahora manda lo que haga.
        let tocando = !congelado && crate::pulsando_iconos();
        if pasado > cuanto || tocando {
            if congelado {
                crate::congelar_iconos(false);
                congelado = false;
            }
            pendiente = None;
            lista_para = None;
            let previo = leer();
            // Lo que no esté donde se puso lo ha movido alguien: se apuntará como suyo.
            if !tocando || m.casa.is_empty() {
                m.puesto = previo.clone();
            }
            if m.casa.is_empty() {
                m.anotar(&previo, area);
            }
            guardar(&m);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn malla(cols: i32, filas: i32) -> Vec<Icono> {
        (0..cols)
            .flat_map(|c| (0..filas).map(move |f| Icono { id: format!("{c}-{f}"), x: 124 + c * 121, y: 2 + f * 130 }))
            .collect()
    }
    const IZQ: Area = (84, 0, 1920, 1080);

    fn sin_encimar(r: &[Icono], hueco: i32) {
        for (k, a) in r.iter().enumerate() {
            assert!(r[k + 1..].iter().all(|b| (a.x - b.x).abs() >= hueco || (a.y - b.y).abs() >= hueco));
        }
    }

    #[test]
    fn cabe_y_no_se_mueve() {
        let c = malla(6, 7);
        assert_eq!(encajar(&c, IZQ, IZQ).0, c);
        assert_eq!(encajar(&c, IZQ, (0, 0, 1920, 996)).0, c);
        assert_eq!(encajar(&malla(15, 8), IZQ, IZQ).0, malla(15, 8));
    }

    #[test]
    fn derecha_desplaza_todo_junto() {
        let c = malla(15, 8);
        let (r, _) = encajar(&c, IZQ, (0, 0, 1836, 1080));
        assert!(c.iter().zip(&r).all(|(a, b)| a.x - 84 == b.x && a.y == b.y));
    }

    #[test]
    fn ocho_filas_se_juntan_un_poco() {
        let c = malla(6, 8);
        for a in [(0, 0, 1920, 996), (0, 84, 1920, 1080), (0, 0, 1920, 943)] {
            let (r, (mx, my)) = encajar(&c, IZQ, a);
            assert!(r.iter().all(|i| i.y >= a.1 && i.y + 136 <= a.3), "{a:?}");
            sin_encimar(&r, 100);
            // Mismo orden, misma columna, y se puede deshacer.
            assert!(c.iter().zip(&r).all(|(a, b)| a.x == b.x && (my.vuelta(b.y) - a.y).abs() <= 1 && mx.vuelta(b.x) == a.x));
        }
    }

    #[test]
    fn barra_muy_gruesa_mueve_solo_los_que_no_caben() {
        let c = malla(6, 8);
        let (r, _) = encajar(&c, IZQ, (0, 0, 1920, 800));
        assert!(r.iter().all(|i| i.y + 136 <= 800));
        assert_eq!(c.iter().zip(&r).filter(|(a, b)| a != b).count(), 12);
        sin_encimar(&r, 90);
    }

    #[test]
    fn lo_movido_a_mano_se_apunta() {
        let c = malla(3, 8);
        let a = (0, 84, 1920, 1080);
        let mut m = Memoria { pantalla: pantalla(), casa: c.clone(), area_casa: IZQ, area: a, ..Default::default() };
        (m.puesto, m.ajuste) = encajar(&c, IZQ, a);
        let mut ahora = m.puesto.clone();
        assert!(!m.anotar(&ahora, a));
        (ahora[0].x, ahora[0].y) = (1000, m.puesto[3].y);
        assert!(m.anotar(&ahora, a));
        assert_eq!(m.casa[0].x, 1000);
        assert!((m.casa[0].y - c[3].y).abs() <= 1);
        assert_eq!(m.casa[1..], c[1..]);
    }
}
