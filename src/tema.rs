//! Aspecto de la barra: color, claro u oscuro, forma, material y marco de la pantalla.
//!
//! Se guarda en el registro junto al color del kit, así que la barra se entera de un cambio por el mismo aviso y no
//! tiene que mirarlo cada poco.

use crate::tono::{self, CLAVE};
use crate::{cargar_ajustes, guardar_todo, otras, Ajustes};
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::Mutex;
use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const VALOR: &str = "Aspecto";

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Color {
    #[default]
    Fondo,
    Azul,
    Celeste,
    Menta,
    Verde,
    Ambar,
    Coral,
    Rosa,
    Violeta,
    Plata,
    /// El que diga `matiz`.
    Propio,
}

impl Color {
    pub const TODOS: [Color; 10] = [
        Color::Fondo,
        Color::Azul,
        Color::Celeste,
        Color::Menta,
        Color::Verde,
        Color::Ambar,
        Color::Coral,
        Color::Rosa,
        Color::Violeta,
        Color::Plata,
    ];

    pub fn nombre(self) -> &'static str {
        match self {
            Color::Fondo => crate::di("Del fondo de pantalla"),
            Color::Azul => crate::di("Azul"),
            Color::Celeste => crate::di("Celeste"),
            Color::Menta => crate::di("Menta"),
            Color::Verde => crate::di("Verde"),
            Color::Ambar => crate::di("Ámbar"),
            Color::Coral => crate::di("Coral"),
            Color::Rosa => crate::di("Rosa"),
            Color::Violeta => crate::di("Violeta"),
            Color::Plata => crate::di("Plata"),
            Color::Propio => crate::di("El tuyo"),
        }
    }

    /// 0x01RRGGBB, o 0 si no es uno fijo. En un aspecto, `Aspecto::tono`: 0x01RRGGBB, o 0 si sale del fondo. Todos con la misma claridad, como los que salen de una imagen.
    pub fn valor(self) -> u32 {
        match self {
            Color::Fondo | Color::Propio => 0,
            Color::Azul => 0x0182_B1FF,
            Color::Celeste => 0x0159_C3E8,
            Color::Menta => 0x0155_CDB0,
            Color::Verde => 0x0186_CB79,
            Color::Ambar => 0x01E3_AE55,
            Color::Coral => 0x01FA_987F,
            Color::Rosa => 0x01F1_94BE,
            Color::Violeta => 0x01B9_A3FA,
            Color::Plata => 0x01B4_BCC8,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Luz {
    #[default]
    Oscuro,
    Claro,
    /// Lo que diga Windows.
    Windows,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Forma {
    /// Separada del borde.
    Flotante,
    /// Programas, estado y reloj, cada uno en su pieza.
    Islas,
    /// Unida al borde de la pantalla.
    Pegada,
    /// De punta a punta.
    Completa,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Material {
    Cristal,
    Solido,
    /// Solo un velo.
    Transparente,
}

/// Cómo se dibuja lo que lleva la barra.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Diseno {
    /// Iconos grandes y separadores.
    #[default]
    Original,
    /// Más estrecho, con cada grupo sobre su pastilla y la hora apilada.
    Bloques,
    /// Fina, y hecha una con el marco: los paneles y el lanzador salen de él.
    Pieza,
    /// Cortada como las plumas del ayaymama: piezas en S, tarjetas con una sola punta y los programas abiertos, con su ojo.
    Ayaymama,
}

/// Cómo se reparte ese color entre los paneles y lo que resalta.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Variante {
    #[default]
    Equilibrada,
    Viva,
    Suave,
    Profunda,
    Neutra,
    Duo,
    Mono,
    Pura,
}

impl Variante {
    pub const TODAS: [Variante; 8] =
        [Variante::Equilibrada, Variante::Viva, Variante::Suave, Variante::Profunda, Variante::Neutra, Variante::Duo, Variante::Mono, Variante::Pura];

    /// El nombre y lo que hace.
    pub fn dice(self) -> (&'static str, &'static str) {
        match self {
            Variante::Equilibrada => (crate::di("Equilibrada"), crate::di("La de siempre: un toque de color en los paneles")),
            Variante::Viva => (crate::di("Viva"), crate::di("El color más intenso, también en los paneles")),
            Variante::Suave => (crate::di("Suave"), crate::di("Tonos pastel y paneles menos oscuros")),
            Variante::Profunda => (crate::di("Profunda"), crate::di("Los paneles, teñidos del color")),
            Variante::Neutra => (crate::di("Neutra"), crate::di("Paneles grises: solo lleva color lo que resalta")),
            Variante::Duo => (crate::di("Dúo"), crate::di("Los paneles, del color contrario")),
            Variante::Mono => (crate::di("Mono"), crate::di("Todo en blanco, negro y grises")),
            Variante::Pura => (crate::di("Pura"), crate::di("Paneles negros del todo o, en claro, blancos")),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct Aspecto {
    pub color: Color,
    pub variante: Variante,
    pub luz: Luz,
    pub forma: Forma,
    pub material: Material,
    /// Un borde fino alrededor de toda la pantalla, con las esquinas redondeadas por dentro.
    pub marco: bool,
    pub diseno: Diseno,
    /// Del color propio, en grados.
    pub matiz: u16,
    /// Cuánto tapa el cristal o el velo. 50, lo de siempre.
    pub opaco: u8,
    /// Del marco, en puntos: grueso y esquinas de dentro.
    pub grueso: u8,
    pub curva: u8,
    /// Las esquinas de la barra, en centésimas de las de su diseño.
    pub esquinas: u8,
}

const BASE: Aspecto = Aspecto { color: Color::Fondo, variante: Variante::Equilibrada, luz: Luz::Oscuro, forma: Forma::Flotante, material: Material::Cristal, marco: false, diseno: Diseno::Original, matiz: 220, opaco: 50, grueso: 5, curva: 16, esquinas: 100 };

impl Aspecto {
    /// 0x01RRGGBB, o 0 si sale del fondo.
    pub fn tono(&self) -> u32 {
        if self.color == Color::Propio { tono::de_matiz(self.matiz) } else { self.color.valor() }
    }

    /// Con todo dentro de lo que se puede elegir.
    pub fn sano(self) -> Self {
        Self { matiz: self.matiz % 360, opaco: self.opaco.min(100), grueso: self.grueso.clamp(1, 14), curva: self.curva.min(32), esquinas: self.esquinas.min(150), ..self }
    }

    /// Por cuánto se multiplica la opacidad.
    pub fn tapa(&self) -> f32 {
        let v = self.opaco.min(100) as f32 / 50.0;
        if v <= 1.0 { 0.25 + 0.75 * v } else { 1.0 + (v - 1.0) * 1.6 }
    }
}

impl Default for Aspecto {
    fn default() -> Self {
        TEMAS[0].1
    }
}

/// El matiz del morado de Vorz, #6E23FC.
pub const MORADO: u16 = 292;

/// Combinaciones hechas. La primera es la de fábrica.
pub const TEMAS: [(&str, Aspecto); 13] = [
    ("Vorz", Aspecto { color: Color::Fondo, luz: Luz::Oscuro, forma: Forma::Flotante, material: Material::Cristal, marco: false, diseno: Diseno::Original, ..BASE }),
    ("Ayaymama", Aspecto { color: Color::Propio, matiz: MORADO, variante: Variante::Viva, diseno: Diseno::Ayaymama, ..BASE }),
    ("Bloques", Aspecto { color: Color::Fondo, luz: Luz::Oscuro, forma: Forma::Completa, material: Material::Solido, marco: true, diseno: Diseno::Bloques, ..BASE }),
    ("Una pieza", Aspecto { color: Color::Fondo, luz: Luz::Oscuro, forma: Forma::Completa, material: Material::Solido, marco: true, diseno: Diseno::Pieza, grueso: 7, curva: 20, ..BASE }),
    ("Nieve", Aspecto { color: Color::Azul, luz: Luz::Claro, forma: Forma::Flotante, material: Material::Cristal, marco: false, diseno: Diseno::Original, ..BASE }),
    ("Islas", Aspecto { color: Color::Celeste, luz: Luz::Oscuro, forma: Forma::Islas, material: Material::Cristal, marco: false, diseno: Diseno::Original, ..BASE }),
    ("Grafito", Aspecto { color: Color::Plata, luz: Luz::Oscuro, forma: Forma::Completa, material: Material::Solido, marco: false, diseno: Diseno::Original, ..BASE }),
    ("Bosque", Aspecto { color: Color::Verde, luz: Luz::Oscuro, forma: Forma::Pegada, material: Material::Solido, marco: true, diseno: Diseno::Original, ..BASE }),
    ("Neón", Aspecto { color: Color::Violeta, luz: Luz::Oscuro, forma: Forma::Islas, material: Material::Solido, marco: true, diseno: Diseno::Original, ..BASE }),
    ("Papel", Aspecto { color: Color::Ambar, luz: Luz::Claro, forma: Forma::Completa, material: Material::Solido, marco: false, diseno: Diseno::Original, ..BASE }),
    ("Medianoche", Aspecto { variante: Variante::Pura, forma: Forma::Islas, material: Material::Solido, diseno: Diseno::Bloques, ..BASE }),
    ("Cereza", Aspecto { color: Color::Rosa, variante: Variante::Profunda, forma: Forma::Pegada, material: Material::Solido, ..BASE }),
    ("Atardecer", Aspecto { color: Color::Coral, variante: Variante::Duo, forma: Forma::Completa, material: Material::Solido, marco: true, diseno: Diseno::Bloques, ..BASE }),
];

static PUESTO: Mutex<Option<Aspecto>> = Mutex::new(None);
static CLARO: AtomicBool = AtomicBool::new(false);
static VARIANTE: AtomicU8 = AtomicU8::new(0);
static BLOQUES: AtomicBool = AtomicBool::new(false);
static PIEZA: AtomicBool = AtomicBool::new(false);
static AYA: AtomicBool = AtomicBool::new(false);
/// Sube con cada cambio: así la barra sabe que tiene que recolocarse.
static VEZ: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// Si aquí se dibuja en claro o en oscuro, sin mirar el modo elegido. Lo que se escribe directamente sobre el fondo de
    /// pantalla va siempre en blanco.
    static LUZ: Cell<Option<bool>> = const { Cell::new(None) };
    /// Encima del cristal líquido: lo que resalta deja ver a través.
    static VIDRIO: Cell<bool> = const { Cell::new(false) };
}

pub fn actual() -> Aspecto {
    PUESTO.lock().ok().and_then(|p| *p).unwrap_or_default()
}

pub fn variante() -> Variante {
    Variante::TODAS[VARIANTE.load(Ordering::Relaxed) as usize % Variante::TODAS.len()]
}

/// El diseño nuevo, y no el original.
pub fn bloques() -> bool {
    BLOQUES.load(Ordering::Relaxed)
}

/// El fino. Se dibuja como «Bloques», con otras medidas.
pub fn pieza() -> bool {
    PIEZA.load(Ordering::Relaxed)
}

/// El del ayaymama. También se dibuja como «Bloques», con otras formas.
pub fn aya() -> bool {
    AYA.load(Ordering::Relaxed)
}

/// Barra, marco y paneles forman de verdad una sola superficie.
pub fn una_pieza() -> bool {
    let a = actual();
    a.diseno == Diseno::Pieza && a.forma == Forma::Completa && a.marco
}

pub fn vez() -> u32 {
    VEZ.load(Ordering::Relaxed)
}

/// Fondos claros y texto oscuro.
pub fn claro() -> bool {
    LUZ.get().unwrap_or_else(|| CLARO.load(Ordering::Relaxed))
}

/// Lo que se dibuje dentro sale como en el modo oscuro.
pub fn a_oscuras<R>(si: bool, f: impl FnOnce() -> R) -> R {
    let antes = LUZ.replace(si.then_some(false));
    let r = f();
    LUZ.set(antes);
    r
}

/// Lo que se dibuje dentro va encima del cristal líquido, con el texto que diga él.
pub fn sobre_vidrio<R>(claro: bool, f: impl FnOnce() -> R) -> R {
    let (antes, v) = (LUZ.replace(Some(claro)), VIDRIO.replace(true));
    let r = f();
    LUZ.set(antes);
    VIDRIO.set(v);
    r
}

pub fn vidrio() -> bool {
    VIDRIO.get()
}

fn windows_claro() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("SystemUsesLightTheme"))
        .is_ok_and(|v| v != 0)
}

pub fn sera_claro(l: Luz) -> bool {
    match l {
        Luz::Oscuro => false,
        Luz::Claro => true,
        Luz::Windows => windows_claro(),
    }
}

/// Pone en uso este aspecto. Dice si ha cambiado algo.
pub fn usar(a: Aspecto) -> bool {
    let claro = sera_claro(a.luz);
    let otro = PUESTO.lock().is_ok_and(|mut p| p.replace(a).unwrap_or_default() != a);
    let otra_luz = CLARO.swap(claro, Ordering::Relaxed) != claro;
    BLOQUES.store(a.diseno != Diseno::Original, Ordering::Relaxed);
    PIEZA.store(a.diseno == Diseno::Pieza, Ordering::Relaxed);
    AYA.store(a.diseno == Diseno::Ayaymama, Ordering::Relaxed);
    VARIANTE.store(a.variante as u8, Ordering::Relaxed);
    tono::fijar(a.tono());
    if otro || otra_luz {
        VEZ.fetch_add(1, Ordering::Relaxed);
    }
    otro || otra_luz
}

pub fn de_la_principal() -> Aspecto {
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey(CLAVE);
    let s: String = k.and_then(|k| k.get_value(VALOR)).unwrap_or_default();
    serde_json::from_str(&s).unwrap_or_default()
}

/// Lee lo guardado. Dice si ha cambiado.
pub fn leer() -> bool {
    usar(if otras::cual().is_some() { cargar_ajustes().aspecto.unwrap_or_default() } else { de_la_principal() })
}

/// Con «Como Windows», si Windows ha cambiado.
pub fn seguir_windows() -> bool {
    let a = actual();
    a.luz == Luz::Windows && usar(a)
}

/// Lo pone aquí y lo guarda; los demás procesos se enteran por el registro.
pub fn poner(a: Aspecto) {
    usar(a);
    if otras::cual().is_some() {
        return guardar_todo(&Ajustes { aspecto: Some(a), ..cargar_ajustes() });
    }
    a_la_principal(a);
}

pub fn a_la_principal(a: Aspecto) {
    if let (Ok((k, _)), Ok(s)) = (RegKey::predef(HKEY_CURRENT_USER).create_subkey(CLAVE), serde_json::to_string(&a)) {
        let _ = k.set_value(VALOR, &s);
    }
}

/// Al desinstalar.
pub fn olvidar() {
    let k = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(CLAVE, winreg::enums::KEY_SET_VALUE);
    let _ = k.and_then(|k| k.delete_value(VALOR));
}

/// Aquí y ahora, sin guardarlo.
#[cfg(test)]
pub fn fijar(a: Aspecto) {
    usar(a);
}

/// Con las variables `VARIANTE` (su número) y `COLOR`, las fotos salen con ellos.
#[cfg(test)]
pub fn de_prueba() {
    let n = |v: &str| std::env::var(v).ok().and_then(|v| v.parse::<usize>().ok());
    if let Some(i) = n("TEMA") {
        usar(TEMAS[i].1);
        return;
    }
    usar(Aspecto { variante: Variante::TODAS[n("VARIANTE").unwrap_or(0)], color: Color::TODOS[n("COLOR").unwrap_or(0)], ..actual() });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lo_guardado_se_entiende_aunque_falte_algo() {
        for (_, a) in TEMAS {
            assert_eq!(serde_json::from_str::<Aspecto>(&serde_json::to_string(&a).unwrap()).unwrap(), a);
        }
        let a: Aspecto = serde_json::from_str(r#"{"forma":"Islas","otra":1}"#).unwrap();
        assert_eq!(a, Aspecto { forma: Forma::Islas, ..Default::default() });
        // Sin nada guardado, la barra de siempre.
        assert_eq!(Aspecto::default(), Aspecto { color: Color::Fondo, variante: Variante::Equilibrada, luz: Luz::Oscuro, forma: Forma::Flotante, material: Material::Cristal, marco: false, diseno: Diseno::Original, matiz: 220, opaco: 50, grueso: 5, curva: 16, esquinas: 100 });
        assert_eq!(BASE.tapa(), 1.0);
    }

    #[test]
    fn los_temas_son_distintos() {
        for (i, a) in TEMAS.iter().enumerate() {
            assert!(TEMAS[..i].iter().all(|b| b.1 != a.1 && b.0 != a.0));
        }
    }
}
