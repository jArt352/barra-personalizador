//! Una barra más en cada pantalla que se quiera, cada una con sus ajustes y su aspecto.
//!
//! Cada una es otro proceso del mismo programa. La principal los abre, y es la única que lleva los widgets, la tecla
//! Windows, los iconos del escritorio, las actualizaciones y la barra de Windows: las demás solo enseñan la suya, y se
//! cierran solas si se apagan, si se desconecta su pantalla o si la principal se va.

use crate::pantallas::{self, Pantalla};
use crate::{archivo_de, datos, escritorio, guardar_en, modo, Ajustes};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::*;

/// La pantalla de la barra cuyos ajustes se leen y se guardan aquí. Sin ninguna, los de la principal.
static CUAL: Mutex<Option<String>> = Mutex::new(None);
/// Este proceso es una de las otras.
static SOY: AtomicBool = AtomicBool::new(false);

/// Lo tienen abierto mientras quede alguna.
pub const VIVAS: PCWSTR = w!("Local\\PersonalizadorOtraBarra");
const ANTES: PCWSTR = w!("Local\\PersonalizadorIconosAntes");
const LISTO: PCWSTR = w!("Local\\PersonalizadorIconosListo");
const DESPUES: PCWSTR = w!("Local\\PersonalizadorIconosDespues");

pub fn cual() -> Option<String> {
    CUAL.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// En la ventana de configuración: la barra que se está cambiando.
pub fn mirar(clave: Option<String>) {
    *CUAL.lock().unwrap_or_else(|e| e.into_inner()) = clave;
}

pub fn soy() -> bool {
    SOY.load(Ordering::Relaxed)
}

/// El nombre de sus archivos y de su ventana. No cambia de una versión a otra.
fn huella(clave: &str) -> String {
    let h = clave.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    format!("{h:08x}")
}

pub fn ajustes_de(clave: &str) -> PathBuf {
    datos().join(format!("barra-{}.json", huella(clave)))
}

/// Sus programas anclados, si no son los de la principal.
pub fn anclados_de(clave: &str) -> PathBuf {
    datos().join(format!("barra-{}-programas.json", huella(clave)))
}

/// Como si fuera la de una pantalla que no existe: no hay ninguna ventana que se llame como ella.
#[cfg(test)]
pub fn de_prueba() {
    mirar(Some("de prueba".into()));
    SOY.store(true, Ordering::Relaxed);
}

pub fn titulo() -> String {
    const PRINCIPAL: &str = "Personalizador Dock";
    match cual().filter(|_| soy()) {
        Some(c) => format!("{PRINCIPAL} {}", huella(&c)),
        None => PRINCIPAL.into(),
    }
}

pub fn principal() -> Ajustes {
    archivo_de(None)
}

/// Dónde está la principal.
fn la_principal(hay: &[Pantalla], a: &Ajustes) -> Option<pantallas::Marco> {
    pantallas::donde(hay, &a.pantalla)
}

/// ¿Tiene que haber una en esa pantalla? No donde ya está la principal, ni si no está conectada.
fn toca(clave: &str, hay: &[Pantalla], a: &Ajustes) -> bool {
    a.otras.iter().any(|c| c == clave) && hay.iter().any(|p| p.clave == clave && Some(p.marco) != la_principal(hay, a))
}

/// Las pantallas en las que se puede poner otra: todas menos la de la principal.
pub fn sitios(hay: &[Pantalla], a: &Ajustes) -> Vec<usize> {
    let suya = la_principal(hay, a);
    (0..hay.len()).filter(|i| Some(hay[*i].marco) != suya).collect()
}

/// La pone o la quita. La primera vez empieza como la principal; después recuerda cómo estaba.
pub fn poner(clave: &str, si: bool) {
    let mut a = principal();
    a.otras.retain(|c| c != clave);
    if si {
        if !ajustes_de(clave).exists() {
            como_la_principal(clave);
        }
        a.otras.push(clave.into());
    }
    guardar_en(None, &a);
}

/// Con los ajustes y el aspecto de la principal, que después se cambian por separado.
pub fn como_la_principal(clave: &str) {
    let a = principal();
    // Para no enseñar lo mismo dos veces, aquí solo salen las ventanas de esta pantalla y no el control de volumen.
    let suyos = Ajustes { pantalla: clave.into(), aspecto: Some(crate::tema::de_la_principal()), otras: vec![], solo_suyas: true, propios: false, lateral: crate::lateral::Modo::No, ..a };
    guardar_en(Some(clave), &suyos);
}

/// La principal se va a esa pantalla: si allí había otra, se cambian el sitio.
pub fn mudar(a_donde: &str) {
    let (mut a, hay) = (principal(), pantallas::todas());
    let Some(de) = hay.iter().find(|p| Some(p.marco) == la_principal(&hay, &a)).map(|p| p.clave.clone()) else { return };
    if de == a_donde || !a.otras.iter().any(|c| c == a_donde) {
        return;
    }
    a.otras.retain(|c| *c != a_donde && *c != de);
    if !ajustes_de(&de).exists() {
        guardar_en(Some(&de), &Ajustes { pantalla: de.clone(), ..archivo_de(Some(a_donde)) });
        let _ = std::fs::copy(anclados_de(a_donde), anclados_de(&de));
    }
    a.otras.push(de);
    guardar_en(None, &a);
}

// ---------------------------------------------------------------- en la principal

unsafe fn suceso(nombre: PCWSTR) -> Option<HANDLE> {
    unsafe { CreateEventW(None, false, false, nombre) }.ok()
}

/// Abre las que falten y atiende lo que piden. Solo en la principal.
pub fn cuidar() {
    std::thread::spawn(|| unsafe {
        let (Some(antes), Some(listo), Some(despues)) = (suceso(ANTES), suceso(LISTO), suceso(DESPUES)) else { return };
        let mut abiertas: HashMap<String, Child> = HashMap::new();
        let mut caidas: Vec<Instant> = vec![];
        loop {
            let i = WaitForMultipleObjects(&[antes, despues], false, 1200);
            if i == WAIT_OBJECT_0 {
                crate::vigilar_barra_de_windows(1500);
                escritorio::antes();
                let _ = SetEvent(listo);
                // Los iconos se han quedado quietos: aunque quien lo pidió se cierre a medias, hay que soltarlos.
                WaitForSingleObject(despues, 3000);
                escritorio::despues(false);
                continue;
            }
            if crate::suelta() {
                return;
            }
            abiertas.retain(|_, h| match h.try_wait() {
                Ok(Some(s)) => {
                    if !matches!(s.code(), Some(0 | modo::YA_ESTABA)) {
                        caidas.push(Instant::now());
                    }
                    false
                }
                Ok(None) => true,
                Err(_) => false,
            });
            // Hasta que la principal no está en su sitio no se abre ninguna.
            if !crate::a_la_vista() {
                continue;
            }
            caidas.retain(|t| t.elapsed() < Duration::from_secs(120));
            let a = principal();
            if a.otras.is_empty() || caidas.len() >= 3 {
                continue;
            }
            let hay = pantallas::todas();
            for c in a.otras.iter().filter(|c| toca(c, &hay, &a) && !abiertas.contains_key(*c)).cloned().collect::<Vec<_>>() {
                let Ok(yo) = std::env::current_exe() else { continue };
                if let Ok(h) = Command::new(yo).args(["--barra", &huella(&c), &std::process::id().to_string()]).spawn() {
                    abiertas.insert(c, h);
                }
            }
        }
    });
}

// ---------------------------------------------------------------- en las otras

/// Este proceso es la barra de esa pantalla. `false` si no se sabe cuál o ya la hay.
pub fn ser(de: &str) -> bool {
    let Some(c) = principal().otras.into_iter().find(|c| huella(c) == de) else { return false };
    mirar(Some(c));
    SOY.store(true, Ordering::Relaxed);
    // Hasta que el proceso acabe: así se sabe cuándo se ha cerrado la última.
    unsafe {
        let _ = CreateMutexW(None, false, VIVAS);
    }
    crate::una_sola_vez(&format!("Local\\PersonalizadorBarra{de}"))
}

/// ¿Sigue haciendo falta? Se ha podido apagar, mover la principal aquí o desconectar la pantalla.
pub fn sigo() -> bool {
    cual().is_none_or(|c| toca(&c, &pantallas::todas(), &principal()))
}

/// Se cierra con la principal.
pub fn seguir_a(quien: u32, ctx: eframe::egui::Context) {
    std::thread::spawn(move || unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, quien) {
            WaitForSingleObject(h, INFINITE);
        }
        modo::SALIR.store(true, Ordering::Relaxed);
        ctx.request_repaint();
        std::thread::sleep(Duration::from_secs(3));
        std::process::exit(0);
    });
}

