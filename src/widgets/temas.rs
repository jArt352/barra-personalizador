//! Temas de escritorio: varios widgets ya colocados, para ponerlos todos a la vez.

use super::{dentro, Caja, Clase, Fondo, Letra, Lista, Mio, Widget, MIOS};
use crate::pantallas;
use crate::tema::Color;

pub struct Pieza {
    pub clase: Clase,
    pub estilo: usize,
    pub tam: f32,
    pub fondo: Fondo,
    letra: Option<Letra>,
    color: Option<Color>,
    /// A qué parte de la pantalla se pega: 0 es la izquierda o arriba, y 1, la derecha o abajo.
    en: (f32, f32),
    /// Y cuánto se aparta de ahí, en puntos.
    mas: (f32, f32),
}

const fn p(clase: Clase, estilo: usize, tam: f32, en: (f32, f32), mas: (f32, f32)) -> Pieza {
    Pieza { clase, estilo, tam, fondo: Fondo::Cristal, letra: None, color: None, en, mas }
}

const fn liquido(q: Pieza) -> Pieza {
    Pieza { fondo: Fondo::Liquido, ..q }
}

const fn sin_fondo(q: Pieza) -> Pieza {
    Pieza { fondo: Fondo::Nada, ..q }
}

const fn con(q: Pieza, letra: Option<Letra>, color: Option<Color>) -> Pieza {
    Pieza { letra, color, ..q }
}

const DERECHA: (f32, f32) = (1.0, 0.0);
const LIBRO: Option<Letra> = Some(Letra::Libro);

