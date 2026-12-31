//! Ventana de configuración de la barra: elegir barra, posición, tamaño y fondo, y los complementos.

use crate::gasto::{self, Bateria, Motivo, Perfil};
use crate::logo;
use crate::med::{self, Logo, Raton};
use crate::teclado;
use crate::tema::{self, Aspecto, Color, Diseno, Forma, Luz, Material, Variante};
use crate::tono::{self, acento, capa, sobre_acento, sobre_suave, suave};
use crate::archivos;
use crate::animaciones::{self, Animaciones};
use crate::avisos::Campana;
use crate::complementos::Complementos;
use crate::copia;
use crate::escena::Escena;
use crate::historial::Historial;
use crate::fondos::Fondos;
use crate::lateral::Modo as Lateral;
use crate::modo::{self, Modo};
use crate::pantallas;
use crate::widgets;
use crate::{
    blanco, cargar_ajustes, deslizador, fuerte, glifo, guardar_en, guardar_todo, otras, titular, poner_estilo, Ajustes, Borde, tinta_suave, tinta,
    ZOOM_MAX, ZOOM_MIN,
};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Context, CornerRadius, FontId, Painter, Rect, Sense, Stroke, StrokeKind,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetPropW, RemovePropW, SetForegroundWindow, SetPropW, ShowWindow, SW_RESTORE};

pub const TITULO: &str = "Configuración de la barra de tareas";
/// Lo que ocupan las secciones, a la izquierda.
const LADO: f32 = 196.0;

#[derive(Clone, Copy, PartialEq)]
enum Pestana {
    Barra,
    Botones,
    Atajos,
    Aspecto,
    Escritorio,
    Fondos,
    Complementos,
    Plantillas,
    Historial,
    Rendimiento,
}

const SECCIONES: [(char, &str, Pestana); 10] = [
    ('\u{E90D}', "Barra", Pestana::Barra),
    ('\u{E76E}', "Botones", Pestana::Botones),
    ('\u{E765}', "Atajos", Pestana::Atajos),
    ('\u{E771}', "Aspecto", Pestana::Aspecto),
    ('\u{E8A9}', "Plantillas", Pestana::Plantillas),
    ('\u{E7F4}', "Escritorio", Pestana::Escritorio),
    ('\u{E91B}', "Fondos", Pestana::Fondos),
    ('\u{E81C}', "Historial", Pestana::Historial),
    ('\u{EC4A}', "Rendimiento", Pestana::Rendimiento),
    ('\u{E71D}', "Complementos", Pestana::Complementos),
];

/// Lo que encuentra el buscador: dónde está, cómo se llama la fila y otras palabras con las que se puede buscar.
const OPCIONES: [(Pestana, &str, &str); 91] = [
    (Pestana::Barra, "Idioma", "language lengua traducir español inglés english português français deutsch italiano"),
    (Pestana::Rendimiento, "Máximo rendimiento", "perfil ahorrar gastar menos rapido ligero consumo"),
    (Pestana::Rendimiento, "Equilibrado", "perfil rendimiento normal"),
    (Pestana::Rendimiento, "Visual", "perfil rendimiento efectos fluido fps"),
    (Pestana::Rendimiento, "Con la batería", "ahorro enchufado cargador portatil energia"),
    (Pestana::Rendimiento, "A pantalla completa", "juego jugar video gaming"),
    (Pestana::Barra, "Posición", "borde lado izquierda derecha arriba abajo mover"),
    (Pestana::Barra, "Pantalla", "monitor segunda hdmi otra barra cada"),
    (Pestana::Barra, "Al pasar el ratón", "hover efecto ampliar resaltar iconos crecen animacion"),
    (Pestana::Barra, "Animaciones", "movimiento transiciones rendimiento ahorrar"),
    (Pestana::Barra, "Tamaño", "zoom escala pequeña grande"),
    (Pestana::Barra, "Tamaño de los iconos", "escala grandes pequeños"),
    (Pestana::Barra, "Al iniciar sesión", "animacion bienvenida saludo logotipo inicio arranque"),
    (Pestana::Barra, "Al apagar", "animacion despedida reiniciar cerrar sesion"),
    (Pestana::Barra, "Al enchufar", "animacion cargador bateria carga enchufe"),
    (Pestana::Barra, "Ocultar la barra", "esconder automaticamente autohide pantalla completa"),
    (Pestana::Barra, "Ventanas abiertas", "monitor pantalla programas filtro"),
    (Pestana::Barra, "Fondo adaptable", "color degradado ambiente ventana"),
    (Pestana::Barra, "Colores del fondo de pantalla", "vorzletras vorztokens acento"),
    (Pestana::Barra, "Actualizar el programa solo", "version nueva actualizacion automatica"),
    (Pestana::Barra, "Exportar la configuración", "guardar copia seguridad respaldo archivo"),
    (Pestana::Barra, "Importar una configuración", "traer restaurar abrir copia archivo"),
    (Pestana::Botones, "Botón de inicio", "logo icono imagen lanzador gif animado movimiento"),
    (Pestana::Botones, "Fecha en el reloj", "dia mes hora"),
    (Pestana::Botones, "Segundos en el reloj", "hora segundero"),
    (Pestana::Botones, "Formato de la hora", "12 24 horas am pm"),
    (Pestana::Botones, "Botón de apagado", "reiniciar suspender bloquear energia"),
    (Pestana::Atajos, "Añadir un atajo", "teclado teclas combinacion propio abrir programa carpeta pagina web accion hotkey"),
    (Pestana::Atajos, "Windows + número", "tecla atajo teclado numeros abrir programa"),
    (Pestana::Atajos, "Abrir el lanzador", "tecla atajo teclado windows alt espacio menu inicio buscar"),
    (Pestana::Botones, "Rueda del ratón", "scroll desplazar volumen escritorios"),
    (Pestana::Botones, "Escritorios virtuales", "workspaces numeros"),
    (Pestana::Botones, "Temperatura", "clima tiempo grados ciudad"),
    (Pestana::Botones, "Título de la ventana", "nombre programa activo"),
    (Pestana::Botones, "Programas en segundo plano", "bandeja ocultos flecha tray"),
    (Pestana::Botones, "Campana de avisos", "notificaciones centro bateria"),
    (Pestana::Botones, "Repisa", "archivos carpetas arrastrar soltar guardar estante bandeja drop"),
    (Pestana::Botones, "Vaciar al arrastrar", "repisa archivos quitar"),
    (Pestana::Botones, "Bloq Mayús", "mayusculas caps lock teclado indicador"),
    (Pestana::Botones, "Control en el borde", "volumen brillo lateral osd"),
    (Pestana::Aspecto, "Temas de la barra", "vorz bloques nieve islas grafito bosque neon papel medianoche cereza atardecer estilos"),
    (Pestana::Aspecto, "Color", "acento tono"),
    (Pestana::Aspecto, "Tu color", "personalizado matiz arcoiris"),
    (Pestana::Aspecto, "Variante del color", "viva suave pastel profunda neutra gris duo mono monocromo pura negro oled paleta"),
    (Pestana::Aspecto, "Modo", "oscuro claro noche dia"),
    (Pestana::Aspecto, "Diseño", "original bloques"),
    (Pestana::Aspecto, "Forma", "flotante islas pegada completa redondeada"),
    (Pestana::Aspecto, "Material", "cristal vidrio solido transparente blur"),
    (Pestana::Aspecto, "Transparencia", "opacidad cristal"),
    (Pestana::Aspecto, "Esquinas de la barra", "redondeo rectas radio"),
    (Pestana::Aspecto, "Marco de la pantalla", "borde esquinas redondeadas"),
    (Pestana::Botones, "Orden de los botones", "mover reordenar quitar wifi idioma bateria volumen"),
    (Pestana::Aspecto, "Marco de neón", "luz led rgb borde animado"),
    (Pestana::Escritorio, "Visualizador", "widget sonido espectro barras ecualizador musica grosor suavidad sensibilidad graves agudos"),
    (Pestana::Escritorio, "Tus temas", "guardar plantilla propia conjunto widgets"),
    (Pestana::Escritorio, "Reloj", "widget hora agujas digital"),
    (Pestana::Escritorio, "Horas", "widget hora suelta separada reloj contorno"),
    (Pestana::Escritorio, "Minutos", "widget minuto suelto separado reloj contorno"),
    (Pestana::Escritorio, "Fecha", "widget dia mes año semana luna fase sello hoja"),
    (Pestana::Escritorio, "Separar horas y minutos", "reloj piezas sueltas partir"),
    (Pestana::Escritorio, "Calendario", "widget mes dia fecha"),
    (Pestana::Escritorio, "El tiempo", "widget clima pronostico ciudad"),
    (Pestana::Escritorio, "Música", "widget cancion spotify vinilo poster onda portada"),
    (Pestana::Escritorio, "Equipo", "widget procesador memoria cpu ram disco"),
    (Pestana::Escritorio, "Nota", "widget apuntes texto escribir"),
    (Pestana::Escritorio, "Texto", "widget rotulo frase letra fuente"),
    (Pestana::Escritorio, "Caja de iconos", "widget ordenar archivos carpetas"),
    (Pestana::Plantillas, "Plantillas de Vorz", "escritorio completo todo de una vez un clic escena barra widgets fondo conjunto galeria plantilla"),
    (Pestana::Plantillas, "Guardar tu escritorio", "plantilla propia mia copia compartir exportar tema archivo"),
    (Pestana::Plantillas, "Añadir una plantilla", "importar abrir tema archivo vorztema compartida"),
    (Pestana::Escritorio, "Temas de escritorio", "conjunto colocar widgets"),
    (Pestana::Escritorio, "Editar en el escritorio", "inclinar inclinacion 3d perspectiva girar tamaño letra fuente tipografia widget"),
    (Pestana::Escritorio, "Usar este fondo en todos", "cristal liquido vidrio liquid glass solido transparente refraccion"),
    (Pestana::Fondos, "Figura del fondo", "pincel corregir pintar profundidad delante detras silueta recortar persona"),
    (Pestana::Escritorio, "Figura", "detras del fondo profundidad reloj delante widget ilustracion foto propia persona capa depth"),
    (Pestana::Escritorio, "Buscar las letras en", "cancion servidor lrclib unison karaoke palabra"),
    (Pestana::Escritorio, "Fijar en su sitio", "bloquear mover widgets"),
    (Pestana::Escritorio, "Ocultar los iconos de Windows", "escritorio limpio"),
    (Pestana::Fondos, "Fondo de pantalla", "wallpaper imagen foto monitor"),
    (Pestana::Fondos, "Fondos de Vorz", "ilustraciones lago ave cerezo velero surfista caballero flautista esqueleto acampada furgoneta casa arbol rio barca ballena zorro globo gato luna sencillos ciudad valle santuario neon nubes isla aurora montana dunas pliegues horizonte esferas relieve pixeles nebulosa papel paisajes gama colores tono paleta noche atardecer bosque vino gris"),
    (Pestana::Fondos, "Fondo con movimiento", "animado video gif letra cancion musica nieve lluvia estrellas aurora luciernagas burbujas petalos live"),
    (Pestana::Fondos, "Cambiar solo", "siguiente rotar presentacion automatico cada hora dia aleatorio"),
    (Pestana::Fondos, "Colores de la letra", "cancion portada musica"),
    (Pestana::Fondos, "Ajuste", "rellenar centrar mosaico extender"),
    (Pestana::Fondos, "Imágenes", "carpeta fotos windows"),
    (Pestana::Historial, "Últimos 30 cambios", "historial volver atras anterior deshacer recuperar restaurar copia configuracion"),
    (Pestana::Complementos, "Añadir desde un archivo", "complemento plugin extension widget otras personas instalar"),
    (Pestana::Complementos, "Añadir desde un enlace", "complemento plugin extension widget github descargar"),
    (Pestana::Complementos, "Crear uno", "complemento plugin guia ejemplo programar"),
    (Pestana::Complementos, "VorzLetras", "letra cancion karaoke spotify"),
    (Pestana::Complementos, "VorzTokens", "uso limites ia claude chatgpt gemini"),
];