unsafe fn avisar(nombre: PCWSTR) -> bool {
    unsafe {
        let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, nombre) else { return false };
        let bien = SetEvent(e).is_ok();
        let _ = CloseHandle(e);
        bien
    }
}

/// Va a cambiar lo reservado en esta pantalla: que la principal apunte dónde están los iconos.
pub fn iconos_antes() {
    unsafe {
        let Ok(listo) = OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, LISTO) else { return };
        if avisar(ANTES) {
            WaitForSingleObject(listo, 800);
        }
        let _ = CloseHandle(listo);
    }
}

pub fn iconos_despues() {
    unsafe {
        avisar(DESPUES);
    }
}

/// La ventana de este proceso con ese título: cada barra tiene sus paneles, y se llaman igual.
pub fn ventana_mia(titulo: &str) -> windows::core::Result<windows::Win32::Foundation::HWND> {
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
    let t = HSTRING::from(titulo);
    let mut antes = None;
    unsafe {
        loop {
            let h = FindWindowExW(None, antes, PCWSTR::null(), &t)?;
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == std::process::id() {
                return Ok(h);
            }
            antes = Some(h);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn hay_una_donde_se_quiere_y_no_esta_la_principal() {
        let p = |c: &str, x: i32| Pantalla { clave: c.into(), marco: (x, 0, x + 1920, 1080) };
        let hay = [p("", 0), p("B", 1920), p("C", 3840)];
        let mut a = principal();
        (a.pantalla, a.otras) = ("B".into(), vec!["".into(), "B".into(), "D".into()]);
        assert!(toca("", &hay, &a));
        // Donde está la principal, sin pedirla y sin conectar.
        assert!(!toca("B", &hay, &a) && !toca("C", &hay, &a) && !toca("D", &hay, &a));
        assert_eq!(sitios(&hay, &a), [0, 2]);
        // Si se desconecta la de la principal, esta pasa a la primera y la otra sobra.
        assert!(!toca("", &hay[..1], &a));
    }

    #[test]
    fn cada_pantalla_tiene_sus_archivos() {
        assert_ne!(ajustes_de(""), ajustes_de("B"));
        assert_ne!(ajustes_de("B"), anclados_de("B"));
        assert_eq!(huella(""), "811c9dc5");
    }
}
