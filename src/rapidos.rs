//! Ajustes rápidos: red, Bluetooth, VPN, captura, temporizador, brillo, volumen y apagado.
//! Lo que tarda (antenas y brillo) se pregunta en otro hilo al abrir el panel, y solo entonces.

use crate::buscador::Orden;
use crate::azul::{self, Aparato};
use crate::cerca::{self, Red, Salida, Sonido};
use crate::sistema::{self, Estado};
use crate::tono::{acento, capa, sobre_acento, sobre_suave, suave};
use crate::vpn::{self, Fallo, Paso, Vpn};
use crate::{blanco, boton_cerrar, deslizador, fuerte, glifo, titular, icono_bateria, icono_volumen, icono_wifi, pildora, tinta, tinta_suave, tinta_viva};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Id, Rect, Sense, Stroke, Ui};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};

const FICHA: f32 = 54.0;
/// Un segundo clic antes de esto es un doble clic, no una confirmación.
const SEGURO: u128 = 600;
const MINUTOS: [u32; 5] = [5, 10, 15, 30, 60];

pub enum Pedido {
    Cerrar,
    Abrir(&'static str),
    Orden(Orden),
    Silencio,
    Volumen(f32),
}

#[derive(Default)]
struct Leido {
    wifi: Option<bool>,
    bluetooth: Option<bool>,
    brillos: Option<Vec<sistema::Brillo>>,
    /// `Some(None)`: Windows no deja verlas.
    redes: Option<Option<Vec<Red>>>,
    aparatos: Option<Option<Vec<Aparato>>>,
    vpn: Option<Vec<Vpn>>,
    /// Las que se están conectando o desconectando, y lo que pasó con las que no pudieron.
    ocupadas: Vec<String>,
    fallos: Vec<(String, Fallo)>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Pagina {
    #[default]
    Inicio,
    Redes,
    Aparatos,
    Vpn,
    Mezclador,
}

#[derive(Default)]
pub struct Rapidos {
    pagina: Pagina,
    sonidos: Vec<Sonido>,
    salidas: Vec<Salida>,
    /// Cuándo se miraron por última vez las redes o los sonidos.
    mirado: Option<Instant>,
    leido: Arc<Mutex<Leido>>,
    /// Cuál de los de abajo espera un segundo clic, y desde cuándo.
    seguro: Option<(usize, Instant)>,
    eligiendo: bool,
    fin: Option<(Instant, u32)>,
}

fn tomar(l: &Mutex<Leido>) -> MutexGuard<'_, Leido> {
    l.lock().unwrap_or_else(|e| e.into_inner())
}

fn antena(que: RadioKind) -> Option<Radio> {
    Radio::GetRadiosAsync().ok()?.get().ok()?.into_iter().find(|r| r.Kind() == Ok(que))
}

/// `None` si el equipo no la tiene o no deja tocarla.
fn encendida(que: RadioKind) -> Option<bool> {
    match antena(que)?.State().ok()? {
        RadioState::On => Some(true),
        RadioState::Off => Some(false),
        _ => None,
    }
}

fn encender(que: RadioKind, si: bool) -> Option<()> {
    if Radio::RequestAccessAsync().ok()?.get().ok()? != RadioAccessStatus::Allowed {
        return None;
    }
    let e = if si { RadioState::On } else { RadioState::Off };
    (antena(que)?.SetStateAsync(e).ok()?.get().ok()? == RadioAccessStatus::Allowed).then_some(())
}

/// «4:09», o «1:02:00» si pasa de una hora.
fn cuenta(s: u64) -> String {
    match s / 3600 {
        0 => format!("{}:{:02}", s / 60, s % 60),
        h => format!("{h}:{:02}:{:02}", s / 60 % 60, s % 60),
    }
}

impl Rapidos {
    pub fn abrir(&mut self, ctx: &egui::Context) {
        (self.seguro, self.eligiendo, self.pagina) = (None, false, Pagina::Inicio);
        let (l, ctx) = (self.leido.clone(), ctx.clone());
        std::thread::spawn(move || {
            let (w, b) = (encendida(RadioKind::WiFi), encendida(RadioKind::Bluetooth));
            {
                let mut g = tomar(&l);
                (g.wifi, g.bluetooth) = (w, b);
            }
            ctx.request_repaint();
            let v = vpn::todas();
            {
                let mut g = tomar(&l);
                g.vpn = Some(v);
                g.fallos.clear();
            }
            ctx.request_repaint();
            let v = sistema::brillos();
            tomar(&l).brillos = Some(v);
            ctx.request_repaint();
        });
    }

    pub fn alto(&self) -> f32 {
        let n = tomar(&self.leido).brillos.as_ref().map_or(1, |b| b.len());
        // Sin ninguno queda una línea que lo dice, y ahí los deslizadores altos necesitan algo más de sitio.
        610.0 + 66.0 * n.saturating_sub(1) as f32 + if n == 0 && crate::tema::aya() { 10.0 } else { 0.0 }
    }

    pub fn empezar(&mut self, minutos: u32) {
        self.fin = Some((Instant::now() + Duration::from_secs(minutos as u64 * 60), minutos));
    }

    /// Los minutos que se pidieron, una vez, cuando se acaban. Mientras, deja encargado que se vuelva a mirar.
    pub fn acabado(&mut self, ctx: &egui::Context) -> Option<u32> {
        let (t, m) = self.fin?;
        let queda = t.saturating_duration_since(Instant::now());
        if queda.is_zero() {
            self.fin = None;
            return Some(m);
        }
        ctx.request_repaint_after(queda + Duration::from_millis(20));
        None
    }