/// En minúsculas y sin tildes, para que dé igual cómo se escriba.
pub fn llano(t: &str) -> String {
    crate::buscador::llano(t)
}

/// Las que tienen todas las palabras, delante las que las llevan en el nombre.
fn buscar(t: &str) -> Vec<&'static (Pestana, &'static str, &'static str)> {
    let t = llano(t);
    let palabras: Vec<&str> = t.split_whitespace().collect();
    if palabras.is_empty() {
        return vec![];
    }
    let puntos = |o: &(Pestana, &str, &str)| {
        let (n, mas) = (llano(crate::di(o.1)), llano(&format!("{} {}", o.1, o.2)));
        // Vale el principio de cada palabra: «ram» no es «programa».
        let empieza = |en: &str, p: &str| en.split(' ').any(|x| x.starts_with(p));
        palabras.iter().map(|p| if n.split(' ').any(|x| x == *p) { Some(0) } else if empieza(&n, p) { Some(1) } else { empieza(&mas, p).then_some(2) }).sum::<Option<u32>>()
    };
    let mut v: Vec<_> = OPCIONES.iter().filter_map(|o| Some((puntos(o)?, o))).collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).collect()
}

/// La opción a la que se acaba de llegar buscándola.
pub fn lo_buscado(ctx: &Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<(String, f64, bool)>(buscada())).filter(|b| !b.2).map(|b| b.0)
}

fn buscada() -> egui::Id {
    egui::Id::new("fila buscada")
}

/// La ventana de la configuración, para lo que se abra encima.
pub fn ventana() -> isize {
    la_ventana().map_or(0, |h| h.0 as isize)
}

/// Se abrió con el título en el idioma que hubiera entonces.
pub fn la_ventana() -> windows::core::Result<windows::Win32::Foundation::HWND> {
    static TITULOS: std::sync::OnceLock<Vec<HSTRING>> = std::sync::OnceLock::new();
    let v = TITULOS.get_or_init(|| crate::idioma::en_todas(TITULO).into_iter().map(HSTRING::from).collect());
    v.iter().find_map(|t| unsafe { FindWindowW(PCWSTR::null(), t) }.ok()).ok_or_else(windows::core::Error::empty)
}

struct Ventana {
    modo: Modo,
    ajustes: Ajustes,
    ocupado: Arc<AtomicBool>,
    /// El color que tiene puesto.
    titulo: Option<Color32>,
    complementos: Complementos,
    pestana: Pestana,
    widgets: widgets::Lista,
    /// El widget del que se están viendo todas las opciones; 0, ninguno.
    abierto: u32,
    /// Se crea la primera vez que se mira.
    fondos: Option<Fondos>,
    escena: Option<Escena>,
    historial: Option<Historial>,
    atajos: Option<teclado::Pagina>,
    gasto: Consumo,
    busca: String,
    /// Cómo ha ido lo de exportar o importar.
    copia: (Sender<Result<&'static str, String>>, Receiver<Result<&'static str, String>>),
    dicho: Option<Result<&'static str, String>>,
    /// El logo de Vorz, quien hace el programa.
    vorz: Option<egui::TextureHandle>,
}

/// La barra de título, del mismo color que la ventana.
fn pintar_titulo(f: Color32) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE};
    unsafe {
        let Ok(h) = la_ventana() else { return false };
        let fondo = f.r() as u32 | (f.g() as u32) << 8 | (f.b() as u32) << 16;
        let claro = tema::claro() as i32;
        let canto = if tema::claro() { 0x00D8_D2CEu32 } else { 0x0040_3A36 };
        // El texto y los botones de la barra de título.
        let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &(1 - claro) as *const i32 as *const _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &fondo as *const u32 as *const _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWA_BORDER_COLOR, &canto as *const u32 as *const _, 4);
        true
    }
}

/// Lo que cabe en la pantalla, sin la barra de título.
fn alto_libre() -> f32 {
    use windows::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSY};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CYSCREEN};
    unsafe {
        let d = GetDC(None);
        let ppp = GetDeviceCaps(Some(d), LOGPIXELSY) as f32 / 96.0;
        ReleaseDC(None, d);
        GetSystemMetrics(SM_CYSCREEN) as f32 / ppp.max(1.0) - 48.0
    }
}

/// Una propiedad de la ventana: la sección que se ha pedido desde fuera, más uno.
const PEDIDA: PCWSTR = windows::core::w!("VorzSeccion");

/// En la sección que se pida: «botones», «atajos», «aspecto», «widgets», «plantillas», «fondos», «historial», «rendimiento» o la primera.
pub fn abrir(en: &str) -> eframe::Result {
    let en = match en {
        "botones" => Pestana::Botones,
        "atajos" => Pestana::Atajos,
        "aspecto" => Pestana::Aspecto,
        "widgets" => Pestana::Escritorio,
        "plantillas" => Pestana::Plantillas,
        "historial" => Pestana::Historial,
        "fondos" => Pestana::Fondos,
        "rendimiento" => Pestana::Rendimiento,
        _ => Pestana::Barra,
    };
    // Una sola ventana: si ya está abierta, se trae al frente.
    unsafe {
        if let Ok(h) = la_ventana() {
            // Que enseñe lo que se ha pedido ahora.
            let _ = SetPropW(h, PEDIDA, Some(HANDLE((en as usize + 1) as *mut _)));
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
            return Ok(());
        }
    }
    let mut icono = egui::IconData::default();
    if let Ok(i) = image::load_from_memory(include_bytes!("../assets/barra.ico")) {
        let i = i.to_rgba8();
        icono = egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() };
    }
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(crate::di(TITULO))
            .with_icon(icono)
            .with_inner_size([LADO + 552.0 + 48.0, 690f32.min(alto_libre())])
            .with_resizable(false)
            .with_maximize_button(false),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        crate::di(TITULO),
        opciones,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            crate::seguir_fondo(&cc.egui_ctx);
            // Como la principal, aunque se abra desde otra barra.
            pantallas::elegir(&cargar_ajustes().pantalla);
            poner_estilo(&cc.egui_ctx);
            let vorz = image::load_from_memory(include_bytes!("../assets/vorz.png")).ok().map(|i| crate::textura(&cc.egui_ctx, "vorz", 0, &i.to_rgba8()));
            Ok(Box::new(Ventana { vorz, ..Ventana::nueva(&cc.egui_ctx, en) }))
        }),
    )
}

/// Cierra esta ventana si está abierta, para poder cambiar el programa.
pub fn cerrar() {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
    unsafe {
        if let Ok(h) = la_ventana() {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    }
}

/// La barra con ese aspecto, sobre una pantalla en miniatura.
pub fn barrita(p: &Painter, r: Rect, a: &Aspecto, borde: Borde) {
    let (panel, tono, _) = tono::muestra(a);
    let claro = tema::sera_claro(a.luz);
    let vertical = matches!(borde, Borde::Izquierda | Borde::Derecha);
    if a.marco {
        p.rect_stroke(r, CornerRadius::same(8), Stroke::new(3.0f32, panel), StrokeKind::Inside);
    }
    let eje = if vertical { r.height() } else { r.width() };
    let aire = if matches!(a.forma, Forma::Flotante | Forma::Islas) { 5.0 } else { 0.0 };
    let largo = if a.forma == Forma::Completa { eje } else { (eje * 0.74).min(150.0) };
    // Desde el borde de la pantalla hacia dentro, y a lo largo desde el centro.
    let caja = |a0: f32, a1: f32| {
        let (c0, c1) = (aire, aire + if a.diseno == Diseno::Pieza { 11.0 } else { 13.0 });
        match borde {
            Borde::Izquierda => Rect::from_min_max(pos2(r.left() + c0, r.center().y + a0), pos2(r.left() + c1, r.center().y + a1)),
            Borde::Derecha => Rect::from_min_max(pos2(r.right() - c1, r.center().y + a0), pos2(r.right() - c0, r.center().y + a1)),
            Borde::Arriba => Rect::from_min_max(pos2(r.center().x + a0, r.top() + c0), pos2(r.center().x + a1, r.top() + c1)),
            Borde::Abajo => Rect::from_min_max(pos2(r.center().x + a0, r.bottom() - c1), pos2(r.center().x + a1, r.bottom() - c0)),
        }
    };
    if a.diseno == Diseno::Ayaymama {
        return aya_en_pequeno(p, a, (-largo / 2.0, largo / 2.0), vertical, &caja);
    }
    let opaco = match a.material {
        Material::Cristal => 0.80,
        Material::Solido => 1.0,
        Material::Transparente => 0.30,
    };
    let m = largo / 2.0;
    let (corte1, corte2) = (m - largo * 0.36, m - largo * 0.17);
    let trozos = if a.forma == Forma::Islas { vec![(-m, corte1 - 1.5), (corte1 + 1.5, corte2 - 1.5), (corte2 + 1.5, m)] } else { vec![(-m, m)] };
    let e = if a.forma == Forma::Completa { CornerRadius::same(if eje > 0.0 { 3 } else { 0 }) } else { CornerRadius::same(5) };
    let raya = if claro { Color32::from_black_alpha(40) } else { Color32::from_white_alpha(50) };
    for (a0, a1) in trozos {
        p.rect_filled(caja(a0, a1), e, panel.gamma_multiply(opaco));
        if a.material != Material::Transparente {
            p.rect_stroke(caja(a0, a1), e, Stroke::new(1.0f32, raya), StrokeKind::Inside);
        }
    }
    if a.diseno != Diseno::Original {
        let bloque = panel.lerp_to_gamma(if claro { Color32::BLACK } else { Color32::WHITE }, 0.11);
        for (a0, a1) in [(-m + 3.0, corte1 - 1.0), (corte1 + 1.0, corte2 - 1.0)] {
            p.rect_filled(caja(a0, a1).shrink2(if vertical { vec2(1.5, 0.0) } else { vec2(0.0, 1.5) }), CornerRadius::same(4), bloque);
        }
    }
    let texto = if claro { Color32::from_rgb(60, 66, 80) } else { Color32::from_rgb(214, 220, 232) };
    let cabe = ((largo * 0.60) / 11.0).floor().clamp(3.0, 5.0) as usize;
    let medio = (-m + corte1) / 2.0;
    for i in 0..cabe {
        let c = caja(medio, medio).center() + if vertical { vec2(0.0, 1.0) } else { vec2(1.0, 0.0) } * (i as f32 - (cabe as f32 - 1.0) / 2.0) * 10.0;
        let t = [tono, Color32::from_rgb(255, 176, 92), Color32::from_rgb(120, 210, 160), texto, tono][i];
        p.rect_filled(Rect::from_center_size(c, vec2(6.0, 6.0)), CornerRadius::same(2), t);
    }
    let c = (corte1 + corte2) / 2.0;
    p.circle_filled(caja(c, c).center(), 1.8, texto);
    let c = (corte2 + m) / 2.0;
    let l = caja(c - 4.0, c + 4.0).shrink2(if vertical { vec2(3.5, 2.5) } else { vec2(0.0, 5.0) });
    p.rect_filled(l, CornerRadius::same(1), texto);
}

/// La de «Ayaymama»: cuatro piezas en S, la primera del color que resalta.
fn aya_en_pequeno(p: &Painter, a: &Aspecto, (ini, fin): (f32, f32), vertical: bool, caja: &dyn Fn(f32, f32) -> Rect) {
    use crate::pluma::{ojo, Pluma};
    let ((panel, tono, _), claro) = (tono::muestra(a), tema::sera_claro(a.luz));
    let (r, u) = (caja(ini, fin), if vertical { vec2(0.0, 1.0) } else { vec2(1.0, 0.0) });
    // El lado de dentro es el que mira al centro de la pantalla: aquí basta con que sea siempre el mismo.
    let (v, ancho) = if vertical { (vec2(1.0, 0.0), r.width()) } else { (vec2(0.0, -1.0), r.height()) };
    let o = if vertical { pos2(r.left(), r.center().y) } else { pos2(r.center().x, r.bottom()) };
    let base = Pluma { o, u, v, a0: 0.0, a1: 0.0, d0: 0.0, d1: 0.0, c0: 0.0, c1: ancho, r0: (0.0, 0.0), r1: (0.0, 0.0) };
    let l = fin - ini;
    let cortes = [ini + l * 0.23, ini + l * 0.65, ini + l * 0.82];
    let opaco = match a.material {
        Material::Cristal => 0.86,
        Material::Solido => 1.0,
        Material::Transparente => 0.35,
    };
    let tip = if a.forma == Forma::Completa { 0.0 } else { ancho * 0.45 };
    for (i, q) in Pluma::de_barra(base, (ini, fin), &cortes, 5.0, if a.forma == Forma::Islas { 3.5 } else { 1.8 }, tip).iter().enumerate() {
        let c = if i == 0 { tono.gamma_multiply(0.94) } else { panel.gamma_multiply(opaco) };
        q.llenar(p, |_| c);
    }
    let en = |t: f32, c: f32| o + u * (ini + l * t) + v * ancho * c;
    for (i, t) in [0.34, 0.44, 0.54].into_iter().enumerate() {
        let c = [Color32::from_rgb(255, 176, 92), Color32::from_rgb(120, 210, 160), Color32::from_rgb(130, 177, 255)][i];
        p.rect_filled(Rect::from_center_size(en(t, 0.56), vec2(6.0, 6.0)), CornerRadius::same(2), c);
    }
    ojo(p, en(0.44, 0.14), u, 7.0, 0.0, tono);
    let texto = if claro { Color32::from_rgb(60, 66, 80) } else { Color32::from_rgb(214, 220, 232) };
    p.circle_filled(en(0.735, 0.5), 1.8, texto);
    p.rect_filled(Rect::from_center_size(en(0.88, 0.5), if vertical { vec2(6.0, 3.0) } else { vec2(7.0, 3.0) }), CornerRadius::same(1), texto);
}

fn fondo_de_muestra(p: &Painter, r: Rect) {
    p.rect_filled(r, CornerRadius::same(8), Color32::from_rgb(44, 62, 104));
    let p = p.with_clip_rect(r.intersect(p.clip_rect()));
    p.circle_filled(r.center() + vec2(18.0, 6.0), 26.0, Color32::from_rgb(58, 84, 140));
    p.circle_filled(r.center() + vec2(-6.0, 14.0), 20.0, Color32::from_rgb(72, 102, 168));
}

/// Un tema: la pantalla en miniatura y su nombre. Dice si se acaba de elegir.
fn tema_ui(ui: &mut egui::Ui, nombre: &str, a: &Aspecto, puesto: bool, borde: Borde) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(129.0, 106.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(16), if puesto { suave() } else { capa(1) });
    if puesto || resp.hovered() {
        p.rect_stroke(r, CornerRadius::same(16), Stroke::new(2.0f32, if puesto { acento() } else { capa(3) }), StrokeKind::Inside);
    }
    let m = Rect::from_min_size(r.min + vec2(9.0, 9.0), vec2(r.width() - 18.0, 66.0));
    fondo_de_muestra(p, m);
    barrita(p, m, a, borde);
    p.text(pos2(r.center().x, r.bottom() - 15.0), Align2::CENTER_CENTER, crate::di(nombre), fuerte(12.5), if puesto { sobre_suave() } else { tinta() });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !puesto
}