pub const TEMAS: [(&str, &[Pieza]); 15] = [
    (
        "Vorz",
        &[
            sin_fondo(p(Clase::Reloj, 14, 1.0, DERECHA, (-24.0, 24.0))),
            sin_fondo(p(Clase::Musica, 9, 1.0, (1.0, 1.0), (-24.0, -24.0))),
            sin_fondo(p(Clase::Cancion, 0, 1.0, (0.08, 1.0), (0.0, -40.0))),
        ],
    ),
    (
        "Esencial",
        &[
            p(Clase::Reloj, 0, 1.0, DERECHA, (-16.0, 16.0)),
            p(Clase::Tiempo, 0, 1.0, DERECHA, (-16.0, 146.0)),
            p(Clase::Musica, 0, 1.0, DERECHA, (-16.0, 316.0)),
            p(Clase::Equipo, 0, 1.0, DERECHA, (-16.0, 436.0)),
        ],
    ),
    (
        "Despejado",
        &[sin_fondo(p(Clase::Reloj, 0, 1.6, (0.5, 0.0), (0.0, 56.0))), sin_fondo(p(Clase::Musica, 4, 1.0, (0.5, 1.0), (0.0, -36.0)))],
    ),
    (
        "Estudio",
        &[
            p(Clase::Reloj, 0, 1.0, DERECHA, (-16.0, 16.0)),
            p(Clase::Calendario, 0, 1.0, DERECHA, (-16.0, 146.0)),
            p(Clase::Equipo, 1, 1.0, DERECHA, (-16.0, 420.0)),
            p(Clase::Nota, 0, 1.0, DERECHA, (-328.0, 16.0)),
            p(Clase::Tiempo, 0, 1.0, DERECHA, (-328.0, 218.0)),
            p(Clase::Musica, 0, 1.0, DERECHA, (-328.0, 388.0)),
        ],
    ),
    (
        "Vinilo",
        &[
            con(p(Clase::Musica, 2, 1.25, (1.0, 1.0), (-24.0, -24.0)), None, Some(Color::Ambar)),
            con(p(Clase::Reloj, 2, 1.0, DERECHA, (-24.0, 24.0)), None, Some(Color::Ambar)),
            con(p(Clase::Calendario, 1, 1.0, DERECHA, (-180.0, 24.0)), None, Some(Color::Ambar)),
        ],
    ),
    (
        "Póster",
        &[
            p(Clase::Musica, 3, 1.25, (1.0, 0.5), (-24.0, 0.0)),
            p(Clase::Reloj, 1, 1.0, (1.0, 0.5), (-286.0, -78.0)),
            p(Clase::Tiempo, 1, 1.0, (1.0, 0.5), (-286.0, 104.0)),
        ],
    ),
    (
        "Revista",
        &[
            sin_fondo(con(p(Clase::Reloj, 0, 1.6, DERECHA, (-24.0, 24.0)), LIBRO, None)),
            sin_fondo(con(p(Clase::Texto, 1, 1.0, DERECHA, (-84.0, 222.0)), LIBRO, None)),
            sin_fondo(con(p(Clase::Musica, 4, 1.25, (1.0, 1.0), (-24.0, -24.0)), LIBRO, None)),
        ],
    ),
    (
        "Líquido",
        &[
            liquido(p(Clase::Reloj, 0, 1.25, DERECHA, (-24.0, 24.0))),
            liquido(p(Clase::Tiempo, 0, 1.25, DERECHA, (-24.0, 184.0))),
            liquido(p(Clase::Musica, 0, 1.25, (1.0, 1.0), (-24.0, -24.0))),
        ],
    ),
    (
        "Piezas",
        &[
            sin_fondo(p(Clase::Horas, 0, 1.25, DERECHA, (-140.0, 24.0))),
            sin_fondo(p(Clase::Minutos, 0, 1.25, DERECHA, (-24.0, 216.0))),
            sin_fondo(p(Clase::Fecha, 2, 1.0, DERECHA, (-24.0, 410.0))),
        ],
    ),
    (
        "Contorno",
        &[
            sin_fondo(p(Clase::Horas, 1, 1.0, (0.5, 0.0), (-166.0, 56.0))),
            sin_fondo(p(Clase::Minutos, 4, 1.0, (0.5, 0.0), (166.0, 56.0))),
            sin_fondo(p(Clase::Fecha, 0, 0.8, (0.5, 0.0), (0.0, 222.0))),
        ],
    ),
    (
        "Agenda",
        &[
            p(Clase::Fecha, 4, 1.0, DERECHA, (-24.0, 24.0)),
            p(Clase::Fecha, 3, 1.0, DERECHA, (-180.0, 142.0)),
            p(Clase::Fecha, 8, 1.0, DERECHA, (-24.0, 142.0)),
            p(Clase::Fecha, 6, 1.0, DERECHA, (-24.0, 302.0)),
            p(Clase::Nota, 2, 1.0, DERECHA, (-24.0, 426.0)),
        ],
    ),
    (
        "Concierto",
        &[
            sin_fondo(p(Clase::Reloj, 10, 1.0, DERECHA, (-24.0, 24.0))),
            sin_fondo(p(Clase::Cancion, 5, 0.8, DERECHA, (-24.0, 164.0))),
            sin_fondo(p(Clase::Visualizador, 1, 1.6, (1.0, 1.0), (-24.0, -116.0))),
            liquido(p(Clase::Musica, 5, 1.25, (1.0, 1.0), (-24.0, -24.0))),
        ],
    ),
    (
        "Mínimo",
        &[
            sin_fondo(p(Clase::Fecha, 10, 0.8, DERECHA, (-24.0, 24.0))),
            liquido(p(Clase::Reloj, 8, 1.0, (1.0, 1.0), (-24.0, -100.0))),
            liquido(p(Clase::Musica, 5, 1.0, (1.0, 1.0), (-24.0, -24.0))),
        ],
    ),
    // El reloj se lleva luego detrás de la figura del fondo, si hay alguna.
    (
        "Ayaymama",
        &[
            sin_fondo(p(Clase::Reloj, 15, 0.92, (0.0, 0.0), (24.0, 72.0))),
            p(Clase::Tiempo, 2, 1.0, (0.0, 1.0), (24.0, -176.0)),
            p(Clase::Fecha, 11, 1.0, (0.0, 1.0), (228.0, -176.0)),
            p(Clase::Musica, 10, 1.0, (0.0, 1.0), (24.0, -24.0)),
        ],
    ),
    (HONDO, &[sin_fondo(p(Clase::Reloj, 15, 1.25, (0.5, 0.0), (0.0, 64.0))), liquido(p(Clase::Musica, 0, 1.0, (1.0, 1.0), (-24.0, -24.0)))]),
];

