//! Estado del sistema que enseña la barra: wifi, volumen, batería e idioma del teclado.
//! Todo se lee con las API de Windows; no se modifica nada (salvo el volumen, si el
//! usuario gira la rueda sobre el altavoz).

use std::cell::{Cell, RefCell};
use std::time::Instant;
use windows::Win32::Foundation::HANDLE;
use std::ffi::c_void;
use windows::Win32::Foundation::HWND;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::NetworkManagement::WiFi::{
    wlan_intf_opcode_current_connection, wlan_interface_state_connected, WlanCloseHandle,
    WlanEnumInterfaces, WlanFreeMemory, WlanOpenHandle, WlanQueryInterface, WLAN_CONNECTION_ATTRIBUTES,
    WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

#[derive(Clone, Debug, PartialEq)]
pub struct Estado {
    /// Calidad de la señal wifi (0–100); `None` si no hay conexión wifi.
    pub wifi: Option<u8>,
    /// ¿El equipo tiene adaptador wifi?
    pub hay_wifi: bool,
    /// Nombre de la red a la que se está conectado.
    pub ssid: Option<String>,
    /// La VPN por la que se sale a Internet.
    pub vpn: Option<String>,
    pub volumen: f32,
    pub silencio: bool,
    /// Carga de la batería (0–100); `None` si el equipo no tiene batería.
    pub bateria: Option<u8>,
    pub cargando: bool,
    pub idioma: String,
    /// El de la pantalla del portátil (0–100).
    pub brillo: Option<u8>,
    /// En qué escritorio virtual se está, y cuántos hay.
    pub escritorio: (usize, usize),
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            wifi: None,
            hay_wifi: true,
            ssid: None,
            vpn: None,
            volumen: 0.5,
            silencio: false,
            bateria: None,
            cargando: false,
            idioma: String::new(),
            brillo: None,
            escritorio: (0, 1),
        }
    }
}

pub fn leer() -> Estado {
    let mut e = Estado::default();
    let (hay, senal, ssid, vpn) = wifi();
    e.hay_wifi = hay;
    e.wifi = senal;
    e.ssid = ssid;
    e.vpn = vpn;
    if let Some((v, m)) = volumen() {
        e.volumen = v;
        e.silencio = m;
    }
    let (b, c) = bateria();
    e.bateria = b;
    e.cargando = c;
    e.idioma = idioma();
    e.brillo = pantalla_brillo(None);
    e.escritorio = escritorios();
    e
}

/// Lo que puede cambiar en cualquier momento y se quiere saber al instante. Cuesta muy poco.
pub fn niveles() -> (Option<(f32, bool)>, Option<u8>) {
    (volumen(), pantalla_brillo(None))
}

