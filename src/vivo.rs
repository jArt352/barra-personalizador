//! Lo que se mueve en el fondo: nieve, lluvia, estrellas…, un vídeo, un GIF o la letra de la canción, y el marco de neón alrededor de la pantalla.
//!
//! Va en un proceso aparte que solo existe si hay algo de esto puesto. Lo pinta el compositor de Windows con la tarjeta
//! gráfica; aquí solo se le dice dónde va cada cosa, treinta veces por segundo. Si las moviera él, compondría la pantalla
//! entera a la velocidad del monitor, y con uno de 120 Hz eso gasta cuatro veces más. Con el perfil «Visual» sí lo hace.
//! Cuando las ventanas tapan una pantalla, lo de esa pantalla se quita, y vuelve al destaparla.

use crate::cantar::Cantar;
use crate::lienzo::{Gif, Lienzo};
use crate::{datos, modo, pantallas, tono};
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::os::windows::process::CommandExt;
use std::time::{Duration, Instant};
use windows::core::{h, w, Interface, HSTRING, PCWSTR};
use windows::Foundation::TimeSpan;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::MediaPlayer;
use windows::Storage::StorageFile;
use windows::System::DispatcherQueueController;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::{CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_STA, DQTYPE_THREAD_CURRENT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    AnimationIterationBehavior, CompositionBrush, CompositionGradientExtendMode, CompositionMappingMode, CompositionStretch, Compositor, ContainerVisual, ICompositionSurface, SpriteVisual, Visual,
};
use windows_numerics::{Vector2, Vector3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Efecto {
    #[default]
    Nada,
    Nieve,
    Lluvia,
    Estrellas,
    Aurora,
    Luciernagas,
    Burbujas,
    Petalos,
    Cancion,
    Video,
}

impl Efecto {
    pub const TODOS: [(Efecto, &str); 10] = [
        (Efecto::Nada, "Quieto"),
        (Efecto::Nieve, "Nieve"),
        (Efecto::Lluvia, "Lluvia"),
        (Efecto::Estrellas, "Estrellas"),
        (Efecto::Aurora, "Aurora"),
        (Efecto::Luciernagas, "Luciérnagas"),
        (Efecto::Burbujas, "Burbujas"),
        (Efecto::Petalos, "Pétalos"),
        (Efecto::Cancion, "Letra de la canción"),
        (Efecto::Video, "Vídeo o GIF…"),
    ];
}

/// Lo guardado en `vivo.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Vivo {
    pub efecto: Efecto,
    pub video: Option<String>,
    pub neon: bool,
    /// La letra de la canción, con los colores de la barra y no con los de la portada.
    pub de_la_barra: bool,
    /// Las pantallas que tienen lo suyo, por su clave.
    pub pantallas: BTreeMap<String, Suyo>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Suyo {
    pub efecto: Efecto,
    pub video: Option<String>,
}

impl Suyo {
    fn gif(&self) -> Option<&str> {
        self.video.as_deref().filter(|v| self.efecto == Efecto::Video && v.to_ascii_lowercase().ends_with(".gif"))
    }

    fn hay(&self) -> bool {
        self.efecto != Efecto::Nada && (self.efecto != Efecto::Video || self.video.is_some())
    }
}

impl Vivo {
    fn archivo() -> std::path::PathBuf {
        datos().join("vivo.json")
    }

    pub fn cargar() -> Self {
        std::fs::read_to_string(Self::archivo()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn hay(&self) -> bool {
        self.neon || self.del_fondo()
    }

    fn del_fondo(&self) -> bool {
        self.en("").hay() || self.pantallas.values().any(Suyo::hay)
    }

    /// Lo que se mueve en esa pantalla.
    pub fn en(&self, clave: &str) -> Suyo {
        self.pantallas.get(clave).cloned().unwrap_or_else(|| Suyo { efecto: self.efecto, video: self.video.clone() })
    }

    /// Lo cambia en esa pantalla o, sin ninguna, en todas.
    pub fn cambiar(&mut self, clave: Option<&str>, s: Suyo) {
        match clave {
            Some(c) => {
                self.pantallas.insert(c.into(), s);
            }
            None => {
                self.pantallas.clear();
                (self.efecto, self.video) = (s.efecto, s.video.or(self.video.take()));
            }
        }
    }

    /// Lo guarda y lo pone en marcha, o avisa al que ya está.
    pub fn poner(&self) {
        let (f, t) = (Self::archivo(), Self::archivo().with_extension("nuevo"));
        if let Ok(j) = serde_json::to_string_pretty(self) {
            if std::fs::write(&t, j).is_ok() {
                let _ = std::fs::rename(&t, &f);
            }
        }
        if !avisar(LEER) {
            lanzar();
        }
        crate::widgets::avisar(crate::widgets::Que::Fondo);
    }
}

pub const MUTEX: PCWSTR = w!("Local\\PersonalizadorVivoUnico");
const CLASE: PCWSTR = w!("PersonalizadorVivo");
const LEER: usize = 1;
const COLORES: usize = 2;
const CERRAR: usize = 3;

fn avisar(que: usize) -> bool {
    unsafe { FindWindowExW(Some(HWND_MESSAGE), None, CLASE, None).is_ok_and(|h| PostMessageW(Some(h), WM_APP, WPARAM(que), LPARAM(0)).is_ok()) }
}

/// Lo arranca si hay algo que mover y no está ya.
pub fn lanzar() {
    if Vivo::cargar().hay() && modo::actual() == modo::Modo::Propia {
        let yo = std::env::current_exe().unwrap_or_default();
        let _ = std::process::Command::new(yo).arg("--vivo").creation_flags(0x0000_0008).spawn();
    }
}

pub fn cerrar() {
    avisar(CERRAR);
}

// ---------------------------------------------------------------- el proceso

thread_local! {
    static ORDENES: Cell<u32> = const { Cell::new(0) };
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_APP || m == WM_DISPLAYCHANGE || m == WM_SETTINGCHANGE {
        ORDENES.set(ORDENES.get() | 1 << if m == WM_APP { w.0.min(31) } else { LEER });
        return LRESULT(0);
    }
    DefWindowProcW(h, m, w, l)
}

pub fn proceso() {
    if !crate::una_sola_vez("Local\\PersonalizadorVivoUnico") {
        return;
    }
    // Sin esto, en una pantalla al 125 % Windows da medidas encogidas y el fondo no la cubre entera.
    crate::pantallas::en_pixeles();
    crate::win::iniciar_com();
    // Un fallo aquí no toca a la barra: se queda sin movimiento y ya.
    let _ = unsafe { atender() };
}

/// Encima de las demás solo va el neón; lo del fondo, debajo de los iconos.
struct Hoja {
    h: HWND,
    _destino: DesktopWindowTarget,
    raiz: ContainerVisual,
    /// Dónde empieza, en píxeles del escritorio.
    origen: (i32, i32),
}

impl Drop for Hoja {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.h);
        }
    }
}

