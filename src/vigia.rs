//! Lo que enseña la barra se mira aquí, aparte, y a ella solo se la despierta cuando algo cambia:
//! redibujarla «por si acaso» era casi todo lo que gastaba.

use crate::widgets::es_escritorio;
use crate::{ambiente, archivo, atajos, archivo_ajustes, barra_de_windows, bandeja_de_windows, iconos, modo, otras, programas, sistema, ventanas_abiertas, win, Ventana, PUESTOS};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::Foundation::RECT;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongW, GetWindowRect, IsHungAppWindow, IsIconic, SetWindowPos, GWL_EXSTYLE, HWND_NOTOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOOWNERZORDER, SWP_NOSIZE, WS_EX_TOPMOST,
};

/// Milisegundos desde la última vez que se tocó el ratón o el teclado.
pub fn sin_tocar() -> u32 {
    let mut u = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    unsafe { if GetLastInputInfo(&mut u).as_bool() { GetTickCount().wrapping_sub(u.dwTime) } else { 0 } }
}

/// Bloq Mayús está puesto.
pub fn mayusculas() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CAPITAL};
    unsafe { GetKeyState(VK_CAPITAL.0 as i32) & 1 != 0 }
}

/// Lo barato de mirar: si cambia, hay algo que redibujar o recolocar.
#[derive(PartialEq, Clone, Copy)]
struct Huella {
    frente: isize,
    bandeja: isize,
    pantalla: crate::pantallas::Marco,
    sitio: (i32, i32, i32, i32),
    /// Y el segundo, si el reloj los lleva.
    hora: (u16, u16),
    escritorio: (usize, usize),
    /// Maximizada o no: de eso depende el marco de la pantalla.
    llena: bool,
    mayusculas: bool,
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
        let hilo = std::thread::Builder::new().name("vigia".into()).spawn(move || {
            win::iniciar_com();
            bucle(&c, avisar)
        });
        let hilo = hilo.expect("sin hilos no hay barra");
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
    a.len() == b.len() && a.iter().all(|x| b.iter().any(|y| x.id == y.id && x.monitor == y.monitor && x.exe == y.exe && x.app == y.app))
}

/// Las que Windows deja «siempre encima» sin que nadie lo pida: al volver del escritorio, si un programa tiene además una
/// ventana oculta de esas, pone la normal justo detrás y se le pega la marca. Luego tapa a las demás aunque se cambie a otra.
#[derive(Default)]
struct Pegadas(HashMap<isize, (bool, Option<Instant>)>);

impl Pegadas {
    /// De cada ventana, si está siempre encima y si está minimizada. Devuelve las que han vuelto con la marca sin tenerla antes.
    fn paso(&mut self, ahora: &[(isize, bool, bool)], ya: Instant) -> Vec<isize> {
        // Windows puede tardar un poco en colocarla después de volver.
        const MARGEN: Duration = Duration::from_secs(4);
        let mut quitar = vec![];
        let nuevas = ahora.iter().map(|&(id, encima, abajo)| {
            // Si no la tenía, y cuándo se la vio minimizada por última vez.
            let (antes, bajo) = self.0.get(&id).copied().unwrap_or((encima, None));
            let bajo = if abajo { Some(ya) } else { bajo.filter(|b| ya.duration_since(*b) < MARGEN) };
            let pegada = encima && !abajo && !antes && bajo.is_some();
            if pegada {
                quitar.push(id);
            }
            // Mientras está abajo no se apunta: aún puede estar volviendo.
            (id, (if abajo { antes } else { encima && !pegada }, bajo))
        });
        self.0 = nuevas.collect();
        quitar
    }