/// Los colores que se pueden elegir, de derecha a izquierda.
fn colores_ui(ui: &mut egui::Ui, a: &mut Aspecto) -> bool {
    let mut cambia = false;
    ui.spacing_mut().item_spacing.x = 6.0;
    for c in Color::TODOS.into_iter().rev() {
        let (r, resp) = ui.allocate_exact_size(vec2(27.0, 27.0), Sense::click());
        let p = ui.painter();
        let tono = tono::muestra(&Aspecto { color: c, ..*a }).1;
        p.circle_filled(r.center(), 9.5, tono);
        if c == Color::Fondo {
            // Este no es un color: es el que tenga la imagen.
            p.text(r.center(), Align2::CENTER_CENTER, "A", FontId::proportional(11.0), sobre_acento());
        }
        if a.color == c || resp.hovered() {
            p.circle_stroke(r.center(), 12.5, Stroke::new(1.8f32, if a.color == c { tinta() } else { blanco(70) }));
        }
        if resp.on_hover_text(c.nombre()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && a.color != c {
            a.color = c;
            cambia = true;
        }
    }
    cambia
}

/// Cada variante, con los colores que daría.
fn variantes_ui(ui: &mut egui::Ui, a: &mut Aspecto) {
    let antes = *a;
    for fila in Variante::TODAS.chunks(4) {
        ui.horizontal(|ui| {
            for v in fila {
                let b = Aspecto { variante: *v, ..antes };
                let ((panel, acento, segundo), puesta) = (tono::muestra(&b), antes.variante == *v);
                let (r, resp) = ui.allocate_exact_size(vec2(129.0, 44.0), Sense::click());
                let p = ui.painter();
                p.rect_filled(r, CornerRadius::same(14), panel);
                let raya = if puesta { Stroke::new(2.0f32, acento) } else { Stroke::new(1.0f32, blanco(if resp.hovered() { 90 } else { 34 })) };
                p.rect_stroke(r, CornerRadius::same(14), raya, StrokeKind::Inside);
                p.circle_filled(r.left_center() + vec2(28.0, 0.0), 8.0, segundo);
                p.circle_filled(r.left_center() + vec2(19.0, 0.0), 8.0, panel);
                p.circle_filled(r.left_center() + vec2(18.0, 0.0), 7.5, acento);
                let texto = if tema::sera_claro(b.luz) { Color32::from_rgb(20, 24, 33) } else { Color32::WHITE };
                let (nombre, dice) = v.dice();
                p.text(r.left_center() + vec2(44.0, 0.0), Align2::LEFT_CENTER, nombre, fuerte(12.5), texto);
                if resp.on_hover_text(dice).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    *a = b;
                }
            }
        });
    }
}

/// Todos los matices en una tira. Devuelve el que se elija.
fn matiz_ui(ui: &mut egui::Ui, m: u16, puesto: bool) -> Option<u16> {
    let (rc, resp) = ui.allocate_exact_size(vec2(302.0, 28.0), Sense::click_and_drag());
    let r = Rect::from_center_size(rc.center(), vec2(rc.width() - 10.0, 14.0));
    let color = |g: u16| tono::muestra(&Aspecto { color: Color::Propio, matiz: g, ..tema::actual() }).1;
    let p = ui.painter();
    const TROZOS: u16 = 36;
    let mut malla = egui::Mesh::default();
    for i in 0..=TROZOS {
        let x = r.left() + r.width() * i as f32 / TROZOS as f32;
        malla.colored_vertex(pos2(x, r.top()), color(i * 10));
        malla.colored_vertex(pos2(x, r.bottom()), color(i * 10));
        if i > 0 {
            let k = 2 * i as u32;
            malla.add_triangle(k - 2, k - 1, k);
            malla.add_triangle(k - 1, k, k + 1);
        }
    }
    p.add(egui::Shape::mesh(malla));
    // Las puntas, redondas.
    p.rect_stroke(r.expand(1.5), CornerRadius::same(8), Stroke::new(3.0f32, capa(1)), StrokeKind::Middle);
    if puesto {
        let c = pos2(r.left() + r.width() * m as f32 / 359.0, r.center().y);
        p.circle_filled(c, 11.0, capa(1));
        p.circle_filled(c, 8.5, color(m));
    }
    let q = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let x = q.interact_pointer_pos().filter(|_| q.is_pointer_button_down_on() || q.clicked())?.x;
    let nuevo = (((x - r.left()) / r.width()).clamp(0.0, 1.0) * 359.0).round() as u16;
    (nuevo != m || !puesto).then_some(nuevo)
}

/// Una fila con un deslizador, y un botón para volver a lo de siempre si se ha cambiado.
fn numero(ui: &mut egui::Ui, titulo: &str, sub: &str, v: &mut u8, (desde, hasta): (u8, u8), normal: u8) {
    fila(ui, titulo, sub, |ui| {
        let (a, b) = (desde as f32, hasta as f32);
        let mut t = (*v as f32 - a) / (b - a);
        if deslizador(ui, &mut t, 190.0).0 {
            *v = (a + t * (b - a)).round() as u8;
        }
        if *v != normal && boton(ui, crate::di("Normal"), false) {
            *v = normal;
        }
    });
}

pub fn mide(ui: &egui::Ui, t: &str, tam: f32) -> f32 {
    ui.painter().layout_no_wrap(t.into(), fuerte(tam), tinta()).size().x
}

/// El texto de un botón, en el centro. Si no cabe, algo más pequeño.
pub fn letrero(ui: &egui::Ui, r: Rect, t: &str, c: Color32) {
    let tam = 12.5 * ((r.width() - 10.0) / mide(ui, t, 12.5).max(1.0)).clamp(0.75, 1.0);
    let g = crate::tablero::recortado_en(ui, t, fuerte(tam), c, r.width() - 6.0);
    ui.painter().galley(r.center() - g.size() / 2.0, g, c);
}

