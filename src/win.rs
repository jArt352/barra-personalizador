//! Todo lo que habla directamente con Windows (COM, GDI, Shell, parámetros del sistema).

use image::RgbaImage;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use windows::core::{Interface, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{
    GetFileAttributesW, SetFileAttributesW, FILE_FLAGS_AND_ATTRIBUTES,
};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn iniciar_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

/// Para los hilos sin ventanas: los avisos de Windows les llegan sin tener que atender mensajes.
pub fn iniciar_com_libre() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn h(s: &str) -> HSTRING {
    HSTRING::from(s)
}

fn hp(p: &Path) -> HSTRING {
    HSTRING::from(p.to_string_lossy().as_ref())
}

fn texto(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

// ---------------------------------------------------------------- accesos directos

#[derive(Clone, Debug, Default)]
pub struct InfoAcceso {
    pub destino: String,
    pub argumentos: String,
    pub icono: String,
    #[allow(dead_code)]
    pub indice: i32,
}

pub fn leer_acceso(ruta: &Path) -> Result<InfoAcceso, String> {
    unsafe {
        let sl: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
        let pf: IPersistFile = sl.cast().map_err(|e| e.message())?;
        pf.Load(&hp(ruta), STGM_READ).map_err(|e| e.message())?;
        let mut b = vec![0u16; 2048];
        let _ = sl.GetPath(&mut b, std::ptr::null_mut(), 0);
        let destino = texto(&b);
        let mut a = vec![0u16; 4096];
        let _ = sl.GetArguments(&mut a);
        let mut i = vec![0u16; 2048];
        let mut indice = 0i32;
        let _ = sl.GetIconLocation(&mut i, &mut indice);
        Ok(InfoAcceso {
            destino,
            argumentos: texto(&a),
            icono: texto(&i),
            indice,
        })
    }
}

/// Cambia el icono de un acceso. `None` quita el icono personalizado (vuelve al del programa).
pub fn poner_icono_acceso(ruta: &Path, icono: Option<(&str, i32)>) -> Result<(), String> {
    const EXP_SZ_ICON_SIG: u32 = 0xA000_0007;
    const SLDF_HAS_ICONLOCATION: u32 = 0x40;
    const SLDF_HAS_EXP_ICON_SZ: u32 = 0x4000;
    unsafe {
        let sl: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
        let pf: IPersistFile = sl.cast().map_err(|e| e.message())?;
        pf.Load(&hp(ruta), STGM_READWRITE)
            .map_err(|e| e.message())?;
        let dl: IShellLinkDataList = sl.cast().map_err(|e| e.message())?;
        let _ = sl.SetIconLocation(&h(""), 0);
        let _ = dl.RemoveDataBlock(EXP_SZ_ICON_SIG);
        if let Ok(f) = dl.GetFlags() {
            let _ = dl.SetFlags(f & !(SLDF_HAS_ICONLOCATION | SLDF_HAS_EXP_ICON_SZ));
        }
        if let Some((p, i)) = icono {
            sl.SetIconLocation(&h(p), i).map_err(|e| e.message())?;
        }
        pf.Save(PCWSTR::null(), true).map_err(|e| {
            if e.code().0 as u32 == 0x8007_0005 {
                crate::idioma::t(
                    "Windows no deja cambiarlo sin permisos de administrador.",
                    "Windows needs administrator rights to change this.",
                )
                .to_string()
            } else {
                e.message()
            }
        })?;
    }
    avisar_cambio_ruta(ruta);
    Ok(())
}

// ---------------------------------------------------------------- una sola ventana

/// Devuelve false si ya hay otra ventana del Personalizador abierta (y la trae al frente).
pub fn primera_instancia() -> bool {
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    unsafe {
        // El mutex se queda abierto mientras dure el proceso.
        let m = CreateMutexW(None, true, &h("Local\\PersonalizadorUnico"));
        if m.is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(w) = FindWindowW(None, &h("Personalizador")) {
                let _ = ShowWindow(w, SW_RESTORE);
                let _ = SetForegroundWindow(w);
            }
            return false;
        }
    }
    true
}

// ---------------------------------------------------------------- apps de Microsoft Store

pub fn nombre_item(it: &IShellItem, tipo: SIGDN) -> Option<String> {
    unsafe {
        let p = it.GetDisplayName(tipo).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

/// Apps empaquetadas (Microsoft Store) de la carpeta Aplicaciones: (nombre, AppUserModelID).
pub fn apps_tienda() -> Vec<(String, String)> {
    let mut v = vec![];
    unsafe {
        let Ok(carpeta) =
            SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
        else {
            return v;
        };
        let Ok(lista) = carpeta.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else {
            return v;
        };
        loop {
            let mut items = [None];
            let mut n = 0u32;
            let _ = lista.Next(&mut items, Some(&mut n));
            if n == 0 {
                break;
            }
            let Some(it) = items[0].take() else { break };
            let (Some(nombre), Some(id)) = (
                nombre_item(&it, SIGDN_NORMALDISPLAY),
                nombre_item(&it, SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            if id.contains('!') {
                v.push((nombre, id));
            }
        }
    }
    v
}

/// Identificador de app que declara una ventana. En las de la Tienda es `familia!app`,
/// también cuando están minimizadas.
pub fn app_de_ventana(v: HWND) -> Option<String> {
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    // PKEY_AppUserModel_ID
    let clave = windows::Win32::Foundation::PROPERTYKEY {
        fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 5,
    };
    unsafe {
        let props: IPropertyStore = SHGetPropertyStoreForWindow(v).ok()?;
        let t = props.GetValue(&clave).ok()?.to_string();
        (!t.is_empty()).then_some(t)
    }
}

/// A qué lleva un acceso directo: la ruta del programa o el identificador de la app de la Store.
pub fn destino_acceso(ruta: &str) -> Option<String> {
    unsafe {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let pf: IPersistFile = sl.cast().ok()?;
        pf.Load(&h(ruta), STGM_READ).ok()?;
        let lista = sl.GetIDList().ok()?;
        let item = SHCreateItemFromIDList::<IShellItem>(lista);
        CoTaskMemFree(Some(lista as *const c_void));
        let t = nombre_item(&item.ok()?, SIGDN_DESKTOPABSOLUTEPARSING)?;
        // «::{carpeta Aplicaciones}\\familia!app»
        Some(match t.rsplit('\\').next() {
            Some(u) if t.starts_with("::{") && u.contains('!') => u.to_string(),
            _ => t,
        })
    }
}

/// Crea un acceso directo a una app de la Store con un icono propio.
pub fn crear_acceso_tienda(ruta: &Path, aumid: &str, icono: &str) -> Result<(), String> {
    unsafe {
        let mut pidl: *mut windows::Win32::UI::Shell::Common::ITEMIDLIST = std::ptr::null_mut();
        SHParseDisplayName(
            &h(&format!("shell:AppsFolder\\{aumid}")),
            None,
            &mut pidl,
            0,
            None,
        )
        .map_err(|e| e.message())?;
        let sl: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
        let r = sl.SetIDList(pidl);
        CoTaskMemFree(Some(pidl as *const c_void));
        r.map_err(|e| e.message())?;
        sl.SetIconLocation(&h(icono), 0).map_err(|e| e.message())?;
        if let Some(d) = ruta.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        let pf: IPersistFile = sl.cast().map_err(|e| e.message())?;
        pf.Save(&hp(ruta), true).map_err(|e| e.message())?;
    }
    avisar_cambio_ruta(ruta);
    Ok(())
}

// ---------------------------------------------------------------- imágenes de iconos

/// Icono que muestra el Shell para una ruta o un nombre de análisis ("::{CLSID}").
pub fn icono_shell(nombre: &str, lado: i32) -> Option<RgbaImage> {
    dibujo_shell(nombre, lado, SIIGBF_ICONONLY).map(sin_recuadro)
}

/// Lo que enseña el Explorador: la foto, la primera página… o el icono, si no hay otra cosa.
pub fn miniatura(ruta: &str, lado: i32) -> Option<RgbaImage> {
    dibujo_shell(ruta, lado, SIIGBF_RESIZETOFIT)
}

fn dibujo_shell(nombre: &str, lado: i32, como: SIIGBF) -> Option<RgbaImage> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&h(nombre), None).ok()?;
        let hbm = f
            .GetImage(SIZE { cx: lado, cy: lado }, como)
            .ok()?;
        let img = hbitmap_a_rgba(hbm);
        let _ = DeleteObject(hbm.into());
        img
    }
}

/// Cuando un programa solo trae iconos pequeños, Windows los centra en un recuadro de borde fino: se quita, y queda el
/// icono entero.
fn sin_recuadro(i: RgbaImage) -> RgbaImage {
    const BORDE: u32 = 3;
    let (w, h) = i.dimensions();
    if w != h || w < 32 {
        return i;
    }
    let raya = |x: u32, y: u32| (1..=90).contains(&i.get_pixel(x, y)[3]);
    let vacio = |n: u32| (n..w - n).all(|k| [(k, n), (k, w - 1 - n), (n, k), (w - 1 - n, k)].iter().all(|p| i.get_pixel(p.0, p.1)[3] == 0));
    let entero = (w / 4..w * 3 / 4).all(|k| raya(k, 0) && raya(k, w - 1) && raya(0, k) && raya(w - 1, k));
    if !entero || !vacio(BORDE) {
        return i;
    }
    let dentro = |x: &u32, y: &u32| (BORDE..w - BORDE).contains(x) && (BORDE..w - BORDE).contains(y);
    let margen = i.enumerate_pixels().filter(|(x, y, p)| p[3] > 0 && dentro(x, y)).map(|(x, y, _)| x.min(y).min(w - 1 - x).min(w - 1 - y)).min();
    match margen {
        Some(m) if m > BORDE => image::imageops::crop_imm(&i, m, m, w - 2 * m, w - 2 * m).to_image(),
        _ => i,
    }
}

/// Lo mismo que Win + D.
pub fn ver_escritorio() {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IShellDispatch4, Shell};
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        if let Ok(s) = CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_INPROC_SERVER) {
            let _ = s.ToggleDesktop();
        }
        if com {
            CoUninitialize();
        }
    }
}

