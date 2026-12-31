//! Las VPN: las guardadas en Windows, que se conectan y se desconectan desde aquí, y las de otros programas, que solo se
//! ven. Las contraseñas las guarda y las pide Windows.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Instant;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::NetworkManagement::Rras::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paso {
    Fuera,
    Entrando,
    Dentro,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vpn {
    pub nombre: String,
    pub paso: Paso,
    /// El archivo de Windows en el que está guardada; `None`, la lleva otro programa.
    libreta: Option<PathBuf>,
}

fn texto(v: &[u16]) -> String {
    String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(v.len())])
}

/// Pide una lista a Windows, con más sitio si no cabe. `f` devuelve el código y cuántas hay.
fn lista<T: Copy + Default>(una: T, f: impl Fn(*mut T, &mut u32, &mut u32) -> u32) -> Vec<T> {
    let paso = std::mem::size_of::<T>();
    let mut caben = 8;
    for _ in 0..4 {
        let mut v = vec![una; caben];
        let (mut pesa, mut n) = ((caben * paso) as u32, 0);
        match f(v.as_mut_ptr(), &mut pesa, &mut n) {
            0 => {
                v.truncate(n as usize);
                return v;
            }
            // No cabe: dice cuánto hace falta.
            603 | 122 => caben = (pesa as usize).div_ceil(paso).max(caben * 2),
            _ => return vec![],
        }
    }
    vec![]
}

/// Las conexiones que lleva Windows ahora mismo.
fn abiertas() -> Vec<RASCONNW> {
    let una = RASCONNW { dwSize: std::mem::size_of::<RASCONNW>() as u32, ..Default::default() };
    lista(una, |p, pesa, n| unsafe { RasEnumConnectionsW(Some(p), pesa, n) })
}

fn es_vpn(c: &RASCONNW) -> bool {
    texto(&{ c.szDeviceType }).eq_ignore_ascii_case("vpn")
}

fn paso(h: HRASCONN) -> Paso {
    let mut e = RASCONNSTATUSW { dwSize: std::mem::size_of::<RASCONNSTATUSW>() as u32, ..Default::default() };
    match unsafe { RasGetConnectStatusW(h, &mut e) } {
        0 if e.rasconnstate == RASCS_Connected => Paso::Dentro,
        0 if e.rasconnstate != RASCS_Disconnected => Paso::Entrando,
        _ => Paso::Fuera,
    }
}

/// Las guardadas en `libreta`, o en las de Windows.
fn guardadas(libreta: Option<&str>) -> Vec<Vpn> {
    let l = libreta.map(HSTRING::from);
    let l = l.as_ref().map_or(PCWSTR::null(), |l| PCWSTR(l.as_ptr()));
    let una = RASENTRYNAMEW { dwSize: std::mem::size_of::<RASENTRYNAMEW>() as u32, ..Default::default() };
    let v = lista(una, |p, pesa, n| unsafe { RasEnumEntriesW(PCWSTR::null(), l, Some(p), pesa, n) });
    if v.is_empty() {
        return vec![];
    }
    let ya = abiertas();
    let mut r: Vec<Vpn> = v
        .iter()
        // Una línea telefónica o un PPPoE también salen aquí.
        .filter(|e| {
            let mut p = [RASENTRYW { dwSize: std::mem::size_of::<RASENTRYW>() as u32, ..Default::default() }; 2];
            let mut pesa = std::mem::size_of_val(&p) as u32;
            let r = unsafe { RasGetEntryPropertiesW(PCWSTR(e.szPhonebookPath.as_ptr()), PCWSTR(e.szEntryName.as_ptr()), Some(p.as_mut_ptr()), &mut pesa, None, None) };
            r != 0 || p[0].dwType == RASET_Vpn
        })
        .map(|e| {
            let (nombre, libro) = (texto(&e.szEntryName), texto(&e.szPhonebookPath));
            let esta = ya.iter().find(|c| es_esta(c, &nombre, &libro));
            Vpn { paso: esta.map_or(Paso::Fuera, |c| paso(c.hrasconn)), nombre, libreta: Some(libro.into()) }
        })
        .collect();
    r.sort_by_key(|v| (v.paso == Paso::Fuera, v.nombre.to_lowercase()));
    r
}

fn es_esta(c: &RASCONNW, nombre: &str, libreta: &str) -> bool {
    texto(&{ c.szEntryName }) == nombre && texto(&{ c.szPhonebook }).eq_ignore_ascii_case(libreta)
}

/// Una conexión de red encendida.
struct Puerta {
    nombre: String,
    que_es: String,
    tipo: u32,
    indice: u32,
}

const PPP: u32 = 23;

impl Puerta {
    /// Por lo que dice ser: los programas de VPN ponen una tarjeta de red propia.
    fn de_vpn(&self) -> bool {
        const NOMBRES: [&str; 18] = [
            "vpn", "wireguard", "wintun", "tap-windows", "tap-win32", "openvpn", "tailscale", "zerotier", "nordlynx", "anyconnect", "secure client", "fortinet", "fortissl", "globalprotect", "pangp",
            "juniper", "check point virtual", "cloudflare warp",
        ];
        let t = format!("{} {}", self.que_es, self.nombre).to_lowercase();
        self.tipo != PPP && NOMBRES.iter().any(|n| t.contains(n))
    }
}

