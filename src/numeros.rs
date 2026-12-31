//! Windows + 1 a 9 y 0: los programas de la barra, por su orden. Con Mayús, una ventana nueva. Windows lo hace con los
//! de la suya, que no está a la vista: por eso se atiende aquí y no le llega. De lo demás que se escribe no se mira nada.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

/// Lo que hay que mantener la tecla Windows para que salgan los números.
const ESPERA: u32 = 450;

/// Cuáles se han pulsado y aún no se han atendido: el lugar, desde 0, y si es con Mayús.
static PEDIDOS: Mutex<Vec<(usize, bool)>> = Mutex::new(vec![]);
/// Desde cuándo está pulsada la tecla Windows, sin otra que no sea un número. 0: no lo está.
static DESDE: AtomicU32 = AtomicU32::new(0);
static TECLAS: Mutex<Teclas> = Mutex::new(Teclas(0));

/// Los números que se han quitado a Windows y siguen pulsados: soltarlos tampoco le llega.
struct Teclas(u16);

#[derive(Debug, PartialEq)]
enum Que {
    /// No es cosa nuestra.
    Pasa,
    /// Es nuestra, pero no hay nada nuevo que hacer.
    Quitar,
    Pedir(usize),
}

impl Teclas {
    /// `con` es si está pulsada la tecla Windows, sin Ctrl ni Alt.
    fn paso(&mut self, tecla: u32, baja: bool, con: bool) -> Que {
        let Some(n @ 0..=9) = tecla.checked_sub(0x30) else { return Que::Pasa };
        let suya = self.0 & (1 << n) != 0;
        match (baja, suya) {
            (true, true) => Que::Quitar,
            (true, false) if con => {
                self.0 |= 1 << n;
                Que::Pedir((n as usize + 9) % 10)
            }
            (false, true) => {
                self.0 &= !(1 << n);
                Que::Quitar
            }
            _ => Que::Pasa,
        }
    }
}

fn pulsada(v: i32) -> bool {
    unsafe { GetAsyncKeyState(v) < 0 }
}

fn windows() -> bool {
    pulsada(0x5B) || pulsada(0x5C)
}

/// Lo que hay que hacer con una tecla.
#[derive(Default)]
pub struct Efecto {
    pub quitar: bool,
    /// Se ha pedido uno, y si es con Mayús.
    pub pedido: bool,
    /// Ha cambiado lo que se ve.
    pub avisar: bool,
}

/// Cada tecla, antes de que llegue a su programa.
pub fn tecla(v: u32, baja: bool) -> Efecto {
    let mut e = Efecto::default();
    match v {
        0x5B | 0x5C => {
            if !baja {
                e.avisar = DESDE.swap(0, Ordering::Relaxed) != 0;
            } else if !pulsada(v as i32) {
                DESDE.store(unsafe { GetTickCount() }.max(1), Ordering::Relaxed);
                e.avisar = true;
            }
        }
        0x30..=0x39 => {
            let con = baja && windows() && !pulsada(0x11) && !pulsada(0x12);
            match TECLAS.lock().map_or(Que::Pasa, |mut t| t.paso(v, baja, con)) {
                Que::Pasa => {}
                Que::Quitar => e.quitar = true,
                Que::Pedir(n) => {
                    if let Ok(mut p) = PEDIDOS.lock() {
                        p.push((n, pulsada(0x10)));
                    }
                    (e.quitar, e.pedido) = (true, true);
                }
            }
        }
        // Mayús, para una ventana nueva.
        0x10 | 0xA0 | 0xA1 => {}
        _ if baja => e.avisar = DESDE.swap(0, Ordering::Relaxed) != 0,
        _ => {}
    }
    e
}

pub fn pedidos() -> Vec<(usize, bool)> {
    PEDIDOS.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default()
}

/// Si hay que enseñar los números, y dentro de cuánto volver a mirarlo.
pub fn a_la_vista() -> (bool, Option<Duration>) {
    let d = DESDE.load(Ordering::Relaxed);
    if d == 0 {
        return (false, None);
    }
    // Al bloquear el equipo no se entera uno de que se ha soltado.
    if !windows() {
        DESDE.store(0, Ordering::Relaxed);
        return (false, None);
    }
    let hace = unsafe { GetTickCount() }.wrapping_sub(d);
    (hace >= ESPERA, Some(Duration::from_millis(if hace >= ESPERA { 250 } else { (ESPERA - hace) as u64 + 5 })))
}

/// Con varias ventanas: la última que se usó o, si ya se está en una de ellas, la siguiente.
pub fn cual(suyas: &[isize], por_uso: &[isize], frente: isize) -> Option<isize> {
    match suyas.iter().position(|v| *v == frente) {
        Some(i) => suyas.get((i + 1) % suyas.len()).copied(),
        None => por_uso.iter().find(|v| suyas.contains(v)).or(suyas.first()).copied(),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_los_numeros_con_windows() {
        let mut t = Teclas(0);
        assert_eq!(t.paso(0x31, true, false), Que::Pasa);
        assert_eq!(t.paso(0x31, false, true), Que::Pasa);
        assert_eq!((t.paso(0x31, true, true), t.paso(0x39, true, true), t.paso(0x30, true, true)), (Que::Pedir(0), Que::Pedir(8), Que::Pedir(9)));
        // Mantenido no se repite, y soltarlo no le llega a nadie aunque la otra ya se haya soltado.
        assert_eq!((t.paso(0x31, true, true), t.paso(0x31, true, false), t.paso(0x31, false, false)), (Que::Quitar, Que::Quitar, Que::Quitar));
        assert_eq!((t.paso(0x31, false, false), t.paso(0x31, true, false)), (Que::Pasa, Que::Pasa));
        for v in [0x2F, 0x3A, 0x41, 0x5B, 0x60, 0x0D, 0] {
            assert_eq!(t.paso(v, true, true), Que::Pasa, "{v:x}");
        }
    }

    #[test]
    fn pasa_por_todas_sus_ventanas() {
        assert_eq!(cual(&[1, 2, 3], &[9, 3, 1, 2], 9), Some(3));
        assert_eq!((cual(&[1, 2, 3], &[3, 1, 2], 3), cual(&[1, 2, 3], &[1], 1)), (Some(1), Some(2)));
        assert_eq!((cual(&[], &[1], 1), cual(&[4, 5], &[], 0)), (None, Some(4)));
    }
}
