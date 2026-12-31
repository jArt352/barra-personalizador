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

/// Un icono: quién es y dónde está, contado desde la esquina de la pantalla principal.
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

/// Explorer cuenta desde la esquina de todas las pantallas juntas: si se conecta otra encima o a la izquierda, los
/// mismos iconos pasan a tener otros números. Esto es lo que hay que sumarles.
fn origen() -> (i32, i32) {
    let mut p = POINT::default();
    if let Some(l) = crate::lista_de_iconos() {
        unsafe {
            let _ = windows::Win32::Graphics::Gdi::ClientToScreen(l, &mut p);
        }
    }
    (p.x, p.y)
}

/// Dónde está cada icono ahora. Vacío si Explorer no responde.
fn leer() -> Vec<Icono> {
    let mut r = vec![];
    if let Some(v) = vista() {
        let o = origen();
        recorrer(&v, |_, id, p| r.push(Icono { id, x: p.x + o.0, y: p.y + o.1 }));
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
        let o = origen();
        self.ids.iter().zip(&self.puntos).any(|(id, p)| unsafe {
            self.v.GetItemPosition(*id).is_ok_and(|q| (q.x + o.0, q.y + o.1) != (p.x, p.y))
        })
    }

    /// Los coloca todos de una vez, con «Alinear a la cuadrícula» apagado (si no, Explorer los
    /// reparte a su manera). Devuelve si estaba encendido.
    fn aplicar(&self) -> bool {
        let c = FWF_SNAPTOGRID.0 as u32;
        let o = origen();
        let puntos: Vec<POINT> = self.puntos.iter().map(|p| POINT { x: p.x - o.0, y: p.y - o.1 }).collect();
        unsafe {
            let tenia = self.v.GetCurrentFolderFlags().unwrap_or(0) & c != 0;
            if tenia {
                let _ = self.v.SetCurrentFolderFlags(c, 0);
            }
            let _ = self.v.SelectAndPositionItems(
                self.ids.len() as u32,
                self.ids.as_ptr(),
                Some(puntos.as_ptr()),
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
    ejes: (Eje, Eje),
    /// La barra apagó «Alinear a la cuadrícula» (y tiene que volver a encenderla).
    apagada: bool,
    /// Hasta la 0.5.8 se guardaban los números de Explorer tal cual (ver `origen`).
    #[serde(default = "si")]
    de_explorer: bool,
    /// Lo mismo para otros tamaños de la pantalla principal: con la tapa cerrada, por ejemplo, pasa a serlo otra.
    #[serde(default)]
    otras: Vec<Memoria>,
}

fn si() -> bool {
    true
}

fn archivo() -> std::path::PathBuf {
    crate::datos().join("escritorio.json")
}

fn cargar() -> Memoria {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN};
    let mut m: Memoria =
        std::fs::read_to_string(archivo()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    m.al_dia(unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) });
    m
}

fn guardar(m: &Memoria) {
    if let Ok(mut o) = OCUPADO.lock() {
        *o = m.puesto.iter().map(|i| (i.x, i.y)).collect();
    }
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

/// Separación entre columnas (o filas) y por dónde empiezan: la cuadrícula en la que encajan más iconos. Los que se
/// hayan soltado fuera de ella no cuentan.
fn rejilla(v: impl Iterator<Item = i32>, normal: i32) -> (i32, i32) {
    let mut v: Vec<i32> = v.collect();
    v.sort_unstable();
    let mut distintos = v.clone();
    distintos.dedup();
    let mut pasos: Vec<i32> = distintos
        .iter()
        .enumerate()
        .flat_map(|(i, a)| distintos[i + 1..].iter().map(move |b| b - a))
        .filter(|d| (normal / 2..=normal * 2).contains(d))
        .collect();
    pasos.sort_unstable();
    pasos.dedup();
    if pasos.is_empty() {
        pasos.push(normal);
    }
    let (mut mejor, mut dentro) = ((normal, v.first().copied().unwrap_or(0)), 0);
    for p in pasos {
        for cero in &distintos {
            let n = v.iter().filter(|x| (*x - cero) % p == 0).count();
            if n > dentro {
                (mejor, dentro) = ((p, *cero), n);
            }
        }
    }
    mejor
}

/// Pone en la cuadrícula los que estén sueltos, cada uno en la celda libre más cercana. Los demás no se mueven.
fn alinear(v: &[Icono], area: Area) -> Vec<Icono> {
    let ((px, x0), (py, y0)) = (rejilla(v.iter().map(|i| i.x), 100), rejilla(v.iter().map(|i| i.y), 110));
    let mut r = v.to_vec();
    let mut ocupadas: Vec<(i32, i32)> = vec![];
    let mut sueltos = vec![];
    for (k, i) in v.iter().enumerate() {
        if (i.x - x0) % px == 0 && (i.y - y0) % py == 0 && !ocupadas.contains(&(i.x, i.y)) {
            ocupadas.push((i.x, i.y));
        } else {
            sueltos.push(k);
        }
    }
    let celdas = |cero: i32, p: i32, a: i32, b: i32| -> Vec<i32> { (0..=(b - a) / p).map(|k| a + (cero - a).rem_euclid(p) + k * p).filter(|c| *c <= b).collect() };
    let (cols, filas) = (celdas(x0, px, area.0 + px / 4, area.2 - px * 2 / 3), celdas(y0, py, area.1, area.3 - py));
    let mut libres: Vec<(i32, i32)> = cols.iter().flat_map(|x| filas.iter().map(move |y| (*x, *y))).filter(|c| !ocupadas.contains(c)).collect();
    let lejos = |i: &Icono, c: &(i32, i32)| (i.x - c.0).pow(2) + (i.y - c.1).pow(2);
    // Primero el que tenga su celda más a mano.
    while let Some((s, l)) = (0..sueltos.len()).flat_map(|s| (0..libres.len()).map(move |l| (s, l))).min_by_key(|(s, l)| lejos(&v[sueltos[*s]], &libres[*l])) {
        let k = sueltos.remove(s);
        (r[k].x, r[k].y) = libres.remove(l);
    }
    r
}

/// ¿Es la misma cuadrícula, contada desde la esquina de cada área? Entonces la de Explorer también vale y no hace falta
/// apagarla.
fn misma(casa: &[Icono], de: Area, puesto: &[Icono], a: Area) -> bool {
    let eje = |c: Vec<i32>, p: Vec<i32>, d: i32, normal: i32| {
        let ((pc, cc), (pp, cp)) = (rejilla(c.into_iter(), normal), rejilla(p.iter().copied(), normal));
        pc == pp && (cp - cc - d) % pc == 0 && p.iter().all(|x| (x - cp) % pp == 0)
    };
    let x = |v: &[Icono]| v.iter().map(|i| i.x).collect::<Vec<_>>();
    let y = |v: &[Icono]| v.iter().map(|i| i.y).collect::<Vec<_>>();
    eje(x(casa), x(puesto), a.0 - de.0, 100) && eje(y(casa), y(puesto), a.1 - de.1, 110)
}

/// Un grupo de columnas (o filas) seguidas, que se mueve junto: sumar y, si falta sitio, juntar un poco.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Tramo {
    /// Lo que ocupa en `casa`.
    de: (i32, i32),
    suma: f32,
    por: f32,
}

impl Tramo {
    fn ida(&self, v: i32) -> i32 {
        (v as f32 * self.por + self.suma).round() as i32
    }
    fn vuelta(&self, v: i32) -> i32 {
        ((v as f32 - self.suma) / self.por).round() as i32
    }
}

/// Cómo se pasa de `casa` a otra área en un eje.
#[derive(Clone, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Eje {
    tramos: Vec<Tramo>,
    /// Lo que se movió cada borde del área, y dónde está ahora.
    borde: (i32, i32),
    a: (i32, i32),
    paso: i32,
}