fn puertas() -> Vec<Puerta> {
    let como = GAA_FLAG_SKIP_UNICAST | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut r = vec![];
    let mut pesa = 16 * 1024u32;
    for _ in 0..3 {
        // Alineado como lo que lleva dentro.
        let mut b = vec![0u64; pesa.div_ceil(8) as usize];
        let p = b.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH;
        match unsafe { GetAdaptersAddresses(0, como, None, Some(p), &mut pesa) } {
            0 => unsafe {
                let mut q = p;
                while let Some(a) = q.as_ref() {
                    q = a.Next;
                    // Encendida.
                    if a.OperStatus.0 == 1 {
                        let (nombre, que_es) = (a.FriendlyName.to_string().unwrap_or_default(), a.Description.to_string().unwrap_or_default());
                        r.push(Puerta { nombre, que_es, tipo: a.IfType, indice: a.Anonymous1.Anonymous.IfIndex });
                    }
                }
                return r;
            },
            111 => {}
            _ => break,
        }
    }
    r
}

/// Todas: primero las de Windows, y luego las encendidas de otros programas.
pub fn todas() -> Vec<Vpn> {
    let mut v = guardadas(None);
    v.extend(puertas().into_iter().filter(Puerta::de_vpn).map(|p| Vpn { nombre: p.nombre, paso: Paso::Dentro, libreta: None }));
    v
}

/// La VPN por la que se sale a Internet, o la de Windows que esté conectada. Una red privada que solo une unos equipos
/// con otros no cuenta. No manda nada por la red.
pub fn en_uso() -> Option<String> {
    thread_local! {
        /// Por dónde se salía, y lo que se vio entonces.
        static ANTES: RefCell<Option<(Instant, u32, Option<String>)>> = const { RefCell::new(None) };
    }
    let mut por = 0;
    // Una dirección cualquiera de fuera: solo se pregunta por dónde se iría.
    if unsafe { GetBestInterface(u32::from_ne_bytes([1, 1, 1, 1]), &mut por) } != 0 {
        por = 0;
    }
    // Mirar las conexiones cuesta más: solo si se sale por otra, y cada tanto por si una no se lleva todo.
    ANTES.with_borrow_mut(|a| match a {
        Some((t, p, r)) if *p == por && t.elapsed().as_secs() < 20 => r.clone(),
        _ => a.insert((Instant::now(), por, mirar_en_uso(por))).2.clone(),
    })
}

