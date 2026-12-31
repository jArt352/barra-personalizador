//! Los cuadros de Windows para elegir una carpeta o un archivo.

use std::path::PathBuf;
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileSaveDialog, IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NODEREFERENCELINKS,
    FOS_OVERWRITEPROMPT, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};

pub enum Que {
    /// Empezando en esta.
    Carpeta(PathBuf),
    Abrir,
    Cualquiera,
    Imagen,
    Video,
    Letra,
    Plantilla,
    Complemento,
    /// Con este nombre propuesto.
    Guardar(String),
}

/// Espera a que se elija; hay que llamarla en un hilo aparte. `ventana`: la que queda detrás, sin poder tocarse.
pub fn elegir(que: Que, ventana: isize) -> Option<PathBuf> {
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let r = preguntar(que, ventana);
        if com {
            CoUninitialize();
        }
        r.ok()
    }
}

unsafe fn preguntar(que: Que, ventana: isize) -> windows::core::Result<PathBuf> {
    let d: IFileDialog = match que {
        Que::Guardar(_) => CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_ALL)?.cast()?,
        _ => CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_ALL)?.cast()?,
    };
    let tema = matches!(&que, Que::Plantilla) || matches!(&que, Que::Guardar(n) if n.ends_with(crate::compartir::EXTENSION));
    let ajeno = matches!(&que, Que::Complemento) || matches!(&que, Que::Guardar(n) if n.ends_with(crate::widgets::ajeno::EXTENSION));
    let (nombre, tipo) = if ajeno { (crate::di("Complemento de Personalizador"), crate::widgets::ajeno::EXTENSION) } else if tema { (crate::di("Plantilla de Personalizador"), crate::compartir::EXTENSION) } else { (crate::di("Configuración de Personalizador"), "json") };
    let (nombre, ext, tipo) = (HSTRING::from(nombre), HSTRING::from(tipo), HSTRING::from(format!("*.{tipo}")));
    let tipos = [COMDLG_FILTERSPEC { pszName: PCWSTR(nombre.as_ptr()), pszSpec: PCWSTR(tipo.as_ptr()) }];
    let antes = d.GetOptions()? | FOS_FORCEFILESYSTEM;
    match &que {
        Que::Carpeta(de) => {
            d.SetOptions(antes | FOS_PICKFOLDERS)?;
            if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(de.as_path()), None) {
                let _ = d.SetFolder(&i);
            }
        }
        Que::Abrir | Que::Plantilla | Que::Complemento => {
            d.SetOptions(antes | FOS_FILEMUSTEXIST)?;
            d.SetFileTypes(&tipos)?;
        }
        Que::Cualquiera => d.SetOptions(antes | FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS)?,
        Que::Imagen => {
            d.SetOptions(antes | FOS_FILEMUSTEXIST)?;
            let (nombre, tipo) = (HSTRING::from("Imágenes"), HSTRING::from("*.png;*.apng;*.gif;*.webp;*.jpg;*.jpeg;*.ico;*.bmp"));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(nombre.as_ptr()), pszSpec: PCWSTR(tipo.as_ptr()) }])?;
        }
        Que::Video => {
            d.SetOptions(antes | FOS_FILEMUSTEXIST)?;
            let (nombre, tipo) = (HSTRING::from("Vídeos y GIF"), HSTRING::from("*.gif;*.mp4;*.m4v;*.mov;*.wmv;*.mkv;*.webm"));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(nombre.as_ptr()), pszSpec: PCWSTR(tipo.as_ptr()) }])?;
        }
        Que::Letra => {
            d.SetOptions(antes | FOS_FILEMUSTEXIST)?;
            let (nombre, tipo) = (HSTRING::from("Letras"), HSTRING::from("*.ttf;*.otf"));
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(nombre.as_ptr()), pszSpec: PCWSTR(tipo.as_ptr()) }])?;
        }
        Que::Guardar(n) => {
            d.SetOptions(antes | FOS_OVERWRITEPROMPT)?;
            d.SetFileTypes(&tipos)?;
            d.SetDefaultExtension(&ext)?;
            d.SetFileName(&HSTRING::from(n.as_str()))?;
        }
    }
    d.Show(Some(HWND(ventana as *mut _)))?;
    let p = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
    let t = p.to_string();
    CoTaskMemFree(Some(p.0 as *const _));
    Ok(PathBuf::from(t?))
}