    fn alternar(&self, ctx: &egui::Context, que: RadioKind, si: bool) {
        let (l, ctx) = (self.leido.clone(), ctx.clone());
        std::thread::spawn(move || {
            encender(que, si);
            // Lo que de verdad ha quedado, no lo que se pidió.
            let e = encendida(que);
            let mut g = tomar(&l);
            *(if que == RadioKind::WiFi { &mut g.wifi } else { &mut g.bluetooth }) = e;
            drop(g);
            ctx.request_repaint();
        });
    }

    pub fn ui(&mut self, ui: &mut Ui, st: &Estado) -> Option<Pedido> {
        let mut pedido = None;
        match self.pagina {
            Pagina::Inicio => {}
            Pagina::Redes => return self.redes(ui),
            Pagina::Aparatos => return self.aparatos(ui),
            Pagina::Vpn => return self.vpn(ui),
            Pagina::Mezclador => return self.mezclador(ui),
        }
        self.cabecera(ui, &mut pedido);
        self.fichas(ui, st, &mut pedido);
        ui.add_space(2.0);
        self.brillo(ui);
        self.volumen(ui, st, &mut pedido);
        self.pie(ui, st, &mut pedido);
        pedido
    }

    /// El título de una página, con la flecha para volver.
    fn titulo(&mut self, ui: &mut Ui, texto: &str) -> bool {
        ui.horizontal(|ui| {
            let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
            if resp.hovered() {
                ui.painter().circle_filled(r.center(), 14.0, capa(2));
            }
            let (c, t) = (r.center(), Stroke::new(1.8f32, tinta()));
            ui.painter().line_segment([c + vec2(2.5, -5.5), c + vec2(-3.0, 0.0)], t);
            ui.painter().line_segment([c + vec2(-3.0, 0.0), c + vec2(2.5, 5.5)], t);
            if resp.clicked() {
                self.pagina = Pagina::Inicio;
            }
            ui.label(egui::RichText::new(texto).font(titular(15.0)).color(tinta()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), boton_cerrar).inner
        })
        .inner
    }

    /// Toca volver a mirar.
    fn toca(&mut self, cada: Duration) -> bool {
        let si = self.mirado.is_none_or(|t| t.elapsed() >= cada);
        if si {
            self.mirado = Some(Instant::now());
        }
        si
    }