impl Hoja {
    unsafe fn nueva(c: &Compositor, del_fondo: bool) -> windows::core::Result<Self> {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (an, al) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        let i = GetModuleHandleW(None)?;
        #[cfg(test)]
        let en_prueba = std::env::var("VORZ_HOJA").ok().and_then(|x| x.parse::<i32>().ok());
        #[cfg(not(test))]
        let en_prueba: Option<i32> = None;
        let h = if let Some(x) = en_prueba {
            // Aparte del escritorio, para verlo sin tocar nada.
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
            let h = CreateWindowExW(ex, CLASE, w!("Fondo de prueba"), WS_POPUP, x, y, an, al, None, None, Some(i.into()), None)?;
            let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            h
        } else if del_fondo {
            let (padre, iconos) = escritorio().ok_or_else(windows::core::Error::from_win32)?;
            let mut q = POINT { x, y };
            let _ = windows::Win32::Graphics::Gdi::ScreenToClient(padre, &mut q);
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
            let h = CreateWindowExW(ex, CLASE, w!("Fondo con movimiento"), WS_CHILD | WS_DISABLED, q.x, q.y, an, al, Some(padre), None, Some(i.into()), None)?;
            let _ = SetWindowPos(h, iconos, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            h
        } else {
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            let h = CreateWindowExW(ex, CLASE, w!("Marco de neón"), WS_POPUP, x, y, an, al, None, None, Some(i.into()), None)?;
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            h
        };
        let hecho = (|| {
            let destino = c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(h, !del_fondo)?;
            let raiz = c.CreateContainerVisual()?;
            raiz.SetSize(Vector2 { X: an as f32, Y: al as f32 })?;
            destino.SetRoot(&raiz)?;
            Ok((destino, raiz))
        })();
        match hecho {
            Ok((_destino, raiz)) => Ok(Self { h, _destino, raiz, origen: (x, y) }),
            Err(e) => {
                let _ = DestroyWindow(h);
                Err(e)
            }
        }
    }
}

/// La ventana en la que va el fondo y la de los iconos, si es hermana de la nuestra.
unsafe fn escritorio() -> Option<(HWND, Option<HWND>)> {
    let p = FindWindowW(w!("Progman"), None).ok()?;
    // Windows separa así los iconos del fondo; si ya lo estaban, no hace nada.
    let _ = SendMessageTimeoutW(p, 0x052C, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
    if let Ok(iconos) = FindWindowExW(Some(p), None, w!("SHELLDLL_DefView"), None) {
        return Some((p, Some(iconos)));
    }
    // En versiones anteriores los iconos pasan a otra ventana, y el fondo es la siguiente.
    let mut q = HWND::default();
    loop {
        q = FindWindowExW(None, Some(q), w!("WorkerW"), None).ok()?;
        if FindWindowExW(Some(q), None, w!("SHELLDLL_DefView"), None).is_ok() {
            return FindWindowExW(None, Some(q), w!("WorkerW"), None).ok().map(|w| (w, None));
        }
    }
}

/// Lo puesto en una pantalla.
struct Escena {
    marco: pantallas::Marco,
    /// Nada: es el marco de neón.
    que: Option<Suyo>,
    caja: Option<ContainerVisual>,
    /// Mientras se vea en alguna pantalla, sigue abierto.
    video: Option<Rc<Video>>,
    gif: Option<Rc<RefCell<Gif>>>,
    /// Lo que se mueve desde aquí.
    piezas: Vec<Pieza>,
}

impl Escena {
    fn quitar(&mut self, raiz: &ContainerVisual) {
        if let Some(c) = self.caja.take() {
            let _ = raiz.Children().and_then(|h| h.Remove(&c));
        }
        (self.video, self.gif) = (None, None);
        self.piezas.clear();
    }

    fn canta(&self) -> bool {
        self.que.as_ref().is_some_and(|q| q.efecto == Efecto::Cancion)
    }
}

/// El que ya esté abierto con ese archivo, o uno nuevo.
fn compartir<T>(v: &mut Vec<(String, Weak<T>)>, clave: &str, nuevo: impl FnOnce() -> Option<T>) -> Option<Rc<T>> {
    v.retain(|x| x.1.strong_count() > 0);
    if let Some(r) = v.iter().find(|x| x.0 == clave).and_then(|x| x.1.upgrade()) {
        return Some(r);
    }
    let r = Rc::new(nuevo()?);
    v.push((clave.into(), Rc::downgrade(&r)));
    Some(r)
}

/// Se lee una sola vez para todas las pantallas, y sigue leyéndose hasta que se cierra.
struct Video {
    p: MediaPlayer,
    s: ICompositionSurface,
    /// Ya tiene su medida, que no se sabe hasta que se abre.
    medido: Cell<bool>,
}

impl Drop for Video {
    fn drop(&mut self) {
        let _ = self.p.Close();
    }
}

impl Video {
    fn nuevo(c: &Compositor, r: &str) -> R<Self> {
        let p = MediaPlayer::new()?;
        // Que no salga en los mandos de música de Windows, y siempre sin sonido.
        p.CommandManager()?.SetIsEnabled(false)?;
        p.SetIsMuted(true)?;
        p.SetIsLoopingEnabled(true)?;
        let s = p.GetSurface(c)?.CompositionSurface()?;
        let v = Self { p, s, medido: Cell::new(false) };
        v.p.SetSource(&MediaSource::CreateFromStorageFile(&StorageFile::GetFileFromPathAsync(&HSTRING::from(r))?.get()?)?)?;
        v.p.Play()?;
        Ok(v)
    }

    /// Con sus proporciones, para que llene la pantalla sin bandas, y sin más puntos de los que se ven.
    fn medir(&self, an: f32, al: f32) {
        let Ok(q) = self.p.PlaybackSession() else { return };
        let (w, h) = (q.NaturalVideoWidth().unwrap_or(0) as f32, q.NaturalVideoHeight().unwrap_or(0) as f32);
        if w > 0.0 && h > 0.0 {
            let (w, h) = llenar(w, h, an, al);
            self.medido.set(self.p.SetSurfaceSize(windows::Foundation::Size { Width: w, Height: h }).is_ok());
        }
    }
}

/// Lo justo para cubrir `an` × `al`, sin agrandar.
fn llenar(w: f32, h: f32, an: f32, al: f32) -> (f32, f32) {
    let k = (an / w).max(al / h).min(1.0);
    ((w * k).round(), (h * k).round())
}

unsafe fn atender() -> windows::core::Result<()> {
    let i = GetModuleHandleW(None)?;
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: i.into(), lpszClassName: CLASE, ..Default::default() });
    let buzon = CreateWindowExW(Default::default(), CLASE, w!(""), Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)?;
    let opciones = DispatcherQueueOptions { dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
    let _cola: DispatcherQueueController = CreateDispatcherQueueController(opciones)?;
    let c = Compositor::new()?;
    tono::vigilar(|| {
        avisar(COLORES);
    });
    let mut que = Vivo::cargar();
    let (mut fondo, mut encima): (Option<Hoja>, Option<Hoja>) = (None, None);
    let mut escenas: Vec<Escena> = vec![];
    let (mut videos, mut gifs): (Vec<(String, Weak<Video>)>, Vec<(String, Weak<RefCell<Gif>>)>) = (vec![], vec![]);
    // Solo si hay un GIF o la letra: abrir la tarjeta gráfica ocupa memoria.
    let (mut lienzo, mut cantar): (Option<Lienzo>, Option<Cantar>) = (None, None);
    let mut sin_barra = Instant::now();
    let mut rehacer = true;
    SetTimer(Some(buzon), 1, 600, None);
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() {
        DispatchMessageW(&m);
        let o = ORDENES.take();
        // Lo que se pinta aquí va por su cuenta: no hace falta repasar las ventanas en cada cuadro.
        if m.message == WM_TIMER && m.wParam.0 == CUADRO {
            if o == 0 {
                pintar(buzon, &c, lienzo.as_ref(), cantar.as_mut(), &gifs, &escenas, que.de_la_barra);
                continue;
            }
        }
        if o & 1 << CERRAR != 0 {
            break;
        }
        rehacer |= o != 0;
        if o & 1 << LEER != 0 {
            que = Vivo::cargar();
        }
        // Es parte de la barra: si ella se va, esto también, con margen para que se reinicie.
        if FindWindowW(None, w!("Personalizador Dock")).is_ok() {
            sin_barra = Instant::now();
        }
        if !que.hay() || (sin_barra.elapsed() > Duration::from_secs(25) && std::env::var_os("VORZ_PRUEBA").is_none()) {
            break;
        }
        // Explorer se ha reiniciado y se ha llevado la nuestra.
        rehacer |= [&fondo, &encima].into_iter().flatten().any(|h| !IsWindow(Some(h.h)).as_bool());
        if std::mem::take(&mut rehacer) {
            pantallas::actualizar();
            escenas.clear();
            (fondo, encima, cantar) = (None, None, None);
            let con_fondo = que.del_fondo();
            if con_fondo {
                fondo = Hoja::nueva(&c, true).ok();
                // El escritorio aún no está listo: se prueba otra vez en el próximo aviso.
                rehacer = fondo.is_none();
            }
            if que.neon {
                encima = Hoja::nueva(&c, false).ok();
            }
            for p in pantallas::todas() {
                let q = que.en(&p.clave);
                if q.hay() {
                    escenas.push(Escena { marco: p.marco, que: Some(q), caja: None, video: None, gif: None, piezas: vec![] });
                }
                if que.neon {
                    escenas.push(Escena { marco: p.marco, que: None, caja: None, video: None, gif: None, piezas: vec![] });
                }
            }
            let gif = |e: &Escena| e.que.as_ref().is_some_and(|q| q.gif().is_some());
            if !escenas.iter().any(|e| e.canta() || gif(e)) {
                lienzo = None;
            } else if lienzo.is_none() {
                lienzo = Lienzo::nuevo(&c).ok();
            }
            if let Some(l) = lienzo.as_ref().filter(|_| escenas.iter().any(Escena::canta)) {
                let m = |f: fn(pantallas::Marco) -> i32| escenas.iter().filter(|e| e.canta()).map(|e| f(e.marco)).max().unwrap_or(0) as f32;
                cantar = Cantar::nuevo(&c, l, m(|m| m.2 - m.0), m(|m| m.3 - m.1)).ok();
            }
        }
        if let (Some(q), Some(l)) = (&mut cantar, &lienzo) {
            q.paso(&c, l, que.de_la_barra);
            if !escenas.iter().any(|e| e.canta() && e.caja.is_some()) {
                q.quitar();
            }
        }
        // Con el perfil de menos gasto, nada se mueve.
        let otro = crate::gasto::mirar();
        let ahorra = crate::gasto::minimo();
        let a_mano = crate::gasto::ahora() != crate::gasto::Perfil::Completo;
        for e in &mut escenas {
            let Some(hoja) = (if e.que.is_none() { &encima } else { &fondo }) else { continue };
            // Cambia quien lo mueve: se monta otra vez. Un vídeo sigue por donde iba.
            if otro && e.video.is_none() && e.gif.is_none() && !e.canta() {
                e.quitar(&hoja.raiz);
            }
            // La letra solo está mientras suena algo: si no, se ve el fondo de siempre.
            let hay = !e.canta() || cantar.as_ref().is_some_and(Cantar::suena);
            let toca = !ahorra && hay && if e.que.is_none() { !a_pantalla_completa(e.marco) } else { se_ve(e.marco) };
            if toca == e.caja.is_some() {
                continue;
            }
            if !toca {
                e.quitar(&hoja.raiz);
                continue;
            }
            let caja = c.CreateContainerVisual()?;
            let (an, al) = ((e.marco.2 - e.marco.0) as f32, (e.marco.3 - e.marco.1) as f32);
            caja.SetSize(Vector2 { X: an, Y: al })?;
            caja.SetOffset(Vector3 { X: (e.marco.0 - hoja.origen.0) as f32, Y: (e.marco.1 - hoja.origen.1) as f32, Z: 0.0 })?;
            caja.SetClip(&c.CreateInsetClip()?)?;
            let k = pantallas::escala(e.marco).unwrap_or(1.0);
            let t = Teatro { c: &c, caja: &caja, an, al, k, azar: Cell::new(0x9E37_79B9 ^ e.marco.0 as u32 ^ (e.marco.3 as u32) << 8), piezas: a_mano.then(RefCell::default) };
            let r = match &e.que {
                None => t.neon(),
                Some(q) if q.efecto == Efecto::Cancion => cantar.as_mut().map_or(Ok(()), |k| k.poner(&c, &caja, an, al)),
                Some(q) if q.efecto == Efecto::Video => {
                    if let Some(g) = q.gif() {
                        e.gif = compartir(&mut gifs, g, || Gif::nuevo(lienzo.as_ref()?, g).map(RefCell::new));
                    } else if let Some(v) = &q.video {
                        e.video = compartir(&mut videos, v, || Video::nuevo(&c, v).ok());
                    }
                    let s = e.gif.as_ref().and_then(|g| g.borrow().s.cast().ok()).or(e.video.as_ref().map(|v| v.s.clone()));
                    s.map_or(Ok(()), |s| t.llena(&s))
                }
                Some(q) => t.poner(q.efecto),
            };
            e.piezas = t.piezas.map(RefCell::into_inner).unwrap_or_default();
            e.piezas.iter().for_each(|p| p.mover(0.0));
            if r.is_ok() {
                hoja.raiz.Children()?.InsertAtTop(&caja)?;
            }
            e.caja = Some(caja);
        }
        for v in videos.iter().filter_map(|v| v.1.upgrade()).filter(|v| !v.medido.get()) {
            let m = |f: fn(pantallas::Marco) -> i32| escenas.iter().map(|e| f(e.marco)).max().unwrap_or(0) as f32;
            v.medir(m(|m| m.2 - m.0), m(|m| m.3 - m.1));
        }
        pintar(buzon, &c, lienzo.as_ref(), cantar.as_mut(), &gifs, &escenas, que.de_la_barra);
    }
    Ok(())
}

/// El aviso de que toca otro cuadro.
const CUADRO: usize = 2;

/// Pone los cuadros que ya tocan y pide que se avise para el siguiente.
unsafe fn pintar(buzon: HWND, c: &Compositor, l: Option<&Lienzo>, cantar: Option<&mut Cantar>, gifs: &[(String, Weak<RefCell<Gif>>)], escenas: &[Escena], de_la_barra: bool) {
    let mut luego = cantar.zip(l).filter(|q| q.0.suena()).map(|(q, l)| q.paso(c, l, de_la_barra));
    if escenas.iter().any(|e| !e.piezas.is_empty()) {
        thread_local! {
            /// Desde cuándo se mueven, y cuándo se movieron por última vez.
            static RELOJ: Cell<(Instant, Instant)> = Cell::new((Instant::now(), Instant::now() - PASO));
        }
        let ya = Instant::now();
        let (desde, antes) = RELOJ.get();
        // El aviso de Windows no es exacto: si falta muy poco, ya vale.
        let falta = PASO.saturating_sub(ya - antes);
        let falta = if falta > Duration::from_millis(4) {
            falta
        } else {
            let t = (ya - desde).as_secs_f64();
            escenas.iter().flat_map(|e| &e.piezas).for_each(|p| p.mover(t));
            RELOJ.set((desde, ya));
            PASO
        };
        luego = Some(luego.map_or(falta, |l| l.min(falta)));
    }
    for g in gifs.iter().filter_map(|g| g.1.upgrade()) {
        let mut g = g.borrow_mut();
        if g.toca <= Instant::now() {
            g.avanzar();
        }
        let falta = g.toca.saturating_duration_since(Instant::now());
        luego = Some(luego.map_or(falta, |l| l.min(falta)));
    }
    let _ = match luego {
        Some(d) => SetTimer(Some(buzon), CUADRO, d.as_millis().clamp(10, 600_000) as u32, None),
        None => KillTimer(Some(buzon), CUADRO).map_or(0, |_| 0),
    };
}

fn clase(h: HWND) -> String {
    let mut c = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut c) }.max(0) as usize;
    String::from_utf16_lossy(&c[..n])
}

