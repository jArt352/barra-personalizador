//! Los aparatos Bluetooth emparejados. Se miran solo con su página abierta.
//!
//! Windows solo deja conectar desde un programa los de sonido, pidiéndoselo a su controlador. Los demás (ratones,
//! teclados, mandos) se conectan solos al usarlos.

use std::collections::HashSet;
use windows::core::{Interface, GUID, HSTRING};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind};
use windows_collections::IIterable;
use windows::Foundation::{IPropertyValue, PropertyType};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::{eAll, IDeviceTopology, IMMDevice, IMMDeviceEnumerator, IPart, MMDeviceEnumerator, DEVICE_STATE, DEVICE_STATEMASK_ALL};
use windows::Win32::Media::KernelStreaming::{IKsControl, KSIDENTIFIER, KSIDENTIFIER_0, KSIDENTIFIER_0_0};
use windows::Win32::System::Com::StructuredStorage::PropVariantToGUID;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, STGM_READ};

#[derive(Clone, Debug, PartialEq)]
pub struct Aparato {
    pub nombre: String,
    pub conectado: bool,
    /// Se le puede pedir que se conecte o se desconecte.
    pub de_sonido: bool,
    /// El que comparten todas las partes de un mismo aparato.
    cual: GUID,
}

/// Los dos tipos de Bluetooth: un aparato puede estar en ambos.
const PROTOCOLOS: [&str; 2] = ["{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}", "{bb7bb05e-5972-42b5-94fc-76eaa7084d49}"];
const CUAL: &str = "System.Devices.Aep.ContainerId";
const CONECTADO: &str = "System.Devices.Aep.IsConnected";
const EMPAREJADO: &str = "System.Devices.Aep.IsPaired";
const CONTENEDOR: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c), pid: 2 };
const SONIDO_BT: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);

fn valor(d: &DeviceInformation, clave: &str) -> Option<IPropertyValue> {
    d.Properties().ok()?.Lookup(&HSTRING::from(clave)).ok()?.cast().ok()
}

fn cierto(d: &DeviceInformation, clave: &str) -> bool {
    valor(d, clave).is_some_and(|v| v.Type() == Ok(PropertyType::Boolean) && v.GetBoolean() == Ok(true))
}

fn de_protocolo(p: &str) -> windows::core::Result<Vec<Aparato>> {
    // Sin decirle que no pregunte por radio, Windows tarda medio minuto.
    let que = format!("System.Devices.Aep.ProtocolId:=\"{p}\" AND (System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True OR System.Devices.Aep.Bluetooth.IssueInquiry:=System.StructuredQueryType.Boolean#False)");
    let claves: Vec<HSTRING> = [CUAL, CONECTADO, EMPAREJADO].map(HSTRING::from).into();
    let hay = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(
        &HSTRING::from(que),
        &IIterable::from(claves),
        DeviceInformationKind::AssociationEndpoint,
    )?
    .get()?;
    Ok(hay
        .into_iter()
        .filter(|d| cierto(d, EMPAREJADO))
        .map(|d| Aparato {
            nombre: d.Name().map(|n| n.to_string()).unwrap_or_default(),
            conectado: cierto(&d, CONECTADO),
            de_sonido: false,
            cual: valor(&d, CUAL).and_then(|v| v.GetGuid().ok()).unwrap_or_default(),
        })
        .collect())
}

/// Cada altavoz o micrófono, también los que no están conectados, con el aparato al que pertenece.
fn de_sonido() -> Option<Vec<(IMMDevice, GUID)>> {
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let v = e.EnumAudioEndpoints(eAll, DEVICE_STATE(DEVICE_STATEMASK_ALL)).ok()?;
        let uno = |i: u32| {
            let d = v.Item(i).ok()?;
            let c = PropVariantToGUID(&d.OpenPropertyStore(STGM_READ).ok()?.GetValue(&CONTENEDOR).ok()?).ok()?;
            Some((d, c))
        };
        Some((0..v.GetCount().ok()?).filter_map(uno).collect())
    }
}

