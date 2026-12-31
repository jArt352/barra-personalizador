//! «Complementos», en la configuración: los otros programas de Vorz, para instalarlos con un clic.
//! Se bajan de su página de GitHub y solo se abren si son exactamente lo que GitHub dice (SHA-256).

use crate::configuracion::{boton, fila_en, interruptor};
use crate::programas::{Programa, LETRAS, USO};
use crate::{datos, modo, nueva, tinta_suave};
use eframe::egui::{self, pos2, vec2, Color32, Context, FontId, Rect, TextureHandle};
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ERROR: Color32 = Color32::from_rgb(255, 150, 140);

struct Complemento {
    nombre: &'static str,
    detalle: &'static str,
    repo: &'static str,
    archivo: &'static str,
    icono: &'static [u8],
    /// Los flotantes se instalan ellos mismos. El Personalizador es un solo archivo, sin instalador.
    flotante: Option<&'static Programa>,
}

static TODOS: [Complemento; 3] = [
    Complemento {
        nombre: "VorzLetras",
        detalle: "Reproductor flotante con la letra en modo karaoke, para Spotify",
        repo: "vorzletras",
        archivo: "VorzLetras.exe",
        icono: include_bytes!("../assets/vorzletras.png"),
        flotante: Some(&LETRAS),
    },
    Complemento {
        nombre: "VorzTokens",
        detalle: "Uso y límites de Claude, ChatGPT, Gemini y otras IA",
        repo: "vorztokens",
        archivo: "VorzTokens.exe",
        icono: include_bytes!("../assets/vorztokens.png"),
        flotante: Some(&USO),
    },
    Complemento {
        nombre: "Personalizador",
        detalle: "Iconos, carpetas, fondo y sonidos de Windows",
        repo: "personalizador",
        archivo: "Personalizador.exe",
        icono: include_bytes!("../assets/personalizador.png"),
        flotante: None,
    },
];

#[derive(Clone, PartialEq)]
enum Tarea {
    Nada,
    Bajando,
    Instalando,
    Fallo(String),
}

fn exe_personalizador() -> PathBuf {
    PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join(r"Programs\Personalizador\Personalizador.exe")
}

fn acceso_personalizador() -> PathBuf {
    PathBuf::from(std::env::var("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Start Menu\Programs\Personalizador.lnk")
}

impl Complemento {
    fn instalado(&self) -> bool {
        self.flotante.map_or_else(|| exe_personalizador().is_file(), |p| p.instalado())
    }

    /// Lo que se le dice a quien lo usa: qué ha fallado, sin detalles técnicos.
    fn instalar(&self, avisar: impl Fn(Tarea)) -> Result<(), &'static str> {
        let apuntar = |e: String| {
            let _ = std::fs::write(datos().join("dock-error.txt"), format!("{}: {e}", self.nombre));
        };
        let b = nueva::bajar_programa(self.repo, self.archivo).map_err(|e| {
            apuntar(e);
            crate::di("No se pudo descargar. Comprueba la conexión y vuelve a intentarlo")
        })?;
        avisar(Tarea::Instalando);
        self.poner(b).map_err(|e| {
            apuntar(e);
            crate::di("No se pudo instalar. Vuelve a intentarlo")
        })
    }

    fn poner(&self, b: Vec<u8>) -> Result<(), String> {
        let texto = |e: std::io::Error| e.to_string();
        if self.flotante.is_none() {
            let exe = exe_personalizador();
            let copia = exe.with_extension("nuevo");
            std::fs::create_dir_all(exe.parent().unwrap_or(&exe)).map_err(texto)?;
            std::fs::write(&copia, b).and_then(|_| std::fs::rename(&copia, &exe)).map_err(texto)?;
            return modo::acceso(&acceso_personalizador(), &exe, "", self.detalle);
        }
        let carpeta = datos().join("complementos");
        let f = carpeta.join(self.archivo);
        std::fs::create_dir_all(&carpeta).and_then(|_| std::fs::write(&f, b)).map_err(texto)?;
        let r = Command::new(&f).arg("--instalar").status();
        let _ = std::fs::remove_dir_all(&carpeta);
        match r {
            Ok(s) if s.success() && self.instalado() => Ok(()),
            Ok(s) => Err(format!("instalar: {s}")),
            Err(e) => Err(format!("instalar: {e}")),
        }
    }
}

pub struct Complementos {
    iconos: Vec<Option<TextureHandle>>,
    tareas: Arc<Mutex<[Tarea; 3]>>,
    /// (instalado, activado) de cada uno.
    como: [(bool, bool); 3],
    /// El otro programa tarda un momento en apuntar un cambio.
    mirar: Instant,
    pub ajenos: crate::widgets::ajeno::Pagina,
}