#[cfg(test)]
mod pruebas_recuadro {
    use super::*;

    #[test]
    fn se_quita_el_recuadro_de_windows() {
        let con = |recuadro: bool| {
            RgbaImage::from_fn(128, 128, |x, y| {
                let d = x.min(y).min(127 - x).min(127 - y);
                image::Rgba(match d {
                    0 if recuadro => [0, 0, 0, 38],
                    1 if recuadro => [255, 255, 255, 64],
                    40.. => [9, 9, 9, 255],
                    _ => [0; 4],
                })
            })
        };
        assert_eq!(sin_recuadro(con(true)).dimensions(), (48, 48));
        assert_eq!(sin_recuadro(con(false)).dimensions(), (128, 128));
        let lleno = RgbaImage::from_pixel(128, 128, image::Rgba([5, 5, 5, 60]));
        assert_eq!(sin_recuadro(lleno.clone()), lleno);
    }
}

use windows::Win32::Foundation::SIZE;

unsafe fn hbitmap_a_rgba(hbm: HBITMAP) -> Option<RgbaImage> {
    let mut bm = BITMAP::default();
    if GetObjectW(
        hbm.into(),
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bm as *mut _ as *mut c_void),
    ) == 0
    {
        return None;
    }
    let (w, hgt) = (bm.bmWidth, bm.bmHeight.abs());
    if w <= 0 || hgt <= 0 {
        return None;
    }
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -hgt,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut buf = vec![0u8; (w * hgt * 4) as usize];
    let dc = CreateCompatibleDC(None);
    let n = GetDIBits(
        dc,
        hbm,
        0,
        hgt as u32,
        Some(buf.as_mut_ptr() as *mut c_void),
        &mut bi,
        DIB_RGB_COLORS,
    );
    let _ = DeleteDC(dc);
    if n != hgt {
        return None;
    }
    let sin_alfa = buf.chunks_exact(4).all(|p| p[3] == 0);
    for p in buf.chunks_exact_mut(4) {
        let (b, g, r) = (p[0], p[1], p[2]);
        let a = if sin_alfa { 255 } else { p[3] };
        // GetImage entrega el alfa «recto» (no premultiplicado): dividir aquí aclaraba los bordes.
        let des = |c: u8| if a == 0 { 0 } else { c };
        if sin_alfa {
            p.copy_from_slice(&[r, g, b, 255]);
        } else {
            p.copy_from_slice(&[des(r), des(g), des(b), a]);
        }
    }
    RgbaImage::from_raw(w as u32, hgt as u32, buf)
}