/// Asoma algo del escritorio en esa pantalla.
fn se_ve(m: pantallas::Marco) -> bool {
    #[cfg(test)]
    if std::env::var_os("VORZ_HOJA").is_some() {
        return true;
    }
    let (an, al) = (m.2 - m.0, m.3 - m.1);
    (1..8).any(|i| {
        (1..6).any(|j| unsafe {
            let q = GetAncestor(WindowFromPoint(POINT { x: m.0 + an * i / 8, y: m.1 + al * j / 6 }), GA_ROOT);
            matches!(clase(q).as_str(), "Progman" | "WorkerW" | "PersonalizadorWidget")
        })
    })
}

pub fn algo_a_pantalla_completa() -> bool {
    pantallas::todas().iter().any(|p| a_pantalla_completa(p.marco))
}

/// Un juego o un vídeo a pantalla completa: el marco no debe estar delante.
fn a_pantalla_completa(m: pantallas::Marco) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        let mut r = Default::default();
        GetWindowRect(h, &mut r).is_ok()
            && (r.left, r.top, r.right, r.bottom) == (m.0, m.1, m.2, m.3)
            && !matches!(clase(h).as_str(), "Progman" | "WorkerW")
            && !IsZoomed(h).as_bool()
    }
}

// ---------------------------------------------------------------- lo que se mueve