    fn mirar(&mut self, v: &[Ventana]) {
        // Con el escritorio delante, aún pueden estar bajando: cuentan como minimizadas.
        let escritorio = es_escritorio(unsafe { GetForegroundWindow() });
        let como = |w: &Ventana| unsafe {
            let h = crate::hwnd(w.id);
            (w.id, GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0, escritorio || IsIconic(h).as_bool())
        };
        let mut quitar = self.paso(&v.iter().map(como).collect::<Vec<_>>(), Instant::now());
        if quitar.is_empty() {
            return;
        }
        // La que se está usando, la primera; las demás, detrás de ella y en el orden que tenían.
        let frente = unsafe { GetForegroundWindow().0 as isize };
        quitar.sort_by_key(|id| *id != frente);
        let mut tras = HWND_NOTOPMOST;
        for h in quitar.into_iter().map(crate::hwnd) {
            unsafe {
                // Una que no responde haría esperar aquí.
                if !IsHungAppWindow(h).as_bool() && SetWindowPos(h, Some(tras), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER).is_ok() {
                    tras = h;
                }
            }
        }
    }
}

fn fecha(p: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

fn bucle(c: &Comun, avisar: impl Fn()) {
    let huella = || unsafe {
        crate::pantallas::actualizar();
        let mut r = RECT::default();
        let _ = GetWindowRect(crate::hwnd(c.barra.load(Ordering::Relaxed)), &mut r);
        Huella {
            frente: GetForegroundWindow().0 as isize,
            bandeja: bandeja_de_windows(),
            pantalla: crate::pantallas::mia(),
            sitio: (r.left, r.top, r.right, r.bottom),
            hora: { let t = GetLocalTime(); (t.wMinute, if crate::med::segundos() { t.wSecond } else { 0 }) },
            escritorio: sistema::escritorios(),
            mayusculas: mayusculas(),
            llena: crate::llena_la_pantalla(crate::pantallas::mia()),
        }
    };
    let archivos = || (fecha(&archivo_ajustes()), fecha(&archivo()), fecha(&atajos::archivo()), iconos::marca());
    let mut antes = huella();
    let (mut niveles, mut mirados, mut borde) = (sistema::niveles(), Instant::now(), 0);
    let mut enchufado = sistema::enchufado();
    let mut antes_archivos = archivos();
    let mut luz = (ambiente::luz(), ambiente::presencia());
    let mut puestos = [0, 1].map(|i| PUESTOS[i].load(Ordering::Relaxed));
    let mut cima = 0;
    let mut pegadas = Pegadas::default();
    let (mut escaneo, mut estado, mut flotantes) = (Instant::now(), Instant::now(), Instant::now() - Duration::from_secs(10));
    // Cuántas veces seguidas ha faltado cada programa flotante, y si llegó a verse.
    let mut faltan = [(0u32, false); 2];
    // Cuándo se miró si la barra de Windows sigue sin reservar sitio, y cada cuánto se mira.
    let mut hueco = (Instant::now(), Duration::from_secs(1));
    loop {
        // Sin nadie delante, o con un juego o un vídeo a toda pantalla, no hay prisa.
        let ocioso = sin_tocar() > 5_000;
        // Hace rato que no hay nadie. Lo que gasta no es mirar, sino despertar al procesador: se le despierta la mitad.
        let solo = sin_tocar() > 30_000;
        let completa = ambiente::pantalla_completa();
        std::thread::park_timeout(Duration::from_millis(if completa || solo { 500 } else if ocioso { 250 } else { 120 }));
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
        if ahora.escritorio != antes.escritorio {
            c.ya.store(true, Ordering::Relaxed);
        }
        // El cargador se nota al momento, también en el icono.
        let e = sistema::enchufado();
        if let (Some(antes), Some(e)) = (enchufado, e) {
            if antes.0 != e.0 {
                c.ya.store(true, Ordering::Relaxed);
                if !completa && !otras::soy() {
                    crate::animaciones::al_enchufar(e.0, e.1);
                }
            }
        }
        enchufado = e;
        if !completa {
            // Cambiados desde el teclado o el ratón, al momento; si nadie los toca, solo puede ser otro programa.
            if sin_tocar() < 1500 || mirados.elapsed().as_millis() > 900 {
                mirados = Instant::now();
                let n = sistema::niveles();
                if n != niveles {
                    niveles = n;
                    c.ya.store(true, Ordering::Relaxed);
                }
            }
            cambia |= crate::lateral::en_el_borde(&mut borde) | crate::cima::en_lo_alto(&mut cima);
        }
        if ahora != antes {
            antes = ahora;
            cambia = true;
        }
        let l = (ambiente::luz(), ambiente::presencia());
        if (l.0 - luz.0).abs() + (l.1 - luz.1).abs() > ambiente::SE_NOTA {
            luz = l;
            cambia = true;
        }

        if otra || escaneo.elapsed().as_millis() > if solo { 3000 } else if ocioso || completa { 1500 } else { 480 } {
            escaneo = Instant::now();
            cambia |= crate::gasto::mirar();
            let v = ventanas_abiertas();
            if !otras::soy() {
                pegadas.mirar(&v);
            }
            if let Ok(mut g) = c.visto.lock() {
                let titulo = |v: &[Ventana]| v.iter().find(|w| w.id == ahora.frente).map(|w| w.titulo.clone());
                cambia |= !mismas(&v, &g.0) || crate::ver_titulo() && titulo(&v) != titulo(&g.0);
                g.0 = v;
            }
            c.vez.fetch_add(1, Ordering::Release);
            if otras::soy() && !otras::sigo() && !modo::SALIR.swap(true, Ordering::Relaxed) {
                cambia = true;
            }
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

        if flotantes.elapsed().as_millis() > if solo { 6000 } else { 2000 } {
            flotantes = Instant::now();
            for (i, p) in programas::TODOS.iter().enumerate() {
                let si = p.activo();
                PUESTOS[i].store(si, Ordering::Relaxed);
                cambia |= std::mem::replace(&mut puestos[i], si) != si;
                // Si se cerró sin querer, vuelve.
                let (n, visto) = &mut faltan[i];
                *n = if !otras::soy() && p.se_ha_caido(visto) && !crate::suelta() { *n + 1 } else { 0 };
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
        let v = |id, titulo: &str| Ventana { id, titulo: titulo.into(), exe: format!("{id}.exe"), ..Default::default() };
        let a = [v(1, "uno"), v(2, "dos")];
        assert!(mismas(&a, &[v(2, "dos (3)"), v(1, "uno")]));
        assert!(!mismas(&a, &[v(1, "uno")]));
        assert!(!mismas(&a, &[v(1, "uno"), v(3, "dos")]));
    }

    #[test]
    fn lo_recordado_de_una_ventana_caduca() {
        let s = |v, l| crate::sirve(Duration::from_secs(v), Duration::from_secs(l));
        // Recién abierta se pregunta siempre; luego, cada poco.
        assert!(!s(0, 0) && !s(4, 1) && s(5, 1) && s(100, 4) && !s(100, 5));
    }

    #[test]
    fn solo_pierde_la_marca_quien_vuelve_con_ella() {
        let t = Instant::now();
        let s = |n: u64| t + Duration::from_millis(n * 500);
        let mut p = Pegadas::default();
        // La 1 no la tenía; la 2 sí, desde siempre; a la 3 se la ponen estando a la vista; la 4 aparece con ella.
        assert!(p.paso(&[(1, false, false), (2, true, false), (3, false, false)], s(0)).is_empty());
        assert!(p.paso(&[(1, false, true), (2, true, true), (3, false, false)], s(1)).is_empty());
        assert_eq!(p.paso(&[(1, true, false), (2, true, false), (3, true, false), (4, true, false)], s(2)), [1]);
        assert!(p.paso(&[(1, false, false), (2, true, false), (3, true, false), (4, true, false)], s(3)).is_empty());
        // Se la pegan un poco después de volver, o antes de que se note que ha vuelto.
        assert!(p.paso(&[(1, false, true)], s(20)).is_empty());
        assert!(p.paso(&[(1, false, false)], s(21)).is_empty());
        assert_eq!(p.paso(&[(1, true, false)], s(24)), [1]);
        assert!(p.paso(&[(1, true, true)], s(40)).is_empty());
        assert_eq!(p.paso(&[(1, true, false)], s(41)), [1]);
        // Mucho después, es cosa de quien la usa.
        assert!(p.paso(&[(1, false, false)], s(42)).is_empty());
        assert!(p.paso(&[(1, true, false)], s(60)).is_empty());
        assert!(p.paso(&[(1, true, true)], s(61)).is_empty());
        assert!(p.paso(&[(1, true, false)], s(62)).is_empty());
    }

    /// Lo que cuesta cada mirada.
    #[test]
    #[ignore]
    fn cuanto_cuesta() {
        #[link(name = "kernel32")]
        extern "system" {
            fn QueryThreadCycleTime(hilo: isize, ciclos: *mut u64) -> i32;
            fn GetCurrentThread() -> isize;
        }
        win::iniciar_com();
        let mide = |n: &str, f: &dyn Fn()| {
            f();
            let ciclos = || unsafe {
                let mut c = 0u64;
                QueryThreadCycleTime(GetCurrentThread(), &mut c);
                c
            };
            let (t, c) = (Instant::now(), ciclos());
            (0..50).for_each(|_| f());
            print!("{n}: {:?}, {} mil ciclos", t.elapsed() / 50, (ciclos() - c) / 50_000);
            // Con pausas, como en la barra: el procesador ha bajado el ritmo y olvidado lo anterior.
            let frio: u64 = (0..12).map(|_| {
                std::thread::sleep(Duration::from_millis(60));
                let c = ciclos();
                f();
                ciclos() - c
            }).sum();
            println!("; en frio, {} mil", frio / 12_000);
        };
        mide("nada", &|| ());
        mide("esperar", &|| std::thread::park_timeout(Duration::from_millis(1)));
        mide("sin tocar", &|| { sin_tocar(); });
        mide("autoocultada", &|| { modo::estado_de_windows(); });
        mide("lateral y cima", &|| { crate::lateral::en_el_borde(&mut 0); crate::cima::en_lo_alto(&mut 0); });
        mide("pantallas", &|| crate::pantallas::actualizar());
        mide("llena", &|| { crate::llena_la_pantalla(crate::pantallas::mia()); });
        mide("enchufado", &|| { sistema::enchufado(); });
        mide("brillo", &|| { sistema::pantalla_brillo(None); });
        mide("gasto", &|| { crate::gasto::mirar(); });
        mide("mayusculas", &|| { mayusculas(); });
        mide("buscar la barra de Windows", &|| unsafe {
            use windows::core::{w, PCWSTR};
            for c in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
                let mut antes = None;
                while let Ok(h) = windows::Win32::UI::WindowsAndMessaging::FindWindowExW(None, antes, c, PCWSTR::null()) {
                    antes = Some(h);
                }
            }
        });
        mide("ventanas", &|| drop(ventanas_abiertas()));
        std::thread::sleep(Duration::from_secs(5));
        ventanas_abiertas();
        mide("ventanas, ya conocidas", &|| drop(ventanas_abiertas()));
        mide("escritorios", &|| { sistema::escritorios(); });
        mide("niveles", &|| { sistema::niveles(); });
        mide("sistema", &|| drop(sistema::leer()));
        mide("flotantes", &|| programas::TODOS.iter().for_each(|p| { p.se_ha_caido(&mut false); }));
        mide("bandeja", &|| { bandeja_de_windows(); });
        mide("archivos", &|| { (fecha(&archivo_ajustes()), iconos::marca()); });
    }
}