/// El brillo de la pantalla del portátil, hablando con su controlador: al momento y sin lanzar nada. Con un valor, lo
/// cambia. `None` si no la hay o no contesta.
pub fn pantalla_brillo(poner: Option<u8>) -> Option<u8> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows::Win32::System::IO::DeviceIoControl;
    const LEER: u32 = 0x0023_0498;
    const PONER: u32 = 0x0023_049C;
    thread_local! {
        /// Sin pantalla propia no se pregunta más que de vez en cuando.
        static NO_HAY: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    if NO_HAY.get().is_some_and(|t| t.elapsed().as_secs() < 30) {
        return None;
    }
    unsafe {
        let r = CreateFileW(windows::core::w!(r"\\.\LCD"), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok().and_then(|h| {
            // Con cuál se está (1, enchufado; 2, con batería; 3, ambos) y el valor de cada uno.
            let mut b = [3u8, poner.unwrap_or(0).min(100), poner.unwrap_or(0).min(100)];
            let (p, mut n) = (b.as_mut_ptr() as *mut c_void, 0);
            let bien = match poner {
                Some(_) => DeviceIoControl(h, PONER, Some(p), 3, None, 0, Some(&mut n), None).is_ok(),
                None => DeviceIoControl(h, LEER, None, 0, Some(p), 3, Some(&mut n), None).is_ok() && n >= 3,
            };
            let _ = CloseHandle(h);
            bien.then_some(if b[0] == 1 { b[1] } else { b[2] }).filter(|v| *v <= 100)
        });
        NO_HAY.set(if r.is_none() { Some(Instant::now()) } else { None });
        r
    }
}

type Red = (bool, Option<u8>, Option<String>, Option<String>);

thread_local! {
    /// Conectar con el servicio wifi es lo más caro de todo esto: se deja abierto.
    static WLAN: Cell<Option<HANDLE>> = const { Cell::new(None) };
    static RED: RefCell<Option<(Instant, Red)>> = const { RefCell::new(None) };
    static ALTAVOZ: RefCell<Option<(Instant, IAudioEndpointVolume)>> = const { RefCell::new(None) };
}

/// La red cambia poco: basta con mirarla cada pocos segundos.
fn wifi() -> Red {
    RED.with_borrow_mut(|g| match g {
        Some((t, r)) if t.elapsed().as_millis() < 4500 => r.clone(),
        _ => {
            let (hay, senal, ssid) = leer_wifi();
            g.insert((Instant::now(), (hay, senal, ssid, crate::vpn::en_uso()))).1.clone()
        }
    })
}

fn leer_wifi() -> (bool, Option<u8>, Option<String>) {
    unsafe {
        let mut version = 0u32;
        let mut cliente = WLAN.take().unwrap_or_default();
        if cliente.is_invalid() && WlanOpenHandle(2, None, &mut version, &mut cliente) != 0 {
            return (false, None, None);
        }
        let mut lista: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        let mut hay = false;
        let mut senal = None;
        let mut ssid = None;
        let bien = WlanEnumInterfaces(cliente, None, &mut lista) == 0;
        if bien && !lista.is_null() {
            let n = (*lista).dwNumberOfItems as usize;
            hay = n > 0;
            let items = std::slice::from_raw_parts((*lista).InterfaceInfo.as_ptr(), n);
            for it in items {
                if it.isState != wlan_interface_state_connected {
                    continue;
                }
                let mut tam = 0u32;
                let mut datos: *mut c_void = std::ptr::null_mut();
                let r = WlanQueryInterface(
                    cliente,
                    &it.InterfaceGuid,
                    wlan_intf_opcode_current_connection,
                    None,
                    &mut tam,
                    &mut datos,
                    None,
                );
                if r == 0 && !datos.is_null() {
                    let c = &*(datos as *const WLAN_CONNECTION_ATTRIBUTES);
                    senal = Some(c.wlanAssociationAttributes.wlanSignalQuality.min(100) as u8);
                    let nombre = &c.wlanAssociationAttributes.dot11Ssid;
                    let largo = (nombre.uSSIDLength as usize).min(32);
                    let texto = String::from_utf8_lossy(&nombre.ucSSID[..largo]).to_string();
                    if !texto.is_empty() {
                        ssid = Some(texto);
                    }
                    WlanFreeMemory(datos);
                    break;
                }
            }
            WlanFreeMemory(lista as *const c_void);
        }
        // Si el servicio se ha reiniciado, la próxima vez se conecta de nuevo.
        if bien {
            WLAN.set(Some(cliente));
        } else {
            let _ = WlanCloseHandle(cliente, None);
        }
        (hay, senal, ssid)
    }
}

fn punto_final() -> Option<IAudioEndpointVolume> {
    unsafe {
        let enumerador: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let disp = enumerador.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        disp.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()
    }
}

fn volumen() -> Option<(f32, bool)> {
    // El mismo altavoz un rato: si se enchufan unos cascos, se nota enseguida.
    let v = ALTAVOZ.with_borrow_mut(|g| match g {
        Some((t, v)) if t.elapsed().as_secs() < 6 => Some(v.clone()),
        _ => {
            *g = punto_final().map(|v| (Instant::now(), v));
            g.as_ref().map(|x| x.1.clone())
        }
    })?;
    unsafe {
        let nivel = v.GetMasterVolumeLevelScalar().ok()?;
        let mudo = v.GetMute().ok()?.as_bool();
        Some((nivel, mudo))
    }
}

/// Sube o baja el volumen general (`delta` en fracción, p. ej. 0.04).
pub fn cambiar_volumen(delta: f32) {
    unsafe {
        if let Some(v) = punto_final() {
            if let Ok(actual) = v.GetMasterVolumeLevelScalar() {
                let _ = v.SetMasterVolumeLevelScalar((actual + delta).clamp(0.0, 1.0), std::ptr::null());
                if delta > 0.0 {
                    let _ = v.SetMute(false, std::ptr::null());
                }
            }
        }
    }
}

/// Fija el volumen general (0.0–1.0); si se sube, quita el silencio.
pub fn fijar_volumen(v: f32) {
    unsafe {
        if let Some(p) = punto_final() {
            let _ = p.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null());
            if v > 0.0 {
                let _ = p.SetMute(false, std::ptr::null());
            }
        }
    }
}

/// Ejecuta una orden de PowerShell sin ventana y devuelve su salida.
fn powershell(orden: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let salida = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", orden])
        .creation_flags(0x0800_0000) // sin ventana
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&salida.stdout).trim().to_string())
}

