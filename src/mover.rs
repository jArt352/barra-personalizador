//! Pasar una ventana a otra pantalla: con el tamaño que le toca por la escala de cada una, en el mismo sitio
//! relativo, y maximizada, acoplada, a pantalla completa o minimizada si ya lo estaba.

use crate::pantallas::{self, Marco, Pantalla};
use crate::{hwnd, menu, Accion};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Una pantalla: entera, lo que dejan libre las barras y sus píxeles por punto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zona {
    pub marco: Marco,
    pub libre: Marco,
    pub escala: f32,
}

fn zona((_, marco, libre): &(String, Marco, Marco)) -> Zona {
    Zona { marco: *marco, libre: *libre, escala: pantallas::escala(*marco).unwrap_or(1.0) }
}

/// Lo que se ofrece para las ventanas que están en `ahora` (la clave de su pantalla, o nada si están en varias).
pub fn menu(hay: &[Pantalla], ahora: Option<&str>, ids: &[isize]) -> Option<menu::Nodo> {
    if hay.len() < 2 || ids.is_empty() {
        return None;
    }
    let mut v: Vec<(String, &str)> = hay.iter().zip(pantallas::nombres(hay)).filter(|(p, _)| ahora != Some(&p.clave)).map(|(p, n)| (n.to_lowercase(), p.clave.as_str())).collect();
    let a = |c: &str| Accion::APantalla(ids.to_vec(), c.into());
    let que = if ids.len() == 1 { crate::di("Pasar") } else { crate::di("Pasar todas") };
    Some(if v.len() == 1 {
        let (n, c) = v.remove(0);
        menu::orden(&crate::frase!("{que} a la pantalla {n}"), a(c))
    } else {
        menu::Nodo::Grupo(crate::frase!("{que} a otra pantalla"), v.iter().map(|(n, c)| menu::orden(&format!("{}{}", n[..1].to_uppercase(), &n[1..]), a(c))).collect())
    })
}

/// La pantalla en la que están todas, si es la misma.
pub fn donde_estan(ids: &[isize]) -> Option<String> {
    let m = pantallas::de_ventana(hwnd(*ids.first()?));
    if ids.iter().any(|i| pantallas::de_ventana(hwnd(*i)) != m) {
        return None;
    }
    pantallas::clave_de(m)
}

/// Las pasa en otro hilo: un programa ocupado no debe parar la barra. Si es una sola, queda delante.
pub fn pasar(ids: Vec<isize>, clave: String) {
    let _ = std::thread::Builder::new().name("mover".into()).spawn(move || {
        let hay = pantallas::con_libre();
        // Si la han desconectado entre tanto, no se mueve nada.
        let Some(a) = hay.iter().find(|p| p.0 == clave).map(zona) else { return };
        let una = ids.len() == 1;
        for id in ids {
            let Some(de) = pantallas::clave_de(pantallas::de_ventana(hwnd(id))).and_then(|c| hay.iter().find(|p| p.0 == c)).map(zona) else { continue };
            if de != a && llevar(hwnd(id), de, a, una) && una {
                crate::traer(id);
            }
        }
    });
}

fn tam(r: Marco) -> (i32, i32) {
    (r.2 - r.0, r.3 - r.1)
}

/// Con el tamaño dado, a la misma distancia relativa de los bordes y sin salirse.
fn colocar(r: Marco, (w, h): (i32, i32), de: Marco, a: Marco) -> Marco {
    let eje = |p: i32, mide: i32, (d0, d1): (i32, i32), nuevo: i32, (a0, a1): (i32, i32)| {
        let (sobra, queda) = ((d1 - d0 - mide) as f32, (a1 - a0 - nuevo).max(0) as f32);
        let t = if sobra > 0.0 { ((p - d0) as f32 / sobra).clamp(0.0, 1.0) } else { 0.5 };
        a0 + (t * queda).round() as i32
    };
    let (rw, rh) = tam(r);
    let (x, y) = (eje(r.0, rw, (de.0, de.2), w, (a.0, a.2)), eje(r.1, rh, (de.1, de.3), h, (a.1, a.3)));
    (x, y, x + w, y + h)
}

/// El tamaño que le toca en la otra: por la escala, y sin pasarse de lo que hay libre.
fn a_escala(r: Marco, de: Zona, a: Zona) -> (i32, i32) {
    let (k, (w, h), (mw, mh)) = (a.escala / de.escala, tam(r), tam(a.libre));
    (((w as f32 * k).round() as i32).min(mw), ((h as f32 * k).round() as i32).min(mh))
}

