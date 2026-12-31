//! Carpetas de la barra: varias apps ancladas en un solo icono.

use crate::Entrada;

const MARCA: &str = "grupo:";
/// Las que caben en una.
pub const TOPE: usize = 20;

impl Entrada {
    pub fn nueva(nombre: String, ruta: String) -> Self {
        Entrada { nombre, ruta, dentro: vec![] }
    }

    pub fn es_grupo(&self) -> bool {
        self.ruta.starts_with(MARCA)
    }
}

/// Todas las apps, también las de dentro de las carpetas.
pub fn sueltas(v: &[Entrada]) -> impl Iterator<Item = &Entrada> {
    v.iter().flat_map(|a| if a.es_grupo() { &a.dentro[..] } else { std::slice::from_ref(a) })
}

/// Mete una app anclada en una carpeta, o en una nueva que ocupa su sitio.
pub fn meter(v: &mut Vec<Entrada>, ruta: &str, en: Option<&str>) {
    let Some(i) = v.iter().position(|a| a.ruta == ruta && !a.es_grupo()) else { return };
    match en {
        Some(g) => {
            let Some(g) = v.iter().position(|a| a.ruta == g && a.es_grupo() && a.dentro.len() < TOPE) else { return };
            let a = v[i].clone();
            v[g].dentro.push(a);
            v.remove(i);
        }
        None => {
            let n = (1..).find(|n| v.iter().all(|a| a.ruta != format!("{MARCA}{n}"))).unwrap_or(0);
            let a = std::mem::replace(&mut v[i], Entrada::nueva(crate::di("Carpeta").into(), format!("{MARCA}{n}")));
            v[i].dentro.push(a);
        }
    }
}

/// La saca y la deja junto a la carpeta, que desaparece si se queda vacía.
pub fn sacar(v: &mut Vec<Entrada>, ruta: &str) {
    let Some(g) = v.iter().position(|a| a.dentro.iter().any(|d| d.ruta == ruta)) else { return };
    let i = v[g].dentro.iter().position(|d| d.ruta == ruta).unwrap_or(0);
    let a = v[g].dentro.remove(i);
    v.insert(g + 1, a);
    if v[g].dentro.is_empty() {
        v.remove(g);
    }
}

/// Quita la carpeta y deja en su sitio lo que llevaba.
pub fn deshacer(v: &mut Vec<Entrada>, grupo: &str) {
    if let Some(g) = v.iter().position(|a| a.ruta == grupo && a.es_grupo()) {
        let dentro = std::mem::take(&mut v[g].dentro);
        v.splice(g..=g, dentro);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn las_carpetas_no_pierden_apps() {
        let mut v: Vec<Entrada> = ["a", "b", "c", "d"].map(|n| Entrada::nueva(n.into(), format!(r"C:\{n}.lnk"))).to_vec();
        let ver = |v: &[Entrada]| v.iter().map(|a| if a.es_grupo() { format!("[{}]", a.dentro.iter().map(|d| d.nombre.as_str()).collect::<String>()) } else { a.nombre.clone() }).collect::<String>();
        meter(&mut v, r"C:\b.lnk", None);
        assert_eq!(ver(&v), "a[b]cd");
        let g = v[1].ruta.clone();
        meter(&mut v, r"C:\a.lnk", Some(&g));
        meter(&mut v, r"C:\d.lnk", Some(&g));
        meter(&mut v, r"C:\no.lnk", Some(&g));
        meter(&mut v, &g, None);
        assert_eq!(ver(&v), "[bad]c");
        meter(&mut v, r"C:\c.lnk", None);
        assert!(v[1].ruta != g && sueltas(&v).count() == 4);
        // Se guarda y se lee igual; una lista de antes también vale.
        let t = serde_json::to_string(&v).unwrap();
        assert!(serde_json::from_str::<Vec<Entrada>>(&t).unwrap() == v);
        assert!(serde_json::from_str::<Vec<Entrada>>(r#"[{"nombre":"a","ruta":"b"}]"#).unwrap()[0].dentro.is_empty());
        sacar(&mut v, r"C:\c.lnk");
        assert_eq!(ver(&v), "[bad]c");
        sacar(&mut v, r"C:\a.lnk");
        assert_eq!(ver(&v), "[bd]ac");
        deshacer(&mut v, &g);
        assert_eq!(ver(&v), "bdac");
    }
}