/// Primero los conectados. `None` si Windows no contesta.
pub fn aparatos() -> Option<Vec<Aparato>> {
    let v: Vec<_> = PROTOCOLOS.iter().map(|p| de_protocolo(p)).collect();
    if v.iter().all(|r| r.is_err()) {
        return None;
    }
    let suenan: HashSet<GUID> = de_sonido().unwrap_or_default().into_iter().map(|x| x.1).collect();
    Some(juntar(v.into_iter().flatten().flatten().collect(), &suenan))
}

/// Un aparato una vez, aunque esté en los dos tipos de Bluetooth.
fn juntar(todos: Vec<Aparato>, suenan: &HashSet<GUID>) -> Vec<Aparato> {
    let mut v: Vec<Aparato> = vec![];
    for mut a in todos.into_iter().filter(|a| !a.nombre.is_empty()) {
        a.de_sonido = a.cual != GUID::zeroed() && suenan.contains(&a.cual);
        match v.iter_mut().find(|b| if a.cual == GUID::zeroed() { b.nombre == a.nombre } else { b.cual == a.cual }) {
            Some(b) => b.conectado |= a.conectado,
            None => v.push(a),
        }
    }
    v.sort_by_key(|a| (!a.conectado, a.nombre.to_lowercase()));
    v
}

impl Aparato {
    /// Pide que se conecte o se desconecte. Tarda unos segundos en notarse.
    pub fn conectar(&self, si: bool) -> bool {
        let mut bien = false;
        for (d, _) in de_sonido().unwrap_or_default().iter().filter(|x| x.1 == self.cual) {
            bien |= pedir(d, si).is_ok();
        }
        bien
    }
}

/// El controlador está al otro lado del conector del altavoz.
fn pedir(d: &IMMDevice, si: bool) -> windows::core::Result<()> {
    unsafe {
        let t: IDeviceTopology = d.Activate(CLSCTX_ALL, None)?;
        let parte: IPart = t.GetConnector(0)?.GetConnectedTo()?.cast()?;
        let id = parte.GetTopologyObject()?.GetDeviceId()?;
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let c = e.GetDevice(id);
        windows::Win32::System::Com::CoTaskMemFree(Some(id.0 as *const _));
        let c: IKsControl = c?.Activate(CLSCTX_ALL, None)?;
        // 0 es conectar y 1, desconectar; se piden leyéndolos (el último 1).
        let q = KSIDENTIFIER { Anonymous: KSIDENTIFIER_0 { Anonymous: KSIDENTIFIER_0_0 { Set: SONIDO_BT, Id: u32::from(!si), Flags: 1 } } };
        let mut n = 0;
        c.KsProperty(&q, std::mem::size_of::<KSIDENTIFIER>() as u32, std::ptr::null_mut(), 0, &mut n)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_aparato_sale_una_vez() {
        let a = |nombre: &str, conectado, cual| Aparato { nombre: nombre.into(), conectado, de_sonido: false, cual: GUID::from_u128(cual) };
        let v = juntar(vec![a("Ratón", false, 1), a("Cascos", false, 2), a("LE Cascos", true, 2), a("", true, 3), a("Mando", false, 0), a("Mando", false, 0)], &[GUID::from_u128(2)].into());
        assert_eq!(v.iter().map(|x| (x.nombre.as_str(), x.conectado, x.de_sonido)).collect::<Vec<_>>(), [("Cascos", true, true), ("Mando", false, false), ("Ratón", false, false)]);
    }

    /// Solo lee.
    #[test]
    #[ignore]
    fn los_de_este_equipo() {
        crate::win::iniciar_com_libre();
        let t = std::time::Instant::now();
        let v = aparatos().unwrap();
        println!("{} en {:?}: {:?}", v.len(), t.elapsed(), v.iter().map(|a| (a.conectado, a.de_sonido, a.cual == GUID::zeroed())).collect::<Vec<_>>());
    }
}