    fn redes(&mut self, ui: &mut Ui) -> Option<Pedido> {
        let mut pedido = self.titulo(ui, crate::di("Redes Wi-Fi")).then_some(Pedido::Cerrar);
        let nueva = self.mirado.is_none();
        if self.toca(Duration::from_secs(3)) {
            let (l, ctx) = (self.leido.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                if nueva {
                    cerca::buscar_redes();
                }
                let r = cerca::redes();
                tomar(&l).redes = Some(r);
                ctx.request_repaint();
            });
        }
        let redes = tomar(&self.leido).redes.clone();
        let nota = match &redes {
            None => crate::di("Buscando…"),
            Some(None) => crate::di("Windows no deja ver las redes. Puede faltar el permiso de ubicación."),
            Some(Some(v)) if v.is_empty() => crate::di("No se ve ninguna red."),
            _ => "",
        };
        if !nota.is_empty() {
            ui.label(egui::RichText::new(nota).font(FontId::proportional(13.0)).color(tinta_suave()));
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        for r in redes.flatten().unwrap_or_default().into_iter().take(9) {
            let (rc, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
            let p = ui.painter().clone();
            let fondo = match (r.conectada, resp.hovered()) {
                (true, _) => suave(),
                (_, true) => capa(2),
                _ => capa(1),
            };
            p.rect_filled(rc, CornerRadius::same(15), fondo);
            icono_wifi(&p, pos2(rc.left() + 24.0, rc.center().y), Some(r.senal), true, tinta());
            let sub = match (r.conectada, r.conocida(), r.segura) {
                (true, ..) => crate::di("Conectada"),
                (_, true, _) => crate::di("Guardada"),
                (_, _, true) => crate::di("Con contraseña"),
                _ => crate::di("Abierta"),
            };
            let g = crate::tablero::recortado(ui, &r.nombre, 14.0, tinta(), rc.width() - 160.0);
            p.galley(pos2(rc.left() + 46.0, rc.center().y - g.size().y / 2.0), g, tinta());
            p.text(pos2(rc.right() - 14.0, rc.center().y), Align2::RIGHT_CENTER, sub, FontId::proportional(12.0), tinta_suave());
            if resp.clicked() && !r.conectada {
                match r.conocida() {
                    // La contraseña de una red nueva la pide Windows, no este programa.
                    false => pedido = Some(Pedido::Abrir("ms-settings:network-wifi")),
                    true => {
                        std::thread::spawn(move || r.conectar());
                        self.mirado = Some(Instant::now());
                    }
                }
            }
        }
        ui.add_space(4.0);
        if pildora(ui, crate::di("Ajustes de Wi-Fi"), None).clicked() {
            pedido = Some(Pedido::Abrir("ms-settings:network-wifi"));
        }
        pedido
    }

    fn aparatos(&mut self, ui: &mut Ui) -> Option<Pedido> {
        let mut pedido = self.titulo(ui, "Bluetooth").then_some(Pedido::Cerrar);
        // De una en una: hay equipos en los que Windows tarda en contestar.
        static MIRANDO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if self.toca(Duration::from_secs(4)) && !MIRANDO.swap(true, std::sync::atomic::Ordering::Relaxed) {
            let (l, ctx) = (self.leido.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                crate::win::iniciar_com_libre();
                let v = azul::aparatos();
                MIRANDO.store(false, std::sync::atomic::Ordering::Relaxed);
                tomar(&l).aparatos = Some(v);
                ctx.request_repaint();
            });
        }
        let (aparatos, antena) = {
            let g = tomar(&self.leido);
            (g.aparatos.clone(), g.bluetooth)
        };
        let nota = match &aparatos {
            _ if antena == Some(false) => crate::di("El Bluetooth está apagado."),
            None => crate::di("Buscando…"),
            Some(None) => crate::di("Windows no contesta. Prueba en sus ajustes."),
            Some(Some(v)) if v.is_empty() => crate::di("No hay ningún dispositivo emparejado."),
            _ => "",
        };
        if !nota.is_empty() {
            ui.label(egui::RichText::new(nota).font(FontId::proportional(13.0)).color(tinta_suave()));
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        for a in aparatos.flatten().unwrap_or_default().into_iter().filter(|_| antena != Some(false)).take(9) {
            let (rc, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
            let p = ui.painter().clone();
            let fondo = match (a.conectado, resp.hovered() && a.de_sonido) {
                (true, _) => suave(),
                (_, true) => capa(2),
                _ => capa(1),
            };
            p.rect_filled(rc, CornerRadius::same(15), fondo);
            let sub = match (a.conectado, a.de_sonido) {
                (true, true) => crate::di("Conectado · clic: desconectar"),
                (true, false) => crate::di("Conectado"),
                (_, true) => crate::di("Clic: conectar"),
                _ => crate::di("Se conecta solo al usarlo"),
            };
            p.circle_filled(pos2(rc.left() + 20.0, rc.center().y), 4.5, if a.conectado { acento() } else { blanco(60) });
            let g = crate::tablero::recortado(ui, &a.nombre, 14.0, tinta(), rc.width() - 52.0);
            p.galley(rc.left_center() + vec2(38.0, -18.0), g, tinta());
            p.text(rc.left_center() + vec2(38.0, 11.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.0), tinta_suave());
            if a.de_sonido && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                std::thread::spawn(move || {
                    crate::win::iniciar_com_libre();
                    a.conectar(!a.conectado)
                });
                self.mirado = Some(Instant::now());
            }
        }
        ui.add_space(4.0);
        if pildora(ui, crate::di("Ajustes de Bluetooth"), None).clicked() {
            pedido = Some(Pedido::Abrir("ms-settings:bluetooth"));
        }
        pedido
    }

    /// Conecta o desconecta sin parar la barra: puede tardar medio minuto.
    fn mover_vpn(&mut self, ctx: &egui::Context, v: Vpn) {
        {
            let mut g = tomar(&self.leido);
            g.fallos.retain(|f| f.0 != v.nombre);
            // Un segundo clic mientras se conecta la corta, y al dejar de estar apuntada el intento no se cuenta como fallo.
            match (g.ocupadas.iter().position(|n| *n == v.nombre), v.paso) {
                (Some(i), Paso::Entrando) => drop(g.ocupadas.remove(i)),
                (Some(_), _) => return,
                (None, Paso::Entrando) => {}
                (None, _) => g.ocupadas.push(v.nombre.clone()),
            }
        }
        let (l, ctx) = (self.leido.clone(), ctx.clone());
        std::thread::spawn(move || {
            let corta = v.paso != Paso::Fuera;
            let r = if corta { v.desconectar(); Ok(()) } else { v.conectar() };
            let ahora = vpn::todas();
            let mut g = tomar(&l);
            // Si se cortó a propósito, no es un fallo.
            let seguia = g.ocupadas.contains(&v.nombre);
            g.ocupadas.retain(|n| *n != v.nombre);
            if let (Err(f), true) = (r, seguia) {
                g.fallos.push((v.nombre, f));
            }
            g.vpn = Some(ahora);
            drop(g);
            ctx.request_repaint();
        });
    }

    fn vpn(&mut self, ui: &mut Ui) -> Option<Pedido> {
        let mut pedido = self.titulo(ui, "VPN").then_some(Pedido::Cerrar);
        const CADA: Duration = Duration::from_secs(2);
        if self.toca(CADA) {
            let (l, ctx) = (self.leido.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let v = vpn::todas();
                tomar(&l).vpn = Some(v);
                ctx.request_repaint();
            });
        }
        ui.ctx().request_repaint_after(CADA + Duration::from_millis(50));
        let (todas, ocupadas, fallos) = {
            let g = tomar(&self.leido);
            (g.vpn.clone(), g.ocupadas.clone(), g.fallos.clone())
        };
        let hay = todas.is_some();
        let (suyas, otras): (Vec<_>, Vec<_>) = todas.unwrap_or_default().into_iter().partition(Vpn::de_windows);
        let nota = match (hay, suyas.is_empty()) {
            (false, _) => crate::di("Buscando…"),
            (_, true) => crate::di("Windows no tiene ninguna guardada. Añádela una vez en sus ajustes y podrás conectarla desde aquí."),
            _ => "",
        };
        if !nota.is_empty() {
            ui.label(egui::RichText::new(nota).font(FontId::proportional(13.0)).color(tinta_suave()));
        }
        ui.spacing_mut().item_spacing.y = 4.0;
        for v in suyas.into_iter().take(7) {
            let ocupada = ocupadas.contains(&v.nombre);
            let fallo = fallos.iter().find(|f| f.0 == v.nombre).map(|f| f.1);
            let sub = match (v.paso, fallo) {
                (Paso::Dentro, _) if ocupada => crate::di("Desconectando…").into(),
                (Paso::Dentro, _) => crate::di("Conectada · clic: desconectar").into(),
                (Paso::Entrando, _) => crate::di("Conectando… · clic: cancelar").into(),
                _ if ocupada => crate::di("Conectando…").into(),
                (_, Some(f)) => f.dice(),
                _ => crate::di("Clic: conectar").into(),
            };
            if fila_vpn(ui, &v.nombre, &sub, v.paso == Paso::Dentro, true) {
                match fallo {
                    // Los datos los pide Windows, no este programa.
                    Some(Fallo::Pide) if v.paso == Paso::Fuera => pedido = Some(Pedido::Abrir("ms-settings:network-vpn")),
                    _ => self.mover_vpn(ui.ctx(), v),
                }
            }
        }
        if !otras.is_empty() {
            ui.add_space(6.0);
            ui.label(egui::RichText::new(crate::di("De otros programas")).font(FontId::proportional(13.0)).color(tinta_suave()));
            for v in otras.iter().take(4) {
                fila_vpn(ui, &v.nombre, crate::di("Encendida · se maneja en su programa"), true, false);
            }
        }
        ui.add_space(4.0);
        if pildora(ui, crate::di("Añadir o quitar en Windows"), None).clicked() {
            pedido = Some(Pedido::Abrir("ms-settings:network-vpn"));
        }
        pedido
    }

