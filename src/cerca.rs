//! Las redes wifi que se ven y el volumen de cada programa que suena. Se miran solo con su página abierta.

use std::ffi::c_void;
use windows::core::{IUnknown, Interface, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HANDLE, PROPERTYKEY};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, AudioSessionStateExpired, IAudioSessionControl2, IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    DEVICE_STATE_ACTIVE,
};
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};

#[derive(Clone, Debug, PartialEq)]
pub struct Red {
    pub nombre: String,
    pub senal: u8,
    pub segura: bool,
    pub conectada: bool,
    /// Windows ya sabe entrar en ella.
    perfil: Option<String>,
}

/// Abre la conexión con el servicio wifi, hace algo con la primera antena y la cierra.
fn con_antena<R>(f: impl FnOnce(HANDLE, &GUID) -> Option<R>) -> Option<R> {
    unsafe {
        let (mut v, mut c) = (0, HANDLE::default());
        if WlanOpenHandle(2, None, &mut v, &mut c) != 0 {
            return None;
        }
        let mut l: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        let mut r = None;
        if WlanEnumInterfaces(c, None, &mut l) == 0 && !l.is_null() {
            if (*l).dwNumberOfItems > 0 {
                let id = (*l).InterfaceInfo[0].InterfaceGuid;
                r = f(c, &id);
            }
            WlanFreeMemory(l as *const c_void);
        }
        let _ = WlanCloseHandle(c, None);
        r
    }
}

/// Pide a Windows que vuelva a buscar. Tarda unos segundos en notarse.
pub fn buscar_redes() {
    con_antena(|c, id| unsafe { Some(WlanScan(c, id, None, None, None)) });
}

/// `None` si Windows no deja mirarlo (sin wifi, o sin permiso de ubicación).
pub fn redes() -> Option<Vec<Red>> {
    con_antena(|c, id| unsafe {
        let mut l: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        if WlanGetAvailableNetworkList(c, id, 0, None, &mut l) != 0 || l.is_null() {
            return None;
        }
        let todas = std::slice::from_raw_parts((*l).Network.as_ptr(), (*l).dwNumberOfItems as usize);
        let v = todas.iter().map(|r| {
            let n = (r.dot11Ssid.uSSIDLength as usize).min(32);
            let fin = r.strProfileName.iter().position(|x| *x == 0).unwrap_or(256);
            Red {
                nombre: String::from_utf8_lossy(&r.dot11Ssid.ucSSID[..n]).into(),
                senal: r.wlanSignalQuality.min(100) as u8,
                segura: r.bSecurityEnabled.as_bool(),
                conectada: r.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                perfil: (r.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0).then(|| String::from_utf16_lossy(&r.strProfileName[..fin])),
            }
        });
        let v = ordenar(v.collect());
        WlanFreeMemory(l as *const c_void);
        Some(v)
    })
}

/// Cada red una vez, primero la que se usa, luego las conocidas y luego por señal. Las ocultas no dicen su nombre.
fn ordenar(mut v: Vec<Red>) -> Vec<Red> {
    v.retain(|r| !r.nombre.is_empty());
    v.sort_by_key(|r| (!r.conectada, r.perfil.is_none(), 100 - r.senal));
    let mut vistas = std::collections::HashSet::new();
    v.retain(|r| vistas.insert(r.nombre.clone()));
    v
}

impl Red {
    pub fn conocida(&self) -> bool {
        self.perfil.is_some()
    }

    /// Entra en ella con lo que Windows tiene guardado.
    pub fn conectar(&self) -> bool {
        let Some(p) = &self.perfil else { return false };
        let p: Vec<u16> = p.encode_utf16().chain([0]).collect();
        con_antena(|c, id| unsafe {
            let q = WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: PCWSTR(p.as_ptr()),
                dot11BssType: dot11_BSS_type_any,
                ..Default::default()
            };
            Some(WlanConnect(c, id, &q, None) == 0)
        })
        .unwrap_or(false)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sonido {
    /// La ruta del programa, o nada si son los sonidos de Windows.
    pub exe: String,
    pub nombre: String,
    pub valor: f32,
    pub mudo: bool,
}

fn cada_sonido(mut f: impl FnMut(String, &ISimpleAudioVolume)) {
    let mut ir = || unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let m = e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None).ok()?;
        let l = m.GetSessionEnumerator().ok()?;
        for i in 0..l.GetCount().ok()? {
            let Ok(s) = l.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
            if s.GetState() == Ok(AudioSessionStateExpired) {
                continue;
            }
            let exe = match s.IsSystemSoundsSession().0 {
                0 => String::new(),
                _ => match crate::exe_del_proceso(s.GetProcessId().unwrap_or(0)) {
                    e if e.is_empty() => continue,
                    e => e,
                },
            };
            if let Ok(v) = s.cast() {
                f(exe, &v);
            }
        }
        Some(())
    };
    ir();
}