/// Una fila de opciones en una sola pieza.
pub fn elegir_de<T: PartialEq + Copy>(ui: &mut egui::Ui, v: &mut T, de: &[(T, &str)], ancho: f32) -> bool {
    // En otros idiomas puede hacer falta más sitio, hasta donde quepa.
    let largo = de.iter().map(|(_, t)| mide(ui, crate::di(t), 12.5)).fold(0.0, f32::max);
    let ancho = ancho.max(largo + 14.0).min(ancho.max(384.0 / de.len() as f32));
    let (r, _) = ui.allocate_exact_size(vec2(ancho * de.len() as f32 + 6.0, 36.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(18), capa(2));
    let trozo = |i: f32| Rect::from_min_size(r.min + vec2(3.0 + ancho * i, 3.0), vec2(ancho, 30.0));
    if let Some(i) = de.iter().position(|(x, _)| x == v) {
        // La elegida se desliza hasta su sitio.
        let i = ui.ctx().animate_value_with_time(ui.next_auto_id().with(r.min.y as i32), i as f32, 0.14);
        ui.painter().rect_filled(trozo(i), CornerRadius::same(15), acento());
    }
    let mut cambia = false;
    for (i, (x, t)) in de.iter().enumerate() {
        let q = trozo(i as f32);
        let resp = ui.interact(q, ui.id().with(("opcion", r.min.y as i32, i)), Sense::click());
        let puesta = v == x;
        if resp.hovered() && !puesta {
            ui.painter().rect_filled(q, CornerRadius::same(15), capa(3));
        }
        letrero(ui, q, crate::di(t), if puesta { sobre_acento() } else { tinta() });
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !puesta {
            *v = *x;
            cambia = true;
        }
    }
    cambia
}

fn aspecto_ui(ui: &mut egui::Ui, borde: Borde) {
    let antes = tema::actual();
    let mut a = antes;
    for fila in tema::TEMAS.chunks(4) {
        ui.horizontal(|ui| {
            for (nombre, t) in fila {
                if tema_ui(ui, nombre, t, antes == *t, borde) {
                    a = *t;
                }
            }
        });
    }
    ui.add_space(4.0);
    fila(ui, crate::di("Color"), a.color.nombre(), |ui| colores_ui(ui, &mut a));
    fila(ui, crate::di("Tu color"), crate::di("Con la misma claridad que los demás"), |ui| {
        if let Some(m) = matiz_ui(ui, a.matiz, a.color == Color::Propio) {
            (a.color, a.matiz) = (Color::Propio, m);
        }
    });
    fila(ui, crate::di("Variante del color"), a.variante.dice().1, |_| {});
    variantes_ui(ui, &mut a);
    ui.add_space(4.0);
    fila(ui, crate::di("Modo"), crate::di("Barra, paneles y widgets"), |ui| {
        elegir_de(ui, &mut a.luz, &[(Luz::Oscuro, crate::di("Oscuro")), (Luz::Claro, crate::di("Claro")), (Luz::Windows, crate::di("Como Windows"))], 108.0)
    });
    fila(ui, crate::di("Diseño"), crate::di("Cómo se dibuja lo que lleva"), |ui| {
        elegir_de(ui, &mut a.diseno, &[(Diseno::Original, crate::di("Original")), (Diseno::Bloques, crate::di("Bloques")), (Diseno::Pieza, crate::di("Una pieza")), (Diseno::Ayaymama, "Ayaymama")], 82.0)
    });
    fila(ui, crate::di("Forma"), crate::di("Cómo ocupa el borde"), |ui| {
        let v = [(Forma::Flotante, crate::di("Flotante")), (Forma::Islas, crate::di("Islas")), (Forma::Pegada, crate::di("Pegada")), (Forma::Completa, crate::di("Completa"))];
        elegir_de(ui, &mut a.forma, &v, 80.0)
    });
    fila(ui, crate::di("Material"), crate::di("De qué está hecha"), |ui| {
        let v = [(Material::Cristal, crate::di("Cristal")), (Material::Solido, crate::di("Sólido")), (Material::Transparente, crate::di("Transparente"))];
        elegir_de(ui, &mut a.material, &v, 108.0)
    });
    if a.material != Material::Solido {
        numero(ui, crate::di("Transparencia"), crate::di("Cuánto deja ver lo que tiene detrás"), &mut a.opaco, (100, 0), 50);
    }
    if a.forma != Forma::Completa {
        numero(ui, crate::di("Esquinas de la barra"), crate::di("Rectas o redondeadas"), &mut a.esquinas, (0, 150), 100);
    }
    fila(ui, crate::di("Marco de la pantalla"), crate::di("Un borde fino con las esquinas redondeadas"), |ui| interruptor(ui, &mut a.marco));
    if a.marco {
        numero(ui, crate::di("Grueso del marco"), crate::di("Con una ventana maximizada solo se ven las esquinas"), &mut a.grueso, (1, 14), 5);
        numero(ui, crate::di("Curva del marco"), crate::di("Las esquinas de la pantalla"), &mut a.curva, (0, 32), 16);
    }
    let mut v = crate::vivo::Vivo::cargar();
    fila(ui, crate::di("Marco de neón"), crate::di("Una luz con tus colores que recorre el borde de todas las pantallas"), |ui| {
        if interruptor(ui, &mut v.neon) {
            v.poner();
        }
    });
    if a != antes {
        if a.color == Color::Fondo && antes.color != Color::Fondo {
            tono::poner(true);
        }
        tema::poner(a);
        crate::colores(ui.ctx());
        ui.ctx().request_repaint();
    }
}

/// El dibujo del botón de inicio. `mueve`: el elegido es una imagen que se mueve.
fn inicio_ui(ui: &mut egui::Ui, a: &mut Ajustes, mueve: bool, imagen: &mut bool) -> bool {
    let mut cambia = false;
    fila(ui, crate::di("Botón de inicio"), crate::di("Su dibujo"), |ui| {
        let mut v = vec![(Some(Logo::Windows), crate::di("Cuadros")), (Some(Logo::Puntos), crate::di("Puntos")), (Some(Logo::Lupa), crate::di("Lupa")), (Some(Logo::Imagen), crate::di("Imagen…"))];
        // El diseño «Ayaymama» tiene además el suyo.
        let aya = tema::aya();
        if aya {
            v.insert(0, (None, crate::di("Ave")));
        }
        let mut cual = if aya && a.ave { None } else { Some(a.logo) };
        if elegir_de(ui, &mut cual, &v, if aya { 66.0 } else { 84.0 }) {
            match cual {
                None => a.ave = true,
                // La imagen se pone cuando se ha elegido.
                Some(Logo::Imagen) if !logo::hay() || a.logo == Logo::Imagen && !a.ave => return *imagen = true,
                Some(Logo::Imagen) if a.logo != Logo::Imagen => return *imagen = true,
                Some(l) => (a.logo, a.ave) = (l, a.ave && !aya),
            }
            cambia = true;
        }
    });
    if a.logo == Logo::Imagen && !(a.ave && tema::aya()) {
        fila(ui, crate::di("Imagen del botón"), if mueve { crate::di("Se mueve") } else { crate::di("Puede ser un GIF") }, |ui| {
            *imagen |= boton(ui, crate::di("Cambiar"), false);
            if mueve {
                cambia |= elegir_de(ui, &mut a.logo_siempre, &[(true, crate::di("Siempre")), (false, crate::di("Con el ratón"))], 100.0);
            }
        });
    }
    cambia
}

/// Dice si ha cambiado algo.
fn botones_ui(ui: &mut egui::Ui, a: &mut Ajustes, imagen: &mut bool) -> bool {
    let mut cambia = inicio_ui(ui, a, a.logo == Logo::Imagen && logo::hay(), imagen);
    cambia |= orden_ui(ui, a);
    fila(ui, crate::di("Fecha en el reloj"), crate::di("El día y el mes, debajo de la hora"), |ui| cambia |= interruptor(ui, &mut a.reloj.fecha));
    fila(ui, crate::di("Segundos en el reloj"), crate::di("La barra se dibuja una vez por segundo: gasta algo más"), |ui| cambia |= interruptor(ui, &mut a.reloj.segundos));
    fila(ui, crate::di("Formato de la hora"), if a.reloj.doce { "3:05" } else { "15:05" }, |ui| cambia |= elegir_de(ui, &mut a.reloj.doce, &[(false, crate::di("24 horas")), (true, crate::di("12 horas"))], 100.0));
    fila(ui, crate::di("Escritorios virtuales"), crate::di("Un botón numerado por cada uno, si hay más de uno"), |ui| cambia |= interruptor(ui, &mut a.escritorios));
    let sub = match crate::tablero::ciudad() {
        Some(c) => crate::frase!("La de {c}. Datos de Open-Meteo"),
        None => crate::di("Elige antes tu ciudad: clic en el reloj de la barra").into(),
    };
    fila(ui, crate::di("Temperatura"), &sub, |ui| cambia |= interruptor(ui, &mut a.temperatura));
    fila(ui, crate::di("Título de la ventana"), crate::di("Con el diseño Bloques, de punta a punta"), |ui| cambia |= interruptor(ui, &mut a.titulo));
    fila(ui, crate::di("Programas en segundo plano"), crate::di("Los que Windows guarda junto al reloj"), |ui| cambia |= interruptor(ui, &mut a.ocultos));
    fila(ui, crate::di("Campana de avisos"), crate::di("Batería, Wi-Fi y temporizador"), |ui| {
        let v = [(Campana::No, crate::di("No")), (Campana::SiHay, crate::di("Si hay alguno")), (Campana::Siempre, crate::di("Siempre"))];
        cambia |= elegir_de(ui, &mut a.campana, &v, 100.0);
    });
    fila(ui, crate::di("Repisa"), crate::di("Suelta archivos en la barra y arrástralos después a donde quieras"), |ui| {
        let v = [(Campana::No, crate::di("No")), (Campana::SiHay, crate::di("Si hay alguno")), (Campana::Siempre, crate::di("Siempre"))];
        cambia |= elegir_de(ui, &mut a.repisa, &v, 100.0);
    });
    if a.repisa != Campana::No {
        fila(ui, crate::di("Vaciar al arrastrar"), crate::di("Lo que sueltas en otro sitio deja la repisa"), |ui| cambia |= interruptor(ui, &mut a.repisa_vacia));
    }
    fila(ui, crate::di("Bloq Mayús"), crate::di("Una señal en la barra mientras está puesto"), |ui| cambia |= interruptor(ui, &mut a.mayus));
    fila(ui, crate::di("Botón de apagado"), crate::di("Bloquear, suspender, reiniciar o apagar"), |ui| cambia |= interruptor(ui, &mut a.apagado));
    fila(ui, crate::di("Rueda del ratón"), crate::di("Cambia de escritorio, y el volumen y el brillo en su icono"), |ui| cambia |= interruptor(ui, &mut a.rueda));
    fila(ui, crate::di("Control en el borde"), crate::di("Volumen y brillo, al lado contrario"), |ui| {
        let v = [(Lateral::No, crate::di("No")), (Lateral::Cambia, crate::di("Al cambiar")), (Lateral::Borde, crate::di("Y con el ratón"))];
        cambia |= elegir_de(ui, &mut a.lateral, &v, 100.0);
    });
    let nota = match a.lateral {
        Lateral::Borde => crate::di("Sale al cambiarlos y también al dejar el ratón en el centro de ese borde."),
        _ => "",
    };
    ui.label(egui::RichText::new(nota).size(12.5).color(tinta_suave()));
    cambia
}

/// La página de los perfiles.
#[derive(Default)]
struct Consumo {
    /// Desde cuándo hay algo a pantalla completa.
    desde: Option<Instant>,
    /// La última medida, y lo que se usaba entonces.
    medido: Arc<Mutex<(Option<gasto::Medida>, Option<f64>)>>,
    cuando: Option<Instant>,
}

/// «0,04 %».
fn uso_dice(v: f64) -> String {
    match v {
        ..0.05 => crate::di("menos del 0,1 %").into(),
        _ => crate::idioma::con_coma(format!("{v:.1} %")),
    }
}

impl Consumo {
    fn ui(&mut self, ui: &mut egui::Ui) {
        const CADA: Duration = Duration::from_secs(3);
        let mut a = otras::principal();
        let antes = a.gasto;
        let g = &mut a.gasto;
        let ancho = (ui.available_width().min(552.0) - 20.0) / 3.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for (p, d, t, sub) in [
                (Perfil::Minimo, '\u{EC4A}', crate::di("Máximo rendimiento"), crate::di("Sin animaciones ni fondos en movimiento. Todo funciona igual.")),
                (Perfil::Normal, '\u{E9E9}', crate::di("Equilibrado"), crate::di("Todos los efectos, y se calman si no miras. El de siempre.")),
                (Perfil::Completo, '\u{E7B3}', crate::di("Visual"), crate::di("Lo más fluido: el sonido y la letra a 60 imágenes por segundo.")),
            ] {
                if perfil_ui(ui, ancho, d, t, sub, g.perfil == p) {
                    g.perfil = p;
                }
            }
        });
        ui.add_space(8.0);
        if crate::sistema::enchufado().is_some() {
            fila(ui, crate::di("Con la batería"), crate::di("Cuándo ahorrar solo"), |ui| {
                elegir_de(ui, &mut g.bateria, &[(Bateria::Nunca, crate::di("Nunca")), (Bateria::Ahorro, crate::di("Con el ahorro")), (Bateria::SinEnchufar, crate::di("Sin enchufar"))], 104.0)
            });
        }
        fila(ui, crate::di("A pantalla completa"), crate::di("Con un juego o un vídeo, también al máximo rendimiento"), |ui| interruptor(ui, &mut g.completa));
        if *g != antes {
            guardar_en(None, &a);
        }

        let (p, m) = gasto::como_esta(&a.gasto, &mut self.desde);
        let nombre = match p {
            Perfil::Minimo => crate::di("Máximo rendimiento"),
            Perfil::Normal => crate::di("Equilibrado"),
            Perfil::Completo => crate::di("Visual"),
        };
        let por = match m {
            Some(Motivo::Bateria) if a.gasto.bateria == Bateria::Ahorro => crate::di("Por el ahorro de batería de Windows"),
            Some(Motivo::Bateria) => crate::di("Porque el equipo no está enchufado"),
            Some(Motivo::Completa) => crate::di("Porque hay algo a pantalla completa"),
            None => crate::di("El que has elegido"),
        };
        fila(ui, crate::di("Ahora"), por, |ui| dato(ui, nombre));
        if self.cuando.is_none_or(|t| t.elapsed() >= CADA) {
            // La segunda, enseguida: hasta entonces no se sabe cuánto trabaja.
            self.cuando = Some(self.cuando.map_or_else(|| Instant::now() - CADA + Duration::from_millis(900), |_| Instant::now()));
            let (l, ctx) = (self.medido.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let n = gasto::medir();
                let mut g = l.lock().unwrap_or_else(|e| e.into_inner());
                let uso = n.as_ref().zip(g.0.as_ref()).and_then(|(n, a)| n.uso(a));
                *g = (n, uso.or(g.1));
                drop(g);
                ctx.request_repaint();
            });
        }
        ui.ctx().request_repaint_after(Duration::from_millis(950));
        let (n, uso) = *self.medido.lock().unwrap_or_else(|e| e.into_inner());
        let mb = n.map_or(String::new(), |n| format!("{} MB", (n.memoria as f64 / 1_048_576.0).round()));
        fila(ui, crate::di("Lo que usa la barra"), crate::di("Con sus widgets y sus fondos, y sin contar esta ventana"), |ui| {
            dato(ui, &uso.map_or_else(|| mb.clone(), |u| format!("{mb} · {}", uso_dice(u))))
        });
    }
}

