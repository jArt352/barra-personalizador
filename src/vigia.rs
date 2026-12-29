//! Lo que enseña la barra se mira aquí, aparte, y a ella solo se la despierta cuando algo cambia:
//! redibujarla «por si acaso» era casi todo lo que gastaba.

use crate::{ambiente, archivo_ajustes, barra_de_windows, bandeja_de_windows, iconos, modo, programas, sistema, ventanas_abiertas, win, Ventana, PUESTOS};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::RECT;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetSystemMetrics, GetWindowRect, SM_CXSCREEN, SM_CYSCREEN};

/// Milisegundos desde la última vez que se tocó el ratón o el teclado.
pub fn sin_tocar() -> u32 {
    let mut u = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    unsafe { if GetLastInputInfo(&mut u).as_bool() { GetTickCount().wrapping_sub(u.dwTime) } else { 0 } }
}

/// Lo barato de mirar: si cambia, hay algo que redibujar o recolocar.
#[derive(PartialEq, Clone, Copy)]
struct Huella {
    frente: isize,
    bandeja: isize,
    pantalla: (i32, i32),
    sitio: (i32, i32, i32, i32),
    minuto: u16,
}

#[derive(Default)]
struct Comun {
    visto: Mutex<(Vec<Ventana>, sistema::Estado)>,
    /// Sube cada vez que `visto` cambia.
    vez: AtomicU64,
    /// Se quiere el volumen, la red… ahora mismo.
    ya: AtomicBool,
    barra: AtomicIsize,
}

pub struct Vigia {
    comun: Arc<Comun>,
    hilo: std::thread::Thread,
    tomado: u64,
}

impl Vigia {
    pub fn nuevo(avisar: impl Fn() + Send + 'static) -> Self {
        // Lo primero que se ve ya sale completo, también los botones de los programas flotantes.
        for (i, p) in programas::TODOS.iter().enumerate() {
            PUESTOS[i].store(p.activo(), Ordering::Relaxed);
        }
        let comun = Arc::new(Comun { visto: Mutex::new((ventanas_abiertas(), sistema::leer())), vez: AtomicU64::new(1), ..Default::default() });
        let c = comun.clone();
        let hilo = std::thread::spawn(move || {
            win::iniciar_com();
            bucle(&c, avisar)
        });
        Vigia { comun, hilo: hilo.thread().clone(), tomado: 0 }
    }

    /// Lo último que se ha visto, si es nuevo.
    pub fn tomar(&mut self) -> Option<(Vec<Ventana>, sistema::Estado)> {
        let v = self.comun.vez.load(Ordering::Acquire);
        if v == self.tomado {
            return None;
        }
        self.tomado = v;
        self.comun.visto.lock().ok().map(|g| g.clone())
    }

    pub fn ya(&self) {
        self.comun.ya.store(true, Ordering::Relaxed);
        self.hilo.unpark();
    }

    /// Cuál es la ventana de la barra: si alguien la mueve, hay que recolocarla.
    pub fn barra(&self, h: isize) {
        self.comun.barra.store(h, Ordering::Relaxed);
    }
}

/// Las mismas ventanas, aunque estén en otro orden o hayan cambiado de título.
fn mismas(a: &[Ventana], b: &[Ventana]) -> bool {
    a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| x.id == y.id && x.exe == y.exe && x.app == y.app))
}

