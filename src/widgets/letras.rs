//! Las letras que se pueden elegir para un widget: unas pocas escogidas, cualquiera de las instaladas en Windows y las que se
//! añadan desde un archivo. Solo se abren las que se estén usando.

use eframe::egui::{FontData, FontFamily};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use windows::core::Interface;
use windows::Win32::Graphics::DirectWrite::*;

/// Una letra que no es de las escogidas.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Fuente {
    pub nombre: String,
    /// Se guarda sin el nombre de la carpeta personal.
    #[serde(serialize_with = "sin_la_mia", deserialize_with = "con_la_mia")]
    pub archivo: PathBuf,
    /// Cuál es, si el archivo trae varias.
    #[serde(default)]
    pub indice: u32,
}

/// Lo que llevan detrás del nombre las gruesas.
const GRUESA: &str = " · negrita";

const MIA: &str = "%LOCALAPPDATA%";

fn sin_la_mia<S: serde::Serializer>(a: &Path, s: S) -> Result<S::Ok, S::Error> {
    let mia = std::env::var_os("LOCALAPPDATA").and_then(|m| Some(Path::new(MIA).join(a.strip_prefix(m).ok()?)));
    s.serialize_str(&mia.as_deref().unwrap_or(a).to_string_lossy())
}

fn con_la_mia<'d, D: serde::Deserializer<'d>>(d: D) -> Result<PathBuf, D::Error> {
    let a = PathBuf::from(String::deserialize(d)?);
    Ok(match (a.strip_prefix(MIA), std::env::var_os("LOCALAPPDATA")) {
        (Ok(r), Some(m)) => Path::new(&m).join(r),
        _ => a,
    })
}

/// Como se guarda.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Guardada {
    Escogida(String),
    Otra(Fuente),
}

impl TryFrom<Guardada> for Letra {
    type Error = String;

    fn try_from(g: Guardada) -> Result<Self, String> {
        match g {
            Guardada::Escogida(n) => Letra::TODAS.into_iter().find(|l| format!("{l:?}") == n).ok_or(n),
            Guardada::Otra(f) => Ok(Letra::otra(f)),
        }
    }
}