fn dato(ui: &mut egui::Ui, t: &str) {
    ui.label(egui::RichText::new(t).font(fuerte(13.5)).color(tinta()));
}

fn perfil_ui(ui: &mut egui::Ui, ancho: f32, dibujo: char, titulo: &str, sub: &str, elegido: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ancho, 132.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(18), if elegido { suave() } else { capa(1) });
    if elegido || resp.hovered() {
        p.rect_stroke(r, CornerRadius::same(18), Stroke::new(2.0f32, if elegido { acento() } else { capa(3) }), StrokeKind::Inside);
    }
    crate::glifo(p, r.min + vec2(26.0, 27.0), dibujo, 20.0, if elegido { acento() } else { tinta() });
    let tam = 14.0 * ((ancho - 28.0) / mide(ui, titulo, 14.0).max(1.0)).clamp(0.8, 1.0);
    p.text(r.min + vec2(15.0, 54.0), Align2::LEFT_CENTER, titulo, fuerte(tam), tinta());
    let g = p.layout(sub.into(), FontId::proportional(12.0), tinta_suave(), ancho - 28.0);
    p.galley(r.min + vec2(15.0, 68.0), g, tinta_suave());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Los atajos que ya trae la barra. Son de la principal.
fn atajos_ui(ui: &mut egui::Ui) {
    use crate::lanzador::Atajo;
    let mut a = otras::principal();
    let mut cambia = false;
    fila(ui, crate::di("Windows + número"), crate::di("Abre el programa de ese lugar de la barra. Con Mayús, otra ventana"), |ui| cambia |= interruptor(ui, &mut a.numeros));
    fila(ui, crate::di("Abrir el lanzador"), if a.boton_lanzador { crate::di("Y con la tecla Windows") } else { crate::di("Además de su botón") }, |ui| {
        let e = crate::idioma::di_de("Espacio", "tecla");
        let (con_win, con_alt) = (format!("Win+Alt+{e}"), format!("Alt+{e}"));
        let v = [(Atajo::WinAltEspacio, con_win.as_str()), (Atajo::AltEspacio, &con_alt), (Atajo::Ninguno, crate::di("Ninguno"))];
        cambia |= elegir_de(ui, &mut a.atajo, &v, 112.0);
    });
    if cambia {
        guardar_en(None, &a);
    }
}

/// Al elegir una se ve cómo queda.
fn animaciones_ui(ui: &mut egui::Ui, a: &mut Animaciones) -> bool {
    fn una<T: PartialEq + Copy>(ui: &mut egui::Ui, titulo: &str, sub: &str, v: &mut T, de: &[(T, &str)], ver: fn(T)) -> bool {
        fila(ui, titulo, sub, |ui| {
            // La primera es «No».
            let repite = *v != de[0].0 && boton(ui, crate::di("Ver"), false);
            let otra = elegir_de(ui, v, de, 72.0);
            if repite || otra {
                ver(*v);
            }
            otra
        })
    }
    let mut cambia = una(ui, crate::di("Al iniciar sesión"), crate::di("Una bienvenida"), &mut a.inicio, &animaciones::ESTILOS, animaciones::ver_inicio);
    cambia |= una(ui, crate::di("Al apagar"), crate::di("Desde la barra"), &mut a.fin, &animaciones::ESTILOS, animaciones::ver_fin);
    if crate::sistema::enchufado().is_some() {
        cambia |= una(ui, crate::di("Al enchufar"), crate::di("Y al desenchufar"), &mut a.cargador, &animaciones::CARGAS, animaciones::ver_cargador);
    }
    cambia
}

/// Los botones de la bandeja en fila: se arrastran para cambiarlos de sitio.
fn orden_ui(ui: &mut egui::Ui, a: &mut Ajustes) -> bool {
    const DIBUJOS: [char; 12] = ['\u{e70e}', '\u{e7c4}', '\u{e8d6}', '\u{e706}', '\u{ea8f}', '\u{e8e4}', '\u{e775}', '\u{e701}', '\u{e767}', '\u{e83f}', '\u{e7e8}', '\u{e7b8}'];
    let mut cambia = false;
    fila(ui, crate::di("Orden de los botones"), crate::di("Arrástralos. Un clic en idioma, Wi-Fi, volumen o batería lo quita o lo pone"), |ui| {
        if !(a.orden.is_empty() && a.sin.is_empty()) && boton(ui, crate::di("El de antes"), false) {
            (a.orden, a.sin, cambia) = (vec![], vec![], true);
        }
    });
    let mut v = med::en_orden(&a.orden).to_vec();
    let (r, _) = ui.allocate_exact_size(vec2(552.0, 50.0), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(16), capa(1));
    let paso = (r.width() - 12.0) / v.len() as f32;
    let sitio = |i: usize| Rect::from_min_size(pos2(r.left() + 6.0 + paso * i as f32, r.top()), vec2(paso, r.height()));
    let mut mover = None;
    for (i, p) in v.iter().enumerate() {
        let (q, id) = (sitio(i), egui::Id::new(("parte", p.nombre())));
        let resp = ui.interact(q, id, Sense::click_and_drag());
        let llevado = resp.dragged();
        let x = if llevado { ui.input(|i| i.pointer.interact_pos()).map_or(q.center().x, |c| c.x.clamp(r.left() + paso / 2.0, r.right() - paso / 2.0)) } else { ui.ctx().animate_value_with_time(id, q.center().x, 0.12) };
        let c = pos2(x, q.center().y);
        let quitada = a.sin.contains(p);
        if llevado || resp.hovered() {
            ui.painter().rect_filled(Rect::from_center_size(c, vec2(paso - 6.0, 38.0)), CornerRadius::same(12), capa(if llevado { 3 } else { 2 }));
        }
        let tono = if llevado { acento() } else if quitada { tinta_suave().gamma_multiply(0.45) } else { tinta() };
        crate::glifo(ui.painter(), c, DIBUJOS[*p as usize], 16.0, tono);
        if quitada {
            ui.painter().line_segment([c + vec2(-9.0, 9.0), c + vec2(9.0, -9.0)], Stroke::new(1.6f32, tinta_suave()));
        }
        if llevado {
            let a = (((x - r.left() - 6.0) / paso) as usize).min(v.len() - 1);
            if a != i {
                mover = Some((i, a));
            }
        }
        let suelto = resp.drag_stopped();
        if resp.clicked() && p.se_quita() {
            if quitada { a.sin.retain(|q| q != p) } else { a.sin.push(*p) }
            cambia = true;
        }
        // Se guarda al soltar, no a cada paso.
        cambia |= suelto;
        resp.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text(p.nombre());
    }
    if let Some((de, a_)) = mover {
        let p = v.remove(de);
        v.insert(a_, p);
        a.orden = v;
    }
    cambia
}

fn raton_dice(r: Raton) -> &'static str {
    match r {
        Raton::Ampliar => crate::di("Crecen el icono y sus vecinos"),
        Raton::Suave => crate::di("El icono crece un poco"),
        Raton::Resaltar => crate::di("Sin movimiento: gasta menos"),
        Raton::Nada => crate::di("Ni se mueve ni se resalta"),
    }
}

/// Una pantalla en miniatura con su barra.
fn miniatura(p: &Painter, r: Rect, propia: bool, borde: Borde) {
    fondo_de_muestra(p, r);
    if propia {
        barrita(p, r, &tema::actual(), borde);
    } else {
        let b = Rect::from_min_max(pos2(r.left(), r.bottom() - 13.0), r.max);
        p.rect_filled(
            b,
            CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 },
            Color32::from_rgb(28, 30, 38),
        );
        for i in 0..5 {
            let q = b.center() + vec2((i as f32 - 2.0) * 11.0, 0.0);
            p.rect_filled(Rect::from_center_size(q, vec2(6.0, 6.0)), CornerRadius::same(1), Color32::from_white_alpha(150));
        }
    }
}

fn tarjeta(ui: &mut egui::Ui, titulo: &str, sub: &str, elegida: bool, propia: bool, borde: Borde) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(270.0, 206.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(18), if elegida { suave() } else { capa(1) });
    if elegida || resp.hovered() {
        p.rect_stroke(r, CornerRadius::same(18), Stroke::new(2.0f32, if elegida { acento() } else { capa(3) }), StrokeKind::Inside);
    }
    let m = Rect::from_min_size(r.min + vec2(16.0, 16.0), vec2(r.width() - 32.0, 118.0));
    miniatura(p, m, propia, borde);
    let c = pos2(r.left() + 27.0, m.bottom() + 28.0);
    p.circle_stroke(c, 8.0, Stroke::new(1.6f32, if elegida { acento() } else { tinta_suave() }));
    if elegida {
        p.circle_filled(c, 4.2, acento());
    }
    p.text(c + vec2(18.0, 0.0), Align2::LEFT_CENTER, titulo, fuerte(15.0), tinta());
    p.text(c + vec2(18.0, 21.0), Align2::LEFT_CENTER, sub, FontId::proportional(12.5), tinta_suave());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn fila<R>(ui: &mut egui::Ui, titulo: &str, sub: &str, contenido: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let mut o = None;
    fila_en(ui, 0.0, titulo, sub, tinta_suave(), |ui| o = Some(contenido(ui)));
    o.unwrap()
}

/// Con hueco a la izquierda para un icono, y más alta si lo lleva. Devuelve dónde está.
pub fn fila_en(ui: &mut egui::Ui, hueco: f32, titulo: &str, sub: &str, tono: Color32, contenido: impl FnOnce(&mut egui::Ui)) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(552.0, if hueco > 0.0 { 68.0 } else { 54.0 }), Sense::hover());
    ui.painter().rect_filled(r, CornerRadius::same(16), capa(1));
    // La que se ha elegido en el buscador se enseña y se marca un momento.
    if let Some((t, desde, visto)) = ui.data(|d| d.get_temp::<(String, f64, bool)>(buscada())) {
        let pasado = ui.input(|i| i.time) - desde;
        if pasado > 2.2 {
            ui.data_mut(|d| d.remove::<(String, f64, bool)>(buscada()));
        } else if crate::di(&t) == titulo {
            if !visto {
                ui.scroll_to_rect(r, Some(egui::Align::Center));
                ui.data_mut(|d| d.insert_temp(buscada(), (t, desde, true)));
            }
            let c = acento().gamma_multiply((2.2 - pasado).min(1.0) as f32);
            ui.painter().rect_stroke(r, CornerRadius::same(16), Stroke::new(2.0f32, c), StrokeKind::Inside);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
    }
    let mut hijo = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r.shrink2(vec2(14.0, 6.0)))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    contenido(&mut hijo);
    // Los textos ocupan lo que deje lo de la derecha; si no llega, lo de abajo va en dos renglones.
    let cabe = hijo.min_rect().left().min(r.right() - 14.0) - r.left() - 26.0 - hueco;
    let x = r.left() + 16.0 + hueco;
    let p = ui.painter();
    let uno = |t: &str, l: FontId, c: Color32| crate::tablero::recortado_en(ui, t, l, c, cabe);
    // Al 11 mide un poco menos: si así llega, sigue en uno.
    let ancho = p.layout_no_wrap(sub.into(), FontId::proportional(12.0), tono).size().x;
    let (baja, justa) = (ancho * 0.93 > cabe, ancho > cabe);
    let g = uno(titulo, fuerte(13.5), tinta());
    p.galley(pos2(x, r.center().y - if baja { 15.0 } else { 9.0 } - g.size().y / 2.0), g, tinta());
    let (g, y) = if baja {
        let mut j = egui::text::LayoutJob::simple(sub.into(), FontId::proportional(11.0), tono, cabe);
        j.wrap.max_rows = 2;
        (p.layout_job(j), 9.0)
    } else {
        (uno(sub, FontId::proportional(if justa { 11.0 } else { 12.0 }), tono), 11.0)
    };
    p.galley(pos2(x, r.center().y + y - g.size().y / 2.0), g, tono);
    r
}