impl Eje {
    /// Cada grupo conserva la distancia al borde que tiene más cerca, como hace Windows con su barra.
    /// `antes` y `tras`: lo que ocupa la celda a cada lado del punto del icono.
    fn nuevo(v: &[i32], de: (i32, i32), a: (i32, i32), antes: i32, tras: i32) -> Self {
        let (paso, borde) = (antes + tras, (a.0 - de.0, a.1 - de.1));
        // Con un hueco menor, separar dos grupos podría encimarlos.
        let hueco = paso + (borde.1 - borde.0).abs();
        let mut v = v.to_vec();
        v.sort_unstable();
        let mut grupos: Vec<(i32, i32)> = vec![];
        for x in v {
            match grupos.last_mut() {
                Some(g) if x - g.1 <= hueco => g.1 = x,
                _ => grupos.push((x, x)),
            }
        }
        let tramos = grupos
            .into_iter()
            .map(|(min, max)| {
                let cabe = |d: i32| min + d - antes >= a.0 && max + d + tras <= a.1;
                let (cerca, lejos) = if min - antes - de.0 <= de.1 - max - tras { borde } else { (borde.1, borde.0) };
                let normal = |d: i32| Tramo { de: (min, max), suma: d as f32, por: 1.0 };
                if let Some(d) = [cerca, lejos, 0].into_iter().find(|d| cabe(*d)) {
                    return normal(d);
                }
                // No caben: el primero junto al borde y los demás, un poco más juntos.
                let primero = a.0 + (min - de.0).clamp(antes, paso);
                let por = (a.1 - tras - primero) as f32 / (max - min).max(1) as f32;
                if max > min && (0.78..1.0).contains(&por) {
                    Tramo { de: (min, max), suma: primero as f32 - min as f32 * por, por }
                } else {
                    normal(cerca)
                }
            })
            .collect();
        Self { tramos, borde, a, paso }
    }

