//! Los fondos que cambian solos: cada cuánto, de dónde salen y cuál toca. Lo lleva la barra, mirando el reloj cada medio
//! minuto, y con un juego o un vídeo a pantalla completa espera.

use crate::fondos;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const CADA: [(u32, &str); 4] = [(0, "Nunca"), (30, "Media hora"), (60, "Cada hora"), (1440, "Cada día")];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Turno {
    /// Minutos. Cero: nunca.
    pub cada: u32,
    /// La carpeta de la que salen. Nada: los de Vorz.
    pub carpeta: Option<PathBuf>,
    /// La gama de los de Vorz, por su sitio en `fondos::GAMAS`.
    pub gama: usize,
    /// Cuándo cambió la última vez, en segundos.
    pub ultimo: u64,
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Turno {
    fn archivo() -> PathBuf {
        crate::datos().join("fondos-turno.json")
    }

    pub fn cargar() -> Self {
        std::fs::read(Self::archivo()).ok().and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
    }

    pub fn guardar(&self) {
        let (f, t) = (Self::archivo(), Self::archivo().with_extension("nuevo"));
        if serde_json::to_string_pretty(self).is_ok_and(|j| std::fs::write(&t, j).is_ok()) {
            let _ = std::fs::rename(&t, &f);
        }
    }

    /// Lo que se elige en la ventana. Empieza a contar desde ahora.
    pub fn poner(cada: u32, carpeta: Option<PathBuf>, gama: usize) {
        Self { cada, carpeta, gama, ultimo: ahora() }.guardar();
    }

    fn toca(&self, ahora: u64) -> bool {
        // Con el reloj del equipo atrasado, `ultimo` puede quedar en el futuro.
        self.cada > 0 && ahora.abs_diff(self.ultimo) >= self.cada as u64 * 60
    }
}

/// Pasa al siguiente ahora mismo, en otro hilo.
pub fn siguiente() {
    let _ = std::thread::Builder::new().name("turno".into()).spawn(|| {
        crate::win::iniciar_com();
        cambiar(Turno::cargar());
    });
}

fn cambiar(mut t: Turno) {
    fondos::al_azar(t.carpeta.as_deref(), t.gama);
    // Aunque no haya podido: se prueba otra vez cuando vuelva a tocar.
    t.ultimo = ahora();
    if t.cada > 0 {
        t.guardar();
    }
}

/// Para cada elemento, otro de `hay` distinto de los que se ven, y a ser posible distintos entre ellos.
pub fn otros(hay: usize, vistos: &[usize], cuantos: usize, mut semilla: u64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..hay).filter(|i| !vistos.contains(i)).collect();
    let mut r = vec![];
    while r.len() < cuantos && !v.is_empty() {
        semilla = semilla.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        r.push(v.swap_remove((semilla >> 33) as usize % v.len()));
    }
    // Si no llegan para todas las pantallas, se repiten.
    let n = r.len();
    (n > 0).then(|| (0..cuantos).map(|i| r[i % n]).collect()).unwrap_or_default()
}

/// También lleva el historial, que mira igual de a menudo.
pub fn vigilar() {
    let _ = std::thread::Builder::new().name("turno".into()).spawn(|| {
        crate::win::iniciar_com();
        let mut historial = crate::historial::Vigia::default();
        loop {
            std::thread::sleep(crate::historial::CADA);
            historial.mirar();
            let t = Turno::cargar();
            if t.toca(ahora()) && !crate::vivo::algo_a_pantalla_completa() {
                cambiar(t);
            }
        }
    });
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cambia_cuando_toca() {
        let t = |cada, ultimo| Turno { cada, ultimo, ..Default::default() }.toca(100_000);
        assert!(!t(0, 0) && !t(30, 100_000 - 1799) && t(30, 100_000 - 1800) && t(60, 200_000));
        assert_eq!(serde_json::from_str::<Turno>(r#"{"cada":60,"x":1}"#).unwrap().cada, 60);
    }

    #[test]
    fn no_repite_el_que_se_ve() {
        for s in 0..200 {
            let v = otros(5, &[1, 3], 2, s);
            assert!(v.len() == 2 && v[0] != v[1] && !v.contains(&1) && !v.contains(&3), "{v:?}");
        }
        assert_eq!(otros(2, &[0], 3, 9), [1, 1, 1]);
        assert!(otros(1, &[0], 1, 9).is_empty() && otros(0, &[], 1, 9).is_empty());
    }
}