pub fn boton(ui: &mut egui::Ui, texto: &str, principal: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2((mide(ui, texto, 12.5) + 20.0).max(78.0), 32.0), Sense::click());
    let f = if principal { acento() } else { capa(if resp.hovered() { 3 } else { 2 }) };
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(16), if principal && resp.hovered() { f.lerp_to_gamma(Color32::WHITE, 0.18) } else { f });
    let c = if principal { sobre_acento() } else { tinta() };
    letrero(ui, r, texto, c);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Una sección, en la columna de la izquierda.
fn seccion(ui: &mut egui::Ui, dibujo: char, texto: &str, puesta: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(LADO - 28.0, 42.0), Sense::click());
    let p = ui.painter();
    if puesta || resp.hovered() {
        p.rect_filled(r, CornerRadius::same(21), if puesta { suave() } else { capa(2) });
    }
    let t = if puesta { sobre_suave() } else { tinta() };
    glifo(p, r.left_center() + vec2(24.0, 0.0), dibujo, 16.0, if puesta { acento() } else { tinta_suave() });
    p.text(r.left_center() + vec2(46.0, 0.0), Align2::LEFT_CENTER, texto, fuerte(13.5), t);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

pub fn interruptor(ui: &mut egui::Ui, v: &mut bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(42.0, 22.0), Sense::click());
    if resp.clicked() {
        *v = !*v;
    }
    let t = ui.ctx().animate_bool(resp.id, *v);
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(11), if *v { acento() } else { capa(3) });
    let x = r.left() + 11.0 + t * (r.width() - 22.0);
    p.circle_filled(pos2(x, r.center().y), 7.5, if *v { sobre_acento() } else { blanco(220) });
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Un botón de una fila de opciones. Dice si se acaba de elegir.
pub fn opcion(ui: &mut egui::Ui, t: &str, ancho: f32, elegida: bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ancho, 32.0), Sense::click());
    let p = ui.painter();
    let f = if elegida { acento() } else { capa(if resp.hovered() { 3 } else { 2 }) };
    p.rect_filled(r, CornerRadius::same(16), f);
    let c = if elegida { sobre_acento() } else { tinta() };
    letrero(ui, r, t, c);
    resp.clicked() && !elegida
}

impl Ventana {
    fn elegir(&mut self, m: Modo, ctx: &Context) {
        if self.modo == m || self.ocupado.swap(true, Ordering::Relaxed) {
            return;
        }
        self.modo = m;
        let (ocupado, ctx) = (self.ocupado.clone(), ctx.clone());
        std::thread::spawn(move || {
            match m {
                Modo::Propia => modo::usar_barra(),
                Modo::Windows => modo::usar_windows(),
            }
            ocupado.store(false, Ordering::Relaxed);
            ctx.request_repaint();
        });
    }
}

impl Ventana {
    /// Con barras en varias pantallas, cuál se está cambiando.
    fn de_quien(&mut self, ui: &mut egui::Ui) {
        let (a, hay) = (otras::principal(), pantallas::todas());
        let puestas: Vec<usize> = otras::sitios(&hay, &a).into_iter().filter(|i| a.otras.contains(&hay[*i].clave)).collect();
        let ahora = otras::cual();
        // La han quitado o se ha desconectado su pantalla.
        if ahora.as_ref().is_some_and(|c| !puestas.iter().any(|i| hay[*i].clave == *c)) {
            self.pasar_a(None, ui.ctx());
        }
        if puestas.is_empty() {
            return;
        }
        let nombres = pantallas::nombres(&hay);
        let suya = (0..hay.len()).find(|i| !otras::sitios(&hay, &a).contains(i)).unwrap_or(0);
        fila(ui, crate::di("Barra que estás cambiando"), crate::di("Cada pantalla tiene la suya"), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let v: Vec<(usize, Option<String>)> = std::iter::once((suya, None)).chain(puestas.iter().map(|i| (*i, Some(hay[*i].clave.clone())))).take(3).collect();
            for (i, c) in v.into_iter().rev() {
                if opcion(ui, &nombres[i], 112.0, c == ahora) {
                    self.pasar_a(c, ui.ctx());
                }
            }
        });
        ui.add_space(4.0);
    }

    fn pasar_a(&mut self, c: Option<String>, ctx: &Context) {
        otras::mirar(c);
        self.ajustes = cargar_ajustes();
        pantallas::elegir(&self.ajustes.pantalla);
        tema::leer();
        crate::colores(ctx);
        ctx.request_repaint();
    }

    /// Un interruptor por cada pantalla en la que no está la principal.
    fn otras_ui(&mut self, ui: &mut egui::Ui) {
        let (a, hay) = (otras::principal(), pantallas::todas());
        let nombres = pantallas::nombres(&hay);
        for i in otras::sitios(&hay, &a) {
            let mut si = a.otras.contains(&hay[i].clave);
            let titulo = crate::frase!("Otra barra: pantalla {}", nombres[i].to_lowercase());
            let sub = if si { crate::di("Elige arriba cuál cambiar") } else { crate::di("Con su propio borde, tamaño, tema y botones") };
            fila(ui, &titulo, sub, |ui| {
                if interruptor(ui, &mut si) {
                    otras::poner(&hay[i].clave, si);
                    self.ajustes = cargar_ajustes();
                    // La nueva es la que se va a querer cambiar.
                    if si {
                        self.pasar_a(Some(hay[i].clave.clone()), ui.ctx());
                    }
                }
            });
        }
    }
}

/// Se guarda reducida: la original puede moverse o borrarse.
fn elegir_logo(ventana: isize) {
    let Some(i) = archivos::elegir(archivos::Que::Imagen, ventana) else { return };
    if logo::preparar(&i, &crate::archivo_logo(), &logo::archivo()) {
        {
            let a = cargar_ajustes();
            guardar_todo(&Ajustes { logo: Logo::Imagen, ave: a.ave && !tema::aya(), ..a });
        }
    }
}

/// Lo que solo tiene una barra que no es la principal.
fn de_otra_ui(ui: &mut egui::Ui, a: &mut Ajustes) -> bool {
    let mut cambia = false;
    fila(ui, crate::di("Programas anclados"), if a.propios { crate::di("Los que ancles en esta barra") } else { crate::di("Los mismos que en la principal") }, |ui| {
        cambia |= elegir_de(ui, &mut a.propios, &[(false, crate::di("Los mismos")), (true, crate::di("Los suyos"))], 100.0);
    });
    if let Some(c) = otras::cual() {
        fila(ui, crate::di("Igual que la principal"), crate::di("Copia sus ajustes y su tema. Después puedes seguir cambiándola"), |ui| {
            if boton(ui, crate::di("Copiar"), false) {
                otras::como_la_principal(&c);
                *a = cargar_ajustes();
                tema::leer();
                crate::colores(ui.ctx());
            }
        });
        fila(ui, crate::di("Quitar esta barra"), crate::di("Lo que has cambiado se guarda por si la vuelves a poner"), |ui| {
            if boton(ui, crate::di("Quitar"), false) {
                otras::poner(&c, false);
            }
        });
    }
    cambia
}

/// El campo de buscar, encima de las secciones.
fn buscador_ui(ui: &mut egui::Ui, t: &mut String) {
    let (r, _) = ui.allocate_exact_size(vec2(LADO - 28.0, 36.0), Sense::hover());
    let id = egui::Id::new("buscar");
    let dentro = ui.memory(|m| m.has_focus(id));
    ui.painter().rect_filled(r, CornerRadius::same(18), capa(2));
    if dentro {
        ui.painter().rect_stroke(r, CornerRadius::same(18), Stroke::new(1.5f32, acento()), StrokeKind::Inside);
    }
    glifo(ui.painter(), r.left_center() + vec2(19.0, 0.0), '\u{E721}', 13.0, tinta_suave());
    let campo = Rect::from_min_max(r.min + vec2(34.0, 9.0), r.max - vec2(12.0, 7.0));
    let editor = egui::TextEdit::singleline(t).id(id).frame(false).margin(egui::Margin::ZERO).font(FontId::proportional(13.5)).text_color(tinta()).hint_text(egui::RichText::new(crate::di("Buscar")).color(tinta_suave())).char_limit(40);
    ui.put(campo, editor.desired_width(campo.width()));
    if dentro && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        t.clear();
    }
}

/// Lo encontrado. Devuelve lo que se elija; con Entrar, lo primero.
fn resultados_ui(ui: &mut egui::Ui, t: &str) -> Option<(Pestana, &'static str)> {
    ui.label(egui::RichText::new(crate::di("Buscar")).font(titular(22.0)).color(tinta()));
    let v = buscar(t);
    let sub = match v.len() {
        0 => crate::di("No hay ninguna opción con ese nombre. Prueba con otra palabra.").into(),
        1 => crate::di("1 opción").into(),
        n => crate::frase!("{n} opciones"),
    };
    ui.label(egui::RichText::new(sub).size(13.0).color(tinta_suave()));
    ui.add_space(6.0);
    let mut elegida = v.first().filter(|_| ui.input(|i| i.key_pressed(egui::Key::Enter))).map(|o| (o.0, o.1));
    for o in v {
        let (r, resp) = ui.allocate_exact_size(vec2(552.0, 48.0), Sense::click());
        let p = ui.painter();
        p.rect_filled(r, CornerRadius::same(16), capa(if resp.hovered() { 2 } else { 1 }));
        if let Some(s) = SECCIONES.iter().find(|s| s.2 == o.0) {
            glifo(p, r.left_center() + vec2(26.0, 0.0), s.0, 16.0, acento());
            p.text(r.right_center() - vec2(18.0, 0.0), Align2::RIGHT_CENTER, crate::di(s.1), FontId::proportional(12.5), tinta_suave());
        }
        p.text(r.left_center() + vec2(50.0, 0.0), Align2::LEFT_CENTER, crate::di(o.1), fuerte(13.5), tinta());
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            elegida = Some((o.0, o.1));
        }
    }
    elegida
}

const GUARDADA: &str = "Guardada en el archivo.";