    fn ida(&self, v: i32) -> i32 {
        self.tramos.iter().find(|t| (t.de.0..=t.de.1).contains(&v)).map_or(v, |t| t.ida(v))
    }

    /// De dónde vendría algo que ahora está en `v`: con el grupo de al lado o, suelto, con su borde.
    fn vuelta(&self, v: i32) -> i32 {
        let lejos = |t: &Tramo| (t.ida(t.de.0) - v).max(v - t.ida(t.de.1)).max(0);
        match self.tramos.iter().min_by_key(|t| lejos(t)).filter(|t| lejos(t) <= self.paso) {
            Some(t) => t.vuelta(v),
            None if v - self.a.0 <= self.a.1 - v => v - self.borde.0,
            None => v - self.borde.1,
        }
    }
}

/// El mismo orden dentro de otra área: cada grupo sigue a su borde y, si falta sitio, se juntan un
/// poco las filas. Solo cuando ni eso basta (barra muy gruesa)
/// los que quedarían bajo la barra pasan al hueco libre más cercano.
///
/// Tiene que caber la celda entera: si no, Explorer los recoloca en cuanto se toca un icono.
fn encajar(casa: &[Icono], de: Area, a: Area) -> (Vec<Icono>, (Eje, Eje)) {
    let (px, py) = (rejilla(casa.iter().map(|i| i.x), 100).0, rejilla(casa.iter().map(|i| i.y), 110).0);
    // Medido: abajo Explorer pide algo más que una celda (136 px con filas cada 130).
    let (ax, tx, ay, ty) = (px / 3, px - px / 3, 2, py + 8);
    let dentro_x = |x: i32| x - ax >= a.0 && x + tx <= a.2;
    let dentro_y = |y: i32| y - ay >= a.1 && y + ty <= a.3;
    let xs: Vec<i32> = casa.iter().map(|i| i.x).collect();
    let ys: Vec<i32> = casa.iter().map(|i| i.y).collect();
    let mx = Eje::nuevo(&xs, (de.0, de.2), (a.0, a.2), ax, tx);
    let my = Eje::nuevo(&ys, (de.1, de.3), (a.1, a.3), ay, ty);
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

/// ¿Está en la pantalla principal? En las demás no hay barra y sus iconos no se tocan.
fn en_principal(i: &Icono, p: (i32, i32)) -> bool {
    (0..p.0).contains(&i.x) && (0..p.1).contains(&i.y)
}

/// ¿Hay alguna pantalla donde está?
fn se_ve(i: &Icono) -> bool {
    use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
    unsafe { !MonitorFromPoint(POINT { x: i.x + 20, y: i.y + 20 }, MONITOR_DEFAULTTONULL).is_invalid() }
}

/// `encajar` para los de la pantalla principal. Los de otras se quedan donde estaban, y los de una que ya no está
/// conectada, donde los haya dejado Explorer. `barras`: las demás pantallas con una barra, enteras y lo que dejan libre.
fn repartir(casa: &[Icono], de: Area, a: Area, p: (i32, i32), barras: &[(Area, Area)], se_ve: impl Fn(&Icono) -> bool) -> (Vec<Icono>, (Eje, Eje)) {
    let (mios, otros): (Vec<Icono>, Vec<Icono>) = casa.iter().cloned().partition(|i| en_principal(i, p));
    let (mut r, ejes) = encajar(&mios, de, a);
    let mut otros: Vec<Icono> = otros.into_iter().filter(|i| se_ve(i)).collect();
    for &(toda, libre) in barras {
        let dentro = |i: &Icono, a: Area| (a.0..a.2).contains(&i.x) && (a.1..a.3).contains(&i.y);
        let (suyos, resto): (Vec<Icono>, Vec<Icono>) = std::mem::take(&mut otros).into_iter().partition(|i| dentro(i, toda));
        // Solo si la barra taparía alguno.
        let cabe = |i: &Icono| dentro(i, libre) && dentro(&Icono { id: String::new(), x: i.x + 75, y: i.y + 100 }, libre);
        // Con otra escala la celda no se mide igual: unos píxeles de más, que son del aire de la franja.
        let holgado = |a: Area| (a.0 - 8, a.1 - 8, a.2, a.3);
        otros = if suyos.iter().all(cabe) { suyos } else { encajar(&suyos, holgado(toda), holgado(libre)).0 };
        otros.extend(resto);
    }
    r.extend(otros);
    (r, ejes)
}

impl Memoria {
    /// Pasa a contar desde la pantalla principal lo que se guardó con los números de Explorer.
    fn al_dia(&mut self, origen: (i32, i32)) {
        if std::mem::take(&mut self.de_explorer) {
            for i in self.casa.iter_mut().chain(&mut self.puesto) {
                (i.x, i.y) = (i.x + origen.0, i.y + origen.1);
            }
        }
    }

    /// Guarda lo de este tamaño de pantalla y saca lo que se supiera del otro.
    fn cambiar(&mut self, p: (i32, i32)) {
        if self.pantalla == p {
            return;
        }
        let (mut otras, apagada) = (std::mem::take(&mut self.otras), self.apagada);
        let nueva = otras.iter().position(|m| m.pantalla == p).map(|i| otras.remove(i)).unwrap_or_default();
        let vieja = std::mem::replace(self, nueva);
        if !vieja.casa.is_empty() {
            otras.insert(0, vieja);
            otras.truncate(5);
        }
        (self.pantalla, self.apagada, self.otras) = (p, apagada, otras);
    }

    /// La cuadrícula es la de Explorer y ha juntado o separado un poco las filas: desde ahora esa es la buena.
    fn adoptar(&mut self, ahora: &[Icono], area: Area) {
        if self.casa.len() == ahora.len() && self.casa.iter().all(|a| ahora.iter().any(|b| a.id == b.id)) {
            (self.casa, self.area_casa, self.ejes) = (ahora.to_vec(), area, Default::default());
        }
    }

    /// Los que se soltaron en cualquier parte, a su celda. Solo los de la pantalla principal.
    fn ordenar(&mut self) -> bool {
        let (mios, otros): (Vec<Icono>, Vec<Icono>) = self.casa.iter().cloned().partition(|i| en_principal(i, self.pantalla));
        let r = [alinear(&mios, self.area_casa), otros].concat();
        let cambia = r.iter().any(|i| !self.casa.contains(i));
        if cambia {
            self.casa = r;
        }
        cambia
    }

    /// Apunta lo que se haya movido a mano (o es nuevo) desde la última vez.
    fn anotar(&mut self, ahora: &[Icono], area: Area) -> bool {
        if ahora.is_empty() {
            return false;
        }
        // Volver al área donde se guardó no basta para apuntarlo todo: si ahí no cabían, lo que se ve es el ajuste
        // que se les hizo y no el orden de quien usa el equipo.
        if self.casa.is_empty() || self.pantalla != pantalla() {
            let cambia = self.casa != ahora || self.area_casa != area;
            self.pantalla = pantalla();
            self.casa = ahora.to_vec();
            self.area_casa = area;
            self.puesto = ahora.to_vec();
            self.area = area;
            self.ejes = Default::default();
            return cambia;
        }
        if area != self.area || self.puesto == ahora {
            return false;
        }
        for i in ahora {
            if !self.puesto.contains(i) {
                // Se movió estando la barra en otro borde: ese es ahora su sitio.
                let i = if en_principal(i, self.pantalla) {
                    Icono { id: i.id.clone(), x: self.ejes.0.vuelta(i.x), y: self.ejes.1.vuelta(i.y) }
                } else {
                    i.clone()
                };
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

/// ¿Está delante el escritorio? Es lo que pasa al arrastrar un icono.
fn en_el_escritorio() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetForegroundWindow, GA_ROOT};
    crate::lista_de_iconos().is_some_and(|l| unsafe { GetAncestor(l, GA_ROOT) == GetForegroundWindow() })
}

/// Lo que ocupan los iconos de la pantalla principal, para no ponerles nada encima.
pub fn ocupado() -> Vec<Area> {
    let mut v = OCUPADO.lock().map(|v| v.clone()).unwrap_or_default();
    if v.is_empty() {
        // La configuración es otro proceso: lo último que apuntó la barra.
        v = cargar().puesto.iter().map(|i| (i.x, i.y)).collect();
    }
    let ((px, _), (py, _)) = (rejilla(v.iter().map(|i| i.0), 100), rejilla(v.iter().map(|i| i.1), 110));
    v.iter().map(|i| (i.0 - px / 3, i.1 - 2, i.0 + px - px / 3, i.1 + py - 2)).collect()
}

static OCUPADO: std::sync::Mutex<Vec<(i32, i32)>> = std::sync::Mutex::new(vec![]);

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
    if crate::otras::soy() {
        return crate::otras::iconos_antes();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = canal().send(Aviso::Antes(tx));
    let _ = rx.recv_timeout(std::time::Duration::from_millis(500));
}

/// Llamar justo después: repone el orden en cuanto Explorer termine de recolocar.
pub fn despues(primera: bool) {
    if crate::otras::soy() {
        return crate::otras::iconos_despues();
    }
    let _ = canal().send(Aviso::Despues { primera });
}

/// Al cerrar la barra: la cuadrícula vuelve a estar como estaba.
pub fn salir() {
    if crate::otras::soy() {
        return antes();
    }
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
    let mut barras_vistas = vec![];
    // Quien tiene apagada «Alinear a la cuadrícula» los quiere donde los suelta.
    let mut con_rejilla = m.apagada || cuadricula(None);
    let mut cabal = false;
    let mut mirado = Instant::now();
    loop {
        // Con la de Explorer apagada los alinea la barra, y se nota si tarda.
        let espera = if pendiente.is_some() { 8 } else if m.apagada && lista { 1000 } else { 15_000 };
        match rx.recv_timeout(Duration::from_millis(espera)) {
            Ok(Aviso::Antes(ok)) => {
                if m.pantalla != pantalla() {
                    m.cambiar(pantalla());
                } else if lista && pendiente.is_none() && m.anotar(&leer(), area_de_trabajo()) {
                    guardar(&m);
                }
                crate::congelar_iconos(true);
                congelado = true;
                con_rejilla = m.apagada || cuadricula(None);
                if m.apagada {
                    cuadricula(Some(true));
                    m.apagada = false;
                }
                // Desde aquí Explorer los mueve: no apuntar nada hasta reponerlos.
                lista = false;
                let _ = ok.send(());
            }
            Ok(Aviso::Despues { primera }) => {
                if primera {
                    m.cambiar(pantalla());
                }
                // Si aún se vigilaba el arranque, no se acorta.
                let queda = pendiente.map_or(0, |(t, c)| c.saturating_sub(t.elapsed().as_millis() as u64));
                pendiente = Some((Instant::now(), queda.max(if primera { 6000 } else { 2600 })));
                lista_para = None;
                intentos = 0;
                lista = true;
            }
            Ok(Aviso::Salir(ok)) => {
                if m.pantalla != pantalla() {
                    m.cambiar(pantalla());
                } else if lista && pendiente.is_none() {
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
            if lista && m.pantalla != pantalla() {
                // Ha cambiado la principal y la barra está en otra.
                m.cambiar(pantalla());
                if !m.casa.is_empty() {
                    pendiente = Some((Instant::now(), 2600));
                    (lista_para, intentos) = (None, 0);
                    continue;
                }
            }
            // Leerlos cuesta un poco: cada segundo, solo si se está en el escritorio y ya se ha soltado el botón.
            let toca = !m.apagada || mirado.elapsed().as_secs() >= 15 || (en_el_escritorio() && !crate::pulsando_iconos());
            if lista && toca {
                mirado = Instant::now();
                if m.anotar(&leer(), area_de_trabajo()) {
                    if m.apagada && m.ordenar() {
                        pendiente = Some((Instant::now(), 400));
                        (lista_para, intentos) = (None, 0);
                    }
                    guardar(&m);
                }
            }
            continue;
        };
        let pasado = t.elapsed().as_millis() as u64;
        let area = area_de_trabajo();
        let barras = crate::pantallas::fuera_de_la_principal();
        // Al encender, Explorer va añadiendo iconos: se vuelve a preparar cada segundo.
        if !m.casa.is_empty()
            && (m.area != area || barras != barras_vistas || lista_para.is_none() || (cuanto > 3000 && preparada_en.elapsed().as_secs() >= 1))
        {
            if con_rejilla {
                m.ordenar();
            }
            let (sitios, ejes) = repartir(&m.casa, m.area_casa, area, pantalla(), &barras, se_ve);
            barras_vistas = barras;
            m.ejes = ejes;
            m.puesto = sitios.clone();
            m.area = area;
            let suyos = |v: &[Icono]| v.iter().filter(|i| en_principal(i, m.pantalla)).cloned().collect::<Vec<_>>();
            cabal = misma(&suyos(&m.casa), m.area_casa, &suyos(&sitios), area);
            lista_para = Preparada::nueva(&sitios);
            preparada_en = Instant::now();
        }
        if let Some(l) = &lista_para {
            // Si la cuadrícula es la misma se deja encendida; si Explorer insiste en alinear alguno a su manera,
            // se respeta.
            if !(cabal && intentos >= 3) && l.fuera() {
                m.apagada |= l.aplicar();
                intentos += 1;
            }
            if m.apagada && cabal {
                cuadricula(Some(true));
                m.apagada = false;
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
            } else if cabal && !tocando {
                m.adoptar(&previo, area);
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

    fn movido(r: &[Icono], dx: i32, dy: i32) -> Vec<Icono> {
        r.iter().map(|i| Icono { id: i.id.clone(), x: i.x + dx, y: i.y + dy }).collect()
    }

    #[test]
    fn en_el_mismo_borde_no_se_mueven() {
        for c in [malla(6, 7), malla(15, 8), movido(&malla(2, 3), 1573, 0)] {
            assert_eq!(encajar(&c, IZQ, IZQ).0, c);
        }
    }

    #[test]
    fn los_sueltos_van_a_la_celda_libre_mas_cercana() {
        // Como quedaron en un escritorio de verdad: siete filas, y ocho iconos soltados en cualquier parte.
        let i = |id: &str, x, y| Icono { id: id.into(), x, y };
        let buenos: Vec<Icono> = (0..6).map(|f| i(&format!("a{f}"), 124, 2 + 136 * f)).chain([0, 2, 3, 4, 5].map(|f| i(&format!("b{f}"), 244, 2 + 136 * f))).collect();
        let sueltos = [i("s0", 245, 782), i("s1", 359, 9), i("s2", 251, 139), i("s3", 371, 137), i("s4", 134, 801), i("s5", 127, 918), i("s6", 262, 918)];
        let c = [buenos.clone(), sueltos.to_vec()].concat();
        assert_eq!((rejilla(c.iter().map(|i| i.x), 100).0, rejilla(c.iter().map(|i| i.y), 110).0), (120, 136));
        let r = alinear(&c, IZQ);
        assert_eq!(r[..buenos.len()], buenos);
        let en = |id: &str| r.iter().find(|i| i.id == id).map(|i| (i.x, i.y)).unwrap();
        assert_eq!((en("s0"), en("s1"), en("s2"), en("s3"), en("s4")), ((244, 818), (364, 2), (244, 138), (364, 138), (124, 818)));
        sin_encimar(&r, 120);
        assert!(r.iter().all(|i| (i.x - 124) % 120 == 0 && (i.y - 2) % 136 == 0 && i.y + 136 <= 1080), "{r:?}");
        assert_eq!(alinear(&r, IZQ), r);
        // Sin la barra a la izquierda la cuadrícula es la misma, corrida; con las filas juntas o con la mitad pegada al otro borde, no.
        let libre = (0, 0, 1920, 1080);
        assert!(misma(&r, IZQ, &encajar(&r, IZQ, libre).0, libre));
        assert!(!misma(&malla(6, 8), IZQ, &encajar(&malla(6, 8), IZQ, (0, 0, 1920, 996)).0, (0, 0, 1920, 996)));
    }

    #[test]
    fn con_el_escritorio_lleno_ninguno_se_pierde() {
        let mut c = malla(15, 8);
        c.push(Icono { id: "sobra".into(), x: 500, y: 500 });
        let r = alinear(&c, IZQ);
        assert_eq!((r.len(), &r[..c.len() - 1]), (c.len(), &c[..c.len() - 1]));
        assert!(alinear(&[], IZQ).is_empty());
    }

    #[test]
    fn ocupan_el_hueco_que_deja_la_barra() {
        let c = malla(3, 3);
        assert_eq!(encajar(&c, IZQ, (0, 0, 1920, 996)).0, movido(&c, -84, 0));
        assert_eq!(encajar(&c, IZQ, (0, 0, 1836, 1080)).0, movido(&c, -84, 0));
        assert_eq!(encajar(&c, IZQ, (0, 84, 1920, 1080)).0, movido(&c, -84, 84));
        // Y se apartan si engorda.
        assert_eq!(encajar(&c, IZQ, (126, 0, 1920, 1080)).0, movido(&c, 42, 0));
    }

    #[test]
    fn cada_grupo_sigue_a_su_borde() {
        // La papelera a la izquierda y lo demás arriba a la derecha.
        let (a, b) = (malla(1, 1), movido(&malla(2, 3), 1573, 0));
        let c = [a.clone(), b.clone()].concat();
        let va = |area: Area| encajar(&c, IZQ, area).0;
        assert_eq!(va((0, 0, 1920, 996)), [movido(&a, -84, 0), b.clone()].concat());
        assert_eq!(va((0, 0, 1836, 1080)), movido(&c, -84, 0));
        assert_eq!(va((0, 84, 1920, 1080)), [movido(&a, -84, 84), movido(&b, 0, 84)].concat());
        // Abajo del todo: sube con la barra abajo y se queda con la barra arriba.
        let d = movido(&a, 0, 930);
        assert_eq!(encajar(&d, IZQ, (0, 0, 1920, 996)).0, movido(&d, -84, -84));
        assert_eq!(encajar(&d, IZQ, (0, 84, 1920, 1080)).0, movido(&d, -84, 0));
    }

    #[test]
    fn se_apartan_de_la_barra_en_la_otra_pantalla() {
        let (toda, libre) = ((435, -1080, 2355, 0), (502, -1080, 2355, 0));
        let principal = malla(2, 8);
        let otros = [Icono { id: "a".into(), x: 467, y: -1078 }, Icono { id: "b".into(), x: 567, y: -1078 }];
        let c = [principal.clone(), otros.to_vec()].concat();
        let va = |casa: &[Icono]| repartir(casa, IZQ, IZQ, (1920, 1080), &[(toda, libre)], |_| true).0;
        let r = va(&c);
        assert_eq!(r[..principal.len()], principal);
        assert!(r[principal.len()..].iter().all(|i| i.x >= 502 && i.y == -1078), "{r:?}");
        sin_encimar(&r, 100);
        // Los que ya están fuera de la barra no se mueven.
        assert_eq!(va(&r), r);
    }

    #[test]
    fn cada_tamano_de_pantalla_recuerda_su_orden() {
        let (grande, chica) = ((1920, 1080), (1024, 768));
        let mut m = Memoria { pantalla: grande, casa: malla(2, 8), area_casa: IZQ, apagada: true, ..Default::default() };
        m.cambiar(chica);
        assert!(m.casa.is_empty() && m.apagada && m.pantalla == chica);
        m.casa = malla(3, 5);
        let mut m: Memoria = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        m.cambiar(grande);
        assert_eq!((m.casa.clone(), m.area_casa), (malla(2, 8), IZQ));
        m.cambiar(chica);
        assert_eq!((m.casa.clone(), m.otras.len()), (malla(3, 5), 1));
    }

    #[test]
    fn ajustarlos_para_que_quepan_no_cambia_lo_guardado() {
        // Guardados con la barra arriba, pero con una fila de más, que se añadió con la barra a la izquierda.
        let arriba = (0, 84, 1920, 1080);
        let c = movido(&malla(2, 8), -84, 84);
        let (r, ejes) = encajar(&c, arriba, arriba);
        assert_ne!(r, c);
        let mut m = Memoria { pantalla: pantalla(), casa: c.clone(), area_casa: arriba, puesto: r.clone(), area: arriba, ejes, ..Default::default() };
        assert!(!m.anotar(&r, arriba));
        assert_eq!((&m.casa, encajar(&m.casa, arriba, IZQ).0), (&c, malla(2, 8)));
        // Mover uno solo cambia ese.
        let mut otro = r.clone();
        otro[3].x += 400;
        assert!(m.anotar(&otro, arriba));
        assert!(m.casa.iter().zip(&c).enumerate().all(|(i, (a, b))| (a == b) == (i != 3)));
    }

    #[test]
    fn los_de_otra_pantalla_no_se_tocan() {
        // Otra pantalla encima, como la de un HDMI: sus iconos tienen la altura negativa.
        let (a, b) = (malla(2, 8), vec![Icono { id: "otra".into(), x: 467, y: -1078 }]);
        let c = [a.clone(), b.clone()].concat();
        let va = |area: Area, hay: bool| repartir(&c, IZQ, area, (1920, 1080), &[], |_| hay).0;
        assert_eq!(va(IZQ, true), c);
        assert_eq!(va((0, 0, 1836, 1080), true), [movido(&a, -84, 0), b].concat());
        // Al desconectarla, los suyos no se mandan a donde ya no se ven.
        assert_eq!(va(IZQ, false), a);
    }

    #[test]
    fn conectar_otra_encima_no_cambia_lo_guardado() {
        let c = malla(2, 8);
        // Con la pantalla de encima ya puesta, Explorer suma su altura.
        let mut m = Memoria { casa: movido(&c, 0, 1080), de_explorer: true, ..Default::default() };
        m.al_dia((0, -1080));
        assert_eq!(m.casa, c);
        // Solo se convierte una vez, también después de guardarlo y volver a leerlo.
        let mut m: Memoria = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        m.al_dia((0, -1080));
        assert_eq!(m.casa, c);
    }

    #[test]
    fn el_archivo_de_antes_sigue_valiendo() {
        let t = r#"{"pantalla":[1920,1080],"casa":[{"id":"a","x":124,"y":2}],"area_casa":[84,0,1920,1080],"puesto":[],"area":[84,0,1920,1080],"ajuste":[{"suma":0.0,"por":1.0},{"suma":0.0,"por":1.0}],"apagada":false}"#;
        let m: Memoria = serde_json::from_str(t).unwrap();
        assert!(m.de_explorer);
        assert_eq!((m.casa.len(), m.ejes), (1, Default::default()));
    }

    #[test]
    fn ocho_filas_se_juntan_un_poco() {
        let c = malla(6, 8);
        for a in [(0, 0, 1920, 996), (0, 84, 1920, 1080), (0, 0, 1920, 943)] {
            let (r, (mx, my)) = encajar(&c, IZQ, a);
            assert!(r.iter().all(|i| i.y >= a.1 && i.y + 136 <= a.3), "{a:?}");
            sin_encimar(&r, 100);
            // Mismo orden, misma columna, y se puede deshacer.
            assert!(c.iter().zip(&r).all(|(a, b)| a.x - 84 == b.x && (my.vuelta(b.y) - a.y).abs() <= 1 && mx.vuelta(b.x) == a.x));
        }
    }

    #[test]
    fn barra_muy_gruesa_mueve_solo_los_que_no_caben() {
        let c = malla(6, 8);
        let (r, _) = encajar(&c, IZQ, (0, 0, 1920, 800));
        assert!(r.iter().all(|i| i.y + 136 <= 800));
        assert_eq!(c.iter().zip(&r).filter(|(a, b)| (a.x - 84, a.y) != (b.x, b.y)).count(), 12);
        sin_encimar(&r, 90);
    }

    #[test]
    fn lo_movido_a_mano_se_apunta() {
        let c = malla(3, 8);
        let a = (0, 84, 1920, 1080);
        let mut m = Memoria { pantalla: pantalla(), casa: c.clone(), area_casa: IZQ, area: a, ..Default::default() };
        (m.puesto, m.ejes) = encajar(&c, IZQ, a);
        let mut ahora = m.puesto.clone();
        assert!(!m.anotar(&ahora, a));
        (ahora[0].x, ahora[0].y) = (1000, m.puesto[3].y);
        assert!(m.anotar(&ahora, a));
        // Suelto y más cerca del borde derecho, que no se movió.
        assert_eq!(m.casa[0].x, 1000);
        assert!((m.casa[0].y - c[3].y).abs() <= 1);
        assert_eq!(m.casa[1..], c[1..]);
    }
}