fn mirar_en_uso(por: u32) -> Option<String> {
    let v = puertas();
    if v.iter().any(|p| p.tipo == PPP) {
        if let Some(c) = abiertas().iter().find(|c| es_vpn(c) && paso(c.hrasconn) == Paso::Dentro) {
            return Some(texto(&{ c.szEntryName }));
        }
    }
    v.into_iter().find(|p| por != 0 && p.indice == por && p.de_vpn()).map(|p| p.nombre)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fallo {
    /// Hace falta escribir algo, y eso se hace en Windows.
    Pide,
    NoContesta,
    Otro(u32),
}

impl Fallo {
    fn de(n: u32) -> Self {
        match n {
            // Usuario o contraseña, sin guardar o mal; o una ventana que solo puede enseñar Windows.
            691 | 703 | 645 | 646 | 647 | 648 | 649 | 850 | 853 | 854 | 13801..=13806 => Fallo::Pide,
            678 | 718 | 721 | 800 | 806 | 807 | 808 | 809 | 868 | 11001 | 13868 => Fallo::NoContesta,
            n => Fallo::Otro(n),
        }
    }

    pub fn dice(self) -> String {
        match self {
            Fallo::Pide => crate::di("Pide tus datos · clic: abrir en Windows").into(),
            Fallo::NoContesta => crate::di("El servidor no contesta · clic: reintentar").into(),
            Fallo::Otro(n) => crate::frase!("No se ha podido (error {n}) · clic: reintentar"),
        }
    }
}

/// Cuelga y espera a que Windows termine de hacerlo.
fn colgar(h: HRASCONN) {
    unsafe {
        RasHangUpW(h);
        let mut e = RASCONNSTATUSW { dwSize: std::mem::size_of::<RASCONNSTATUSW>() as u32, ..Default::default() };
        for _ in 0..30 {
            if RasGetConnectStatusW(h, &mut e) != 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

impl Vpn {
    /// Si se puede conectar y desconectar desde aquí.
    pub fn de_windows(&self) -> bool {
        self.libreta.is_some()
    }

    /// Entra con lo que Windows tiene guardado. No vuelve hasta que lo consigue o se rinde.
    pub fn conectar(&self) -> Result<(), Fallo> {
        let libro = HSTRING::from(self.libreta.clone().unwrap_or_default().as_path());
        let mut p = RASDIALPARAMSW { dwSize: std::mem::size_of::<RASDIALPARAMSW>() as u32, ..Default::default() };
        let mut n = [0u16; 257];
        n.iter_mut().zip(self.nombre.encode_utf16().take(256)).for_each(|(a, b)| *a = b);
        p.szEntryName = n;
        let mut h = HRASCONN::default();
        let r = unsafe {
            let r = RasGetEntryDialParamsW(&libro, &mut p, &mut Default::default());
            if r != 0 { r } else { RasDialW(None, &libro, &p, 0, None, &mut h) }
        };
        if r == 0 {
            return Ok(());
        }
        // Aunque falle, la conexión a medias queda abierta.
        if !h.is_invalid() {
            colgar(h);
        }
        Err(Fallo::de(r))
    }

    /// También corta un intento a medias.
    pub fn desconectar(&self) {
        let Some(l) = &self.libreta else { return };
        let l = l.to_string_lossy();
        abiertas().iter().filter(|c| es_esta(c, &self.nombre, &l)).for_each(|c| colgar(c.hrasconn));
    }

    #[cfg(test)]
    pub fn de_prueba(nombre: &str, paso: Paso, de_windows: bool) -> Self {
        Vpn { nombre: nombre.into(), paso, libreta: de_windows.then(PathBuf::new) }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_reconocen_las_de_otros_programas() {
        let p = |que_es: &str, nombre: &str, tipo| Puerta { nombre: nombre.into(), que_es: que_es.into(), tipo, indice: 1 }.de_vpn();
        assert!(p("Tailscale Tunnel", "Tailscale", 53) && p("WireGuard Tunnel", "casa", 53) && p("TAP-Windows Adapter V9", "Ethernet 3", 6));
        assert!(!p("Intel(R) Wi-Fi 6 AX201 160MHz", "Wi-Fi", 71) && !p("Realtek PCIe GbE", "Ethernet", 6) && !p("Hyper-V Virtual Ethernet Adapter", "vEthernet (WSL)", 6));
        // Las de Windows se cuentan por otro lado: aquí saldrían dos veces.
        assert!(!p("VPN del trabajo", "VPN del trabajo", PPP));
    }

    #[test]
    fn cada_fallo_dice_que_hacer() {
        assert_eq!([691, 703, 868, 809, 720].map(Fallo::de), [Fallo::Pide, Fallo::Pide, Fallo::NoContesta, Fallo::NoContesta, Fallo::Otro(720)]);
    }

    /// Con una libreta propia, que no toca las VPN del equipo. No llega a conectarse a nada: la dirección no existe.
    #[test]
    #[ignore]
    fn con_una_libreta_de_prueba() {
        let f = PathBuf::from(std::env::var("DONDE").unwrap()).join("prueba.pbk");
        let _ = std::fs::remove_file(&f);
        std::fs::write(&f, "").unwrap();
        let l = HSTRING::from(f.as_path());
        for (n, tipo, aparato) in [("Prueba", RASET_Vpn, "vpn"), ("Ñandú y más", RASET_Vpn, "vpn")] {
            let mut e = RASENTRYW { dwSize: std::mem::size_of::<RASENTRYW>() as u32, dwType: tipo, dwFramingProtocol: RASFP_Ppp, dwfOptions: 0x0100_0000 | 0x10, dwVpnStrategy: 5, ..Default::default() };
            let pon = |a: &mut [u16], t: &str| a.iter_mut().zip(t.encode_utf16()).for_each(|(a, b)| *a = b);
            pon(&mut e.szDeviceType, aparato);
            pon(&mut e.szDeviceName, "WAN Miniport (SSTP)");
            pon(&mut e.szLocalPhoneNumber, "vorz-prueba.invalid");
            assert_eq!(unsafe { RasSetEntryPropertiesW(&l, &HSTRING::from(n), &e, std::mem::size_of::<RASENTRYW>() as u32, None, 0) }, 0, "{n}");
        }
        let v = guardadas(Some(&f.to_string_lossy()));
        assert_eq!(v.iter().map(|v| (v.nombre.as_str(), v.paso)).collect::<Vec<_>>(), [("Prueba", Paso::Fuera), ("Ñandú y más", Paso::Fuera)]);
        let antes = abiertas().len();
        let t = std::time::Instant::now();
        for v in &v {
            let r = v.conectar();
            println!("{} -> {r:?} en {:?}", v.nombre, t.elapsed());
            assert!(r.is_err());
            v.desconectar();
        }
        // No queda nada a medias.
        assert_eq!(abiertas().len(), antes);
        let _ = std::fs::remove_file(&f);
    }

    /// Solo mira, y no dice nombres.
    #[test]
    #[ignore]
    fn en_este_equipo() {
        let t = std::time::Instant::now();
        let v = todas();
        println!("de Windows {}, de otros {}, en {:?}", v.iter().filter(|v| v.de_windows()).count(), v.iter().filter(|v| !v.de_windows()).count(), t.elapsed());
        for _ in 0..3 {
            let t = std::time::Instant::now();
            println!("se sale por una: {}, en {:?}", en_uso().is_some(), t.elapsed());
        }
    }
}
