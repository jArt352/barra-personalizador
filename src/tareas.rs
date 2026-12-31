//! Lo que cada programa ofrece en su menú de la barra de Windows: sus tareas («Nueva ventana de incógnito»)
//! y lo abierto hace poco. Solo se lee al pedir el menú; si Windows tiene apagados los recientes, no salen.

use crate::win;
use std::path::PathBuf;
use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, PROPERTYKEY};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;

#[derive(Clone, Debug, Default)]
pub struct Tarea {
    pub titulo: String,
    pub ruta: String,
    pub argumentos: String,
    pub carpeta: String,
}

#[derive(Debug, Default)]
pub struct Lista {
    /// Con su título: «Recientes», «Más visitados»…
    pub grupos: Vec<(String, Vec<Tarea>)>,
    pub tareas: Vec<Tarea>,
}

const POR_GRUPO: usize = 8;
/// El identificador de los accesos directos, tal como se guarda en un archivo.
const CLSID_ACCESO: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46];

/// Con qué nombre guarda Windows las listas de un programa: el CRC-64 de su identificador.
fn archivo_de(id: &str) -> String {
    let mut c = u64::MAX;
    for b in id.to_uppercase().encode_utf16().flat_map(|u| u.to_le_bytes()) {
        c ^= b as u64;
        for _ in 0..8 {
            c = (c >> 1) ^ if c & 1 == 1 { 0x92C6_4265_D321_39A4 } else { 0 };
        }
    }
    format!("{c:x}")
}

fn propiedad(p: &IPropertyStore, fmtid: u128, pid: u32) -> Option<String> {
    let t = unsafe { p.GetValue(&PROPERTYKEY { fmtid: GUID::from_u128(fmtid), pid }) }.ok()?.to_string();
    (!t.is_empty()).then_some(t)
}

/// El identificador de un programa: el que declara su ventana, el de su acceso directo o, si no hay, su ruta.
pub fn identificador(ventana: Option<HWND>, acceso: &str, destino: &str, exe: &str) -> String {
    if let Some(t) = ventana.and_then(win::app_de_ventana) {
        return t;
    }
    if let Some(id) = [acceso, destino].into_iter().filter_map(|r| r.rsplit('\\').next()).find(|id| id.contains('!')) {
        return id.to_string();
    }
    if acceso.to_lowercase().ends_with(".lnk") {
        let id = unsafe {
            CoCreateInstance::<_, IShellLinkW>(&ShellLink, None, CLSCTX_INPROC_SERVER).ok().and_then(|sl| {
                sl.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(acceso), STGM_READ).ok()?;
                propiedad(&sl.cast().ok()?, 0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3, 5)
            })
        };
        if let Some(id) = id {
            return id;
        }
    }
    if exe.to_lowercase().ends_with("\\explorer.exe") {
        return "Microsoft.Windows.Explorer".into();
    }
    // Windows guarda las rutas con el código de la carpeta conocida en la que están.
    for id in [&FOLDERID_ProgramFilesX64, &FOLDERID_ProgramFilesX86, &FOLDERID_System, &FOLDERID_Windows] {
        let Some(c) = win::carpeta_conocida(id) else { continue };
        let c = c.to_string_lossy().to_lowercase();
        if let Some(resto) = exe.to_lowercase().strip_prefix(&c).filter(|r| r.starts_with('\\')) {
            return format!("{{{id:?}}}{resto}");
        }
    }
    exe.to_string()
}

/// «@C:\…\algo.dll,-123» es un texto guardado dentro de un archivo.
fn traducir(t: String) -> String {
    if !t.starts_with('@') {
        return t;
    }
    let mut b = [0u16; 512];
    match unsafe { SHLoadIndirectString(&HSTRING::from(&t), &mut b, None) } {
        Ok(()) => String::from_utf16_lossy(&b).split('\0').next().unwrap_or_default().to_string(),
        Err(_) => String::new(),
    }
}

fn de_acceso(sl: &IShellLinkW) -> Option<Tarea> {
    let leer = |f: &dyn Fn(&mut [u16]) -> windows::core::Result<()>| {
        let mut b = vec![0u16; 4096];
        let _ = f(&mut b);
        String::from_utf16_lossy(&b).split('\0').next().unwrap_or_default().to_string()
    };
    unsafe {
        let ruta = leer(&|b| sl.GetPath(b, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32));
        let titulo = sl
            .cast::<IPropertyStore>()
            .ok()
            .and_then(|p| propiedad(&p, 0xf29f85e0_4ff9_1068_ab91_08002b27b3d9, 2))
            .map(traducir)
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| traducir(leer(&|b| sl.GetDescription(b))));
        // Las rayas de separación no llevan título, y lo que no es un programa no se sabría abrir.
        (!ruta.is_empty() && !titulo.trim().is_empty()).then(|| Tarea {
            titulo,
            ruta: win::expandir(&ruta),
            argumentos: leer(&|b| sl.GetArguments(b)),
            carpeta: win::expandir(&leer(&|b| sl.GetWorkingDirectory(b))),
        })
    }
}