impl Complementos {
    pub fn nuevo(ctx: &Context) -> Self {
        let icono = |c: &Complemento| image::load_from_memory(c.icono).ok().map(|i| crate::textura(ctx, c.nombre, 0, &i.to_rgba8()));
        Complementos {
            iconos: TODOS.iter().map(icono).collect(),
            tareas: Arc::new(Mutex::new([const { Tarea::Nada }; 3])),
            como: Default::default(),
            mirar: Instant::now(),
            ajenos: Default::default(),
        }
    }

    fn instalar(&self, i: usize, ctx: &Context) {
        self.tareas.lock().unwrap()[i] = Tarea::Bajando;
        ctx.request_repaint();
        let (tareas, ctx) = (self.tareas.clone(), ctx.clone());
        std::thread::spawn(move || {
            let avisar = |t: Tarea| {
                tareas.lock().unwrap()[i] = t;
                ctx.request_repaint();
            };
            let r = TODOS[i].instalar(avisar);
            avisar(r.map_or_else(|e| Tarea::Fallo(e.into()), |_| Tarea::Nada));
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        self.ajenos.ui(ui);
        ui.add_space(6.0);
        ui.label(egui::RichText::new(crate::di("Otros programas de Vorz, gratuitos. Se descargan de su página de GitHub al instalarlos.")).size(13.0).color(tinta_suave()));
        let tareas = self.tareas.lock().unwrap().clone();
        if Instant::now() >= self.mirar {
            self.mirar = Instant::now() + Duration::from_millis(600);
            self.como = std::array::from_fn(|i| (TODOS[i].instalado(), TODOS[i].flotante.is_some_and(|p| p.activo())));
        }
        if tareas.iter().any(|t| matches!(t, Tarea::Bajando | Tarea::Instalando)) {
            // Para que al acabar ya se sepa que está.
            self.mirar = Instant::now();
        }
        for (i, c) in TODOS.iter().enumerate() {
            let (instalado, activo) = self.como[i];
            let (sub, tono) = match &tareas[i] {
                Tarea::Fallo(e) => (e.as_str(), crate::tono::vivo(ERROR)),
                _ => (crate::di(c.detalle), tinta_suave()),
            };
            let r = fila_en(ui, 52.0, c.nombre, sub, tono, |ui| {
                let ocupado = |ui: &mut egui::Ui, t: &str| {
                    ui.label(egui::RichText::new(t).font(FontId::proportional(13.0)).color(tinta_suave()));
                };
                match &tareas[i] {
                    Tarea::Bajando => ocupado(ui, crate::di("Descargando…")),
                    Tarea::Instalando => ocupado(ui, crate::di("Instalando…")),
                    _ if !instalado => {
                        if boton(ui, crate::di("Instalar"), true) {
                            self.instalar(i, ui.ctx());
                        }
                    }
                    _ => match c.flotante {
                        Some(p) => {
                            let mut v = activo;
                            if interruptor(ui, &mut v) {
                                p.poner(v);
                                self.como[i].1 = v;
                                self.mirar = Instant::now() + Duration::from_millis(1500);
                            }
                        }
                        None => {
                            if boton(ui, crate::di("Abrir"), true) {
                                let _ = Command::new(exe_personalizador()).spawn();
                            }
                            if boton(ui, crate::di("Quitar"), false) {
                                // Abierto no se puede borrar.
                                let r = std::fs::remove_file(exe_personalizador());
                                if r.is_ok() {
                                    let _ = std::fs::remove_file(acceso_personalizador());
                                }
                                self.tareas.lock().unwrap()[i] =
                                    r.map_or_else(|_| Tarea::Fallo(crate::di("No se pudo quitar. Ciérralo y vuelve a intentarlo").into()), |_| Tarea::Nada);
                                self.mirar = Instant::now();
                                ui.ctx().request_repaint();
                            }
                        }
                    },
                }
            });
            if let Some(t) = &self.iconos[i] {
                let m = Rect::from_center_size(r.left_center() + vec2(32.0, 0.0), vec2(32.0, 32.0));
                ui.painter().image(t.id(), m, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn iconos() {
        assert!(TODOS.iter().all(|c| image::load_from_memory(c.icono).is_ok()));
    }

    /// Con las páginas de verdad: los tres se bajan y se comprueban.
    #[test]
    #[ignore]
    fn en_github() {
        for c in &TODOS {
            let b = nueva::bajar_programa(c.repo, c.archivo).unwrap();
            println!("{} {} bytes", c.nombre, b.len());
            assert_eq!(&b[..2], b"MZ");
        }
    }
}