/// La misma parte de la pantalla: media, un cuarto…
fn misma_parte(r: Marco, de: Marco, a: Marco) -> Marco {
    let p = |v: i32, d0: i32, d1: i32, a0: i32, a1: i32| a0 + ((v - d0) as f32 / (d1 - d0).max(1) as f32 * (a1 - a0) as f32).round() as i32;
    (p(r.0, de.0, de.2, a.0, a.2), p(r.1, de.1, de.3, a.1, a.3), p(r.2, de.0, de.2, a.0, a.2), p(r.3, de.1, de.3, a.1, a.3))
}

fn marco(r: RECT) -> Marco {
    (r.left, r.top, r.right, r.bottom)
}

fn rect(h: HWND) -> Option<Marco> {
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r).ok()? };
    Some(marco(r))
}

/// Lo que mide de más por cada lado sin que se vea: Windows deja ahí el borde para agarrarla.
fn bordes(h: HWND) -> Marco {
    let mut v = RECT::default();
    let bien = unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut v as *mut _ as *mut _, std::mem::size_of::<RECT>() as u32).is_ok() };
    match rect(h) {
        Some(r) if bien && v.right > v.left => (r.0 - v.left, r.1 - v.top, r.2 - v.right, r.3 - v.bottom),
        _ => (0, 0, 0, 0),
    }
}

fn sumar(r: Marco, b: Marco, s: i32) -> Marco {
    (r.0 + s * b.0, r.1 + s * b.1, r.2 + s * b.2, r.3 + s * b.3)
}

/// Windows guarda el sitio de una ventana sin contar lo que ocupan las barras arriba y a la izquierda.
fn guardado(r: Marco, z: Zona, s: i32) -> Marco {
    let (x, y) = (s * (z.libre.0 - z.marco.0), s * (z.libre.1 - z.marco.1));
    (r.0 + x, r.1 + y, r.2 + x, r.3 + y)
}

fn poner(h: HWND, r: Marco, crece: bool) -> bool {
    let sin = if crece { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOSIZE };
    unsafe { SetWindowPos(h, None, r.0, r.1, r.2 - r.0, r.3 - r.1, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS | sin).is_ok() }
}

/// Dice si Windows ha dejado moverla: a un programa abierto como administrador, no.
pub fn llevar(h: HWND, de: Zona, a: Zona, ensenar: bool) -> bool {
    unsafe {
        let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        // La que no responde se quedaría a medias.
        if IsHungAppWindow(h).as_bool() || GetWindowPlacement(h, &mut p).is_err() {
            return false;
        }
        let crece = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 != 0;
        let minima = IsIconic(h).as_bool();
        let maxima = IsZoomed(h).as_bool() || minima && p.flags.contains(WPF_RESTORETOMAXIMIZED);
        let normal = guardado(marco(p.rcNormalPosition), de, 1);
        if minima || maxima {
            let n = guardado(colocar(normal, a_escala(normal, de, a), de.libre, a.libre), a, -1);
            p.rcNormalPosition = RECT { left: n.0, top: n.1, right: n.2, bottom: n.3 };
            p.flags = WPF_ASYNCWINDOWPLACEMENT;
            if minima && !ensenar {
                p.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
                if maxima {
                    p.flags |= WPF_RESTORETOMAXIMIZED;
                }
                return SetWindowPlacement(h, &p).is_ok();
            }
            // Una maximizada no cambia de pantalla sin dejar de estarlo.
            p.showCmd = SW_SHOWNOACTIVATE.0 as u32;
            if SetWindowPlacement(h, &p).is_err() {
                return false;
            }
            if maxima {
                let _ = ShowWindowAsync(h, SW_MAXIMIZE);
            }
            return true;
        }
        let Some(r) = rect(h) else { return false };
        // A pantalla completa: un vídeo o un juego en ventana sin marco.
        let entera = r.0 <= de.marco.0 && r.1 <= de.marco.1 && r.2 >= de.marco.2 && r.3 >= de.marco.3;
        let acoplada = crece && r != normal;
        let destino = |r: Marco| {
            if entera {
                a.marco
            } else if acoplada {
                misma_parte(sumar(r, bordes(h), -1), de.libre, a.libre)
            } else {
                colocar(r, if crece { a_escala(r, de, a) } else { tam(r) }, de.libre, a.libre)
            }
        };
        let quiero = destino(r);
        let con_bordes = |q: Marco| if acoplada && !entera { sumar(q, bordes(h), 1) } else { q };
        if !poner(h, con_bordes(quiero), crece || entera) {
            return false;
        }
        // Con otra escala el programa se cambia él mismo de tamaño al llegar: se le deja, y se repasa.
        if de.escala != a.escala {
            std::thread::sleep(Duration::from_millis(250));
            let Some(ya) = rect(h) else { return true };
            let q = if crece || entera { con_bordes(quiero) } else { colocar(r, tam(ya), de.libre, a.libre) };
            // Si entre tanto la han cogido con el ratón, es suya.
            if ya != q && GetAsyncKeyState(0x01) >= 0 {
                poner(h, q, crece || entera);
            }
        }
        true
    }
}

