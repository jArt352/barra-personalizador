//! El fondo que canta: la palabra que suena, enorme, sobre un degradado con los colores de la portada o de la barra.
//! Solo se pinta al cambiar de palabra; lo demás lo mueve el compositor de Windows.

use crate::letra::{actual, cantado, Buscador, Letra, Linea};
use crate::lienzo::Lienzo;
use crate::tablero::Tablero;
use crate::tono;
use eframe::egui::{Color32, Context};
use std::time::{Duration, Instant};
use windows::core::{h, Interface, Result};
use windows::Foundation::TimeSpan;
use windows::UI::Color;
use windows::UI::Composition::{
    CompositionBrush, CompositionColorGradientStop, CompositionDrawingSurface, CompositionLinearGradientBrush, CompositionStretch, CompositionSurfaceBrush, Compositor, ContainerVisual, Visual,
};
use windows_numerics::{Vector2, Vector3};

/// Lo que ocupa la palabra, de la pantalla.
const PARTE: (f32, f32) = (0.86, 0.60);
/// Parada este rato, vuelve el fondo de siempre.
const PAUSA: Duration = Duration::from_secs(4);

fn dura(ms: i64) -> TimeSpan {
    TimeSpan { Duration: ms * 10_000 }
}

fn liso(c: Color32) -> Color {
    Color { A: 255, R: c.r(), G: c.g(), B: c.b() }
}

/// La palabra que se está cantando: cuál es y cómo se escribe. Nada, si aún no ha empezado.
fn palabra(l: &Linea, hecho: f32) -> Option<(usize, String)> {
    let mut n = 0.0;
    let mut r = None;
    for (i, q) in l.texto.split_whitespace().enumerate() {
        if hecho <= n && !(i == 0 && hecho > 0.0) {
            break;
        }
        n += q.chars().count() as f32 + 1.0;
        let q = q.trim_matches(|c: char| ",.;:\"«»“”()[]".contains(c));
        // Un guion suelto no es una palabra.
        if q.chars().any(char::is_alphanumeric) {
            r = Some((i, q.to_uppercase()));
        }
    }
    r
}

/// Dentro de cuánto toca otra palabra, como mucho en un segundo.
fn siguiente(l: &Linea, fin: f64, s: f64) -> f64 {
    let ya = palabra(l, cantado(l, fin, s)).map(|p| p.0);
    let mut d = 0.02;
    while d < 1.0 && palabra(l, cantado(l, fin, s + d)).map(|p| p.0) == ya {
        d += 0.01;
    }
    d
}

pub struct Cantar {
    tablero: Tablero,
    letra: Buscador,
    ctx: Context,
    hoja: CompositionDrawingSurface,
    tam: (f32, f32),
    texto: CompositionSurfaceBrush,
    fondo: CompositionLinearGradientBrush,
    paradas: [CompositionColorGradientStop; 2],
    /// Lo escrito, y de qué canción, línea y palabra es.
    escrito: String,
    de: (String, Option<usize>, usize),
    colores: (Color32, Color32),
    portada: Option<(String, (Color32, Color32))>,
    vuelta: bool,
    visuales: Vec<Visual>,
    ultima: Option<Instant>,
}