/// Brillo de la pantalla del portátil (0–100); `None` si no tiene.
fn brillo_leer() -> Option<u8> {
    if let Some(v) = pantalla_brillo(None) {
        return Some(v);
    }
    let t = powershell(
        "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1).CurrentBrightness",
    )?;
    t.parse::<u8>().ok().filter(|v| *v <= 100)
}

fn brillo_fijar(porcentaje: u8) {
    if pantalla_brillo(Some(porcentaje)).is_some() {
        return;
    }
    let orden = format!(
        "Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness={}}} | Out-Null",
        porcentaje.min(100)
    );
    let _ = powershell(&orden);
}

/// Una pantalla a la que se le puede cambiar el brillo.
#[derive(Clone, Debug, PartialEq)]
pub struct Brillo {
    pub nombre: String,
    /// De 0 a 1.
    pub valor: f32,
    /// La pantalla externa, por el cable (DDC/CI); `None`, la del portátil.
    externa: Option<isize>,
}

#[cfg(test)]
impl Brillo {
    pub fn de_prueba(valor: f32) -> Self {
        Brillo { nombre: "Portátil".into(), valor, externa: None }
    }
}

/// Hace algo con el monitor que hay al otro lado del cable.
fn con_monitor<R>(m: isize, f: impl Fn(windows::Win32::Foundation::HANDLE) -> Option<R>) -> Option<R> {
    use windows::Win32::Devices::Display::{DestroyPhysicalMonitors, GetNumberOfPhysicalMonitorsFromHMONITOR, GetPhysicalMonitorsFromHMONITOR, PHYSICAL_MONITOR};
    let m = windows::Win32::Graphics::Gdi::HMONITOR(m as *mut c_void);
    unsafe {
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).ok()?;
        let mut v = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(m, &mut v).ok()?;
        let r = v.iter().find_map(|p| f(p.hPhysicalMonitor));
        let _ = DestroyPhysicalMonitors(&v);
        r
    }
}

/// Mínimo, actual y máximo de un monitor externo.
fn brillo_externo(m: isize) -> Option<(u32, u32, u32)> {
    con_monitor(m, |h| unsafe {
        let (mut a, mut b, mut c) = (0, 0, 0);
        (windows::Win32::Devices::Display::GetMonitorBrightness(h, &mut a, &mut b, &mut c) != 0 && c > a).then_some((a, b, c))
    })
}

/// Las pantallas que dejan cambiarlo. Tarda: hay que preguntárselo a cada una.
pub fn brillos() -> Vec<Brillo> {
    let mut v = vec![];
    if let Some(b) = brillo_leer() {
        v.push(Brillo { nombre: crate::di("portátil").into(), valor: b as f32 / 100.0, externa: None });
    }
    for m in crate::pantallas::monitores() {
        if let Some((a, b, c)) = brillo_externo(m) {
            let n = v.iter().filter(|x| x.externa.is_some()).count();
            let nombre = if n == 0 { "externa".into() } else { crate::frase!("externa {}", n + 1) };
            v.push(Brillo { nombre, valor: (b.saturating_sub(a)) as f32 / (c - a) as f32, externa: Some(m) });
        }
    }
    v
}

impl Brillo {
    pub fn poner(&self) {
        let x = self.valor.clamp(0.0, 1.0);
        let Some(m) = self.externa else { return brillo_fijar((x * 100.0).round() as u8) };
        if let Some((a, _, c)) = brillo_externo(m) {
            let n = a + ((c - a) as f32 * x).round() as u32;
            con_monitor(m, |h| unsafe { Some(windows::Win32::Devices::Display::SetMonitorBrightness(h, n)) });
        }
    }
}

/// Sube o baja el brillo de todas (`d` en puntos de cien). Los giros de rueda que lleguen mientras se cambia se suman.
pub fn mover_brillo(d: i32) {
    use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::SeqCst};
    static FALTA: AtomicI32 = AtomicI32::new(0);
    static EN_ELLO: AtomicBool = AtomicBool::new(false);
    FALTA.fetch_add(d, SeqCst);
    if EN_ELLO.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let mut v = brillos();
        loop {
            let d = FALTA.swap(0, SeqCst);
            if d == 0 {
                break;
            }
            for b in &mut v {
                // Nunca del todo a oscuras con la rueda.
                b.valor = (b.valor + d as f32 / 100.0).clamp(0.05, 1.0);
                b.poner();
            }
        }
        EN_ELLO.store(false, SeqCst);
    });
}