pub(super) const HONDO: &str = "Profundidad";

/// Lleva ese widget a donde mejor queda detrás de la figura del fondo. Sin figura, se queda donde está.
pub fn a_la_figura(l: &mut Lista, id: u32) {
    let sin_iconos = l.sin_iconos && l.hay(Clase::Caja);
    let Some(w) = l.puestos.iter_mut().find(|w| w.id == id) else { return };
    let hay = pantallas::con_libre();
    let Some((clave, marco, libre)) = hay.iter().find(|p| p.0 == w.pantalla).or(hay.first()) else { return };
    let dibujos = std::thread::spawn(|| {
        crate::win::iniciar_com();
        crate::fondos::lo_puesto()
    });
    w.a_la_figura = false;
    let Some(f) = dibujos.join().ok().flatten().and_then(|d| d.into_iter().find(|d| d.clave == *clave)?.figura) else { return };
    if !f.lista() {
        // Hay que buscarla: irá solo cuando se encuentre (ver `anfitrion`).
        (w.a_la_figura, w.delante, w.detras) = (true, false, true);
        return;
    }
    let Some(s) = f.silueta() else { return };
    let e = pantallas::escala(*marco).unwrap_or(1.0);
    let (dentro, postura) = w.medidas(w.tam * e);
    let tam = postura.map_or(dentro, |p| p.tam);
    let suyo = (libre.0 - marco.0, libre.1 - marco.1, libre.2 - marco.0, libre.3 - marco.1);
    let iconos = if sin_iconos { vec![] } else { crate::escritorio::ocupado() };
    let iconos: Vec<Caja> = iconos.iter().map(|c| (c.0 - marco.0, c.1 - marco.1, c.2 - marco.0, c.3 - marco.1)).collect();
    if let Some(q) = s.mejor_sitio((marco.2 - marco.0, marco.3 - marco.1), suyo, tam, (12.0 * e).round() as i32, &iconos) {
        (w.sitio, w.delante, w.detras) = (Some(q), false, true);
    }
}

/// Cambia un reloj por sus horas, sus minutos y la fecha, donde estaba. Se puede volver a lo de antes.
pub fn separar(l: &mut Lista, id: u32) {
    let Some(w) = l.puestos.iter().find(|w| w.id == id && w.clase == Clase::Reloj).cloned() else { return };
    let antes = l.puestos.clone();
    let hay = pantallas::con_libre();
    let e = hay.iter().find(|p| p.0 == w.pantalla).or(hay.first()).and_then(|p| pantallas::escala(p.1)).unwrap_or(1.0);
    let nuevo = antes.iter().map(|w| w.id).max().unwrap_or(0) + 1;
    let (x, y) = w.sitio.unwrap_or_default();
    let alto = |c: Clase, estilo| (c.medida(estilo).1 * w.tam * e).round() as i32 + (8.0 * e) as i32;
    let (h, m) = (alto(Clase::Horas, 0), alto(Clase::Minutos, 0));
    l.puestos.retain(|q| q.id != id);
    for (i, (clase, estilo, baja)) in [(Clase::Horas, 0, 0), (Clase::Minutos, 0, h), (Clase::Fecha, 2, h + m)].into_iter().enumerate() {
        l.puestos.push(Widget { id: nuevo + i as u32, clase, estilo, fondo: Fondo::Nada, sitio: w.sitio.map(|_| (x, y + baja)), a_la_figura: false, ..w.clone() });
    }
    l.antes = Some(antes);
}