impl Ventana {
    /// Se cambia al momento, también lo que se haya dejado escrito en Windows.
    fn idioma_ui(&mut self, ui: &mut egui::Ui) {
        fila(ui, crate::di("Idioma"), crate::di("El de la barra, los paneles y los widgets"), |_| {});
        let mut elegido = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let suyos = crate::idioma::TODAS.iter().map(|(_, c, n)| (*c, *n));
            for (c, n) in std::iter::once(("", crate::di("Como Windows"))).chain(suyos) {
                if opcion(ui, n, (mide(ui, n, 12.5) + 18.0).max(60.0), self.ajustes.idioma == c) {
                    elegido = Some(c);
                }
            }
        });
        if let Some(c) = elegido {
            self.ajustes.idioma = c.into();
            guardar_en(None, &Ajustes { idioma: c.into(), ..otras::principal() });
            if crate::idioma::poner(c) {
                (self.historial, self.escena, self.dicho) = (None, None, None);
                std::thread::spawn(crate::modo::traducir_registro);
            }
        }
    }

    /// Exportar, importar y volver a lo de antes.
    fn copia_ui(&mut self, ui: &mut egui::Ui) {
        if let Ok(r) = self.copia.1.try_recv() {
            self.dicho = Some(r);
            (self.ajustes, self.widgets) = (cargar_ajustes(), widgets::Lista::cargar());
            tema::leer();
            crate::colores(ui.ctx());
        }
        let (dar, ctx) = (self.copia.0.clone(), ui.ctx().clone());
        let mandar = |f: fn(isize) -> Option<Result<&'static str, String>>| {
            let (dar, ctx, v) = (dar.clone(), ctx.clone(), ventana());
            std::thread::spawn(move || {
                if let Some(r) = f(v) {
                    let _ = dar.send(r);
                    ctx.request_repaint();
                }
            });
        };
        let (mut exportar, mut importar, mut volver) = (false, false, false);
        // Lo que ha pasado se cuenta en su fila.
        let (mut de_exportar, mut de_importar) = (crate::di("Barra, aspecto y widgets en un archivo, con el texto de tus notas"), crate::di("Sustituye la de ahora, que se guarda por si quieres volver"));
        match &self.dicho {
            Some(Ok(t)) if *t == GUARDADA => de_exportar = crate::di(t),
            Some(Ok(t)) => de_importar = t,
            Some(Err(t)) => de_importar = t,
            None => {}
        }
        fila(ui, crate::di("Exportar la configuración"), de_exportar, |ui| exportar = boton(ui, crate::di("Exportar"), false));
        fila(ui, crate::di("Importar una configuración"), de_importar, |ui| {
            importar = boton(ui, crate::di("Importar"), false);
            if copia::se_puede_volver() {
                volver = boton(ui, crate::di("Volver"), false);
            }
        });
        if exportar {
            mandar(|v| {
                let a = archivos::elegir(archivos::Que::Guardar("Personalizador.json".into()), v)?;
                Some(copia::exportar(&a).map(|_| GUARDADA))
            });
        }
        if importar {
            mandar(|v| Some(copia::importar(&archivos::elegir(archivos::Que::Abrir, v)?).map(|_| crate::di("Puesta. Con Volver tienes otra vez la de antes."))));
        }
        if volver {
            mandar(|_| Some(copia::volver().map(|_| crate::di("Está como antes de importar."))));
        }
    }
}

impl eframe::App for Ventana {
    fn update(&mut self, ctx: &Context, _f: &mut eframe::Frame) {
        self.pintar(ctx);
    }
}

impl Ventana {
    fn nueva(ctx: &Context, en: Pestana) -> Self {
        Ventana {
            vorz: None,
            modo: modo::actual(),
            ajustes: cargar_ajustes(),
            ocupado: Arc::new(AtomicBool::new(false)),
            titulo: None,
            complementos: Complementos::nuevo(ctx),
            pestana: en,
            widgets: widgets::Lista::cargar(),
            abierto: 0,
            fondos: None,
            escena: None,
            historial: None,
            atajos: None,
            gasto: Consumo::default(),
            busca: String::new(),
            copia: channel(),
            dicho: None,
        }
    }