/// Dibuja un HICON/HCURSOR sobre fondo negro y blanco y deduce el canal alfa.
/// Funciona con iconos de color y con cursores monocromos.
unsafe fn hicon_a_rgba(icono: HICON, lado: i32) -> Option<RgbaImage> {
    let pintar = |fondo: u8| -> Option<Vec<u8>> {
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: lado,
                biHeight: -lado,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let dc = CreateCompatibleDC(None);
        let mut bits: *mut c_void = std::ptr::null_mut();
        let dib = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let viejo = SelectObject(dc, dib.into());
        let total = (lado * lado * 4) as usize;
        std::ptr::write_bytes(bits as *mut u8, fondo, total);
        let _ = DrawIconEx(dc, 0, 0, icono, lado, lado, 0, None, DI_NORMAL);
        let _ = GdiFlush();
        let datos = std::slice::from_raw_parts(bits as *const u8, total).to_vec();
        SelectObject(dc, viejo);
        let _ = DeleteObject(dib.into());
        let _ = DeleteDC(dc);
        Some(datos)
    };
    let negro = pintar(0)?;
    let blanco = pintar(255)?;
    let mut out = vec![0u8; negro.len()];
    for i in (0..negro.len()).step_by(4) {
        let mut a = 0u32;
        for c in 0..3 {
            a += 255
                - (blanco[i + c] as u32)
                    .saturating_sub(negro[i + c] as u32)
                    .min(255);
        }
        let a = (a / 3).min(255);
        let col = |c: usize| {
            if a == 0 {
                0
            } else {
                ((negro[i + c] as u32 * 255) / a).min(255) as u8
            }
        };
        out[i] = col(2);
        out[i + 1] = col(1);
        out[i + 2] = col(0);
        out[i + 3] = a as u8;
    }
    RgbaImage::from_raw(lado as u32, lado as u32, out)
}

