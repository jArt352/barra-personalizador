//! Los widgets de una plantilla en un archivo: sin nada del equipo del que salen, y con su sitio dicho desde los bordes,
//! para que queden igual en una pantalla de otro tamaño.

use super::letras::{todas, Letra};
use super::{dentro, pisa, sanos, temas, Caja, Clase, Widget};
use crate::pantallas;
use serde::{Deserialize, Serialize};

/// Una nota larga cabe de sobra.
const LARGO: usize = 4000;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pieza {
    #[serde(flatten)]
    w: Widget,
    /// A lo ancho y a lo alto: el borde del que cuelga (0, 1 en el centro, 2) y cuánto se aparta, en puntos.
    #[serde(default)]
    lugar: Option<[(u8, f32); 2]>,
    /// Una letra instalada, por su nombre: dónde está el archivo es cosa de cada equipo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    letra_de: Option<String>,
}

fn tamano(w: &Widget, e: f32) -> (i32, i32) {
    let (t, p) = w.medidas(w.tam * e);
    p.map_or(t, |p| p.tam)
}

/// De dónde cuelga y a cuánto, en un eje: desde dónde y hasta dónde está libre, y dónde empieza y cuánto mide.
fn colgar((a, b): (i32, i32), x: i32, largo: i32, e: f32) -> (u8, f32) {
    let centro = (x + largo / 2 - a) as f32 / (b - a).max(1) as f32;
    let de = if centro < 0.36 { 0 } else if centro > 0.64 { 2 } else { 1 };
    (de, (x - base((a, b), largo, de)) as f32 / e)
}

fn base((a, b): (i32, i32), largo: i32, de: u8) -> i32 {
    match de {
        0 => a,
        1 => (a + b - largo) / 2,
        _ => b - largo,
    }
}

fn relativa(marco: Caja, libre: Caja) -> Caja {
    (libre.0 - marco.0, libre.1 - marco.1, libre.2 - marco.0, libre.3 - marco.1)
}

/// Los de la pantalla principal o, si ahí no hay ninguno, los de la que más tenga. Dice también cuál es.
pub fn soltar(v: &[Widget]) -> (Vec<Pieza>, usize) {
    let hay = pantallas::con_libre();
    let de = |w: &Widget| hay.iter().position(|p| p.0 == w.pantalla).unwrap_or(0);
    let cuantos = |n: usize| v.iter().filter(|w| de(w) == n).count();
    let cual = if cuantos(0) > 0 { 0 } else { (0..hay.len()).max_by_key(|n| cuantos(*n)).unwrap_or(0) };
    let Some(p) = hay.get(cual) else { return (vec![], 0) };
    let suyos: Vec<Widget> = v.iter().filter(|w| de(w) == cual).cloned().collect();
    (en_piezas(&suyos, relativa(p.1, p.2), pantallas::escala(p.1).unwrap_or(1.0)), cual)
}

fn en_piezas(v: &[Widget], libre: Caja, e: f32) -> Vec<Pieza> {
    let uno = |w: &Widget| {
        let (a, b) = tamano(w, e);
        let lugar = w.sitio.map(|(x, y)| [colgar((libre.0, libre.2), x, a, e), colgar((libre.1, libre.3), y, b, e)]);
        let (letra, letra_de) = match w.letra {
            Some(l @ Letra::Otra(_)) => (None, Some(l.nombre().to_string())),
            l => (l, None),
        };
        Pieza { w: Widget { pantalla: String::new(), sitio: None, a_la_figura: false, letra, ..w.clone() }, lugar, letra_de }
    };
    // Los de otras personas no van: quien la reciba decide qué complementos añade.
    temas::sin_notas(v).iter().filter(|w| !matches!(w.clase, Clase::Ajeno(_))).map(uno).collect()
}

/// Los pone en la pantalla principal de este equipo.
pub fn recoger(v: Vec<Pieza>) -> Vec<Widget> {
    let Some(p) = pantallas::con_libre().into_iter().next() else { return vec![] };
    let letras = if v.iter().any(|q| q.letra_de.is_some()) { todas() } else { vec![] };
    en_widgets(v, &letras, p.0, relativa(p.1, p.2), pantallas::escala(p.1).unwrap_or(1.0))
}