    fn mezclador(&mut self, ui: &mut Ui) -> Option<Pedido> {
        let mut pedido = self.titulo(ui, crate::di("Volumen por aplicación")).then_some(Pedido::Cerrar);
        // Mientras se arrastra uno no se vuelve a leer: daría tirones.
        if !ui.input(|i| i.pointer.any_down()) && self.toca(Duration::from_secs(1)) {
            self.sonidos = cerca::sonidos();
            self.salidas = cerca::salidas();
        }
        // Con una sola no hay nada que elegir.
        if self.salidas.len() > 1 {
            let mut nueva = None;
            ui.label(egui::RichText::new(crate::di("Salida")).font(FontId::proportional(13.0)).color(tinta_suave()));
            for (i, s) in self.salidas.iter().enumerate() {
                let (rc, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                let p = ui.painter().clone();
                p.rect_filled(rc, CornerRadius::same(12), if s.puesta { suave() } else { capa(if resp.hovered() { 2 } else { 1 }) });
                p.circle_filled(pos2(rc.left() + 17.0, rc.center().y), 4.0, if s.puesta { acento() } else { blanco(60) });
                let g = crate::tablero::recortado(ui, &s.nombre, 13.0, tinta(), rc.width() - 44.0);
                p.galley(pos2(rc.left() + 31.0, rc.center().y - g.size().y / 2.0), g, tinta());
                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !s.puesta {
                    nueva = Some(i);
                }
            }
            if let Some(i) = nueva {
                if self.salidas[i].poner().is_ok() {
                    self.salidas.iter_mut().enumerate().for_each(|(k, s)| s.puesta = k == i);
                }
                self.mirado = None;
            }
            ui.add_space(4.0);
        }
        if self.sonidos.is_empty() {
            ui.label(egui::RichText::new(crate::di("Ninguna aplicación tiene sonido abierto.")).font(FontId::proportional(13.0)).color(tinta_suave()));
        }
        for (i, s) in self.sonidos.iter_mut().enumerate() {
            let antes = s.clone();
            let dice = if s.mudo { crate::di("Silenciado").into() } else { format!("{} %", (s.valor * 100.0).round() as i32) };
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            ui.painter().galley(r.min, crate::tablero::recortado(ui, &s.nombre, 13.0, tinta(), r.width() - 80.0), tinta());
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, dice, FontId::proportional(13.0), tinta_suave());
            ui.push_id(("sonido", i), |ui| {
                ui.horizontal(|ui| {
                    let (rc, resp) = ui.allocate_exact_size(vec2(34.0, 28.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().circle_filled(rc.center(), 15.0, capa(2));
                    }
                    icono_volumen(ui.painter(), rc.center(), s.valor, s.mudo, tinta());
                    if resp.clicked() {
                        s.mudo = !s.mudo;
                    }
                    if deslizador(ui, &mut s.valor, ui.available_width()).0 {
                        s.mudo = false;
                    }
                });
            });
            if *s != antes {
                s.poner();
            }
        }
        ui.add_space(4.0);
        if pildora(ui, crate::di("Mezclador de Windows"), None).clicked() {
            pedido = Some(Pedido::Abrir("ms-settings:apps-volume"));
        }
        pedido
    }

    fn cabecera(&mut self, ui: &mut Ui, pedido: &mut Option<Pedido>) {
        ui.horizontal(|ui| {
            if self.eligiendo {
                ui.spacing_mut().item_spacing.x = 6.0;
                for m in MINUTOS {
                    if pildora(ui, &format!("{m} min"), Some(54.0)).clicked() {
                        self.empezar(m);
                        self.eligiendo = false;
                    }
                }
            } else {
                ui.label(egui::RichText::new(crate::di("Ajustes rápidos")).font(titular(16.0)).color(tinta()));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if boton_cerrar(ui) {
                    match std::mem::take(&mut self.eligiendo) {
                        true => {}
                        false => *pedido = Some(Pedido::Cerrar),
                    }
                }
            });
        });
    }