/// En qué escritorio virtual se está (desde 0) y cuántos hay.
pub fn escritorios() -> (usize, usize) {
    thread_local! {
        /// Se mira varias veces por segundo: la clave se deja abierta.
        static CLAVE: RefCell<Option<winreg::RegKey>> = const { RefCell::new(None) };
    }
    let abrir = || {
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops")
            .ok()
    };
    let leer = |k: &winreg::RegKey| Some((k.get_raw_value("CurrentVirtualDesktop").ok()?.bytes, k.get_raw_value("VirtualDesktopIDs").ok()?.bytes));
    CLAVE.with_borrow_mut(|g| {
        let v = g.as_ref().and_then(leer).or_else(|| {
            // La primera vez, o si Explorer la ha hecho de nuevo.
            *g = abrir();
            g.as_ref().and_then(leer)
        });
        v.map_or((0, 1), |(a, t)| cual_escritorio(&a, &t))
    })
}

fn cual_escritorio(actual: &[u8], todos: &[u8]) -> (usize, usize) {
    let mut v = todos.chunks_exact(16);
    let n = v.len().max(1);
    (v.position(|x| x == actual).unwrap_or(0), n)
}

/// El sonido de aviso que tenga puesto Windows.
pub fn sonar() {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC};
    unsafe {
        let _ = PlaySoundW(windows::core::w!("SystemExclamation"), None, SND_ALIAS | SND_ASYNC);
    }
}

/// Abre una página de Configuración de Windows (p. ej. `ms-settings:display`).
pub fn abrir_ajustes(uri: &str) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", uri])
        .creation_flags(0x0800_0000)
        .spawn();
}

/// Apaga (`/s`), reinicia (`/r`) o cierra la sesión (`/l`). Sin forzar: un documento sin guardar aún puede pararlo.
pub fn apagar(como: &str) {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new(r"C:\Windows\System32\shutdown.exe");
    c.arg(como);
    if como != "/l" {
        c.args(["/t", "0"]);
    }
    let _ = c.creation_flags(0x0800_0000).spawn();
}

pub fn suspender() {
    // En otro hilo: no vuelve hasta que el equipo despierta. El respiro es para que se suelte la tecla Intro.
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(600));
        unsafe { windows::Win32::System::Power::SetSuspendState(false, false, false) }
    });
}

pub fn bloquear() {
    unsafe {
        let _ = windows::Win32::System::Shutdown::LockWorkStation();
    }
}

pub fn alternar_silencio() {
    unsafe {
        if let Some(v) = punto_final() {
            if let Ok(m) = v.GetMute() {
                let _ = v.SetMute(!m.as_bool(), std::ptr::null());
            }
        }
    }
}

/// Si está enchufado, y por cuánto va la batería. Sin batería, nada. Cuesta microsegundos.
pub fn enchufado() -> Option<(bool, u8)> {
    let (b, si) = bateria();
    b.map(|b| (si, b))
}

fn bateria() -> (Option<u8>, bool) {
    unsafe {
        let mut s = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut s).is_err() {
            return (None, false);
        }
        // 128 = no hay batería; 255 = desconocido.
        if s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
            return (None, s.ACLineStatus == 1);
        }
        (Some(s.BatteryLifePercent), s.ACLineStatus == 1 || s.BatteryFlag & 8 != 0)
    }
}

fn idioma() -> String {
    unsafe {
        let ventana: HWND = GetForegroundWindow();
        let hilo = GetWindowThreadProcessId(ventana, None);
        let distribucion = GetKeyboardLayout(hilo).0 as usize;
        let id = (distribucion & 0xFFFF) as u16;
        match id & 0x3FF {
            0x0A => "ESP",
            0x09 => "ENG",
            0x16 => "POR",
            0x0C => "FRA",
            0x07 => "DEU",
            0x10 => "ITA",
            0x11 => "JPN",
            0x04 => "CHN",
            0x12 => "KOR",
            0x19 => "RUS",
            _ => "···",
        }
        .to_string()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sabe_en_que_escritorio_esta() {
        let id = |n: u8| [n; 16];
        let t = [id(1), id(2), id(3)].concat();
        assert_eq!(cual_escritorio(&id(3), &t), (2, 3));
        assert_eq!(cual_escritorio(&id(9), &t), (0, 3));
        assert_eq!(cual_escritorio(&[], &[]), (0, 1));
    }

    /// Lo que cuesta cada cosa.
    #[test]
    #[ignore]
    fn cuanto_cuesta_el_estado() {
        crate::win::iniciar_com();
        let mide = |n: &str, f: &dyn Fn()| {
            f();
            let t = std::time::Instant::now();
            (0..40).for_each(|_| f());
            println!("{n}: {:?}", t.elapsed() / 40);
        };
        mide("wifi", &|| drop(leer_wifi()));
        mide("todo", &|| drop(leer()));
        mide("volumen", &|| { volumen(); });
        mide("bateria", &|| { bateria(); });
        mide("idioma", &|| drop(idioma()));
        println!("estado: {:?}", leer().wifi.is_some());
    }
}