fn en_widgets(v: Vec<Pieza>, letras: &[Letra], pantalla: String, libre: Caja, e: f32) -> Vec<Widget> {
    let mut puestos: Vec<Caja> = vec![];
    let (mut lugares, mut w): (Vec<_>, Vec<Widget>) = v
        .into_iter()
        .filter(|q| !matches!(q.w.clase, Clase::Ajeno(_)))
        .map(|q| {
            // Un archivo ajeno no dice qué archivos de aquí se abren: la letra se busca entre las instaladas.
            let suya = q.w.letra.filter(|l| !matches!(l, Letra::Otra(_)));
            let letra = suya.or_else(|| letras.iter().copied().find(|l| Some(l.nombre()) == q.letra_de.as_deref()));
            let texto = q.w.texto.chars().take(LARGO).collect();
            (q.lugar, Widget { pantalla: pantalla.clone(), sitio: None, a_la_figura: false, letra, texto, ..q.w })
        })
        .unzip();
    sanos(&mut w);
    lugares.truncate(w.len());
    for (w, l) in w.iter_mut().zip(lugares) {
        let Some([x, y]) = l.filter(|l| l.iter().all(|q| q.1.is_finite())) else { continue };
        let t = tamano(w, e);
        let en = |eje, largo, (de, mas): (u8, f32)| base(eje, largo, de).saturating_add((mas.clamp(-20_000.0, 20_000.0) * e).round() as i32);
        let s = dentro((en((libre.0, libre.2), t.0, x), en((libre.1, libre.3), t.1, y)), t, libre);
        let c = (s.0, s.1, s.0 + t.0, s.1 + t.1);
        // En una pantalla más pequeña puede no haber sitio para todos ahí: a ese se le busca un hueco.
        if puestos.iter().all(|p| !pisa(*p, c, 0)) {
            puestos.push(c);
            w.sitio = Some(s);
        }
    }
    w
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::widgets::Clase;

    fn varios() -> Vec<Widget> {
        serde_json::from_str(
            r#"[{"id":1,"clase":"Reloj","sitio":[1500,24],"pantalla":"MONITOR\\ABC","letra":{"nombre":"Rara","archivo":"C:\\Users\\alguien\\rara.ttf"}},
                {"id":2,"clase":"Tiempo","sitio":[1500,184],"color":"Rosa"},{"id":3,"clase":"Musica","estilo":9,"inclina":[4,-10,2],"sitio":[1300,700]},
                {"id":4,"clase":"Nota","sitio":[40,40],"texto":"secreto"},{"id":5,"clase":"Texto","estilo":1,"sitio":[760,500],"texto":"Hola"}]"#,
        )
        .unwrap()
    }

    #[test]
    fn en_el_mismo_equipo_vuelven_a_su_sitio_y_no_llevan_nada_suyo() {
        let v = varios();
        let libre = (0, 0, 1920, 1019);
        let t = serde_json::to_string(&en_piezas(&v, libre, 1.25)).unwrap();
        assert!(!t.contains("secreto") && !t.contains("alguien") && !t.contains("MONITOR") && t.contains("Rara"), "{t}");
        let p: Vec<Pieza> = serde_json::from_str(&t).unwrap();
        let w = en_widgets(p, &[], "aqui".into(), libre, 1.25);
        assert_eq!(w.iter().map(|w| w.sitio).collect::<Vec<_>>(), v.iter().map(|w| w.sitio).collect::<Vec<_>>());
        assert!(w[0].letra.is_none() && w[1].color == v[1].color && w[2].inclina == v[2].inclina && w[4].texto == "Hola" && w.iter().all(|w| w.pantalla == "aqui"));
    }

    #[test]
    fn caben_en_otras_pantallas_sin_pisarse() {
        for (libre, e) in [((0, 0, 1366, 728), 1.0), ((84, 0, 3840, 2160), 1.5), ((0, 40, 1280, 720), 1.5), ((0, 0, 1080, 1920), 1.0)] {
            let w = en_widgets(en_piezas(&varios(), (0, 0, 1920, 1019), 1.25), &[], String::new(), libre, e);
            let c: Vec<Caja> = w.iter().filter_map(|w| Some((w.sitio?, tamano(w, e)))).map(|((x, y), (a, b))| (x, y, x + a, y + b)).collect();
            assert!(c.len() >= 3, "{libre:?}");
            for (i, a) in c.iter().enumerate() {
                assert!(a.0 >= libre.0 && a.1 >= libre.1 && a.2 <= libre.2 && a.3 <= libre.3, "{libre:?} {a:?}");
                assert!(c[..i].iter().all(|b| !pisa(*a, *b, 0)));
            }
            // El reloj sigue arriba a la derecha.
            let (x, y) = w[0].sitio.unwrap();
            assert!(x > libre.0 + (libre.2 - libre.0) / 3 && y < libre.1 + 60);
        }
    }

    #[test]
    fn lo_imposible_no_hace_dano() {
        let t = format!(
            r#"[{{"id":1,"clase":"Reloj","estilo":999,"tam":1e30,"lugar":[[9,1e38],[7,-1e38]],"letra":{{"nombre":"x","archivo":"\\\\malo\\x.ttf"}}}},{{"id":1,"clase":"Texto","texto":"{}","sitio":[2147483647,-2147483648]}}]"#,
            "a".repeat(90_000)
        );
        let w = en_widgets(serde_json::from_str(&t).unwrap(), &[], String::new(), (0, 0, 1920, 1080), 1.0);
        assert_eq!((w[0].tam, w[0].letra, w[1].texto.len(), w[1].sitio), (2.5, None, LARGO, None));
        assert!(w[0].id != w[1].id && w[0].estilo == Clase::Reloj.estilos().len() - 1);
    }
}