/// Lo que hay en un archivo «.customDestinations-ms»: grupos propios, tareas y si pide también los recientes.
fn propias(datos: &[u8]) -> Option<(Lista, bool)> {
    let n4 = |p: usize| Some(u32::from_le_bytes(datos.get(p..p + 4)?.try_into().ok()?));
    let mut l = Lista::default();
    let mut recientes = false;
    let flujo = unsafe { SHCreateMemStream(Some(datos)) }?;
    let grupos = n4(4)?;
    let mut p = 12;
    for _ in 0..grupos.min(32) {
        let tipo = n4(p)?;
        p += 4;
        let mut nombre = String::new();
        match tipo {
            0 => {
                let n = u16::from_le_bytes(datos.get(p..p + 2)?.try_into().ok()?) as usize;
                let b = datos.get(p + 2..p + 2 + n * 2)?;
                let u: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                nombre = traducir(String::from_utf16_lossy(&u));
                p += 2 + n * 2;
            }
            1 => {
                recientes = true;
                p += 8; // cuál de las dos listas y la marca del final
                continue;
            }
            2 => {}
            _ => break,
        }
        let cuantas = n4(p)?;
        p += 4;
        let mut v = vec![];
        for _ in 0..cuantas.min(200) {
            // Lo que no es un acceso directo no dice dónde acaba: hasta aquí se lee.
            let suyo = datos.get(p..p + 16)? == CLSID_ACCESO;
            if !suyo {
                break;
            }
            unsafe {
                flujo.Seek(p as i64 + 16, STREAM_SEEK_SET, None).ok()?;
                let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
                sl.cast::<IPersistStream>().ok()?.Load(&flujo).ok()?;
                let mut fin = 0u64;
                flujo.Seek(0, STREAM_SEEK_CUR, Some(&mut fin)).ok()?;
                p = fin as usize;
                v.extend(de_acceso(&sl));
            }
        }
        if tipo == 2 {
            l.tareas = v;
        } else if !v.is_empty() {
            v.truncate(POR_GRUPO);
            l.grupos.push((nombre, v));
        }
        p += 4; // la marca del final
    }
    Some((l, recientes))
}

fn recientes(id: &str, exe: &str) -> Vec<Tarea> {
    let mut v = vec![];
    unsafe {
        let Ok(d) = CoCreateInstance::<_, IApplicationDocumentLists>(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)
        else {
            return v;
        };
        if d.SetAppID(&HSTRING::from(id)).is_err() {
            return v;
        }
        let cual = if id == "Microsoft.Windows.Explorer" { ADLT_FREQUENT } else { ADLT_RECENT };
        let Ok(l) = d.GetList::<IObjectArray>(cual, POR_GRUPO as u32) else { return v };
        for i in 0..l.GetCount().unwrap_or(0) {
            if let Ok(sl) = l.GetAt::<IShellLinkW>(i) {
                v.extend(de_acceso(&sl));
            } else if let Ok(it) = l.GetAt::<IShellItem>(i) {
                let (Some(titulo), Some(doc)) =
                    (win::nombre_item(&it, SIGDN_NORMALDISPLAY), win::nombre_item(&it, SIGDN_FILESYSPATH))
                else {
                    continue;
                };
                // Con el mismo programa que lo abrió; las apps de la Tienda no se llaman así.
                let directo = exe.is_empty() || exe.contains("\\windowsapps\\") || !exe.ends_with(".exe");
                v.push(if directo {
                    Tarea { titulo, ruta: doc, argumentos: String::new(), carpeta: String::new() }
                } else {
                    Tarea { titulo, ruta: exe.to_string(), argumentos: format!("\"{doc}\""), carpeta: String::new() }
                });
            }
        }
    }
    v
}

pub fn listas(id: &str, exe: &str) -> Lista {
    let datos = win::carpeta_conocida(&FOLDERID_Recent)
        .map(|c: PathBuf| c.join("CustomDestinations").join(archivo_de(id) + ".customDestinations-ms"))
        .and_then(|a| std::fs::read(a).ok());
    let (mut l, pide) = datos.as_deref().and_then(propias).unwrap_or((Lista::default(), true));
    if pide || (l.grupos.is_empty() && l.tareas.is_empty()) {
        let v = recientes(id, exe);
        if !v.is_empty() {
            let t = if id == "Microsoft.Windows.Explorer" { crate::di("Carpetas frecuentes") } else { crate::di("Recientes") };
            l.grupos.insert(0, (t.into(), v));
        }
    }
    l
}

pub fn ejecutar(t: &Tarea, verbo: PCWSTR) {
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    unsafe {
        ShellExecuteW(
            None,
            verbo,
            &HSTRING::from(&t.ruta),
            &HSTRING::from(&t.argumentos),
            &HSTRING::from(&t.carpeta),
            SW_SHOWNORMAL,
        );
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_nombre_del_archivo() {
        assert_eq!(archivo_de("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a");
        assert_eq!(archivo_de("chrome"), "5d696d521de238c3");
    }

    #[test]
    fn un_archivo_roto_no_rompe_nada() {
        win::iniciar_com();
        assert!(propias(&[]).is_none());
        assert!(propias(&[2, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255, 1]).is_none());
        let mut d = vec![2, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0];
        d.extend(CLSID_ACCESO);
        d.extend([7; 40]);
        assert!(propias(&d).is_none());
    }

    /// Para mirarlo en este equipo: `cargo test ver_listas -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn ver_listas() {
        win::iniciar_com();
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let n = recientes("Microsoft.Windows.Explorer", "c:\\windows\\explorer.exe").len();
            println!("explorador {n} {:?}", t.elapsed());
        }
        for w in crate::ventanas_abiertas() {
            let t = std::time::Instant::now();
            let id = identificador(Some(HWND(w.id as *mut _)), "", "", &w.exe);
            let l = listas(&id, &w.exe);
            println!("{} [{}] {:?}", w.exe.rsplit('\\').next().unwrap_or(""), id, t.elapsed());
            println!("   grupos {:?}", l.grupos.iter().map(|(n, v)| (n, v.len(), v.iter().filter(|t| !t.ruta.is_empty()).count())).collect::<Vec<_>>());
            println!("   tareas {:?}", l.tareas.iter().map(|t| (&t.titulo, &t.argumentos)).collect::<Vec<_>>());
        }
    }
}