/// Dónde cae cada pieza en una pantalla con ese sitio libre.
pub fn colocar(v: &[Pieza], libre: Caja, escala: f32) -> Vec<Caja> {
    v.iter()
        .map(|q| {
            let (w, h) = q.clase.medida(q.estilo);
            let tam = ((w * q.tam * escala).round() as i32, (h * q.tam * escala).round() as i32);
            let x = libre.0 as f32 + q.en.0 * (libre.2 - libre.0 - tam.0) as f32 + q.mas.0 * escala;
            let y = libre.1 as f32 + q.en.1 * (libre.3 - libre.1 - tam.1) as f32 + q.mas.1 * escala;
            let (x, y) = dentro((x.round() as i32, y.round() as i32), tam, libre);
            (x, y, x + tam.0, y + tam.1)
        })
        .collect()
}

/// Pone el tema en la pantalla principal. Lo que hubiera en otras no se toca, y ningún texto escrito se pierde: pasa a
/// las notas del tema y, si no caben todas, siguen ahí.
pub fn aplicar(l: &mut Lista, cual: usize) {
    let Some((nombre, piezas)) = TEMAS.get(cual) else { return };
    let Some((clave, marco, libre)) = pantallas::con_libre().into_iter().next() else { return };
    let antes: Vec<u32> = l.puestos.iter().map(|w| w.id).collect();
    poner(l, piezas, clave, marco, libre, pantallas::escala(marco).unwrap_or(1.0));
    if *nombre == HONDO {
        if let Some(id) = l.puestos.iter().find(|w| w.clase == Clase::Reloj && !antes.contains(&w.id)).map(|w| w.id) {
            a_la_figura(l, id);
        }
    }
}

pub(super) fn poner(l: &mut Lista, piezas: &[Pieza], clave: String, marco: Caja, libre: Caja, escala: f32) {
    let antes = l.puestos.clone();
    let mut id = antes.iter().map(|w| w.id).max().unwrap_or(0);
    let (fuera, aqui): (Vec<Widget>, Vec<Widget>) = std::mem::take(&mut l.puestos).into_iter().partition(|w| w.pantalla != clave);
    l.puestos = fuera;
    let mut escritas: Vec<Widget> = aqui.into_iter().filter(Widget::escrito).collect();
    for (q, c) in piezas.iter().zip(colocar(piezas, libre, escala)) {
        id += 1;
        let texto = escritas.iter().position(|w| w.clase == q.clase).map(|i| escritas.remove(i).texto).unwrap_or_default();
        l.puestos.push(Widget {
            id,
            clase: q.clase,
            estilo: q.estilo,
            tam: q.tam,
            fondo: q.fondo,
            pantalla: clave.clone(),
            sitio: Some((c.0 - marco.0, c.1 - marco.1)),
            texto,
            letra: q.letra,
            color: q.color,
            delante: false,
            detras: false,
            inclina: [0.0; 3],
            sonido: Default::default(),
            a_la_figura: false,
        });
    }
    // A estas se les busca un hueco.
    l.puestos.extend(escritas.into_iter().map(|w| Widget { sitio: None, ..w }));
    l.antes = Some(antes);
}

/// Lo escrito en las notas es de quien escribe: no va en ninguna plantilla.
pub fn sin_notas(v: &[Widget]) -> Vec<Widget> {
    v.iter().cloned().map(|w| if w.clase == Clase::Nota { Widget { texto: String::new(), ..w } } else { w }).collect()
}

/// Lo que hay puesto, con un nombre. El contenido de las notas no se guarda: es de quien escribe, no del tema.
pub fn guardar(l: &mut Lista, nombre: &str) {
    let nombre: String = nombre.trim().chars().take(24).collect();
    let nombre = if nombre.is_empty() {
        (1..).map(|i| crate::frase!("Mi tema {i}")).find(|n| l.mios.iter().all(|m| m.nombre != *n)).unwrap_or_default()
    } else {
        nombre
    };
    let widgets = sin_notas(&l.puestos);
    match l.mios.iter().position(|m| m.nombre == nombre) {
        Some(i) => l.mios[i].widgets = widgets,
        None if l.mios.len() < MIOS => l.mios.push(Mio { nombre, widgets }),
        None => {}
    }
}