// ---------------------------------------------------------------- cursores

/// Identificadores de los cursores del sistema (IDC_*).
pub fn id_cursor_sistema(rol: &str) -> u16 {
    match rol {
        "Arrow" => 32512,
        "IBeam" => 32513,
        "Wait" => 32514,
        "Crosshair" => 32515,
        "UpArrow" => 32516,
        "SizeNWSE" => 32642,
        "SizeNESW" => 32643,
        "SizeWE" => 32644,
        "SizeNS" => 32645,
        "SizeAll" => 32646,
        "No" => 32648,
        "Hand" => 32649,
        "AppStarting" => 32650,
        "Help" => 32651,
        "NWPen" => 32631,
        "Pin" => 32671,
        "Person" => 32672,
        _ => 32512,
    }
}

/// Imagen y punto activo (en fracción) de un cursor. `archivo` vacío = cursor integrado de Windows.
pub fn imagen_cursor(archivo: &str, rol: &str, lado: i32) -> Option<(RgbaImage, (f32, f32))> {
    unsafe {
        let (hc, propio) = if archivo.trim().is_empty() {
            let id = PCWSTR(id_cursor_sistema(rol) as usize as *const u16);
            let c = LoadImageW(
                None,
                id,
                IMAGE_CURSOR,
                lado,
                lado,
                LR_SHARED | LR_DEFAULTSIZE,
            )
            .ok()?;
            (HICON(c.0), false)
        } else {
            let ruta = expandir(archivo);
            let c = LoadImageW(None, &h(&ruta), IMAGE_CURSOR, lado, lado, LR_LOADFROMFILE).ok()?;
            (HICON(c.0), true)
        };
        let mut info = ICONINFO::default();
        let mut punto = (0.0, 0.0);
        let mut lado_real = lado;
        if GetIconInfo(hc, &mut info).is_ok() {
            if !info.hbmColor.is_invalid() {
                let mut bm = BITMAP::default();
                if GetObjectW(
                    info.hbmColor.into(),
                    std::mem::size_of::<BITMAP>() as i32,
                    Some(&mut bm as *mut _ as *mut c_void),
                ) != 0
                {
                    lado_real = bm.bmWidth.max(1);
                }
                let _ = DeleteObject(info.hbmColor.into());
            } else if !info.hbmMask.is_invalid() {
                let mut bm = BITMAP::default();
                if GetObjectW(
                    info.hbmMask.into(),
                    std::mem::size_of::<BITMAP>() as i32,
                    Some(&mut bm as *mut _ as *mut c_void),
                ) != 0
                {
                    lado_real = bm.bmWidth.max(1);
                }
            }
            if !info.hbmMask.is_invalid() {
                let _ = DeleteObject(info.hbmMask.into());
            }
            punto = (
                info.xHotspot as f32 / lado_real as f32,
                info.yHotspot as f32 / lado_real as f32,
            );
        }
        let img = hicon_a_rgba(hc, lado);
        if propio {
            let _ = DestroyCursor(HCURSOR(hc.0));
        }
        img.map(|i| (i, punto))
    }
}

pub fn recargar_cursores() {
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETCURSORS,
            0,
            None,
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        );
    }
}

// ---------------------------------------------------------------- fondo, color, sonidos

