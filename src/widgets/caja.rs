//! Las cajas de iconos: lo que hay en el escritorio, ordenado por tipos. Los archivos no se mueven de su sitio.

use crate::{iconos, win};
use eframe::egui::{Context, TextureHandle};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_PublicDesktop};

/// Cada cuánto se mira si hay algo nuevo, y solo con la caja a la vista.
pub const RITMO: Duration = Duration::from_secs(4);
/// Lo que se le espera a un icono antes de soltar a quien los carga.
const PACIENCIA: Duration = Duration::from_secs(15);
const OCULTO: u32 = 2;
const DEL_SISTEMA: u32 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Cosa {
    pub ruta: String,
    pub nombre: String,
    tipo: usize,
    cambio: Option<SystemTime>,
}

#[derive(Default)]
pub struct Escritorio {
    cosas: Vec<Cosa>,
    mirado: Option<Instant>,
    tex: HashMap<String, Option<TextureHandle>>,
    /// Carga los iconos en otro proceso, que se cierra al acabar.
    ayudante: Option<(iconos::Ayudante, Instant)>,
    /// Lo que hay bajo el ratón, y en qué caja.
    pub sobre: Option<(u32, String)>,
}

/// En el mismo orden que los estilos de la caja: 1, programas; 2, carpetas; 3, documentos; 4, imágenes y vídeos.
fn tipo(ruta: &Path, carpeta: bool) -> usize {
    if carpeta {
        return 2;
    }
    let e = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match e.as_str() {
        "lnk" | "url" | "exe" | "appref-ms" | "bat" | "cmd" => 1,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "heic" | "psd" | "mp4" | "mov" | "mkv" | "avi" | "webm" => 4,
        _ => 3,
    }
}

fn leer(carpetas: &[PathBuf]) -> Vec<Cosa> {
    use std::os::windows::fs::MetadataExt;
    let mut v: Vec<Cosa> = vec![];
    for a in carpetas.iter().filter_map(|c| std::fs::read_dir(c).ok()).flatten().flatten() {
        let (ruta, Ok(m)) = (a.path(), a.metadata()) else { continue };
        if m.file_attributes() & (OCULTO | DEL_SISTEMA) != 0 {
            continue;
        }
        let t = tipo(&ruta, m.is_dir());
        // Los accesos directos, sin su extensión, como los enseña Windows.
        let nombre = if t == 1 { ruta.file_stem() } else { ruta.file_name() };
        let nombre = nombre.unwrap_or_default().to_string_lossy().into_owned();
        v.push(Cosa { ruta: ruta.to_string_lossy().into_owned(), nombre, tipo: t, cambio: m.modified().ok() });
    }
    v.sort_by_cached_key(|c| (c.tipo != 2, c.nombre.to_lowercase()));
    v
}

impl Escritorio {
    /// Lo que va en una caja de ese estilo; el 0 lo enseña todo.
    pub fn cosas(&self, estilo: usize) -> impl Iterator<Item = &Cosa> {
        self.cosas.iter().filter(move |c| estilo == 0 || c.tipo == estilo)
    }

    pub fn icono(&self, ruta: &str) -> Option<&TextureHandle> {
        self.tex.get(ruta)?.as_ref()
    }

    /// Aún llegan iconos: hay que dibujar aunque la caja esté tapada, para poder soltar a quien los carga.
    pub fn cargando(&self) -> bool {
        self.ayudante.is_some()
    }

    pub fn mirar(&mut self, ctx: &Context) {
        if self.mirado.is_none_or(|t| t.elapsed() >= RITMO - Duration::from_millis(200)) {
            self.mirado = Some(Instant::now());
            let v = leer(&[&FOLDERID_Desktop, &FOLDERID_PublicDesktop].into_iter().filter_map(win::carpeta_conocida).collect::<Vec<_>>());
            if v != self.cosas {
                // Lo que se ha ido o ha cambiado suelta su icono.
                let antes = std::mem::replace(&mut self.cosas, v);
                self.tex.retain(|r, _| self.cosas.iter().any(|c| c.ruta == *r && antes.contains(c)));
                self.pedir(ctx);
            }
        }
        let Some((a, desde)) = &self.ayudante else { return };
        for (ruta, i) in a.listos() {
            if let Some(t) = self.tex.get_mut(&ruta) {
                *t = Some(crate::textura(ctx, &ruta, 64, &i));
            }
        }
        if desde.elapsed() > PACIENCIA || self.tex.values().all(Option::is_some) {
            self.ayudante = None;
        }
    }

    fn pedir(&mut self, ctx: &Context) {
        let faltan: Vec<String> = self.cosas.iter().filter(|c| !self.tex.contains_key(&c.ruta)).map(|c| c.ruta.clone()).collect();
        if faltan.is_empty() {
            return;
        }
        if self.ayudante.is_none() {
            let ctx = ctx.clone();
            self.ayudante = iconos::Ayudante::nuevo(move || crate::despertar(&ctx)).map(|a| (a, Instant::now()));
        }
        if let Some((a, desde)) = &mut self.ayudante {
            *desde = Instant::now();
            for r in faltan {
                a.pedir(&r);
                self.tex.insert(r, None);
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_cosa_en_su_caja() {
        let d = std::env::temp_dir().join(format!("vorz-caja-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Carpeta")).unwrap();
        for f in ["Juego.lnk", "Web.url", "notas.txt", "Foto.PNG", "sin extensión"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let e = Escritorio { cosas: leer(&[d.clone(), d.join("no existe")]), ..Default::default() };
        let en = |i| e.cosas(i).map(|c| c.nombre.as_str()).collect::<Vec<_>>();
        assert_eq!(en(0), ["Carpeta", "Foto.PNG", "Juego", "notas.txt", "sin extensión", "Web"]);
        assert_eq!(en(1), ["Juego", "Web"]);
        assert_eq!(en(2), ["Carpeta"]);
        assert_eq!(en(3), ["notas.txt", "sin extensión"]);
        assert_eq!(en(4), ["Foto.PNG"]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