impl Cantar {
    /// Para pantallas de hasta `an` × `al`.
    pub fn nuevo(c: &Compositor, l: &Lienzo, an: f32, al: f32) -> Result<Self> {
        let tam = ((an * PARTE.0).round(), (al * PARTE.1).round());
        let hoja = l.superficie(tam.0 as u32, tam.1 as u32)?;
        let texto = c.CreateSurfaceBrushWithSurface(&hoja)?;
        texto.SetStretch(CompositionStretch::Uniform)?;
        let fondo = c.CreateLinearGradientBrush()?;
        fondo.SetStartPoint(Vector2 { X: 0.0, Y: 0.1 })?;
        fondo.SetEndPoint(Vector2 { X: 1.0, Y: 0.9 })?;
        let colores = tono::pareja(tono::acento());
        let paradas = [c.CreateColorGradientStopWithOffsetAndColor(0.0, liso(colores.0))?, c.CreateColorGradientStopWithOffsetAndColor(1.0, liso(colores.1))?];
        for p in &paradas {
            fondo.ColorStops()?.Append(p)?;
        }
        let ctx = Context::default();
        let mut tablero = Tablero::default();
        tablero.solo_musica(&ctx, true, 96);
        Ok(Self { tablero, letra: Buscador::sin_unison(), ctx, hoja, tam, texto, fondo, paradas, escrito: String::new(), de: (String::new(), None, 0), colores, portada: None, vuelta: false, visuales: vec![], ultima: None })
    }

    /// Hay música, o la ha habido hace nada.
    pub fn suena(&self) -> bool {
        self.ultima.is_some_and(|t| t.elapsed() < PAUSA)
    }

    /// Lo monta en una pantalla.
    pub fn poner(&mut self, c: &Compositor, caja: &ContainerVisual, an: f32, al: f32) -> Result<()> {
        let f = c.CreateSpriteVisual()?;
        f.SetSize(Vector2 { X: an, Y: al })?;
        f.SetBrush(&self.fondo.cast::<CompositionBrush>()?)?;
        let v = c.CreateSpriteVisual()?;
        let (w, h) = (an * PARTE.0, al * PARTE.1);
        v.SetSize(Vector2 { X: w, Y: h })?;
        v.SetOffset(Vector3 { X: (an - w) / 2.0, Y: (al - h) / 2.0, Z: 0.0 })?;
        v.SetCenterPoint(Vector3 { X: w / 2.0, Y: h / 2.0, Z: 0.0 })?;
        v.SetBrush(&self.texto.cast::<CompositionBrush>()?)?;
        v.SetOpacity(if self.escrito.is_empty() { 0.0 } else { 0.94 })?;
        caja.Children()?.InsertAtTop(&f)?;
        caja.Children()?.InsertAtTop(&v)?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        a.InsertKeyFrame(0.0, 0.0)?;
        a.InsertKeyFrame(1.0, 1.0)?;
        a.SetDuration(dura(600))?;
        caja.StartAnimation(h!("Opacity"), &a)?;
        self.visuales.push(v.cast()?);
        Ok(())
    }

    /// Ya no está en ninguna pantalla.
    pub fn quitar(&mut self) {
        self.visuales.clear();
    }

    fn tenir(&mut self, c: &Compositor) -> Result<()> {
        let v = if self.vuelta { [self.colores.1, self.colores.0] } else { [self.colores.0, self.colores.1] };
        for (p, t) in self.paradas.iter().zip(v) {
            let a = c.CreateColorKeyFrameAnimation()?;
            a.InsertKeyFrame(1.0, liso(t))?;
            a.SetDuration(dura(900))?;
            p.StartAnimation(h!("Color"), &a)?;
        }
        Ok(())
    }