/// Cada cuánto se mueve lo que se mueve desde aquí: unas treinta veces por segundo.
const PASO: Duration = Duration::from_millis(30);

enum Que {
    Sitio(Visual, Vec<(f32, Vector3)>),
    Opaco(Visual, Vec<(f32, f32)>),
    Giro(Visual, Vec<(f32, f32)>),
    /// Un degradado que se desplaza hasta ahí.
    Luz(windows::UI::Composition::CompositionGradientBrush, Vector2),
}

/// Algo que repite un recorrido sin parar. Lo mismo que se le describiría al compositor.
struct Pieza {
    que: Que,
    segundos: f32,
    /// A velocidad constante entre un sitio y otro; si no, con calma al salir y al llegar.
    recto: bool,
}

/// Entre qué dos sitios se va en ese momento, y por dónde.
fn tramo<T>(por: &[(f32, T)], t: f32, recto: bool) -> Option<(&T, &T, f32)> {
    let i = por.iter().rposition(|p| p.0 <= t).unwrap_or(0);
    let (a, b) = (por.get(i)?, por.get(i + 1).or(por.get(i))?);
    let u = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 0.0 };
    Some((&a.1, &b.1, if recto { u } else { u * u * (3.0 - 2.0 * u) }))
}

impl Pieza {
    /// `ahora`: segundos desde que empezó.
    fn mover(&self, ahora: f64) {
        let t = (ahora / self.segundos as f64).fract() as f32;
        let numero = |por| tramo(por, t, self.recto).map(|(a, b, u)| a + (b - a) * u);
        let _ = match &self.que {
            Que::Sitio(v, por) => tramo(por, t, self.recto).map(|(a, b, u)| v.SetOffset(en(a.X + (b.X - a.X) * u, a.Y + (b.Y - a.Y) * u))),
            Que::Opaco(v, por) => numero(por).map(|n| v.SetOpacity(n)),
            Que::Giro(v, por) => numero(por).map(|n| v.SetRotationAngleInDegrees(n)),
            Que::Luz(b, d) => Some(b.SetOffset(Vector2 { X: d.X * t, Y: d.Y * t })),
        };
    }
}