    fn pintar(&mut self, ctx: &Context) {
        let fondo = capa(0);
        if self.titulo != Some(fondo) && pintar_titulo(fondo) {
            self.titulo = Some(fondo);
        }
        unsafe {
            if let Ok(h) = la_ventana() {
                let n = GetPropW(h, PEDIDA).0 as usize;
                if n > 0 {
                    let _ = RemovePropW(h, PEDIDA);
                    if let Some(s) = SECCIONES.iter().find(|s| s.2 as usize + 1 == n) {
                        (self.pestana, self.busca) = (s.2, String::new());
                    }
                }
            }
        }
        let lado = egui::Frame::NONE.fill(capa(1)).inner_margin(egui::Margin::symmetric(14, 18));
        egui::SidePanel::left("secciones").exact_width(LADO).resizable(false).show_separator_line(false).frame(lado).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let (r, _) = ui.allocate_exact_size(vec2(LADO - 28.0, 58.0), Sense::hover());
            if let Some(v) = &self.vorz {
                let tam = v.size_vec2() * (30.0 / v.size_vec2().y);
                let en = Rect::from_min_size(r.min + vec2(10.0, 6.0), tam);
                ui.painter().image(v.id(), en, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if tema::claro() { tinta() } else { Color32::WHITE });
            }
            buscador_ui(ui, &mut self.busca);
            ui.add_space(6.0);
            for (d, t, otra) in SECCIONES {
                if seccion(ui, d, crate::di(t), self.pestana == otra && self.busca.trim().is_empty()) {
                    (self.pestana, self.busca) = (otra, String::new());
                }
            }
            let v = format!("{}{}", crate::di("Versión "), env!("CARGO_PKG_VERSION"));
            ui.painter().text(ui.max_rect().left_bottom() + vec2(12.0, 0.0), Align2::LEFT_BOTTOM, v, FontId::proportional(11.5), tinta_suave());
        });
        let marco = egui::Frame::NONE.fill(fondo).inner_margin(egui::Margin::symmetric(24, 20));
        egui::CentralPanel::default().frame(marco).show(ctx, |ui| {
            // Solo se desplaza si la pantalla es baja.
            egui::ScrollArea::vertical().scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                if !self.busca.trim().is_empty() {
                    if let Some((p, t)) = resultados_ui(ui, &self.busca) {
                        (self.pestana, self.busca) = (p, String::new());
                        let ya = ui.input(|i| i.time);
                        ui.data_mut(|d| d.insert_temp(buscada(), (t.to_string(), ya, false)));
                        ui.ctx().request_repaint();
                    }
                    return;
                }
                let nombre = SECCIONES.iter().find(|s| s.2 == self.pestana).map_or("", |s| crate::di(s.1));
                ui.label(egui::RichText::new(nombre).font(titular(22.0)).color(tinta()));
                let sub = match self.pestana {
                    Pestana::Barra => crate::di("Elige qué barra usa este equipo. El cambio se aplica al momento y se mantiene al reiniciar."),
                    Pestana::Botones => crate::di("Lo que lleva la barra junto al reloj y en el borde de la pantalla."),
                    Pestana::Atajos => crate::di("Abre lo que quieras desde cualquier sitio, sin tocar el ratón."),
                    Pestana::Aspecto => crate::di("Elige un tema o combina las opciones. El cambio se ve al momento."),
                    Pestana::Escritorio => crate::di("Widgets sobre el fondo, detrás de las ventanas. Ponlos de una vez o de uno en uno."),
                    Pestana::Plantillas => crate::di("El fondo, los widgets y la barra a juego, con un clic. Siempre puedes volver."),
                    Pestana::Fondos => crate::di("Elige una imagen y se pone al momento. Los colores de la barra pueden seguirla."),
                    Pestana::Historial => crate::di("Cómo estaban la barra, los widgets y el fondo. Un clic y vuelve a estar así."),
                    Pestana::Rendimiento => crate::di("Cuánto se mueven la barra, los widgets y los fondos. El cambio es al momento."),
                    Pestana::Complementos => crate::di("Widgets hechos por otras personas. Son archivos sin programa dentro: solo dicen qué dibujar."),
                };
                ui.label(egui::RichText::new(sub).size(13.0).color(tinta_suave()));
                ui.add_space(6.0);
                if matches!(self.pestana, Pestana::Barra | Pestana::Botones | Pestana::Aspecto) {
                    self.de_quien(ui);
                }
                let otra = otras::cual().is_some();
                match self.pestana {
                    Pestana::Complementos => return self.complementos.ui(ui),
                    Pestana::Escritorio => {
                        return widgets::ajustes::ui(ui, &self.widgets, &mut self.abierto, self.modo == Modo::Propia);
                    }
                    Pestana::Plantillas => {
                        let activa = self.modo == Modo::Propia;
                        if !activa {
                            ui.label(egui::RichText::new(crate::di("Las plantillas se ponen con la barra Personalizador puesta.")).size(13.0).color(tinta_suave()));
                        }
                        let e = self.escena.get_or_insert_with(|| Escena::nueva(ctx));
                        if ui.add_enabled_ui(activa, |ui| e.ui(ui, self.ajustes.borde)).inner {
                            self.widgets = widgets::Lista::cargar();
                            tema::leer();
                            crate::colores(ctx);
                            // Lo que recordaba la página de los fondos ya no vale.
                            self.fondos = None;
                        }
                        return;
                    }
                    Pestana::Historial => {
                        let activa = self.modo == Modo::Propia;
                        if !activa {
                            ui.label(egui::RichText::new(crate::di("Se puede volver con la barra Personalizador puesta.")).size(13.0).color(tinta_suave()));
                        }
                        let h = self.historial.get_or_insert_with(|| Historial::nuevo(ctx));
                        if ui.add_enabled_ui(activa, |ui| h.ui(ui)).inner {
                            (self.ajustes, self.widgets) = (cargar_ajustes(), widgets::Lista::cargar());
                            tema::leer();
                            crate::colores(ctx);
                            self.fondos = None;
                        }
                        return;
                    }
                    Pestana::Rendimiento => return ui.add_enabled_ui(self.modo == Modo::Propia, |ui| self.gasto.ui(ui)).inner,
                    Pestana::Atajos => {
                        if self.modo != Modo::Propia {
                            ui.label(egui::RichText::new(crate::di("Funcionan con la barra Personalizador puesta.")).size(13.0).color(tinta_suave()));
                        }
                        let p = self.atajos.get_or_insert_with(teclado::Pagina::nueva);
                        p.ui(ui, ventana());
                        if !p.a_medias() {
                            ui.add_space(8.0);
                            atajos_ui(ui);
                        }
                        return;
                    }
                    Pestana::Fondos => {
                        let f = self.fondos.get_or_insert_with(|| Fondos::nuevo(ctx, &otras::principal().carpeta));
                        if let Some(c) = f.ui(ui) {
                            guardar_en(None, &Ajustes { carpeta: c, ..otras::principal() });
                        }
                        return;
                    }
                    Pestana::Aspecto => return ui.add_enabled_ui(self.modo == Modo::Propia, |ui| aspecto_ui(ui, self.ajustes.borde)).inner,
                    Pestana::Botones => {
                        ui.add_enabled_ui(self.modo == Modo::Propia, |ui| {
                            let mut imagen = false;
                            if botones_ui(ui, &mut self.ajustes, &mut imagen) {
                                guardar_todo(&self.ajustes);
                            }
                            if imagen {
                                let v = ventana();
                                std::thread::spawn(move || elegir_logo(v));
                            }
                        });
                        return;
                    }
                    Pestana::Barra => {}
                }
                let mut elegir = None;
                if !otra {
                    ui.horizontal(|ui| {
                        let propia = self.modo == Modo::Propia;
                        if tarjeta(ui, "Personalizador", crate::di("Con el aspecto que elijas"), propia, true, self.ajustes.borde) {
                            elegir = Some(Modo::Propia);
                        }
                        if tarjeta(ui, "Windows", crate::di("La barra normal del sistema"), !propia, false, self.ajustes.borde) {
                            elegir = Some(Modo::Windows);
                        }
                    });
                    ui.add_space(8.0);
                }
                if let Some(m) = elegir {
                    self.elegir(m, ctx);
                }

                let mut guardar = false;
                let activa = self.modo == Modo::Propia;
                ui.add_enabled_ui(activa, |ui| {
                    if !activa {
                        ui.set_opacity(0.45);
                    }
                    fila(ui, crate::di("Posición"), crate::di("Borde de la pantalla"), |ui| {
                        let v = [(Borde::Izquierda, crate::di("Izquierda")), (Borde::Abajo, crate::di("Abajo")), (Borde::Arriba, crate::di("Arriba")), (Borde::Derecha, crate::di("Derecha"))];
                        guardar |= elegir_de(ui, &mut self.ajustes.borde, &v, 80.0);
                    });
                    let hay = pantallas::todas();
                    if hay.len() > 1 && !otra {
                        fila(ui, crate::di("Pantalla"), crate::di("Dónde se muestra"), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            // De derecha a izquierda. No caben más.
                            for (p, t) in hay.iter().zip(pantallas::nombres(&hay)).take(4).rev() {
                                if opcion(ui, &t, if hay.len() > 3 { 96.0 } else { 106.0 }, p.marco == pantallas::mia()) {
                                    otras::mudar(&p.clave);
                                    self.ajustes = Ajustes { pantalla: p.clave.clone(), ..cargar_ajustes() };
                                    pantallas::elegir(&p.clave);
                                    guardar = true;
                                }
                            }
                        });
                        if !guardar {
                            self.otras_ui(ui);
                        }
                    }
                    if hay.len() > 1 {
                        fila(ui, crate::di("Ventanas abiertas"), crate::di("Las que enseña esta barra"), |ui| {
                            guardar |= elegir_de(ui, &mut self.ajustes.solo_suyas, &[(false, crate::di("Todas")), (true, crate::di("Las de su pantalla"))], 132.0);
                        });
                    }
                    if otra {
                        guardar |= de_otra_ui(ui, &mut self.ajustes);
                    }
                    fila(ui, crate::di("Al pasar el ratón"), raton_dice(self.ajustes.raton), |ui| {
                        let v = [(Raton::Ampliar, crate::di("Ampliar")), (Raton::Suave, crate::di("Suave")), (Raton::Resaltar, crate::di("Resaltar")), (Raton::Nada, crate::di("Nada"))];
                        guardar |= elegir_de(ui, &mut self.ajustes.raton, &v, 80.0);
                    });
                    fila(ui, crate::di("Animaciones"), crate::di("Paneles que se deslizan, el salto al abrir un programa…"), |ui| {
                        guardar |= interruptor(ui, &mut self.ajustes.animar);
                    });
                    if !otra {
                        guardar |= animaciones_ui(ui, &mut self.ajustes.animaciones);
                    }
                    let sub = format!("{} %", (self.ajustes.zoom * 100.0).round());
                    fila(ui, crate::di("Tamaño"), &sub, |ui| {
                        let mut v = (self.ajustes.zoom - ZOOM_MIN) / (ZOOM_MAX - ZOOM_MIN);
                        let (cambia, suelta) = deslizador(ui, &mut v, 324.0);
                        if cambia {
                            self.ajustes.zoom = ZOOM_MIN + v * (ZOOM_MAX - ZOOM_MIN);
                        }
                        guardar |= suelta;
                    });
                    let sub = crate::frase!("{} %, sin cambiar la barra", (self.ajustes.iconos * 100.0).round());
                    fila(ui, crate::di("Tamaño de los iconos"), &sub, |ui| {
                        let (a, b) = crate::med::ICONOS;
                        let mut v = (self.ajustes.iconos - a) / (b - a);
                        let (cambia, suelta) = deslizador(ui, &mut v, 324.0);
                        if cambia {
                            self.ajustes.iconos = ((a + v * (b - a)) * 100.0).round() / 100.0;
                        }
                        guardar |= suelta;
                    });
                    fila(ui, crate::di("Ocultar la barra"), crate::di("Sale al llevar el ratón al borde. Las ventanas usan toda la pantalla"), |ui| {
                        guardar |= interruptor(ui, &mut self.ajustes.esconder);
                    });
                    fila(ui, crate::di("Fondo adaptable"), crate::di("Continúa los colores de al lado. No con el material sólido"), |ui| {
                        guardar |= interruptor(ui, &mut self.ajustes.ambiente);
                    });
                });
                if otra {
                    if guardar {
                        guardar_todo(&self.ajustes);
                    }
                    return;
                }
                let mut colores = tono::activo();
                fila(ui, crate::di("Colores del fondo de pantalla"), crate::di("En VorzLetras, VorzTokens y la barra, si no eliges otro"), |ui| {
                    if interruptor(ui, &mut colores) {
                        tono::poner(colores);
                    }
                });
                self.idioma_ui(ui);
                ui.add_enabled_ui(activa, |ui| {
                    if !activa {
                        ui.set_opacity(0.45);
                    }
                    let sub = crate::frase!("Versión {}. Las nuevas se ponen cuando no usas el equipo", env!("CARGO_PKG_VERSION"));
                    fila(ui, crate::di("Actualizar el programa solo"), &sub, |ui| {
                        guardar |= interruptor(ui, &mut self.ajustes.actualizar);
                    });
                });
                if guardar {
                    guardar_todo(&self.ajustes);
                }
                self.copia_ui(ui);
            });
        });

        if tema::seguir_windows() {
            crate::colores(ctx);
        }
        // Las imágenes de la galería no se quedan en la memoria.
        if self.pestana != Pestana::Plantillas && self.escena.as_ref().is_some_and(|e| !e.ocupada()) {
            self.escena = None;
        }
        if self.pestana != Pestana::Historial && self.historial.as_ref().is_some_and(|h| !h.ocupado()) {
            self.historial = None;
        }
        if self.pestana != Pestana::Atajos {
            if let Some(p) = self.atajos.take() {
                p.dejar(ventana());
            }
        }
        // Si la barra se mueve o se redimensiona a mano, aquí se refleja.
        if !ctx.input(|i| i.pointer.any_down()) {
            self.ajustes = cargar_ajustes();
            if self.pestana == Pestana::Escritorio {
                self.widgets = widgets::Lista::cargar();
            }
            pantallas::elegir(&self.ajustes.pantalla);
            if !self.ocupado.load(Ordering::Relaxed) {
                self.modo = modo::actual();
            }
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(700));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_encuentra_sin_tildes_y_por_lo_que_significa() {
        let n = |t| buscar(t).iter().map(|o| o.1).collect::<Vec<_>>();
        assert_eq!(n("tamano")[0], "Tamaño");
        assert_eq!(n("  BLOQ may")[0], "Bloq Mayús");
        assert_eq!(n("wallpaper"), ["Fondo de pantalla"]);
        assert_eq!(n("ram"), ["Equipo"]);
        assert!(n("").is_empty() && n("zzz").is_empty());
        // El nombre va antes que las otras palabras.
        assert_eq!(n("color")[0], "Color");
        assert!(n("color").contains(&"Fondo adaptable"));
    }

    #[test]
    fn lo_que_se_busca_existe() {
        let todo = [include_str!("configuracion.rs"), include_str!("fondos.rs"), include_str!("escena.rs"), include_str!("historial.rs"), include_str!("widgets/ajustes.rs"), include_str!("widgets/mod.rs"), include_str!("complementos.rs"), include_str!("programas.rs"), include_str!("teclado.rs"), include_str!("widgets/ajeno/pagina.rs")].concat();
        for (_, n, _) in OPCIONES {
            let veces = todo.matches(&format!("\"{n}")).count();
            assert!(veces >= if ["Temas de la barra", "Fondo de pantalla"].contains(&n) { 1 } else { 2 }, "{n}");
        }
    }

    /// La página de los perfiles, en `DONDE`. No guarda nada.
    #[test]
    #[ignore]
    fn perfiles_en_foto() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        for claro in [false, true] {
            tema::usar(Aspecto { luz: if claro { Luz::Claro } else { Luz::Oscuro }, ..Default::default() });
            let mut taller = eframe::Taller::default();
            crate::poner_estilo(&taller.ctx);
            crate::colores(&taller.ctx);
            let mut l = eframe::Lamina::nueva(0, 1).unwrap();
            let mut c = Consumo::default();
            for _ in 0..2 {
                taller.dibujar(&mut l, (0, 0), (600, 460), Default::default(), |ctx| {
                    egui::CentralPanel::default().frame(egui::Frame::NONE.fill(capa(0)).inner_margin(24)).show(ctx, |ui| {
                        ui.spacing_mut().item_spacing = vec2(12.0, 8.0);
                        c.ui(ui);
                    });
                });
            }
            crate::foto(&l, if claro { "perfiles-claro" } else { "perfiles" });
        }
    }

    /// Toda la ventana, página a página, en `DONDE`. No guarda nada.
    #[test]
    #[ignore]
    fn paginas_en_foto() {
        assert!(std::env::var("LOCALAPPDATA").unwrap().contains("casa"));
        for (i, (_, _, p)) in SECCIONES.into_iter().enumerate() {
            let mut t = eframe::Taller::default();
            poner_estilo(&t.ctx);
            crate::colores(&t.ctx);
            let mut l = eframe::Lamina::nueva(0, 1).unwrap();
            let mut v = Ventana { modo: Modo::Propia, abierto: 1, ..Ventana::nueva(&t.ctx, p) };
            for n in 0..14 {
                t.dibujar(&mut l, (0, 0), ((LADO + 600.0) as i32, 2300), Default::default(), |ctx| {
                    v.pintar(ctx);
                    if n == 13 {
                        crate::revisa(ctx, &format!("pagina-{i}"));
                    }
                });
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            crate::foto(&l, &format!("pagina-{i}"));
        }
    }

    #[test]
    fn el_uso_se_lee() {
        assert_eq!([0.01, 0.34, 12.0].map(uso_dice), ["menos del 0,1 %", "0,3 %", "12,0 %"]);
    }

    /// Las filas de las animaciones, en `DONDE`.
    #[test]
    #[ignore]
    fn animaciones_en_foto() {
        let mut taller = eframe::Taller::default();
        crate::poner_estilo(&taller.ctx);
        let mut l = eframe::Lamina::nueva(0, 1).unwrap();
        let mut a = Animaciones { inicio: animaciones::Estilo::Logotipo, fin: animaciones::Estilo::No, cargador: animaciones::Carga::Luz };
        taller.dibujar(&mut l, (0, 0), (590, 210), Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| animaciones_ui(ui, &mut a));
        });
        crate::foto(&l, "ajustes-animaciones");
    }

    /// La fila de la imagen del botón, con una que se mueve y con una fija, en `DONDE`.
    #[test]
    #[ignore]
    fn boton_en_foto() {
        let mut taller = eframe::Taller::default();
        crate::poner_estilo(&taller.ctx);
        let mut l = eframe::Lamina::nueva(0, 1).unwrap();
        let mut a = Ajustes { logo: Logo::Imagen, ..cargar_ajustes() };
        for mueve in [true, false] {
            taller.dibujar(&mut l, (0, 0), (590, 140), Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| inicio_ui(ui, &mut a, mueve, &mut false));
            });
            crate::foto(&l, if mueve { "ajustes-boton-gif" } else { "ajustes-boton" });
        }
    }

    /// La página de Aspecto, y la barrita de cada color en cada variante, en `DONDE`.
    #[test]
    #[ignore]
    fn aspecto_en_foto() {
        let mut taller = eframe::Taller::default();
        crate::poner_estilo(&taller.ctx);
        let mut l = eframe::Lamina::nueva(0, 1).unwrap();
        taller.dibujar(&mut l, (0, 0), (600, 1300), Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| aspecto_ui(ui, Borde::Abajo));
        });
        crate::foto(&l, "aspecto");
        let mut l = eframe::Lamina::nueva(0, 1).unwrap();
        taller.dibujar(&mut l, (0, 0), (1330, 1180), Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (i, luz) in [Luz::Oscuro, Luz::Claro].into_iter().enumerate() {
                    for (y, v) in Variante::TODAS.into_iter().enumerate() {
                        for (x, c) in Color::TODOS[1..].iter().enumerate() {
                            let r = Rect::from_min_size(pos2(8.0 + 146.0 * x as f32, 8.0 + 72.0 * (y + 8 * i) as f32), vec2(138.0, 64.0));
                            fondo_de_muestra(ui.painter(), r);
                            barrita(ui.painter(), r, &Aspecto { color: *c, variante: v, luz, material: Material::Solido, diseno: tema::Diseno::Bloques, ..Default::default() }, Borde::Abajo);
                        }
                    }
                }
            });
        });
        crate::foto(&l, "variantes");
    }
}