fn fecha(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn bucle(c: &Comun, avisar: impl Fn()) {
    let huella = || unsafe {
        let mut r = RECT::default();
        let _ = GetWindowRect(crate::hwnd(c.barra.load(Ordering::Relaxed)), &mut r);
        Huella {
            frente: GetForegroundWindow().0 as isize,
            bandeja: bandeja_de_windows(),
            pantalla: (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)),
            sitio: (r.left, r.top, r.right, r.bottom),
            minuto: GetLocalTime().wMinute,
        }
    };
    let archivos = || (fecha(&archivo_ajustes()), iconos::marca());
    let mut antes = huella();
    let mut antes_archivos = archivos();
    let mut luz = (ambiente::luz(), ambiente::presencia());
    let mut puestos = [0, 1].map(|i| PUESTOS[i].load(Ordering::Relaxed));
    let (mut escaneo, mut estado, mut flotantes) = (Instant::now(), Instant::now(), Instant::now() - Duration::from_secs(10));
    // Cuántas veces seguidas ha faltado cada programa flotante, y si llegó a verse.
    let mut faltan = [(0u32, false); 2];
    // Cuándo se miró si la barra de Windows sigue sin reservar sitio, y cada cuánto se mira.
    let mut hueco = (Instant::now(), Duration::from_secs(1));
    loop {
        // Sin nadie delante, o con un juego o un vídeo a toda pantalla, no hay prisa.
        let ocioso = sin_tocar() > 5_000;
        let completa = ambiente::pantalla_completa();
        std::thread::park_timeout(Duration::from_millis(if completa { 500 } else if ocioso { 250 } else { 120 }));
        // Explorer puede volver a enseñar su barra en cualquier momento.
        barra_de_windows(false);
        if hueco.0.elapsed() > hueco.1 {
            // Si Windows insiste en quitarlo, cada vez se espera más.
            let bien = modo::mantener_autoocultada();
            hueco = (Instant::now(), if bien { Duration::from_secs(1) } else { (hueco.1 * 2).min(Duration::from_secs(60)) });
        }
        let mut cambia = false;

        let ahora = huella();
        let otra = ahora.frente != antes.frente;
        if ahora != antes {
            antes = ahora;
            cambia = true;
        }
        let l = (ambiente::luz(), ambiente::presencia());
        if (l.0 - luz.0).abs() + (l.1 - luz.1).abs() > 0.01 {
            luz = l;
            cambia = true;
        }

        if otra || escaneo.elapsed().as_millis() > if ocioso || completa { 1500 } else { 480 } {
            escaneo = Instant::now();
            let v = ventanas_abiertas();
            if let Ok(mut g) = c.visto.lock() {
                cambia |= !mismas(&v, &g.0);
                g.0 = v;
            }
            c.vez.fetch_add(1, Ordering::Release);
            let a = archivos();
            if a != antes_archivos {
                antes_archivos = a;
                cambia = true;
            }
        }

        if c.ya.swap(false, Ordering::Relaxed) || estado.elapsed().as_millis() > if ocioso || completa { 5000 } else { 1500 } {
            estado = Instant::now();
            let e = sistema::leer();
            if let Ok(mut g) = c.visto.lock() {
                cambia |= g.1 != e;
                g.1 = e;
            }
            c.vez.fetch_add(1, Ordering::Release);
        }

        if flotantes.elapsed().as_millis() > 2000 {
            flotantes = Instant::now();
            for (i, p) in programas::TODOS.iter().enumerate() {
                let si = p.activo();
                PUESTOS[i].store(si, Ordering::Relaxed);
                cambia |= std::mem::replace(&mut puestos[i], si) != si;
                // Si se cerró sin querer, vuelve.
                let (n, visto) = &mut faltan[i];
                *n = if p.se_ha_caido(visto) && !crate::suelta() { *n + 1 } else { 0 };
                if *n >= 4 {
                    *n = 0;
                    p.reabrir();
                }
            }
        }
        if cambia {
            avisar();
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn otro_orden_u_otro_titulo_no_redibujan() {
        let v = |id, titulo: &str| Ventana { id, titulo: titulo.into(), exe: format!("{id}.exe"), app: String::new() };
        let a = [v(1, "uno"), v(2, "dos")];
        assert!(mismas(&a, &[v(2, "dos (3)"), v(1, "uno")]));
        assert!(!mismas(&a, &[v(1, "uno")]));
        assert!(!mismas(&a, &[v(1, "uno"), v(3, "dos")]));
    }

    /// Lo que cuesta cada mirada.
    #[test]
    #[ignore]
    fn cuanto_cuesta() {
        win::iniciar_com();
        let mide = |n: &str, f: &dyn Fn()| {
            f();
            let t = Instant::now();
            (0..50).for_each(|_| f());
            println!("{n}: {:?}", t.elapsed() / 50);
        };
        mide("ventanas", &|| drop(ventanas_abiertas()));
        mide("sistema", &|| drop(sistema::leer()));
        mide("flotantes", &|| programas::TODOS.iter().for_each(|p| { p.se_ha_caido(&mut false); }));
        mide("bandeja", &|| { bandeja_de_windows(); });
        mide("archivos", &|| { (fecha(&archivo_ajustes()), iconos::marca()); });
    }
}