/// Donde se monta lo de una pantalla.
struct Teatro<'a> {
    c: &'a Compositor,
    caja: &'a ContainerVisual,
    an: f32,
    al: f32,
    k: f32,
    azar: Cell<u32>,
    /// Lo que se mueve desde aquí. Nada: lo mueve el compositor.
    piezas: Option<RefCell<Vec<Pieza>>>,
}

type R<T> = windows::core::Result<T>;

fn tinte(c: Color32, a: f32) -> Color {
    Color { A: (a.clamp(0.0, 1.0) * 255.0) as u8, R: c.r(), G: c.g(), B: c.b() }
}

fn dura(s: f32) -> TimeSpan {
    TimeSpan { Duration: (s as f64 * 1e7) as i64 }
}

fn en(x: f32, y: f32) -> Vector3 {
    Vector3 { X: x, Y: y, Z: 0.0 }
}

impl Teatro<'_> {
    fn al_azar(&self, a: f32, b: f32) -> f32 {
        let mut s = self.azar.get() | 1;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.azar.set(s);
        a + (b - a) * (s >> 8) as f32 / 16_777_216.0
    }

    /// Un punto de luz que se apaga hacia los bordes. `duro`: hasta dónde es liso.
    fn luz(&self, c: Color32, a: f32, duro: f32) -> R<CompositionBrush> {
        let b = self.c.CreateRadialGradientBrush()?;
        let p = b.ColorStops()?;
        for (en, a) in [(0.0, a), (duro, a), (duro + (1.0 - duro) * 0.4, a * 0.38), (1.0, 0.0)] {
            p.Append(&self.c.CreateColorGradientStopWithOffsetAndColor(en, tinte(c, a))?)?;
        }
        b.cast()
    }

    fn sprite(&self, b: &CompositionBrush, an: f32, al: f32) -> R<SpriteVisual> {
        let v = self.c.CreateSpriteVisual()?;
        v.SetSize(Vector2 { X: an, Y: al })?;
        v.SetBrush(b)?;
        self.caja.Children()?.InsertAtTop(&v)?;
        Ok(v)
    }

    /// Pasa por esos sitios una y otra vez. Cada uno con el momento, de 0 a 1.
    fn camino(&self, v: &Visual, segundos: f32, por: &[(f32, Vector3)], recto: bool) -> R<()> {
        if let Some(p) = &self.piezas {
            p.borrow_mut().push(Pieza { que: Que::Sitio(v.clone(), por.to_vec()), segundos, recto });
            return Ok(());
        }
        let a = self.c.CreateVector3KeyFrameAnimation()?;
        let seguido = self.c.CreateLinearEasingFunction()?;
        for (t, p) in por {
            if recto {
                a.InsertKeyFrameWithEasingFunction(*t, *p, &seguido)?;
            } else {
                a.InsertKeyFrame(*t, *p)?;
            }
        }
        a.SetDuration(dura(segundos))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        v.SetOffset(por[0].1)?;
        v.StartAnimation(h!("Offset"), &a)
    }

    fn numero(&self, v: &Visual, que: &HSTRING, segundos: f32, por: &[(f32, f32)], recto: bool) -> R<()> {
        if let Some(p) = &self.piezas {
            let (v, por) = (v.clone(), por.to_vec());
            p.borrow_mut().push(Pieza { que: if que == h!("Opacity") { Que::Opaco(v, por) } else { Que::Giro(v, por) }, segundos, recto });
            return Ok(());
        }
        let a = self.c.CreateScalarKeyFrameAnimation()?;
        let seguido = self.c.CreateLinearEasingFunction()?;
        for (t, p) in por {
            if recto {
                a.InsertKeyFrameWithEasingFunction(*t, *p, &seguido)?;
            } else {
                a.InsertKeyFrame(*t, *p)?;
            }
        }
        a.SetDuration(dura(segundos))?;
        a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        v.StartAnimation(que, &a)
    }

    /// Cruza la pantalla de arriba abajo (o al revés) empezando ya a medio camino, con un vaivén.
    fn cruzar(&self, v: &Visual, segundos: f32, tam: f32, vaiven: f32, sube: bool) -> R<()> {
        const N: usize = 8;
        let x = self.al_azar(-0.05, 1.0) * self.an;
        let (empieza, fase) = (self.al_azar(0.02, 0.98), self.al_azar(0.0, 6.28));
        let sitio = |t: f32| {
            let y = -tam + (self.al + 2.0 * tam) * if sube { 1.0 - t } else { t };
            en(x + vaiven * (t * 12.6 + fase).sin() + vaiven * 0.8 * t, y)
        };
        // Al llegar al final salta al principio sin que se vea, y sigue hasta donde empezó.
        let corte = 1.0 - empieza;
        let mut p = vec![];
        for i in 0..=N {
            let t = i as f32 / N as f32;
            p.push((corte * t, sitio(empieza + corte * t)));
        }
        for i in 0..=N {
            let t = i as f32 / N as f32;
            p.push(((corte + 0.0005 + (empieza - 0.0005) * t).min(1.0), sitio(empieza * t)));
        }
        self.camino(v, segundos, &p, true)
    }

    /// Cuántos poner: más en una pantalla más grande.
    fn cuantos(&self, n: f32) -> usize {
        (n * (self.an * self.al / (self.k * self.k) / 2_073_600.0).clamp(0.4, 2.0)) as usize
    }

    /// Llena la pantalla, sin deformarlo.
    fn llena(&self, s: &ICompositionSurface) -> R<()> {
        let b = self.c.CreateSurfaceBrushWithSurface(s)?;
        b.SetStretch(CompositionStretch::UniformToFill)?;
        self.sprite(&b.cast()?, self.an, self.al).map(|_| ())
    }

    fn poner(&self, que: Efecto) -> R<()> {
        let k = self.k;
        let blanco = Color32::WHITE;
        match que {
            // Estos no los mueve el compositor.
            Efecto::Nada | Efecto::Video | Efecto::Cancion => {}
            Efecto::Nieve => {
                let b = [self.luz(blanco, 0.95, 0.45)?, self.luz(blanco, 0.55, 0.15)?];
                for i in 0..self.cuantos(110.0) {
                    let cerca = self.al_azar(0.0, 1.0).powi(2);
                    let t = (4.0 + 9.0 * cerca) * k;
                    let v = self.sprite(&b[(cerca > 0.6) as usize], t, t)?.cast::<Visual>()?;
                    v.SetOpacity(0.45 + 0.5 * self.al_azar(0.0, 1.0))?;
                    self.cruzar(&v, 22.0 - 12.0 * cerca + (i % 5) as f32, t, (10.0 + 26.0 * cerca) * k, false)?;
                }
            }
            Efecto::Lluvia => {
                let b = self.c.CreateLinearGradientBrush()?;
                b.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
                b.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
                for (t, a) in [(0.0, 0.0), (0.85, 0.75), (1.0, 0.95)] {
                    b.ColorStops()?.Append(&self.c.CreateColorGradientStopWithOffsetAndColor(t, tinte(Color32::from_rgb(200, 222, 255), a))?)?;
                }
                let b = b.cast()?;
                for _ in 0..self.cuantos(95.0) {
                    let cerca = self.al_azar(0.0, 1.0);
                    let largo = (26.0 + 50.0 * cerca) * k;
                    let v = self.sprite(&b, (1.0 + 0.9 * cerca) * k, largo)?.cast::<Visual>()?;
                    v.SetOpacity(0.18 + 0.42 * cerca)?;
                    self.cruzar(&v, 1.35 - 0.6 * cerca + self.al_azar(0.0, 0.2), largo, 0.0, false)?;
                }
            }
            Efecto::Estrellas => {
                let b = [self.luz(blanco, 1.0, 0.25)?, self.luz(tono::acento(), 1.0, 0.25)?];
                for i in 0..self.cuantos(130.0) {
                    let t = (2.5 + 5.5 * self.al_azar(0.0, 1.0).powi(3)) * k;
                    let v = self.sprite(&b[(i % 5 == 0) as usize], t, t)?.cast::<Visual>()?;
                    v.SetOffset(en(self.al_azar(0.0, self.an), self.al_azar(0.0, self.al)))?;
                    let (a, b) = (self.al_azar(0.05, 0.3), self.al_azar(0.6, 1.0));
                    self.numero(&v, h!("Opacity"), self.al_azar(2.5, 8.0), &[(0.0, a), (self.al_azar(0.3, 0.7), b), (1.0, a)], false)?;
                }
                // De vez en cuando, una fugaz.
                let b = self.c.CreateLinearGradientBrush()?;
                for (t, a) in [(0.0, 0.0), (0.9, 0.7), (1.0, 1.0)] {
                    b.ColorStops()?.Append(&self.c.CreateColorGradientStopWithOffsetAndColor(t, tinte(blanco, a))?)?;
                }
                let b = b.cast()?;
                for i in 0..2 {
                    let v = self.sprite(&b, 190.0 * k, 2.0 * k)?.cast::<Visual>()?;
                    v.SetRotationAngleInDegrees(24.0)?;
                    let (x, y) = (self.al_azar(0.0, 0.5) * self.an, self.al_azar(0.02, 0.4) * self.al);
                    let (dx, dy) = (0.42 * self.an, 0.42 * self.an * 0.445);
                    let s = 13.0 + 8.0 * i as f32;
                    self.camino(&v, s, &[(0.0, en(x, y)), (0.90, en(x, y)), (0.97, en(x + dx, y + dy)), (1.0, en(x + dx, y + dy))], true)?;
                    self.numero(&v, h!("Opacity"), s, &[(0.0, 0.0), (0.90, 0.0), (0.92, 0.9), (0.97, 0.0), (1.0, 0.0)], true)?;
                }
            }
            Efecto::Aurora => {
                let colores = [tono::acento(), tono::segundo(), tono::acento(), tono::segundo(), blanco];
                for (i, c) in colores.into_iter().enumerate() {
                    let b = self.luz(c, if i == 4 { 0.16 } else { 0.42 }, 0.0)?;
                    let (an, al) = (self.an * self.al_azar(0.55, 0.85), self.al * self.al_azar(0.7, 1.1));
                    let v = self.sprite(&b, an, al)?.cast::<Visual>()?;
                    let p: Vec<Vector3> = (0..4).map(|_| en(self.al_azar(-0.35, 0.75) * self.an, self.al_azar(-0.45, 0.55) * self.al)).collect();
                    self.camino(&v, 46.0 + 9.0 * i as f32, &[(0.0, p[0]), (0.25, p[1]), (0.5, p[2]), (0.75, p[3]), (1.0, p[0])], false)?;
                    self.numero(&v, h!("Opacity"), 15.0 + 4.0 * i as f32, &[(0.0, 0.55), (0.5, 1.0), (1.0, 0.55)], false)?;
                }
            }
            Efecto::Luciernagas => {
                let b = self.luz(Color32::from_rgb(255, 226, 130), 1.0, 0.10)?;
                for _ in 0..self.cuantos(42.0) {
                    let t = self.al_azar(9.0, 24.0) * k;
                    let v = self.sprite(&b, t, t)?.cast::<Visual>()?;
                    let (x, y) = (self.al_azar(0.0, self.an), self.al_azar(0.15 * self.al, self.al));
                    let mut p = vec![(0.0, en(x, y))];
                    for i in 1..6 {
                        p.push((i as f32 / 6.0, en(x + self.al_azar(-130.0, 130.0) * k, y + self.al_azar(-90.0, 90.0) * k)));
                    }
                    p.push((1.0, en(x, y)));
                    self.camino(&v, self.al_azar(24.0, 44.0), &p, false)?;
                    self.numero(&v, h!("Opacity"), self.al_azar(3.0, 7.0), &[(0.0, 0.0), (0.35, 0.9), (0.6, 0.6), (1.0, 0.0)], false)?;
                }
            }
            Efecto::Burbujas => {
                let b = [self.luz(blanco, 0.30, 0.88)?, self.luz(tono::acento(), 0.36, 0.88)?, self.luz(tono::segundo(), 0.34, 0.88)?];
                for i in 0..self.cuantos(26.0) {
                    let t = (18.0 + 90.0 * self.al_azar(0.0, 1.0).powi(2)) * k;
                    let v = self.sprite(&b[i % 3], t, t)?.cast::<Visual>()?;
                    v.SetOpacity(self.al_azar(0.25, 0.75))?;
                    self.cruzar(&v, self.al_azar(24.0, 48.0), t, 34.0 * k, true)?;
                }
            }
            Efecto::Petalos => {
                let b = [self.luz(Color32::from_rgb(255, 190, 212), 0.95, 0.72)?, self.luz(Color32::from_rgb(255, 150, 186), 0.9, 0.72)?];
                for i in 0..self.cuantos(38.0) {
                    let t = self.al_azar(9.0, 19.0) * k;
                    let v = self.sprite(&b[i % 2], t, t * 0.56)?.cast::<Visual>()?;
                    v.SetCenterPoint(en(t / 2.0, t * 0.28))?;
                    v.SetOpacity(self.al_azar(0.55, 0.95))?;
                    self.cruzar(&v, self.al_azar(13.0, 24.0), t, 70.0 * k, false)?;
                    let de = self.al_azar(0.0, 360.0);
                    self.numero(&v, h!("RotationAngleInDegrees"), self.al_azar(5.0, 11.0), &[(0.0, de), (1.0, de + 360.0)], true)?;
                }
            }
        }
        Ok(())
    }

    /// Una luz que da la vuelta a la pantalla: por cada lado, unas tiras finas con el mismo degradado, que se desplaza.
    fn neon(&self) -> R<()> {
        /// Lo que tarda en dar una vuelta.
        const VUELTA: f32 = 14.0;
        const TIRAS: [f32; 5] = [0.95, 0.60, 0.34, 0.17, 0.07];
        let (an, al) = (self.an, self.al);
        // Una vuelta entera lleva dos veces los colores, sin costura.
        let largo = an + al;
        let (a, b) = (tono::acento(), tono::segundo());
        let vivo = |c: Color32| c.lerp_to_gamma(Color32::WHITE, 0.10);
        let g = (2.4 * self.k).round().max(2.0);
        // Dónde empieza cada lado contando desde la esquina de arriba a la izquierda, y hacia dónde va.
        for (lado, de) in [0.0, an, an + al, 2.0 * an + al].into_iter().enumerate() {
            let b_ = self.c.CreateLinearGradientBrush()?;
            b_.SetMappingMode(CompositionMappingMode::Absolute)?;
            b_.SetExtendMode(CompositionGradientExtendMode::Wrap)?;
            // `s` es lo andado por el borde; cada tira tiene su propio cero.
            let punto = |s: f32| match lado {
                0 => Vector2 { X: s - de, Y: 0.0 },
                1 => Vector2 { X: 0.0, Y: s - de },
                2 => Vector2 { X: an - (s - de), Y: 0.0 },
                _ => Vector2 { X: 0.0, Y: al - (s - de) },
            };
            b_.SetStartPoint(punto(0.0))?;
            b_.SetEndPoint(punto(largo))?;
            for (t, c, f) in [(0.0, vivo(a), 1.0), (0.22, vivo(b), 1.0), (0.42, vivo(b), 0.18), (0.62, vivo(a), 0.18), (0.82, vivo(a), 1.0), (1.0, vivo(a), 1.0)] {
                b_.ColorStops()?.Append(&self.c.CreateColorGradientStopWithOffsetAndColor(t, tinte(c, f))?)?;
            }
            let (p, q) = (punto(0.0), punto(largo));
            let hasta = Vector2 { X: q.X - p.X, Y: q.Y - p.Y };
            if let Some(p) = &self.piezas {
                p.borrow_mut().push(Pieza { que: Que::Luz(b_.cast()?, hasta), segundos: VUELTA, recto: true });
            } else {
                let anda = self.c.CreateVector2KeyFrameAnimation()?;
                let seguido = self.c.CreateLinearEasingFunction()?;
                anda.InsertKeyFrame(0.0, Vector2 { X: 0.0, Y: 0.0 })?;
                anda.InsertKeyFrameWithEasingFunction(1.0, hasta, &seguido)?;
                anda.SetDuration(dura(VUELTA))?;
                anda.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                b_.StartAnimation(h!("Offset"), &anda)?;
            }
            let b_ = b_.cast()?;
            for (i, f) in TIRAS.into_iter().enumerate() {
                let d = g * i as f32;
                let (tam, sitio) = match lado {
                    0 => ((an, g), en(0.0, d)),
                    1 => ((g, al), en(an - g - d, 0.0)),
                    2 => ((an, g), en(0.0, al - g - d)),
                    _ => ((g, al), en(d, 0.0)),
                };
                let v = self.sprite(&b_, tam.0, tam.1)?;
                v.SetOffset(sitio)?;
                v.SetOpacity(f)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_video_llena_la_pantalla() {
        for (w, h) in [(1080.0, 1920.0), (3840.0, 2160.0), (2560.0, 1080.0)] {
            let (a, b) = llenar(w, h, 1920.0, 1080.0);
            assert!((a / b - w / h).abs() < 0.01 && a <= w && b <= h && (a >= 1920.0 || a == w) && (b >= 1080.0 || b == h), "{a} {b}");
        }
        assert_eq!(llenar(3840.0, 2160.0, 1920.0, 1080.0), (1920.0, 1080.0));
    }

    /// En una ventana aparte, lo que diga `vivo.json`, para fotografiarlo. Con LOCALAPPDATA en una carpeta de pruebas.
    #[test]
    #[ignore]
    fn en_una_ventana() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa") && std::env::var_os("VORZ_HOJA").is_some());
        let s = std::env::var("SEGUNDOS").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
        std::thread::spawn(|| {
            #[link(name = "user32", kind = "raw-dylib")]
            unsafe extern "system" {
                fn SetProcessDpiAwarenessContext(c: isize) -> i32;
            }
            unsafe { SetProcessDpiAwarenessContext(-4) };
            crate::win::iniciar_com();
            println!("fin: {:?}", unsafe { atender() });
        });
        std::thread::sleep(Duration::from_secs(s));
    }

    #[test]
    fn el_recorrido_pasa_por_sus_sitios() {
        let por = [(0.0, 10.0f32), (0.25, 20.0), (0.2505, 0.0), (1.0, 100.0)];
        let en = |t: f32, recto: bool| tramo(&por, t, recto).map(|(a, b, u)| a + (b - a) * u).unwrap();
        assert_eq!((en(0.0, true), en(0.125, true), en(1.0, true)), (10.0, 15.0, 100.0));
        // Con calma, a la mitad va por el mismo sitio, y al salir va más despacio.
        assert!((en(0.125, false) - 15.0).abs() < 1e-4 && en(0.02, false) < en(0.02, true));
        // El salto del final al principio no deja nada a medias.
        assert!(en(0.2505, true) < 0.1 && en(0.6, true) > 40.0);
        assert!(tramo::<f32>(&[], 0.5, true).is_none());
    }

    #[test]
    fn solo_se_abre_si_hay_algo_que_mover() {
        assert!(!Vivo::default().hay());
        assert!(!Vivo { efecto: Efecto::Video, ..Default::default() }.hay());
        assert!(Vivo { neon: true, ..Default::default() }.hay() && Vivo { efecto: Efecto::Nieve, ..Default::default() }.hay());
        // Una pantalla puede tener lo suyo aunque las demás estén quietas; al elegir para todas, se quita.
        let mut v = Vivo::default();
        v.cambiar(Some("b"), Suyo { efecto: Efecto::Video, video: Some("a.GIF".into()) });
        assert!(v.hay() && !v.en("a").hay() && v.en("b").gif().is_some());
        v.cambiar(None, Suyo { efecto: Efecto::Cancion, video: None });
        assert!(v.en("b").efecto == Efecto::Cancion && v.pantallas.is_empty() && v.en("b").gif().is_none());
        v.cambiar(Some("a"), Suyo::default());
        assert!(!v.en("a").hay() && v.hay());
        // Un archivo de otra versión no da problemas.
        assert_eq!(serde_json::from_str::<Vivo>(r#"{"neon":true,"otra":3}"#).unwrap(), Vivo { neon: true, ..Default::default() });
        assert_eq!(Efecto::TODOS.len(), 10);
    }
}
