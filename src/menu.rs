//! Menús de clic derecho con el menú del propio Windows, en oscuro: se colocan sin salirse de
//! la pantalla, se cierran al pulsar fuera y se manejan con el teclado, como los del sistema.

use crate::{corto, tareas, Accion, Borde};
use std::sync::mpsc::{channel, Receiver};
use windows::core::{w, HSTRING, PCSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Nodo {
    Orden(String, Accion),
    /// Lo mismo, con una marca de «elegido».
    Marcada(String, Accion),
    Grupo(String, Vec<Nodo>),
    Raya,
    /// Las tareas y los recientes de un programa (su identificador y su archivo). Se leen al abrir el menú, en
    /// su hilo: la primera vez Windows puede tardar medio segundo.
    DelPrograma(String, String),
}

pub fn orden(t: &str, a: Accion) -> Nodo {
    Nodo::Orden(t.to_string(), a)
}

/// Un menú abierto: cuando se elige algo, `elegida` devuelve la acción.
pub struct Abierto {
    aviso: Receiver<Option<Accion>>,
}

impl Abierto {
    /// None = sigue abierto; Some(None) = cerrado sin elegir.
    pub fn elegida(&mut self) -> Option<Option<Accion>> {
        match self.aviso.try_recv() {
            Ok(a) => Some(a),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Some(None),
            Err(_) => None,
        }
    }
}

enum Fila {
    Orden(HSTRING, usize, bool),
    Grupo(HSTRING, Vec<Fila>),
    Raya,
}

fn preparar(nodos: Vec<Nodo>, acciones: &mut Vec<Accion>) -> Vec<Fila> {
    // «&» subraya la letra siguiente en los menús de Windows.
    let txt = |t: String| HSTRING::from(t.replace('&', "&&"));
    let mut filas = vec![];
    for n in nodos {
        filas.push(match n {
            Nodo::Orden(t, a) => {
                acciones.push(a);
                Fila::Orden(txt(t), acciones.len(), false)
            }
            Nodo::Marcada(t, a) => {
                acciones.push(a);
                Fila::Orden(txt(t), acciones.len(), true)
            }
            Nodo::Grupo(t, v) => Fila::Grupo(txt(t), preparar(v, acciones)),
            Nodo::Raya => Fila::Raya,
            Nodo::DelPrograma(id, exe) => {
                filas.extend(preparar(del_programa(&id, &exe), acciones));
                continue;
            }
        });
    }
    filas
}

fn del_programa(id: &str, exe: &str) -> Vec<Nodo> {
    let l = tareas::listas(id, exe);
    let tarea = |t: tareas::Tarea| Nodo::Orden(corto(&t.titulo, 48), Accion::Tarea(t));
    let grupos: Vec<Nodo> =
        l.grupos.into_iter().map(|(t, v)| Nodo::Grupo(corto(&t, 48), v.into_iter().map(tarea).collect())).collect();
    let tareas: Vec<Nodo> = l.tareas.into_iter().take(10).map(tarea).collect();
    let mut v = vec![];
    for parte in [grupos, tareas] {
        if !parte.is_empty() {
            v.extend(parte);
            v.push(Nodo::Raya);
        }
    }
    v
}

/// Menús oscuros o claros, como la barra (la misma llamada que usan el Explorador y el Bloc de notas).
unsafe fn oscuro() {
    let Ok(m) = LoadLibraryW(w!("uxtheme.dll")) else { return };
    if let Some(f) = GetProcAddress(m, PCSTR(135 as *const u8)) {
        let modo: extern "system" fn(i32) -> i32 = std::mem::transmute(f);
        modo(if crate::tema::claro() { 3 } else { 2 });
    }
    if let Some(f) = GetProcAddress(m, PCSTR(136 as *const u8)) {
        let refrescar: extern "system" fn() = std::mem::transmute(f);
        refrescar();
    }
}

/// Windows solo cierra el menú al pulsar fuera si su dueña tiene el foco, y a veces no se lo da.
/// Esto lo comprueba por su cuenta mientras está abierto: clic fuera, Escape o cambio de ventana.
unsafe extern "system" fn vigilar(h: HWND, _m: u32, _id: usize, _t: u32) {
    let pulsada = |k: VIRTUAL_KEY| GetAsyncKeyState(k.0 as i32) != 0;
    let clic = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(pulsada).contains(&true);
    let fuera = clic && {
        let mut p = Default::default();
        let _ = GetCursorPos(&mut p);
        let mut clase = [0u16; 16];
        let n = GetClassNameW(WindowFromPoint(p), &mut clase) as usize;
        String::from_utf16_lossy(&clase[..n]) != "#32768" // la clase de los menús
    };
    let delante = GetForegroundWindow();
    let otra = !delante.is_invalid() && delante != h && GetWindowLongPtrW(h, GWLP_USERDATA) != delante.0 as isize;
    if fuera || pulsada(VK_ESCAPE) || otra {
        let _ = EndMenu();
    }
}

unsafe fn montar(filas: &[Fila]) -> Option<HMENU> {
    let m = CreatePopupMenu().ok()?;
    for f in filas {
        let _ = match f {
            Fila::Orden(t, id, marca) => {
                let b = MF_STRING | if *marca { MF_CHECKED } else { MF_UNCHECKED };
                AppendMenuW(m, b, *id, t)
            }
            Fila::Grupo(t, v) => match montar(v) {
                Some(sub) => AppendMenuW(m, MF_POPUP, sub.0 as usize, t),
                None => Ok(()),
            },
            Fila::Raya => AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null()),
        };
    }
    Some(m)
}