    /// Lo pone al día y dice cuándo hay que volver.
    pub fn paso(&mut self, c: &Compositor, l: &Lienzo, de_la_barra: bool) -> Duration {
        const LUEGO: Duration = Duration::from_millis(600);
        let (m, portada) = self.tablero.suena(&self.ctx);
        if let Some((k, i)) = portada {
            let px: Vec<Color32> = i.pixels().map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect();
            self.portada = Some((k, tono::pareja(tono::de_imagen(&px))));
        }
        let Some(m) = m.filter(|m| m.sonando) else { return LUEGO };
        self.ultima = Some(Instant::now());
        let clave = m.clave();
        let suyos = self.portada.as_ref().filter(|p| p.0 == clave && !de_la_barra).map(|p| p.1);
        let colores = suyos.unwrap_or_else(|| tono::pareja(tono::acento()));
        let s = m.segundo() + 0.08;
        let (de, texto, luego) = match self.letra.de(&self.ctx, &m) {
            Letra::Hay(v) => {
                let i = actual(&v, s);
                let fin = v.get(i.map_or(0, |i| i + 1)).map_or(f64::INFINITY, |l| l.t);
                let hasta = (fin - s).clamp(0.02, 1.0);
                match i.map(|i| &v[i]) {
                    Some(l) => {
                        let fin = if fin.is_finite() { fin } else { l.t + 6.0 };
                        let p = palabra(l, cantado(l, fin, s));
                        let n = p.as_ref().map_or(usize::MAX, |p| p.0);
                        ((clave, i, n), p.map_or(String::new(), |p| p.1), Duration::from_secs_f64(siguiente(l, fin, s).min(hasta)))
                    }
                    None => ((clave, None, 0), String::new(), Duration::from_secs_f64(hasta)),
                }
            }
            // Sin letra, el nombre de la canción.
            _ => ((clave, None, 1), m.titulo.to_uppercase(), LUEGO),
        };
        // El degradado se da la vuelta en cada línea: más a menudo serían destellos.
        let otra = de.1 != self.de.1 && de.1.is_some();
        if colores != self.colores || otra {
            self.vuelta ^= otra;
            self.colores = colores;
            let _ = self.tenir(c);
        }
        if de != self.de {
            let _ = self.cambiar(c, l, &texto);
            self.de = de;
        }
        luego
    }

    fn cambiar(&mut self, c: &Compositor, l: &Lienzo, t: &str) -> Result<()> {
        if t.is_empty() {
            if !std::mem::take(&mut self.escrito).is_empty() {
                let a = c.CreateScalarKeyFrameAnimation()?;
                a.InsertKeyFrame(1.0, 0.0)?;
                a.SetDuration(dura(500))?;
                self.visuales.iter().try_for_each(|v| v.StartAnimation(h!("Opacity"), &a))?;
            }
            return Ok(());
        }
        l.escribir(&self.hoja, t, self.tam.0, self.tam.1)?;
        self.escrito = t.into();
        let (a, e) = (c.CreateScalarKeyFrameAnimation()?, c.CreateVector3KeyFrameAnimation()?);
        a.InsertKeyFrame(0.0, 0.25)?;
        a.InsertKeyFrame(1.0, 0.94)?;
        a.SetDuration(dura(140))?;
        e.InsertKeyFrame(0.0, Vector3 { X: 0.93, Y: 0.93, Z: 1.0 })?;
        e.InsertKeyFrame(1.0, Vector3 { X: 1.0, Y: 1.0, Z: 1.0 })?;
        e.SetDuration(dura(260))?;
        for v in &self.visuales {
            v.StartAnimation(h!("Opacity"), &a)?;
            v.StartAnimation(h!("Scale"), &e)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sale_la_palabra_que_se_canta() {
        let l = Linea { t: 10.0, texto: "«Uno, dos» - ¿tres?".into(), palabras: vec![] };
        assert_eq!(palabra(&l, 0.0), None);
        let v: Vec<_> = [0.5, 5.9, 6.5, 13.5, 40.0].map(|h| palabra(&l, h).unwrap()).into();
        assert_eq!(v, [(0, "UNO".into()), (0, "UNO".into()), (1, "DOS".into()), (3, "¿TRES?".into()), (3, "¿TRES?".into())] as [(usize, String); 5]);
        // Se vuelve justo cuando cambia, y nunca se queda sin volver.
        let (fin, mut s, mut veces) = (14.0, 10.01, 0);
        while s < fin {
            let d = siguiente(&l, fin, s);
            assert!((0.02..1.02).contains(&d));
            (s, veces) = (s + d, veces + 1);
        }
        assert!(veces < 12, "{veces}");
        assert_eq!(palabra(&Linea { t: 0.0, texto: "  ".into(), palabras: vec![] }, 9.0), None);
    }
}