    fn fichas(&mut self, ui: &mut Ui, st: &Estado, pedido: &mut Option<Pedido>) {
        let (wifi, bluetooth) = {
            let g = tomar(&self.leido);
            (g.wifi, g.bluetooth)
        };
        let ancho = (ui.available_width() - 10.0) / 2.0;
        let red = match (&st.ssid, st.wifi, wifi) {
            (_, _, Some(false)) => crate::idioma::di_de("Apagado", "aparato").into(),
            (Some(n), ..) => n.clone(),
            (None, Some(_), _) => crate::di("Conectado").into(),
            _ => crate::di("Sin conexión").into(),
        };
        let azul = match bluetooth {
            Some(true) => crate::idioma::di_de("Encendido", "aparato"),
            Some(false) => crate::idioma::di_de("Apagado", "aparato"),
            None => crate::di("Abrir ajustes"),
        };
        ui.horizontal(|ui| {
            // Pulsar enciende o apaga; la flecha lleva a sus ajustes. Si no se puede tocar, todo lleva a los ajustes.
            let (r, f) = ficha(ui, ancho, '\u{E701}', "Wi-Fi", &red, wifi.unwrap_or(st.wifi.is_some()), wifi.is_some());
            match wifi {
                _ if f => (self.pagina, self.mirado) = (Pagina::Redes, None),
                Some(w) if r.clicked() => self.alternar(ui.ctx(), RadioKind::WiFi, !w),
                None if r.clicked() => *pedido = Some(Pedido::Abrir("ms-settings:network-wifi")),
                _ => {}
            }
            let (r, f) = ficha(ui, ancho, '\u{E702}', "Bluetooth", azul, bluetooth == Some(true), bluetooth.is_some());
            match bluetooth {
                _ if f => (self.pagina, self.mirado) = (Pagina::Aparatos, None),
                Some(b) if r.clicked() => self.alternar(ui.ctx(), RadioKind::Bluetooth, !b),
                None if r.clicked() => *pedido = Some(Pedido::Abrir("ms-settings:bluetooth")),
                _ => {}
            }
        });
        // La que lleva la conexión; si no, lo que haya.
        let v = tomar(&self.leido).vpn.clone().unwrap_or_default();
        let puesta = v.iter().find(|v| v.de_windows() && v.paso == Paso::Dentro).map(|v| v.nombre.clone()).or_else(|| st.vpn.clone().filter(|n| v.iter().any(|v| !v.de_windows() && v.nombre == *n)));
        let privada = match (&puesta, v.iter().filter(|v| v.de_windows()).count()) {
            (Some(n), _) => n.clone(),
            (_, 1) => crate::di("Sin conectar").into(),
            (_, 2..) => crate::di("Elegir una").into(),
            _ if v.is_empty() => crate::di("Sin configurar").into(),
            _ => v.iter().map(|v| v.nombre.as_str()).collect::<Vec<_>>().join(" · "),
        };
        ui.horizontal(|ui| {
            if ficha(ui, ancho, '\u{E705}', "VPN", &privada, puesta.is_some(), false).0.clicked() {
                (self.pagina, self.mirado) = (Pagina::Vpn, None);
            }
            if ficha(ui, ancho, '\u{E704}', crate::di("Zona Wi-Fi"), crate::di("Abrir ajustes"), false, false).0.clicked() {
                *pedido = Some(Pedido::Abrir("ms-settings:network-mobilehotspot"));
            }
        });
        ui.horizontal(|ui| {
            if ficha(ui, ancho, '\u{E7A8}', crate::di("Capturar"), crate::di("Elegir una parte"), false, false).0.clicked() {
                *pedido = Some(Pedido::Orden(Orden::Abrir("ms-screenclip:")));
            }
            let queda = self.fin.map(|(t, _)| t.saturating_duration_since(Instant::now()).as_secs_f32().ceil() as u64);
            let sub = queda.map_or(crate::di("Elegir tiempo").into(), |s| crate::frase!("{} · quitar", cuenta(s)));
            if ficha(ui, ancho, '\u{E916}', crate::di("Temporizador"), &sub, queda.is_some(), false).0.clicked() {
                match queda {
                    Some(_) => self.fin = None,
                    None => self.eligiendo = !self.eligiendo,
                }
            }
        });
        for par in [
            [('\u{F08C}', crate::di("Luz nocturna"), "ms-settings:nightlight"), ('\u{E709}', crate::di("Modo avión"), "ms-settings:network-airplanemode")],
            [('\u{E7F4}', crate::di("Pantalla"), "ms-settings:display"), ('\u{E776}', crate::di("Accesibilidad"), "ms-settings:easeofaccess")],
        ] {
            ui.horizontal(|ui| {
                for (d, n, u) in par {
                    if ficha(ui, ancho, d, n, crate::di("Abrir ajustes"), false, false).0.clicked() {
                        *pedido = Some(Pedido::Abrir(u));
                    }
                }
            });
        }
    }

    fn brillo(&mut self, ui: &mut Ui) {
        let v = tomar(&self.leido).brillos.clone();
        let nota = match &v {
            None => crate::di("Consultando…"),
            Some(v) if v.is_empty() => crate::di("No disponible en esta pantalla"),
            Some(_) => "",
        };
        if !nota.is_empty() {
            rotulo(ui, crate::di("Brillo"), "");
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, nota, FontId::proportional(12.5), tinta_suave());
        }
        let v = v.unwrap_or_default();
        for (i, b) in v.iter().enumerate() {
            let nombre = if v.len() == 1 { crate::di("Brillo").into() } else { crate::frase!("Brillo · {}", b.nombre) };
            let mut x = b.valor;
            let (cambio, suelto) = ui
                .push_id(("brillo", i), |ui| {
                    if crate::tema::aya() {
                        let (r, cambio, suelto) = crate::pluma::deslizador(ui, &mut x, ui.available_width(), GRUESO);
                        glifo(ui.painter(), r.left_center() + vec2(24.0, 0.0), '\u{E706}', 17.0, Color32::WHITE);
                        if v.len() > 1 {
                            ui.painter().galley(r.left_center() + vec2(44.0, -9.0), crate::tablero::recortado(ui, &b.nombre, 12.5, tinta(), r.width() - 110.0), tinta());
                        }
                        cuanto(ui, r, x);
                        return (cambio, suelto);
                    }
                    rotulo(ui, &nombre, &format!("{} %", (b.valor * 100.0).round() as i32));
                    deslizador(ui, &mut x, ui.available_width())
                })
                .inner;
            if cambio {
                if let Some(q) = tomar(&self.leido).brillos.as_mut().and_then(|v| v.get_mut(i)) {
                    q.valor = x;
                }
            }
            if suelto {
                let mut b = b.clone();
                b.valor = x;
                std::thread::spawn(move || b.poner());
            }
        }
    }