/// Pone uno de los guardados. Las notas escritas pasan a las suyas y, si no caben todas, siguen ahí.
pub fn aplicar_mio(l: &mut Lista, cual: usize) {
    if let Some(m) = l.mios.get(cual).cloned() {
        aplicar_estos(l, m.widgets);
    }
}

pub fn aplicar_estos(l: &mut Lista, nuevos: Vec<Widget>) {
    let antes = std::mem::take(&mut l.puestos);
    let de_un_tema = |w: &Widget| w.clase != Clase::Nota && l.mios.iter().flat_map(|m| &m.widgets).chain(&nuevos).any(|x| x.clase == w.clase && x.texto == w.texto);
    let mut escritas: Vec<Widget> = antes.iter().filter(|w| w.escrito() && !de_un_tema(w)).cloned().collect();
    let mut id = antes.iter().map(|w| w.id).max().unwrap_or(0);
    for w in nuevos.iter().cloned() {
        id += 1;
        let suyo = escritas.iter().position(|e| w.texto.is_empty() && e.clase == w.clase).map(|i| escritas.remove(i).texto);
        l.puestos.push(Widget { id, texto: suyo.unwrap_or_else(|| w.texto.clone()), ..w });
    }
    l.puestos.extend(escritas.into_iter().map(|w| Widget { sitio: None, ..w }));
    l.antes = Some(antes);
}

/// Cada widget con su sitio, de 0 a 1 a lo ancho.
pub type Esbozo = Vec<(Clase, Fondo, [f32; 4])>;