use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

#[cfg(test)]
mod pruebas {
    use super::*;

    fn z(marco: Marco, abajo: i32, escala: f32) -> Zona {
        Zona { marco, libre: (marco.0, marco.1, marco.2, marco.3 - abajo), escala }
    }

    fn p(clave: &str, marco: Marco) -> Pantalla {
        Pantalla { clave: clave.into(), marco }
    }

    #[test]
    fn cabe_y_guarda_su_sitio() {
        let (de, a) = (z((0, 0, 1920, 1080), 56, 1.25), z((1920, -200, 3286, 568), 40, 1.0));
        // Arrimada a un lado, sigue arrimada; en medio, en medio.
        for r in [(0, 0, 1000, 700), (920, 324, 1920, 1024), (460, 162, 1460, 862)] {
            let t = a_escala(r, de, a);
            assert_eq!(t, (800, 560));
            let n = colocar(r, t, de.libre, a.libre);
            assert!(n.0 >= a.libre.0 && n.1 >= a.libre.1 && n.2 <= a.libre.2 && n.3 <= a.libre.3, "{n:?}");
            assert_eq!((r.0 == 0, r.2 == 1920, r.0 == 460), (n.0 == 1920, n.2 == 3286, n.0 == 2203));
        }
        // Más grande que la otra pantalla: se achica. Medio fuera: entra.
        let r = (-300, 900, 1700, 1900);
        let n = colocar(r, a_escala(r, de, a), de.libre, a.libre);
        assert_eq!(n, (1920, -200, 3286, 528));
    }

    #[test]
    fn la_mitad_sigue_siendo_la_mitad() {
        let (de, a) = (z((0, 0, 1920, 1080), 56, 1.25), z((-2560, 0, 0, 1440), 0, 1.0));
        assert_eq!(misma_parte((960, 0, 1920, 1024), de.libre, a.libre), (-1280, 0, 0, 1440));
        assert_eq!(misma_parte((0, 512, 960, 1024), de.libre, a.libre), (-2560, 720, -1280, 1440));
    }

    #[test]
    fn se_ofrece_solo_si_hay_a_donde() {
        let hay = [p("", (0, 0, 1920, 1080)), p("a", (1920, 0, 3840, 1080)), p("b", (-1920, 0, 0, 1080))];
        let ver = |n: Option<menu::Nodo>| match n {
            Some(menu::Nodo::Orden(t, Accion::APantalla(v, c))) => format!("{t} [{c}] {}", v.len()),
            Some(menu::Nodo::Grupo(t, v)) => format!("{t}: {}", v.iter().map(|n| if let menu::Nodo::Orden(t, _) = n { t.as_str() } else { "?" }).collect::<Vec<_>>().join(", ")),
            _ => "nada".into(),
        };
        assert_eq!(ver(menu(&hay[..1], Some(""), &[1])), "nada");
        assert_eq!(ver(menu(&hay, Some(""), &[])), "nada");
        assert_eq!(ver(menu(&hay[..2], Some(""), &[1])), "Pasar a la pantalla de la derecha [a] 1");
        assert_eq!(ver(menu(&hay[..2], Some("a"), &[1, 2])), "Pasar todas a la pantalla principal [] 2");
        assert_eq!(ver(menu(&hay, Some("a"), &[1])), "Pasar a otra pantalla: Principal, De la izquierda");
        // Repartidas en las dos: se puede elegir cualquiera.
        assert_eq!(ver(menu(&hay[..2], None, &[1, 2])), "Pasar todas a otra pantalla: Principal, De la derecha");
    }