    fn volumen(&mut self, ui: &mut Ui, st: &Estado, pedido: &mut Option<Pedido>) {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(crate::di("Volumen")).font(FontId::proportional(13.0)).color(tinta_suave()));
            let t = egui::RichText::new(crate::di("Por aplicación")).font(FontId::proportional(13.0)).color(acento());
            let r = ui.add(egui::Label::new(t).sense(Sense::click())).on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.clicked() {
                (self.pagina, self.mirado) = (Pagina::Mezclador, None);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !crate::tema::aya() {
                    ui.label(egui::RichText::new(format!("{} %", (st.volumen * 100.0).round() as i32)).font(FontId::proportional(13.0)).color(tinta_suave()));
                }
            });
        });
        if crate::tema::aya() {
            let mut v = st.volumen;
            let (r, cambio, _) = crate::pluma::deslizador(ui, &mut v, ui.available_width(), GRUESO);
            // Encima de lo lleno, el botón de silenciar.
            let c = r.left_center() + vec2(24.0, 0.0);
            let resp = ui.interact(Rect::from_center_size(c, vec2(40.0, GRUESO)), Id::new("silencio"), Sense::click());
            if resp.hovered() {
                ui.painter().circle_filled(c, 15.0, Color32::from_white_alpha(20));
            }
            icono_volumen(ui.painter(), c, st.volumen, st.silencio, Color32::WHITE);
            cuanto(ui, r, v);
            if resp.clicked() {
                *pedido = Some(Pedido::Silencio);
            } else if cambio && !resp.is_pointer_button_down_on() {
                *pedido = Some(Pedido::Volumen(v));
            }
            return;
        }
        ui.horizontal(|ui| {
            let (rc, resp) = ui.allocate_exact_size(vec2(34.0, 28.0), Sense::click());
            if resp.hovered() {
                ui.painter().circle_filled(rc.center(), 15.0, capa(2));
            }
            icono_volumen(ui.painter(), rc.center(), st.volumen, st.silencio, tinta());
            if resp.clicked() {
                *pedido = Some(Pedido::Silencio);
            }
            let mut v = st.volumen;
            if deslizador(ui, &mut v, ui.available_width()).0 {
                *pedido = Some(Pedido::Volumen(v));
            }
        });
    }

    fn pie(&mut self, ui: &mut Ui, st: &Estado, pedido: &mut Option<Pedido>) {
        if self.seguro.is_some_and(|(_, t)| t.elapsed().as_secs() >= 5) {
            self.seguro = None;
        }
        const BOTONES: [(char, &str, Orden); 5] = [
            ('\u{E72E}', "Bloquear", Orden::Bloquear),
            ('\u{E708}', "Suspender", Orden::Suspender),
            ('\u{F3B1}', "Cerrar sesión", Orden::CerrarSesion),
            ('\u{E777}', "Reiniciar", Orden::Reiniciar),
            ('\u{E7E8}', "Apagar", Orden::Apagar),
        ];
        let (fila, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        let paso = (fila.width() + 8.0) / BOTONES.len() as f32;
        let mut dicho = None;
        for (i, (dibujo, nombre, orden)) in BOTONES.into_iter().enumerate() {
            let nombre = crate::di(nombre);
            let r = Rect::from_min_size(fila.min + vec2(paso * i as f32, 0.0), vec2(paso - 8.0, 40.0));
            let resp = ui.interact(r, Id::new(("energia", i)), Sense::click());
            let avisa = matches!(self.seguro, Some((j, _)) if j == i);
            let fondo = match (avisa, resp.hovered()) {
                (true, _) if crate::tema::claro() => Color32::from_rgb(246, 178, 172),
                (true, _) => Color32::from_rgb(150, 52, 48),
                (_, s) => capa(if s { 2 } else { 1 }),
            };
            let p = ui.painter();
            p.rect_filled(r, if crate::tema::aya() { crate::pluma::hoja(16) } else { CornerRadius::same(20) }, fondo);
            p.text(r.center(), Align2::CENTER_CENTER, dibujo, FontId::new(17.0, FontFamily::Name("iconos".into())), tinta());
            if avisa {
                dicho = Some(crate::frase!("Pulsa otra vez: {}", nombre.to_lowercase()));
            } else if resp.hovered() && dicho.is_none() {
                dicho = Some(nombre.to_string());
            }
            if resp.clicked() {
                match self.seguro {
                    Some((j, t)) if j == i && t.elapsed().as_millis() < SEGURO => {}
                    Some((j, _)) if j == i => *pedido = Some(Pedido::Orden(orden)),
                    _ if orden.seria() => self.seguro = Some((i, Instant::now())),
                    _ => *pedido = Some(Pedido::Orden(orden)),
                }
            }
        }
        ui.horizontal(|ui| {
            match (&dicho, st.bateria) {
                (Some(d), _) => drop(ui.label(egui::RichText::new(d).font(FontId::proportional(13.0)).color(tinta()))),
                (None, Some(b)) => {
                    let (rc, _) = ui.allocate_exact_size(vec2(34.0, 28.0), Sense::hover());
                    icono_bateria(ui.painter(), rc.center(), b, st.cargando, tinta());
                    let t = format!("{b} %{}", if st.cargando { crate::di(" · cargando") } else { "" });
                    ui.label(egui::RichText::new(t).font(FontId::proportional(13.5)).color(tinta()));
                }
                _ => {}
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pildora(ui, crate::di("Ajustes de Windows"), None).clicked() {
                    *pedido = Some(Pedido::Abrir("ms-settings:"));
                }
            });
        });
    }
}

