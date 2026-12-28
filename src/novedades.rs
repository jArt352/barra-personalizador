//! Después de actualizarse, un aviso de Windows cuenta qué ha cambiado. Al pulsarlo se abre la página
//! de la versión. Solo sale una vez.

use crate::datos;
use std::path::PathBuf;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Qué trae esta versión, en una o dos frases (Windows corta a los 255).
const TEXTO: &str = "El clic derecho en un icono ofrece ahora las tareas y los recientes de cada programa, y «Finalizar tarea». Si un programa tiene varias ventanas abiertas, al pulsar su icono se elige cuál.";
const PAGINA: PCWSTR = w!("https://github.com/jArt352/barra-personalizador/releases/latest");
const AVISO: u32 = WM_APP + 1;

fn marca() -> PathBuf {
    datos().join("barra-recien.txt")
}

/// Al instalar encima de otra versión.
pub fn apuntar(antes: Option<String>) {
    if antes.is_some_and(|a| a != env!("CARGO_PKG_VERSION")) {
        let _ = std::fs::write(marca(), env!("CARGO_PKG_VERSION"));
    }
}

fn copiar<const N: usize>(a: &mut [u16; N], t: &str) {
    a.iter_mut().take(N - 1).zip(t.encode_utf16()).for_each(|(a, b)| *a = b);
}

unsafe fn icono(h: HWND) -> NOTIFYICONDATAW {
    let mut d = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: h,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_INFO,
        uCallbackMessage: AVISO,
        dwInfoFlags: NIIF_USER | NIIF_LARGE_ICON,
        ..Default::default()
    };
    copiar(&mut d.szTip, "Barra Personalizador");
    copiar(&mut d.szInfoTitle, concat!("La barra se ha actualizado a la ", env!("CARGO_PKG_VERSION")));
    copiar(&mut d.szInfo, TEXTO);
    if let Ok(m) = GetModuleHandleW(None) {
        let leer = |x, y| LoadImageW(Some(m.into()), PCWSTR(1 as *const u16), IMAGE_ICON, x, y, LR_SHARED).map(|i| HICON(i.0)).unwrap_or_default();
        d.hIcon = leer(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        d.hBalloonIcon = leer(GetSystemMetrics(SM_CXICON), GetSystemMetrics(SM_CYICON));
    }
    d
}

unsafe extern "system" fn atender(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match (m, lp.0 as u32 & 0xFFFF) {
        (AVISO, q) if q == NIN_BALLOONUSERCLICK || q == WM_LBUTTONUP => {
            let _ = ShellExecuteW(None, w!("open"), PAGINA, None, None, SW_SHOWNORMAL);
            PostQuitMessage(0);
            LRESULT(0)
        }
        // Se ha ido solo, o lo han cerrado. Un aviso perdido no debe dejar el icono para siempre.
        (AVISO, NIN_BALLOONTIMEOUT) | (WM_TIMER, _) => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Si se acaba de actualizar, lo cuenta.
pub fn contar() {
    if !crate::instalar::es_la_instalada() || !marca().exists() {
        return;
    }
    std::thread::spawn(|| unsafe {
        // Primero que se vea la barra.
        std::thread::sleep(std::time::Duration::from_secs(4));
        if std::fs::remove_file(marca()).is_err() {
            return;
        }
        let clase = w!("BarraPersonalizadorNovedades");
        let Ok(m) = GetModuleHandleW(None) else { return };
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(atender), hInstance: m.into(), lpszClassName: clase, ..Default::default() });
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, clase, &HSTRING::new(), WS_POPUP, 0, 0, 0, 0, None, None, Some(m.into()), None) else { return };
        let d = icono(h);
        if Shell_NotifyIconW(NIM_ADD, &d).as_bool() {
            SetTimer(Some(h), 1, 60_000, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
            let _ = Shell_NotifyIconW(NIM_DELETE, &d);
        }
        let _ = DestroyWindow(h);
    });
}