    unsafe extern "system" fn suyo(h: HWND, m: u32, w: windows::Win32::Foundation::WPARAM, l: windows::Win32::Foundation::LPARAM) -> windows::Win32::Foundation::LRESULT {
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    fn atender(ms: u64) {
        let t = std::time::Instant::now();
        while t.elapsed() < Duration::from_millis(ms) {
            let mut g = MSG::default();
            while unsafe { PeekMessageW(&mut g, None, 0, 0, PM_REMOVE).as_bool() } {
                unsafe { DispatchMessageW(&g) };
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn ventana() -> HWND {
        use windows::core::w;
        unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(suyo), lpszClassName: w!("PruebaMover"), ..Default::default() });
            let h = CreateWindowExW(WS_EX_NOACTIVATE, w!("PruebaMover"), w!("Prueba de mover"), WS_OVERLAPPEDWINDOW, 100, 100, 500, 400, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            atender(400);
            h
        }
    }

    /// Entre las pantallas conectadas, como lo hace la barra.
    #[test]
    #[ignore]
    fn mover_entre_pantallas() {
        let hay = pantallas::con_libre();
        println!("{:?}", hay.iter().map(zona).collect::<Vec<_>>());
        assert!(hay.len() > 1);
        let h = ventana();
        let id = h.0 as isize;
        let aqui = || donde_estan(&[id]).unwrap();
        for maxima in [false, true] {
            if maxima {
                let _ = unsafe { ShowWindow(h, SW_MAXIMIZE) };
                atender(500);
            }
            let (antes, casa) = (rect(h).unwrap(), aqui());
            for p in hay.iter().filter(|p| p.0 != casa) {
                pasar(vec![id], p.0.clone());
                atender(900);
                println!("maximizada {maxima}: {antes:?} -> {:?}", rect(h).unwrap());
                assert!(aqui() == p.0 && unsafe { IsZoomed(h).as_bool() } == maxima);
                pasar(vec![id], casa.clone());
                atender(900);
                let v = rect(h).unwrap();
                assert!(aqui() == casa && (v.0 - antes.0).abs() <= 2 && (v.3 - antes.3).abs() <= 2, "{v:?}");
            }
        }
        let _ = unsafe { DestroyWindow(h) };
    }

    /// Con una ventana propia y las dos mitades de la pantalla como si fueran dos.
    #[test]
    #[ignore]
    fn mover_una_ventana() {
        let m = pantallas::mia();
        let l = pantallas::libre().unwrap();
        let medio = (m.0 + m.2) / 2;
        let k = pantallas::escala(m).unwrap();
        let de = Zona { marco: (m.0, m.1, medio, m.3), libre: (l.0, l.1, medio, l.3), escala: k };
        let a = Zona { marco: (medio, m.1, m.2, m.3), libre: (medio, l.1, l.2, l.3), escala: k };
        let en = |h: HWND, de: Zona, a: Zona, ver: bool| {
            let i = h.0 as isize;
            let t = std::thread::spawn(move || llevar(hwnd(i), de, a, ver));
            atender(700);
            assert!(t.join().unwrap());
        };
        unsafe {
            let h = ventana();
            // Suelta, ida y vuelta.
            let r = rect(h).unwrap();
            en(h, de, a, true);
            let n = rect(h).unwrap();
            println!("suelta {r:?} -> {n:?}");
            assert!(tam(n) == tam(r) && n.0 >= medio && n.2 <= m.2);
            en(h, a, de, true);
            let v = rect(h).unwrap();
            assert!((v.0 - r.0).abs() <= 1 && (v.1 - r.1).abs() <= 1, "{v:?}");
            // Minimizada con otras: se queda minimizada y, al volver, sale en la otra.
            let _ = ShowWindow(h, SW_SHOWMINNOACTIVE);
            atender(400);
            en(h, de, a, false);
            assert!(IsIconic(h).as_bool());
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            atender(400);
            println!("minimizada {:?}", rect(h).unwrap());
            assert!(rect(h).unwrap().0 >= medio);
            // Minimizada y sola: sale ya puesta.
            let _ = ShowWindow(h, SW_SHOWMINNOACTIVE);
            atender(400);
            en(h, a, de, true);
            assert!(!IsIconic(h).as_bool() && rect(h).unwrap().2 <= medio);
            // Maximizada: sigue así, y al dejar de estarlo queda en la otra.
            let _ = ShowWindow(h, SW_MAXIMIZE);
            atender(500);
            en(h, de, a, true);
            assert!(IsZoomed(h).as_bool());
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            atender(500);
            println!("maximizada, y luego {:?}", rect(h).unwrap());
            assert!(rect(h).unwrap().0 >= medio);
            let _ = DestroyWindow(h);
        }
    }
}
