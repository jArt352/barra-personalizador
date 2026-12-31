//! Lo que ha ido pasando desde que arrancó la barra: temporizadores, batería, Wi-Fi y versiones nuevas.
//! Solo mira lo que el vigía ya trae, así que no gasta nada. Los avisos de los demás programas los guarda Windows.

use crate::sistema::Estado;
use crate::tono::{acento, capa};
use crate::{fuerte, glifo, pildora, tinta, tinta_suave, titular};
use eframe::egui::{self, vec2, Align2, CornerRadius, FontId, Sense, Ui};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Cuándo sale la campana en la barra.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Campana {
    No,
    #[default]
    SiHay,
    Siempre,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tipo {
    Temporizador,
    Bateria,
    Red,
    Version,
    Teclas,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Aviso {
    tipo: Tipo,
    hora: String,
    titulo: String,
    texto: String,
}

const TOPE: usize = 30;
const FILA: f32 = 62.0;
const A_LA_VEZ: usize = 6;
/// Un corte más corto no es noticia: pasa al volver de la suspensión o al cambiar de antena.
const CORTE: Duration = Duration::from_secs(15);

#[derive(Default)]
pub struct Avisos {
    lista: Vec<Aviso>,
    pub sin_ver: usize,
    /// El último escalón de batería del que se avisó; 0, ninguno.
    escalon: u8,
    llena: bool,
    con_red: bool,
    sin_red: Option<Instant>,
    /// Ya se ha dicho que no hay red.
    dicho: bool,
}

fn hora() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{}:{:02}", t.wHour, t.wMinute)
}

impl Avisos {
    pub fn poner(&mut self, tipo: Tipo, titulo: &str, texto: String) {
        self.lista.insert(0, Aviso { tipo, hora: hora(), titulo: titulo.into(), texto });
        self.lista.truncate(TOPE);
        self.sin_ver = (self.sin_ver + 1).min(self.lista.len());
    }

    pub fn hay(&self) -> bool {
        !self.lista.is_empty()
    }

    pub fn vaciar(&mut self) {
        self.lista.clear();
        self.sin_ver = 0;
    }

    pub fn mirar(&mut self, e: &Estado) {
        self.mirar_en(e, Instant::now());
    }

    fn mirar_en(&mut self, e: &Estado, ya: Instant) {
        if let Some(b) = e.bateria {
            let ahora = if e.cargando { 0 } else if b <= 10 { 10 } else if b <= 20 { 20 } else { 0 };
            if ahora != 0 && (self.escalon == 0 || ahora < self.escalon) {
                self.poner(Tipo::Bateria, if ahora == 10 { crate::di("Queda muy poca batería") } else { crate::di("Batería baja") }, crate::frase!("Está al {b} %. Conecta el cargador."));
                self.escalon = ahora;
            }
            // Con un margen, para que no se repita si va y viene del 20 al 21.
            if e.cargando || b > 25 {
                self.escalon = 0;
            }
            if e.cargando && b >= 100 && !std::mem::replace(&mut self.llena, true) {
                self.poner(Tipo::Bateria, crate::di("Batería cargada"), crate::di("Ya puedes desconectar el cargador.").into());
            }
            if b < 95 {
                self.llena = false;
            }
        }
        if e.wifi.is_some() {
            if self.dicho {
                if let Some(a) = self.lista.iter_mut().find(|a| a.tipo == Tipo::Red) {
                    a.texto = crate::frase!("Ha vuelto a las {}.", hora());
                }
            }
            (self.con_red, self.sin_red, self.dicho) = (true, None, false);
        } else if self.con_red && !self.dicho {
            let desde = *self.sin_red.get_or_insert(ya);
            if ya.duration_since(desde) >= CORTE {
                self.dicho = true;
                self.poner(Tipo::Red, crate::di("La Wi-Fi se ha desconectado"), crate::di("El equipo sigue sin red.").into());
            }
        }
    }

    /// Lo que mide el panel por dentro, con sus márgenes.
    pub fn medida(&self) -> (f32, f32) {
        (360.0, 120.0 + FILA * self.lista.len().clamp(1, A_LA_VEZ) as f32)
    }

    /// Dice si hay que cerrar el panel y si se han pedido los avisos de Windows.
    pub fn ui(&mut self, ui: &mut Ui) -> (bool, bool) {
        self.sin_ver = 0;
        let ancho = ui.available_width();
        let mut vaciar = false;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(crate::di("Avisos")).font(titular(17.0)).color(tinta()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                vaciar = self.hay() && pildora(ui, crate::di("Vaciar"), None).clicked();
            });
        });
        let alto = FILA * self.lista.len().clamp(1, A_LA_VEZ) as f32;
        egui::ScrollArea::vertical().max_height(alto).auto_shrink([false, false]).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if self.lista.is_empty() {
                let (r, _) = ui.allocate_exact_size(vec2(ancho, FILA - 6.0), Sense::hover());
                ui.painter().text(r.center(), Align2::CENTER_CENTER, crate::di("Nada nuevo"), FontId::proportional(13.0), tinta_suave());
            }
            for a in &self.lista {
                let (r, _) = ui.allocate_exact_size(vec2(ancho, FILA - 6.0), Sense::hover());
                let p = ui.painter();
                p.rect_filled(r, CornerRadius::same(16), capa(1));
                let d = match a.tipo {
                    Tipo::Temporizador => '\u{E916}',
                    Tipo::Bateria => '\u{E83F}',
                    Tipo::Red => '\u{E701}',
                    Tipo::Version => '\u{E896}',
                    Tipo::Teclas => '\u{E765}',
                };
                glifo(p, r.left_center() + vec2(24.0, 0.0), d, 17.0, acento());
                p.text(r.left_center() + vec2(46.0, -9.0), Align2::LEFT_CENTER, &a.titulo, fuerte(13.0), tinta());
                let g = crate::tablero::recortado(ui, &a.texto, 12.0, tinta_suave(), ancho - 60.0);
                ui.painter().galley(r.left_center() + vec2(46.0, 10.0 - g.size().y / 2.0), g, tinta_suave());
                ui.painter().text(r.right_center() + vec2(-14.0, -9.0), Align2::RIGHT_CENTER, &a.hora, FontId::proportional(11.5), tinta_suave());
            }
        });
        if vaciar {
            self.vaciar();
        }
        let de_windows = pildora(ui, crate::di("Notificaciones de Windows"), Some(ancho)).clicked();
        (de_windows || vaciar, de_windows)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn con(b: u8, cargando: bool) -> Estado {
        Estado { bateria: Some(b), cargando, wifi: Some(80), ..Default::default() }
    }

    #[test]
    fn la_bateria_avisa_una_vez_por_escalon() {
        let mut a = Avisos::default();
        for b in [40, 21, 20, 21, 20, 19, 11, 10, 9, 10, 8] {
            a.mirar(&con(b, false));
        }
        assert_eq!(a.lista.iter().map(|x| x.titulo.as_str()).collect::<Vec<_>>(), ["Queda muy poca batería", "Batería baja"]);
        (0..3).for_each(|_| a.mirar(&con(100, true)));
        assert_eq!((a.lista.len(), a.sin_ver), (3, 3));
        // Tras cargarla, vuelve a avisar.
        a.mirar(&con(18, false));
        assert_eq!(a.lista.len(), 4);
    }

    #[test]
    fn un_corte_de_red_breve_no_es_noticia() {
        let (mut a, t) = (Avisos::default(), Instant::now());
        let (si, no) = (Estado { wifi: Some(70), ..Default::default() }, Estado::default());
        // Un equipo que nunca ha tenido wifi no lo echa en falta.
        a.mirar_en(&no, t);
        a.mirar_en(&no, t + Duration::from_secs(60));
        a.mirar_en(&si, t + Duration::from_secs(61));
        a.mirar_en(&no, t + Duration::from_secs(62));
        a.mirar_en(&no, t + Duration::from_secs(70));
        a.mirar_en(&si, t + Duration::from_secs(71));
        assert!(!a.hay());
        for s in [80, 96, 120] {
            a.mirar_en(&no, t + Duration::from_secs(s));
        }
        assert_eq!((a.lista.len(), a.lista[0].texto.as_str()), (1, "El equipo sigue sin red."));
        a.mirar_en(&si, t + Duration::from_secs(200));
        assert!(a.lista.len() == 1 && a.lista[0].texto.starts_with("Ha vuelto"));
    }
}