/// Dónde cae cada uno en la pantalla en la que más hay, de 0 a 1 a lo ancho.
pub fn en_pequeno(v: &[Widget]) -> Esbozo {
    let todas = pantallas::con_libre();
    let de = |w: &Widget| todas.iter().find(|p| p.0 == w.pantalla).or(todas.first());
    let Some(p) = todas.iter().max_by_key(|p| v.iter().filter(|w| de(w).is_some_and(|q| q.0 == p.0)).count()) else { return vec![] };
    let (ancho, e) = ((p.1 .2 - p.1 .0).max(1) as f32, pantallas::escala(p.1).unwrap_or(1.0));
    v.iter()
        .filter(|w| de(w).is_some_and(|q| q.0 == p.0))
        .filter_map(|w| {
            let ((x, y), (a, b)) = (w.sitio?, w.clase.medida(w.estilo));
            let (x, y) = (x as f32, y as f32);
            Some((w.clase, w.fondo, [x, y, x + a * w.tam * e, y + b * w.tam * e].map(|n| n / ancho)))
        })
        .collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn caben_y_no_se_pisan() {
        // Un portátil al 125 % con la barra a la izquierda, uno pequeño, y una pantalla grande.
        for (libre, e) in [((84, 0, 1920, 1080), 1.25), ((0, 0, 1366, 728), 1.0), ((0, 0, 3840, 2080), 1.5)] {
            for (n, v) in TEMAS {
                let c = colocar(v, libre, e);
                for (i, a) in c.iter().enumerate() {
                    assert!(a.0 >= libre.0 && a.1 >= libre.1 && a.2 <= libre.2 && a.3 <= libre.3, "{n} {a:?}");
                    for b in &c[..i] {
                        assert!(!super::super::pisa(*a, *b, 0), "{n} en {libre:?}: {a:?} {b:?}");
                    }
                }
                assert!(v.iter().all(|q| q.estilo < q.clase.estilos().len()), "{n}");
            }
        }
    }

    #[test]
    fn los_temas_propios_vuelven_y_las_notas_siguen() {
        let mut l: Lista = serde_json::from_str(r#"{"puestos":[{"id":1,"clase":"Nota","texto":"compra","sitio":[5,6]},{"id":2,"clase":"Texto","texto":"Hola"}]}"#).unwrap();
        guardar(&mut l, "  Casa ");
        guardar(&mut l, "");
        assert_eq!(l.mios.iter().map(|m| m.nombre.as_str()).collect::<Vec<_>>(), ["Casa", "Mi tema 1"]);
        assert!(l.mios[0].widgets[0].texto.is_empty());
        l.puestos = serde_json::from_str(r#"[{"id":7,"clase":"Nota","texto":"otra cosa"},{"id":8,"clase":"Reloj"},{"id":9,"clase":"Nota","texto":"y otra"}]"#).unwrap();
        aplicar_mio(&mut l, 0);
        assert_eq!(l.puestos.iter().map(|w| w.texto.as_str()).collect::<Vec<_>>(), ["otra cosa", "Hola", "y otra"]);
        assert_eq!((l.puestos[0].sitio, l.puestos[2].sitio), (Some((5, 6)), None));
        // El rótulo es del tema: al poner otro no se queda encima.
        guardar(&mut l, "Con reloj");
        l.mios[2].widgets.retain(|w| w.clase == Clase::Nota);
        aplicar_mio(&mut l, 2);
        assert!(l.puestos.iter().all(|w| w.clase == Clase::Nota) && l.puestos.len() == 2);
        // Guardar con el mismo nombre lo cambia, y hay un tope.
        (0..20).for_each(|i| guardar(&mut l, &format!("t{i}")));
        guardar(&mut l, "Casa");
        assert_eq!((l.mios.len(), l.mios[0].widgets.len()), (MIOS, 2));
        let otra: Lista = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(otra.mios, l.mios);
    }

    #[test]
    fn un_reloj_se_separa_y_se_vuelve_a_juntar() {
        let mut l: Lista = serde_json::from_str(r#"{"puestos":[{"id":4,"clase":"Reloj","estilo":3,"sitio":[10,20],"color":"Rosa"},{"id":9,"clase":"Nota"}]}"#).unwrap();
        let antes = l.puestos.clone();
        l.cumplir(super::super::Orden::Separar(9));
        assert_eq!(l.puestos, antes);
        l.cumplir(super::super::Orden::Separar(4));
        assert_eq!(l.puestos.iter().map(|w| (w.id, w.clase)).collect::<Vec<_>>(), [(9, Clase::Nota), (10, Clase::Horas), (11, Clase::Minutos), (12, Clase::Fecha)]);
        assert!(l.puestos[1].sitio == Some((10, 20)) && l.puestos[2].sitio.unwrap().1 >= 20 + 150 && l.puestos[3].color == antes[0].color);
        l.cumplir(super::super::Orden::Volver);
        assert_eq!(l.puestos, antes);
    }

    #[test]
    fn lo_escrito_no_se_pierde() {
        let mut l: Lista = serde_json::from_str(
            r#"{"puestos":[{"id":1,"clase":"Nota","texto":"uno"},{"id":2,"clase":"Nota","texto":"dos"},{"id":3,"clase":"Reloj"},{"id":4,"clase":"Nota","pantalla":"otra","texto":"allí"}]}"#,
        )
        .unwrap();
        let antes = l.puestos.clone();
        let m = (0, 0, 1920, 1080);
        poner(&mut l, TEMAS[3].1, String::new(), m, m, 1.0);
        let t = |l: &Lista| l.puestos.iter().filter(|w| !w.texto.is_empty()).map(|w| w.texto.clone()).collect::<Vec<_>>();
        assert_eq!(t(&l), ["allí", "uno", "dos"]);
        assert_eq!((l.puestos.len(), l.puestos.iter().filter(|w| w.clase == Clase::Reloj).count()), (8, 1));
        l.cumplir(super::super::Orden::Volver);
        assert_eq!(l.puestos, antes);
        l.cumplir(super::super::Orden::Volver);
        assert_eq!(l.puestos.len(), 8);
    }
}