pub fn poner_fondo(ruta: &str) -> Result<(), String> {
    let mut w: Vec<u16> = ruta.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(w.as_mut_ptr() as *mut c_void),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
        .map_err(|e| e.message())
    }
}

pub fn papelera_vacia() -> bool {
    unsafe {
        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            ..Default::default()
        };
        if SHQueryRecycleBinW(PCWSTR::null(), &mut info).is_ok() {
            info.i64NumItems == 0
        } else {
            true
        }
    }
}

// ---------------------------------------------------------------- refresco y utilidades

pub fn avisar_cambio_ruta(ruta: &Path) {
    let w = hp(ruta);
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEITEM,
            SHCNF_PATHW,
            Some(w.as_ptr() as *const c_void),
            None,
        );
    }
}

pub fn avisar_carpeta(ruta: &Path) {
    let w = hp(ruta);
    unsafe {
        SHChangeNotify(
            SHCNE_UPDATEDIR,
            SHCNF_PATHW,
            Some(w.as_ptr() as *const c_void),
            None,
        );
    }
}

/// Pide al Explorador que vuelva a leer todos los iconos.
pub fn refrescar_iconos() {
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
    let sys = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let _ = oculto(&format!("{sys}\\System32\\ie4uinit.exe"), &["-show"]);
}

/// Reinicia el Explorador (barra de tareas incluida) para que tome iconos guardados en caché.
pub fn reiniciar_explorador() {
    let _ = oculto("taskkill.exe", &["/f", "/im", "explorer.exe"]);
    std::thread::sleep(std::time::Duration::from_millis(800));
    let _ = std::process::Command::new("explorer.exe").spawn();
}

fn oculto(exe: &str, args: &[&str]) -> std::io::Result<std::process::ExitStatus> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new(exe)
        .args(args)
        .creation_flags(0x0800_0000)
        .status()
}

pub fn es_administrador() -> bool {
    unsafe { IsUserAnAdmin().as_bool() }
}

pub fn abrir_como_administrador() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    unsafe {
        let r = ShellExecuteW(
            None,
            &h("runas"),
            &hp(&exe),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        r.0 as isize > 32
    }
}

/// Abre una dirección web en el navegador predeterminado.
pub fn abrir_enlace(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err(crate::idioma::t("Enlace no válido.", "Invalid link.").into());
    }
    let r = unsafe { ShellExecuteW(None, &h("open"), &h(url), None, None, SW_SHOWNORMAL) };
    if r.0 as usize > 32 {
        Ok(())
    } else {
        Err(crate::idioma::t(
            "No se pudo abrir el navegador.",
            "Couldn't open the browser.",
        )
        .into())
    }
}

pub fn abrir_en_explorador(ruta: &Path) {
    let _ = std::process::Command::new("explorer.exe").arg(ruta).spawn();
}

/// Abre la carpeta de un archivo con él ya seleccionado.
pub fn mostrar_en_carpeta(ruta: &str) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{ruta}\"")).spawn();
}

/// La ventana de propiedades de un archivo, la misma del Explorador.
pub fn propiedades(ruta: &str) {
    unsafe {
        let _ = SHObjectProperties(None, SHOP_FILEPATH, &h(ruta), PCWSTR::null());
    }
}

pub fn carpeta_conocida(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(PathBuf::from)
    }
}

pub fn atributos(ruta: &Path) -> Option<u32> {
    let a = unsafe { GetFileAttributesW(&hp(ruta)) };
    if a == u32::MAX {
        None
    } else {
        Some(a)
    }
}

pub fn poner_atributos(ruta: &Path, a: u32) -> Result<(), String> {
    unsafe { SetFileAttributesW(&hp(ruta), FILE_FLAGS_AND_ATTRIBUTES(a)).map_err(|e| e.message()) }
}

pub fn expandir(s: &str) -> String {
    let mut out = String::new();
    let mut resto = s;
    while let Some(i) = resto.find('%') {
        out.push_str(&resto[..i]);
        let tras = &resto[i + 1..];
        if let Some(j) = tras.find('%') {
            let nombre = &tras[..j];
            match std::env::var(nombre) {
                Ok(v) if !nombre.is_empty() => out.push_str(&v),
                _ => {
                    out.push('%');
                    out.push_str(nombre);
                    out.push('%');
                }
            }
            resto = &tras[j + 1..];
        } else {
            out.push('%');
            resto = tras;
        }
    }
    out.push_str(resto);
    out
}

#[allow(dead_code)]
pub fn ventana_nula() -> HWND {
    HWND(std::ptr::null_mut())
}