/// Una VPN de la lista. Dice si se ha pulsado.
fn fila_vpn(ui: &mut Ui, nombre: &str, sub: &str, dentro: bool, se_pulsa: bool) -> bool {
    let (rc, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), if se_pulsa { Sense::click() } else { Sense::hover() });
    let p = ui.painter().clone();
    p.rect_filled(rc, CornerRadius::same(15), if dentro && se_pulsa { suave() } else { capa(if se_pulsa && resp.hovered() { 2 } else { 1 }) });
    p.circle_filled(pos2(rc.left() + 20.0, rc.center().y), 4.5, if dentro { acento() } else { blanco(60) });
    for (y, t, tam, c) in [(-18.0, nombre, 14.0, tinta()), (3.0, sub, 12.0, tinta_suave())] {
        p.galley(rc.left_center() + vec2(38.0, y), crate::tablero::recortado(ui, t, tam, c, rc.width() - 52.0), c);
    }
    se_pulsa && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Lo que miden de alto el brillo y el volumen en «Ayaymama».
const GRUESO: f32 = 40.0;

/// El tanto por ciento, al final de un deslizador grueso. Sobre lo lleno, en blanco.
fn cuanto(ui: &Ui, r: Rect, v: f32) {
    ui.painter().text(r.right_center() - vec2(14.0, 0.0), Align2::RIGHT_CENTER, format!("{}", (v * 100.0).round() as i32), fuerte(13.0), if v > 0.86 { Color32::WHITE } else { tinta() });
}

fn rotulo(ui: &mut Ui, izq: &str, der: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    ui.painter().text(r.left_center(), Align2::LEFT_CENTER, izq, FontId::proportional(13.0), tinta_suave());
    ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, der, FontId::proportional(13.0), tinta_suave());
}

/// Una ficha y, si `flecha`, un botón a la derecha que lleva a sus ajustes. Devuelve también si se ha pulsado la flecha.
fn ficha(ui: &mut Ui, ancho: f32, dibujo: char, titulo: &str, sub: &str, activa: bool, flecha: bool) -> (egui::Response, bool) {
    let (rc, resp) = ui.allocate_exact_size(vec2(ancho, FICHA), Sense::click());
    let lado = Rect::from_min_max(pos2(rc.right() - 34.0, rc.top()), rc.max);
    let otra = flecha.then(|| ui.interact(lado, resp.id.with("ajustes"), Sense::click()));
    let sobre_otra = otra.as_ref().is_some_and(|o| o.hovered());
    let sobre = resp.hovered() && !sobre_otra;
    let p = ui.painter();
    let aya = crate::tema::aya();
    let fondo = if activa { suave() } else { capa(if sobre { 2 } else { 1 }) };
    if aya && activa {
        crate::pluma::brasa(p, rc, 18, sobre);
    } else {
        p.rect_filled(rc, crate::pluma::hoja(18), fondo);
    }
    if activa && sobre && !aya {
        p.rect_filled(rc, CornerRadius::same(18), blanco(10));
    }
    let c = rc.left_center() + vec2(27.0, 0.0);
    let (redondel, dentro) = match (activa, aya) {
        (true, true) => (Color32::from_white_alpha(40), Color32::WHITE),
        (true, false) => (acento(), sobre_acento()),
        _ => (capa(if sobre { 3 } else { 2 }), tinta()),
    };
    p.circle_filled(c, 17.0, redondel);
    glifo(p, c, dibujo, 16.0, dentro);
    let (t1, t2) = if activa && aya { (Color32::WHITE, Color32::from_white_alpha(200)) } else if activa { (sobre_suave(), sobre_suave().gamma_multiply(0.75)) } else { (tinta(), tinta_suave()) };
    let cabe = ancho - 62.0 - if flecha { 24.0 } else { 0.0 };
    p.text(rc.left_center() + vec2(52.0, -8.5), Align2::LEFT_CENTER, titulo, fuerte(13.0), t1);
    p.galley(rc.left_center() + vec2(52.0, 1.5), crate::tablero::recortado(ui, sub, 11.5, t2, cabe), t2);
    if flecha {
        let c = lado.center();
        if sobre_otra {
            p.circle_filled(c, 13.0, blanco(30));
        }
        let t = Stroke::new(1.6f32, if aya && activa { Color32::WHITE } else if sobre_otra { tinta_viva() } else { tinta() });
        p.line_segment([c + vec2(-2.0, -4.5), c + vec2(2.5, 0.0)], t);
        p.line_segment([c + vec2(2.5, 0.0), c + vec2(-2.0, 4.5)], t);
    }
    (resp, otra.is_some_and(|o| o.clicked()))
}