/// Lo que tiene sonido abierto, una vez por programa y siempre en el mismo orden.
pub fn sonidos() -> Vec<Sonido> {
    let mut r: Vec<Sonido> = vec![];
    cada_sonido(|exe, v| unsafe {
        if r.iter().any(|s| s.exe.eq_ignore_ascii_case(&exe)) {
            return;
        }
        let (Ok(valor), Ok(mudo)) = (v.GetMasterVolume(), v.GetMute()) else { return };
        let archivo = || std::path::Path::new(&exe).file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let nombre = if exe.is_empty() { crate::di("Sonidos de Windows").into() } else { crate::descripcion_exe(&exe).unwrap_or_else(archivo) };
        r.push(Sonido { exe, nombre, valor, mudo: mudo.as_bool() });
    });
    r.sort_by_key(|s| (s.exe.is_empty(), s.nombre.to_lowercase()));
    r
}

/// Por dónde puede salir el sonido.
#[derive(Clone, Debug, PartialEq)]
pub struct Salida {
    id: String,
    pub nombre: String,
    pub puesta: bool,
}

pub fn salidas() -> Vec<Salida> {
    const NOMBRE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
    let id = |d: &IMMDevice| unsafe {
        let p = d.GetId().ok()?;
        let t = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        t
    };
    let mirar = || unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let puesta = e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok().as_ref().and_then(id);
        let l = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE).ok()?;
        let v = (0..l.GetCount().ok()?).filter_map(|i| {
            let d = l.Item(i).ok()?;
            let nombre = d.OpenPropertyStore(STGM_READ).ok()?.GetValue(&NOMBRE).ok()?.to_string();
            let id = id(&d)?;
            Some(Salida { puesta: puesta.as_ref() == Some(&id), id, nombre })
        });
        Some(v.collect())
    };
    mirar().unwrap_or_default()
}

impl Salida {
    /// La deja como salida de todo. Windows no tiene una función pública para esto: es la que usan sus propios ajustes.
    pub fn poner(&self) -> windows::core::Result<()> {
        const POLITICA: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
        const FORMA: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
        /// Tras las tres de siempre y otras diez.
        const PONER: usize = 13;
        type Poner = unsafe extern "system" fn(*mut c_void, PCWSTR, i32) -> HRESULT;
        let id = HSTRING::from(&self.id);
        unsafe {
            let u: IUnknown = CoCreateInstance(&POLITICA, None, CLSCTX_ALL)?;
            let mut p: *mut c_void = std::ptr::null_mut();
            u.query(&FORMA, &mut p).ok()?;
            let suyo = IUnknown::from_raw(p);
            let poner: Poner = std::mem::transmute(*(*(p as *const *const *const c_void)).add(PONER));
            // Para todo, la música y las llamadas.
            let r = (0..3).try_for_each(|papel| poner(p, PCWSTR(id.as_ptr()), papel).ok());
            drop(suyo);
            r
        }
    }
}

impl Sonido {
    pub fn poner(&self) {
        cada_sonido(|exe, v| unsafe {
            if exe.eq_ignore_ascii_case(&self.exe) {
                let _ = v.SetMasterVolume(self.valor.clamp(0.0, 1.0), std::ptr::null());
                let _ = v.SetMute(self.mudo, std::ptr::null());
            }
        });
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_redes_salen_una_vez_y_en_orden() {
        let r = |n: &str, senal, conectada, conocida: bool| Red { nombre: n.into(), senal, segura: true, conectada, perfil: conocida.then(|| n.into()) };
        let v = ordenar(vec![r("Bar", 90, false, false), r("Casa", 40, false, true), r("", 99, false, false), r("Casa", 60, true, true), r("Tren", 95, false, false), r("Oficina", 20, false, true)]);
        assert_eq!(v.iter().map(|r| r.nombre.as_str()).collect::<Vec<_>>(), ["Casa", "Oficina", "Tren", "Bar"]);
        assert!(v[0].conectada && v[0].senal == 60);
    }

    /// Lo lee todo y deja cada volumen como está. No escribe nombres de redes.
    #[test]
    #[ignore]
    fn en_este_equipo() {
        crate::win::iniciar_com();
        println!("redes {:?}", redes().map(|r| r.iter().map(|r| (r.senal, r.conectada, r.conocida())).collect::<Vec<_>>()));
        let v = sonidos();
        v.iter().for_each(Sonido::poner);
        println!("sonidos {}", v.len());
        // Se vuelve a poner la misma: así se prueba sin cambiar nada.
        let s = salidas();
        println!("salidas {} puesta {}", s.len(), s.iter().filter(|s| s.puesta).count());
        s.iter().filter(|s| s.puesta).for_each(|s| s.poner().unwrap());
        assert_eq!(s, salidas());
        assert_eq!(v, sonidos());
    }
}