impl From<Letra> for Guardada {
    fn from(l: Letra) -> Self {
        match l {
            Letra::Otra(f) => Guardada::Otra(f.clone()),
            l => Guardada::Escogida(format!("{l:?}")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Guardada", into = "Guardada")]
pub enum Letra {
    Vorz,
    Segoe,
    Tecnica,
    Libro,
    Clasica,
    Maquina,
    Cartel,
    Pluma,
    Mano,
    /// Vive lo que el programa: son pocas, y cada una se guarda una sola vez.
    Otra(&'static Fuente),
}

impl Letra {
    pub const TODAS: [Letra; 9] =
        [Letra::Vorz, Letra::Segoe, Letra::Tecnica, Letra::Libro, Letra::Clasica, Letra::Maquina, Letra::Cartel, Letra::Pluma, Letra::Mano];

    /// El borde de ese texto con esta letra.
    pub fn trazos(self, t: &str) -> Option<Vec<Vec<eframe::egui::Pos2>>> {
        match self.abrir() {
            Some((_, d)) => eframe::trazos(&d, t),
            None if self == Letra::Segoe => eframe::trazos(&eframe::fuente(Path::new(r"C:\Windows\Fonts\segoeui.ttf"))?, t),
            None => eframe::trazos(&FontData::from_static(include_bytes!("../../assets/Vorz-Regular.ttf")), t),
        }
    }

    pub fn otra(f: Fuente) -> Self {
        static HAY: Mutex<Vec<&'static Fuente>> = Mutex::new(vec![]);
        let mut hay = HAY.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(x) = hay.iter().find(|x| ***x == f) {
            return Letra::Otra(x);
        }
        let x: &'static Fuente = Box::leak(Box::new(f));
        hay.push(x);
        Letra::Otra(x)
    }

    fn datos(self) -> (&'static str, &'static str) {
        match self {
            Letra::Vorz => ("Vorz", ""),
            Letra::Segoe => ("Segoe UI", "segoeui.ttf"),
            Letra::Tecnica => ("Bahnschrift", "bahnschrift.ttf"),
            Letra::Libro => ("Georgia", "georgia.ttf"),
            Letra::Clasica => ("Palatino", "pala.ttf"),
            Letra::Maquina => ("Consolas", "consola.ttf"),
            Letra::Cartel => ("Impact", "impact.ttf"),
            Letra::Pluma => ("Segoe Script", "segoesc.ttf"),
            Letra::Mano => ("Ink Free", "Inkfree.ttf"),
            Letra::Otra(f) => (&f.nombre, ""),
        }
    }

    pub fn nombre(self) -> &'static str {
        self.datos().0
    }

    /// Para leerlo: «negrita», que se guarda así, va en el idioma elegido.
    pub fn se_llama(self) -> String {
        match (self, self.nombre().strip_suffix(GRUESA)) {
            (Letra::Otra(_), Some(n)) => format!("{n}{}", crate::di(GRUESA)),
            _ => self.nombre().into(),
        }
    }

    fn archivo(self) -> Option<PathBuf> {
        if let Letra::Otra(f) = self {
            return Some(f.archivo.clone());
        }
        let a = self.datos().1;
        (!a.is_empty()).then(|| Path::new(r"C:\Windows\Fonts").join(a))
    }

    /// Algunas no vienen en todos los Windows.
    pub fn esta(self) -> bool {
        // Una de la red no se mira: preguntar por ella ya le diría a ese equipo quién eres.
        self.archivo().is_none_or(|a| !a.as_os_str().to_string_lossy().starts_with(['\\', '/']) && a.exists())
    }

    pub fn familia(self) -> FontFamily {
        match self {
            Letra::Vorz => FontFamily::Name("vorz".into()),
            Letra::Segoe => FontFamily::Proportional,
            Letra::Otra(f) => FontFamily::Name(f.clave().into()),
            _ => FontFamily::Name(self.nombre().into()),
        }
    }

    /// Lo que hay que cargar para usarla, si no está siempre cargada.
    pub fn abrir(self) -> Option<(String, FontData)> {
        if matches!(self, Letra::Vorz | Letra::Segoe) {
            return None;
        }
        // Si la han borrado, que su familia exista igual, con la de siempre.
        let siempre = || eframe::fuente(Path::new(r"C:\Windows\Fonts\segoeui.ttf"));
        let mut d = self.archivo().and_then(|a| eframe::fuente(&a)).or_else(siempre)?;
        let mut clave = self.nombre().to_string();
        if let Letra::Otra(f) = self {
            (d.index, clave) = (f.indice, f.clave());
            if !eframe::sirve(&d) {
                d = siempre()?;
            }
        }
        Some((clave, d))
    }
}

impl Fuente {
    /// El archivo también cuenta: dos con el mismo nombre pueden ser distintas.
    fn clave(&self) -> String {
        format!("{}|{}|{}", self.nombre, self.archivo.display(), self.indice)
    }
}

/// Donde se copian las que se añaden desde un archivo.
fn carpeta() -> PathBuf {
    // `letras` ya es de las letras de las canciones.
    crate::datos().join("fuentes")
}

/// Copia ese archivo con los demás. Nada, si no es una letra que se entienda.
pub fn anadir(f: &Path) -> Option<Letra> {
    let b = std::fs::read(f).ok()?;
    if !eframe::sirve(&FontData::from_owned(b.clone())) {
        return None;
    }
    std::fs::create_dir_all(carpeta()).ok()?;
    let a = carpeta().join(f.file_name()?);
    if !a.is_file() {
        std::fs::write(&a, &b).ok()?;
    }
    Some(Letra::otra(Fuente { nombre: nombre_en(&b).or_else(|| Some(f.file_stem()?.to_string_lossy().into_owned()))?, archivo: a, indice: 0 }))
}

/// Las añadidas y las instaladas, cada una en normal y, si la trae, en negrita. Tarda un poco: en otro hilo.
pub fn todas() -> Vec<Letra> {
    let mut v = vec![];
    for e in std::fs::read_dir(carpeta()).into_iter().flatten().flatten() {
        if let Some(b) = std::fs::read(e.path()).ok().filter(|b| eframe::sirve(&FontData::from_owned(b.clone()))) {
            let nombre = nombre_en(&b).unwrap_or_else(|| e.path().file_stem().unwrap_or_default().to_string_lossy().into_owned());
            v.push(Letra::otra(Fuente { nombre, archivo: e.path(), indice: 0 }));
        }
    }
    let mut w = unsafe { instaladas() }.unwrap_or_default();
    w.sort_by_key(|f| f.nombre.to_lowercase());
    w.dedup();
    v.extend(w.into_iter().map(Letra::otra));
    v
}

unsafe fn instaladas() -> windows::core::Result<Vec<Fuente>> {
    let f: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
    let mut c = None;
    f.GetSystemFontCollection(&mut c, false)?;
    let Some(c) = c else { return Ok(vec![]) };
    let mut v: Vec<Fuente> = vec![];
    for i in 0..c.GetFontFamilyCount() {
        let Ok(fam) = c.GetFontFamily(i) else { continue };
        let Some(nombre) = fam.GetFamilyNames().ok().and_then(|n| en_texto(&n)) else { continue };
        let mut normal: Option<PathBuf> = None;
        for (peso, mas) in [(DWRITE_FONT_WEIGHT_NORMAL, ""), (DWRITE_FONT_WEIGHT_BOLD, GRUESA)] {
            let Ok(x) = fam.GetFirstMatchingFont(peso, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL) else { continue };
            // Las de símbolos no traen letras.
            if x.IsSymbolFont().as_bool() || x.GetSimulations() != DWRITE_FONT_SIMULATIONS_NONE {
                continue;
            }
            let Some((archivo, indice)) = de_que_archivo(&x) else { continue };
            // Las variables llevan todos los pesos en el mismo: solo se usa el normal.
            if v.last().is_some_and(|u| normal.as_ref() == Some(&archivo) && u.indice == indice) {
                continue;
            }
            normal.get_or_insert_with(|| archivo.clone());
            v.push(Fuente { nombre: format!("{nombre}{mas}"), archivo, indice });
        }
    }
    Ok(v)
}

unsafe fn en_texto(n: &IDWriteLocalizedStrings) -> Option<String> {
    let (mut i, mut hay) = (0, windows::core::BOOL::default());
    n.FindLocaleName(windows::core::w!("en-us"), &mut i, &mut hay).ok()?;
    let i = if hay.as_bool() { i } else { 0 };
    let mut b = vec![0u16; n.GetStringLength(i).ok()? as usize + 1];
    n.GetString(i, &mut b).ok()?;
    Some(String::from_utf16_lossy(&b[..b.len() - 1]))
}

unsafe fn de_que_archivo(x: &IDWriteFont) -> Option<(PathBuf, u32)> {
    let c = x.CreateFontFace().ok()?;
    let mut n = 1;
    let mut f = [None];
    c.GetFiles(&mut n, Some(f.as_mut_ptr())).ok()?;
    let f = f[0].take()?;
    let (mut k, mut l) = (std::ptr::null_mut(), 0);
    f.GetReferenceKey(&mut k, &mut l).ok()?;
    let c2: IDWriteLocalFontFileLoader = f.GetLoader().ok()?.cast().ok()?;
    let mut b = vec![0u16; c2.GetFilePathLengthFromKey(k, l).ok()? as usize + 1];
    c2.GetFilePathFromKey(k, l, &mut b).ok()?;
    Some((PathBuf::from(String::from_utf16_lossy(&b[..b.len() - 1])), c.GetIndex()))
}

/// El nombre que trae escrito un archivo de letra.
fn nombre_en(b: &[u8]) -> Option<String> {
    let n16 = |i: usize| Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize);
    let n32 = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    let t = (0..n16(4)?).map(|i| 12 + i * 16).find(|i| b.get(*i..i + 4) == Some(b"name"))?;
    let t = n32(t + 8)?;
    let textos = t + n16(t + 4)?;
    // Mejor el nombre completo; si no, el de la familia.
    [4, 16, 1].into_iter().find_map(|cual| {
        (0..n16(t + 2)?).map(|i| t + 6 + i * 12).find_map(|r| {
            if n16(r)? != 3 || n16(r + 6)? != cual {
                return None;
            }
            let d = textos + n16(r + 10)?;
            let v: Vec<u16> = b.get(d..d + n16(r + 8)?)?.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            Some(String::from_utf16_lossy(&v)).filter(|s| !s.trim().is_empty())
        })
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_guardan_y_se_leen() {
        assert_eq!(serde_json::to_string(&Letra::Libro).unwrap(), "\"Libro\"");
        assert_eq!(serde_json::from_str::<Letra>("\"Libro\"").unwrap(), Letra::Libro);
        let l = Letra::otra(Fuente { nombre: "Arial".into(), archivo: r"C:\Windows\Fonts\arial.ttf".into(), indice: 0 });
        assert_eq!(serde_json::from_str::<Letra>(&serde_json::to_string(&l).unwrap()).unwrap(), l);
        assert!(serde_json::from_str::<Letra>("\"Rara\"").is_err());
        let mia = Letra::otra(Fuente { nombre: "Y".into(), archivo: Path::new(&std::env::var("LOCALAPPDATA").unwrap()).join("y.ttf"), indice: 0 });
        let t = serde_json::to_string(&mia).unwrap();
        assert!(t.contains(MIA) && serde_json::from_str::<Letra>(&t).unwrap() == mia, "{t}");
        assert!(mia.abrir().is_some());
        assert!(!Letra::otra(Fuente { nombre: "X".into(), archivo: r"C:\no\hay.ttf".into(), indice: 0 }).esta());
        assert!(!Letra::otra(Fuente { nombre: "X".into(), archivo: r"\\localhost\C$\Windows\Fonts\arial.ttf".into(), indice: 0 }).esta());
    }

    #[test]
    fn las_instaladas_se_abren() {
        let v = todas();
        assert!(v.len() > 40);
        let a = v.iter().find(|l| l.nombre() == "Arial").unwrap();
        assert!(v.iter().any(|l| l.nombre() == "Arial · negrita") && a.esta());
        assert_eq!(nombre_en(&std::fs::read(r"C:\Windows\Fonts\arial.ttf").unwrap()).as_deref(), Some("Arial"));
        for l in &v {
            assert!(l.abrir().is_some(), "{}", l.nombre());
        }
    }
}
