//! Guardar la configuración en un archivo y traerla de otro: la barra, el aspecto y los widgets.

use crate::tema::{self, Aspecto};
use crate::widgets::{self, Lista};
use crate::{datos, guardar_en, otras, Ajustes, ZOOM_MAX, ZOOM_MIN};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const DE: &str = "Personalizador, de Vorz";
/// Ninguna copia de verdad se acerca.
const TOPE: u64 = 4 << 20;

#[derive(Serialize, Deserialize)]
struct Copia {
    programa: String,
    version: String,
    barra: Ajustes,
    aspecto: Aspecto,
    widgets: Lista,
}

fn ahora() -> Copia {
    // Lo de antes del último tema solo le sirve a este equipo.
    let widgets = Lista { antes: None, ..Lista::cargar() };
    Copia { programa: DE.into(), version: env!("CARGO_PKG_VERSION").into(), barra: Ajustes { otras: vec![], idioma: String::new(), ..otras::principal() }, aspecto: tema::de_la_principal(), widgets }
}

fn leer(t: &str) -> Result<Copia, String> {
    let c: Copia = serde_json::from_str(t).map_err(|_| crate::di("Ese archivo no es una configuración de Personalizador."))?;
    if c.programa != DE {
        return Err(crate::di("Ese archivo es de otro programa.").into());
    }
    let zoom = if c.barra.zoom.is_finite() { c.barra.zoom.clamp(ZOOM_MIN, ZOOM_MAX) } else { 1.0 };
    Ok(Copia { barra: Ajustes { zoom, ..c.barra }, widgets: Lista { antes: None, ..c.widgets.sana() }, aspecto: c.aspecto.sano(), ..c })
}

fn poner(c: Copia) {
    // La pantalla, las otras barras y la carpeta de fondos son de este equipo, no del que hizo la copia.
    let aqui = otras::principal();
    guardar_en(None, &Ajustes { pantalla: aqui.pantalla, carpeta: aqui.carpeta, otras: aqui.otras, aspecto: None, ..c.barra });
    tema::a_la_principal(c.aspecto);
    let hay = Lista::cargar();
    // Una copia sin temas propios no borra los de aquí.
    let mios = if c.widgets.mios.is_empty() { hay.mios } else { c.widgets.mios };
    Lista { antes: Some(hay.puestos), mios, ..c.widgets }.guardar();
    widgets::avisar(widgets::Que::Lista);
}

fn anterior() -> PathBuf {
    datos().join("antes-de-importar.json")
}

pub fn exportar(a: &Path) -> Result<(), String> {
    let t = serde_json::to_string_pretty(&ahora()).map_err(|e| e.to_string())?;
    std::fs::write(a, t).map_err(|e| crate::frase!("No se ha podido guardar ahí: {e}"))
}

/// Antes guarda la de ahora, para poder volver.
pub fn importar(de: &Path) -> Result<(), String> {
    if std::fs::metadata(de).is_ok_and(|m| m.len() > TOPE) {
        return Err(crate::di("Ese archivo no es una configuración de Personalizador.").into());
    }
    let c = leer(&std::fs::read_to_string(de).map_err(|e| crate::frase!("No se ha podido abrir: {e}"))?)?;
    exportar(&anterior())?;
    crate::win::iniciar_com();
    crate::historial::antes_de_cambiar();
    poner(c);
    Ok(())
}

pub fn se_puede_volver() -> bool {
    anterior().exists()
}

pub fn volver() -> Result<(), String> {
    let c = leer(&std::fs::read_to_string(anterior()).map_err(|e| e.to_string())?)?;
    poner(c);
    let _ = std::fs::remove_file(anterior());
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn va_y_vuelve_igual() {
        let mut c = ahora();
        c.barra.zoom = 0.8;
        c.widgets = serde_json::from_str(r#"{"puestos":[{"id":1,"clase":"Nota","texto":"ñandú «¿?»"}],"fijos":true}"#).unwrap();
        let t = serde_json::to_string_pretty(&c).unwrap();
        let v = leer(&t).unwrap();
        assert_eq!((v.barra.zoom, &v.widgets, v.aspecto), (0.8, &c.widgets, c.aspecto));
        assert_eq!(serde_json::to_string_pretty(&v).unwrap(), t);
    }

    #[test]
    fn lo_ajeno_y_lo_imposible_no_entra() {
        assert!(leer("hola").is_err() && leer("{}").is_err() && leer("[1]").is_err());
        let t = serde_json::to_string(&ahora()).unwrap();
        assert!(leer(&t.replace(DE, "Otro")).is_err());
        let mut v: serde_json::Value = serde_json::from_str(&t).unwrap();
        v["barra"]["zoom"] = 900.into();
        v["widgets"] = serde_json::json!({"puestos": [{"id": 1, "clase": "Reloj", "tam": 1e9, "estilo": 77}]});
        let c = leer(&v.to_string()).unwrap();
        assert_eq!((c.barra.zoom, c.widgets.puestos[0].tam, c.widgets.puestos[0].estilo), (ZOOM_MAX, 2.5, crate::widgets::Clase::Reloj.estilos().len() - 1));
    }
}