/// Lo que se ve al acabarse el tiempo. Devuelve si se cierra y, si se pide más, cuántos minutos.
pub fn aviso_ui(ui: &mut Ui, minutos: u32) -> (bool, Option<u32>) {
    ui.label(egui::RichText::new(crate::di("Se acabó el tiempo")).font(titular(16.0)).color(tinta()));
    let t = if minutos == 1 { crate::di("Ha pasado 1 minuto.").into() } else { crate::frase!("Han pasado {minutos} minutos.") };
    ui.label(egui::RichText::new(t).font(FontId::proportional(13.5)).color(tinta_suave()));
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let bien = pildora(ui, crate::di("Aceptar"), Some(110.0)).clicked();
        let mas = pildora(ui, crate::di("5 minutos más"), None).clicked();
        (bien || mas, mas.then_some(5))
    })
    .inner
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_temporizador_avisa_una_sola_vez() {
        let ctx = egui::Context::default();
        let mut r = Rapidos::default();
        assert_eq!(r.acabado(&ctx), None);
        r.empezar(5);
        assert_eq!(r.acabado(&ctx), None);
        r.fin = Some((Instant::now(), 5));
        assert_eq!(r.acabado(&ctx), Some(5));
        assert_eq!(r.acabado(&ctx), None);
    }

    #[test]
    fn la_cuenta_se_lee() {
        assert_eq!([cuenta(9), cuenta(249), cuenta(3600), cuenta(3725)], ["0:09", "4:09", "1:00:00", "1:02:05"]);
    }

    /// El panel y la página de las VPN, en `DONDE`, con redes inventadas. No enseña ninguna ventana.
    #[test]
    #[ignore]
    fn en_foto() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        let u = |n: &str, p, w| Vpn::de_prueba(n, p, w);
        let muchas = vec![u("Oficina", Paso::Dentro, true), u("Casa", Paso::Entrando, true), u("Universidad", Paso::Fuera, true), u("Una VPN con un nombre larguísimo que no cabe de ninguna manera", Paso::Fuera, true), u("Otra", Paso::Fuera, true), u("Red del equipo", Paso::Dentro, false)];
        let solo_otra = vec![u("Red del equipo", Paso::Dentro, false)];
        let aya = crate::tema::TEMAS.iter().find(|t| t.0 == "Ayaymama").unwrap().1;
        for (claro, base, dice) in [(false, Default::default(), ""), (true, Default::default(), ""), (false, aya, "-aya"), (true, aya, "-aya"), (false, aya, "-aya-sin-brillo")] {
            crate::tema::usar(crate::tema::Aspecto { luz: if claro { crate::tema::Luz::Claro } else { crate::tema::Luz::Oscuro }, ..base });
            for (n, pagina, v) in [("panel", Pagina::Inicio, &muchas), ("panel-sin", Pagina::Inicio, &vec![]), ("lista", Pagina::Vpn, &muchas), ("vacia", Pagina::Vpn, &vec![]), ("otra", Pagina::Vpn, &solo_otra)] {
                let mut taller = eframe::Taller::default();
                crate::poner_estilo(&taller.ctx);
                crate::colores(&taller.ctx);
                let mut l = eframe::Lamina::nueva(0, 1).unwrap();
                let mut r = Rapidos { pagina, mirado: Some(Instant::now()), ..Default::default() };
                {
                    let mut g = tomar(&r.leido);
                    (g.wifi, g.bluetooth, g.vpn) = (Some(true), Some(true), Some(v.clone()));
                    g.brillos = Some(if dice.is_empty() || dice.ends_with("brillo") { vec![] } else { vec![sistema::Brillo::de_prueba(0.72)] });
                    g.fallos = vec![("Universidad".into(), Fallo::Pide), ("Otra".into(), Fallo::NoContesta)];
                }
                let st = Estado { wifi: Some(80), ssid: Some("Mi casa".into()), bateria: Some(70), vpn: (v.len() > 1).then(|| "Oficina".into()), ..Default::default() };
                let alto = r.alto();
                for _ in 0..2 {
                    taller.dibujar(&mut l, (0, 0), (372, alto as i32), Default::default(), |ctx| {
                        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(capa(0)).inner_margin(18)).show(ctx, |ui| {
                            ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                            r.ui(ui, &st);
                            crate::revisa(ui.ctx(), &format!("rapidos-{n}"));
                            // Lo que ocupa cabe en lo que mide el panel.
                            assert!(ui.min_rect().bottom() <= alto - 14.0, "{n}: {} de {alto}", ui.min_rect().bottom());
                            if n == "panel" {
                                // Y el candado, con los dos dibujos de la barra.
                                let c = pos2(300.0, 24.0);
                                crate::original::wifi(ui.painter(), c, Some(80), true, tinta());
                                crate::candado(ui.painter(), c, &st);
                                icono_wifi(ui.painter(), c - vec2(34.0, 0.0), Some(80), true, tinta());
                                crate::candado(ui.painter(), c - vec2(34.0, 0.0), &st);
                            }
                        });
                    });
                }
                crate::foto(&l, &format!("vpn-{n}{dice}{}", if claro { "-claro" } else { "" }));
            }
        }
    }

    /// Lee las antenas y las deja exactamente como están.
    #[test]
    #[ignore]
    fn antenas() {
        for q in [RadioKind::WiFi, RadioKind::Bluetooth] {
            let e = encendida(q);
            println!("antena {} -> {e:?}, dejarla igual: {:?}", q.0, e.map(|e| encender(q, e)));
            assert_eq!(e, encendida(q));
        }
        println!("brillos {:?}", sistema::brillos());
        println!("escritorios {:?}", sistema::escritorios());
    }
}
