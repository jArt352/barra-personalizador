//! Los botones de «VorzLetras» (música) y «VorzTokens» (uso de Claude y ChatGPT): programas aparte
//! que la barra maneja solo si están instalados.
//! Se entienden por su archivo de ajustes, su ventana, una señal y sus argumentos.

use std::path::PathBuf;
use std::process::Command;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows::Win32::Graphics::Gdi::{GetWindowRgnBox, NULLREGION};
use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

pub struct Programa {
    /// El de su carpeta de datos y su entrada de arranque.
    nombre: &'static str,
    titulo: PCWSTR,
    senal: PCWSTR,
    /// Cómo se llama en los menús, y qué es.
    pub que: &'static str,
    pub detalle: &'static str,
    pub corto: &'static str,
}

// Los textos de Windows que guarda son constantes.
unsafe impl Sync for Programa {}

pub static LETRAS: Programa = Programa {
    nombre: "VorzLetras",
    titulo: w!("VorzLetras · Reproductor"),
    senal: w!("Local\\VorzLetrasAlternar"),
    que: "Reproductor con letra",
    detalle: "La ventana flotante de VorzLetras",
    corto: "el reproductor",
};

pub static USO: Programa = Programa {
    nombre: "VorzTokens",
    titulo: w!("VorzTokens · Uso"),
    senal: w!("Local\\VorzTokensAlternar"),
    que: "Uso de Claude y ChatGPT",
    detalle: "La ventana flotante de VorzTokens",
    corto: "el uso de Claude y ChatGPT",
};

pub static TODOS: [&Programa; 2] = [&LETRAS, &USO];

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct Ajustes {
    activo: bool,
    exe: PathBuf,
}

impl Programa {
    /// Sus ajustes, solo si el programa sigue donde dice.
    fn ajustes(&self) -> Option<Ajustes> {
        let f = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(self.nombre).join("ajustes.json");
        let a: Ajustes = serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()?;
        a.exe.is_file().then_some(a)
    }

    fn ventana(&self) -> Option<HWND> {
        unsafe { FindWindowW(PCWSTR::null(), self.titulo).ok() }
    }

    fn llamar(&self, args: &[&str]) {
        if let Some(a) = self.ajustes() {
            let _ = Command::new(a.exe).args(args).spawn();
        }
    }

    pub fn instalado(&self) -> bool {
        self.ajustes().is_some()
    }

    pub fn activo(&self) -> bool {
        self.ajustes().is_some_and(|a| a.activo)
    }

    /// Está abierto y a la vista (escondido tiene una región vacía).
    pub fn visible(&self) -> bool {
        self.ventana().is_some_and(|h| unsafe { GetWindowRgnBox(h, &mut RECT::default()) != NULLREGION })
    }

    /// Lo enseña o lo esconde. Si estaba cerrado o desactivado, lo abre.
    pub fn alternar(&self) {
        if self.ventana().is_none() || !self.activo() {
            return self.llamar(&[]);
        }
        unsafe {
            if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, self.senal) {
                let _ = SetEvent(e);
                let _ = CloseHandle(e);
            }
        }
    }

    pub fn poner(&self, si: bool) {
        self.llamar(if si { &[] } else { &["--desactivar"] });
    }

    /// Estaba abierto y ha desaparecido sin que nadie lo desactivara: un error. `visto` recuerda si
    /// ha llegado a estar abierto; si no, abrirlo es cosa suya y no de la barra.
    pub fn se_ha_caido(&self, visto: &mut bool) -> bool {
        let (abierto, activo) = (self.ventana().is_some(), self.activo());
        *visto = activo && (abierto || *visto);
        *visto && !abierto
    }

    pub fn reabrir(&self) {
        self.llamar(&["--inicio"]);
    }

    /// Windows hace esperar a las apps de inicio. Si esta es una de ellas, sale ya con la barra.
    pub fn adelantar_inicio(&self) {
        let run = r"Software\Microsoft\Windows\CurrentVersion\Run";
        let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(run);
        if k.and_then(|k| k.get_value::<String, _>(self.nombre)).is_ok() && self.activo() {
            self.reabrir();
        }
    }
}