/// Abre el menú junto a la barra (`franja` en píxeles), a la altura del cursor.
pub fn abrir(nodos: Vec<Nodo>, borde: Borde, franja: (i32, i32, i32, i32), ctx: eframe::egui::Context) -> Abierto {
    let (tx, aviso) = channel();
    let mut p = Default::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    std::thread::spawn(move || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut acciones = vec![];
        let filas = preparar(nodos, &mut acciones);
        if com {
            CoUninitialize();
        }
        oscuro();
        let previa = GetForegroundWindow();
        let mut n = 0;
        // El menú necesita una ventana dueña con el foco para cerrarse al pulsar fuera.
        let duena = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            w!("STATIC"),
            w!(""),
            WS_POPUP,
            // En la pantalla de la barra: el menú toma su escala.
            p.x,
            p.y,
            0,
            0,
            None,
            None,
            None,
            None,
        );
        if let (Ok(h), Some(m)) = (duena, montar(&filas)) {
            let _ = SetForegroundWindow(h);
            SetWindowLongPtrW(h, GWLP_USERDATA, GetForegroundWindow().0 as isize);
            for k in [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_ESCAPE] {
                GetAsyncKeyState(k.0 as i32); // lo pulsado antes de abrirlo no cuenta
            }
            SetTimer(Some(h), 1, 30, Some(vigilar));
            let (x, y, lado) = match borde {
                Borde::Izquierda => (franja.2, p.y, TPM_LEFTALIGN | TPM_VCENTERALIGN),
                Borde::Derecha => (franja.0, p.y, TPM_RIGHTALIGN | TPM_VCENTERALIGN),
                Borde::Arriba => (p.x, franja.3, TPM_CENTERALIGN | TPM_TOPALIGN),
                Borde::Abajo => (p.x, franja.1, TPM_CENTERALIGN | TPM_BOTTOMALIGN),
            };
            let f = lado | TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
            n = TrackPopupMenuEx(m, f.0, x, y, h, None).0 as usize;
            let _ = PostMessageW(Some(h), WM_NULL, WPARAM(0), LPARAM(0));
            // Con Escape, el foco vuelve a la ventana en la que se estaba.
            if n == 0 && GetForegroundWindow() == h && previa != HWND::default() {
                let _ = SetForegroundWindow(previa);
            }
            let _ = KillTimer(Some(h), 1);
            let _ = DestroyMenu(m);
            let _ = DestroyWindow(h);
        }
        let _ = tx.send((n > 0).then(|| acciones.swap_remove(n - 1)));
        ctx.request_repaint();
    });
    Abierto { aviso }
}
