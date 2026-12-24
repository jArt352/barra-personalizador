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
    pub volumen: f32,
    pub silencio: bool,
    /// Carga de la batería (0–100); `None` si el equipo no tiene batería.
    pub bateria: Option<u8>,
    pub cargando: bool,
    pub idioma: String,
}

impl Default for Estado {
    fn default() -> Self {
        Estado {
            wifi: None,
            hay_wifi: true,
            ssid: None,
            volumen: 0.5,
            silencio: false,
            bateria: None,
            cargando: false,
            idioma: String::new(),
        }
    }
}

pub fn leer() -> Estado {
    let mut e = Estado::default();
    let (hay, senal, ssid) = wifi();
    e.hay_wifi = hay;
    e.wifi = senal;
    e.ssid = ssid;
    if let Some((v, m)) = volumen() {
        e.volumen = v;
        e.silencio = m;
    }
    let (b, c) = bateria();
    e.bateria = b;
    e.cargando = c;
    e.idioma = idioma();
    e
}

type Red = (bool, Option<u8>, Option<String>);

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
        _ => g.insert((Instant::now(), leer_wifi())).1.clone(),
    })
}

fn leer_wifi() -> Red {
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

/// Brillo de la pantalla (0–100); `None` si el equipo no lo permite (monitores externos).
pub fn brillo_leer() -> Option<u8> {
    let t = powershell(
        "(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1).CurrentBrightness",
    )?;
    t.parse::<u8>().ok().filter(|v| *v <= 100)
}

pub fn brillo_fijar(porcentaje: u8) {
    let orden = format!(
        "Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness={}}} | Out-Null",
        porcentaje.min(100)
    );
    let _ = powershell(&orden);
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
