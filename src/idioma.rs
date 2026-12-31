//! El idioma de lo que se lee en la barra. En el código los textos están en español, y ese mismo texto es la clave con la
//! que se busca en `assets/idiomas`. Sin elegir ninguno se usa el de Windows y, si no está entre estos, el inglés.

use std::collections::HashMap;
#[cfg(not(test))]
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(u8)]
pub enum Lengua {
    Es,
    En,
    Pt,
    Fr,
    De,
    It,
}

use Lengua::*;

/// Cada uno con su nombre en su propio idioma.
pub const TODAS: [(Lengua, &str, &str); 6] = [(Es, "es", "Español"), (En, "en", "English"), (Pt, "pt", "Português"), (Fr, "fr", "Français"), (De, "de", "Deutsch"), (It, "it", "Italiano")];

#[cfg(not(test))]
static ACTUAL: AtomicU8 = AtomicU8::new(0);

#[cfg(not(test))]
pub fn actual() -> Lengua {
    TODAS[ACTUAL.load(Relaxed) as usize % TODAS.len()].0
}

/// «es», «en»…
pub fn codigo() -> &'static str {
    TODAS[actual() as usize].1
}

/// Pone el elegido; vacío o desconocido, el de Windows. Dice si ha cambiado.
pub fn poner(elegido: &str) -> bool {
    let l = TODAS.iter().find(|x| x.1 == elegido).map_or_else(de_windows, |x| x.0);
    cambiar(l) != l
}

#[cfg(not(test))]
fn cambiar(l: Lengua) -> Lengua {
    TODAS[ACTUAL.swap(l as u8, Relaxed) as usize].0
}

pub fn de_windows() -> Lengua {
    // Los diez bits bajos dicen la lengua, sea del país que sea.
    match unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff {
        0x0a => Es,
        0x16 => Pt,
        0x0c => Fr,
        0x07 => De,
        0x10 => It,
        _ => En,
    }
}

/// Ese texto en todos los idiomas, sin repetir y con el elegido delante: para dar con lo que se dejó escrito en otro.
pub fn en_todas(es: &'static str) -> Vec<&'static str> {
    let de = |l| crudo(l).and_then(|t| t.lines().find_map(|x| x.strip_prefix(es)?.strip_prefix('\t'))).unwrap_or(es);
    let mut v = vec![de(actual())];
    for (l, ..) in TODAS {
        if !v.contains(&de(l)) {
            v.push(de(l));
        }
    }
    v
}

struct Diccionario {
    /// Todo el archivo: lo que apunta aquí ya está traducido.
    texto: &'static str,
    por: HashMap<&'static str, &'static str>,
}

fn crudo(l: Lengua) -> Option<&'static str> {
    Some(match l {
        Es => return None,
        En => include_str!("../assets/idiomas/en.txt"),
        Pt => include_str!("../assets/idiomas/pt.txt"),
        Fr => include_str!("../assets/idiomas/fr.txt"),
        De => include_str!("../assets/idiomas/de.txt"),
        It => include_str!("../assets/idiomas/it.txt"),
    })
}

/// Solo se prepara el que se usa.
fn diccionario(l: Lengua) -> Option<&'static Diccionario> {
    static HECHOS: [OnceLock<Diccionario>; 6] = [const { OnceLock::new() }; 6];
    let crudo = crudo(l)?;
    Some(HECHOS[l as usize].get_or_init(|| {
        // Una por línea: el español, un tabulador y la traducción. Los saltos de línea van como «\n».
        let crudo = crudo.replace('\r', "");
        // Para las fotos: lo que salga sin marcar es que no pasa por aquí.
        #[cfg(test)]
        let crudo = if l == En && std::env::var("LENGUA").is_ok_and(|l| l == "xx") { crudo.lines().filter_map(|x| x.split_once('\t')).map(|(a, _)| format!("{a}\t{}[{a}]\n", if a.starts_with(' ') { " " } else { "" })).collect() } else { crudo };
        let texto: &'static str = Box::leak(crudo.into_boxed_str());
        let entero = |t: &'static str| if t.contains("\\n") { &*Box::leak(t.replace("\\n", "\n").into_boxed_str()) } else { t };
        Diccionario { texto, por: texto.lines().filter_map(|x| x.split_once('\t')).map(|(a, b)| (entero(a), entero(b))).collect() }
    }))
}

/// Ese texto, en el idioma elegido. Lo que no se conoce, como el nombre de un programa, se queda como está.
pub fn di(es: &str) -> &str {
    let Some(d) = diccionario(actual()) else { return es };
    // Ya traducido: no se hace dos veces, que «Apagar» es «desligar» en portugués y «borrar» se dice «apagar».
    if d.texto.as_bytes().as_ptr_range().contains(&es.as_ptr()) {
        return es;
    }
    d.por.get(es).copied().unwrap_or(es)
}

/// Una palabra que en español vale para dos cosas y fuera no: en los diccionarios, «palabra|cuál».
pub fn di_de(es: &'static str, cual: &str) -> &'static str {
    diccionario(actual()).and_then(|d| d.por.get(format!("{es}|{cual}").as_str()).copied()).unwrap_or_else(|| di(es))
}

/// Como `format!`, en el idioma elegido.
#[macro_export]
macro_rules! frase {
    ($es:literal $($resto:tt)*) => { $crate::idioma::frase($es, format!($es $($resto)*)) };
}

/// Los trozos fijos y los huecos de una plantilla.
fn partes(t: &str) -> (Vec<&str>, Vec<&str>) {
    let (mut fijos, mut huecos, mut queda) = (vec![], vec![], t);
    while let Some((a, b)) = queda.find('{').and_then(|a| Some((a, a + queda[a..].find('}')?))) {
        fijos.push(&queda[..a]);
        huecos.push(&queda[a + 1..b]);
        queda = &queda[b + 1..];
    }
    fijos.push(queda);
    (fijos, huecos)
}

/// `hecho` es la plantilla en español ya rellena: de ahí salen los valores, que se ponen en la traducción. En ella, `{}` es
/// el siguiente, `{2}` el segundo y `{n}` el que se llama así.
pub fn frase(plantilla: &str, hecho: String) -> String {
    let Some(d) = diccionario(actual()) else { return hecho };
    let Some(otra) = d.por.get(plantilla) else { return hecho };
    let (fijos, huecos) = partes(plantilla);
    let Some(mut queda) = hecho.strip_prefix(fijos[0]) else { return hecho };
    let mut valores = vec![];
    for (i, f) in fijos.iter().enumerate().skip(1) {
        // El último llega hasta el final; los demás, hasta lo primero que sigue.
        let Some(n) = (if i + 1 == fijos.len() { queda.strip_suffix(f).map(str::len) } else { queda.find(f) }) else { return hecho };
        valores.push(&queda[..n]);
        queda = &queda[n + f.len()..];
    }
    let (fijos, suyos) = partes(otra);
    let mut t = fijos[0].to_string();
    for (i, h) in suyos.iter().enumerate() {
        let cual = match h.parse::<usize>() {
            Ok(n) => n.wrapping_sub(1),
            _ => huecos.iter().position(|x| x == h && !h.is_empty()).unwrap_or(i),
        };
        t += valores.get(cual).unwrap_or(&"");
        t += fijos[i + 1];
    }
    t
}

// ---------------------------------------------------------------- fechas y horas

pub fn meses_largo() -> [&'static str; 12] {
    match actual() {
        Es => ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"],
        En => ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
        Pt => ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"],
        Fr => ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"],
        De => ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"],
        It => ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"],
    }
}

/// El mes, en tres letras o poco más.
pub fn meses() -> [&'static str; 12] {
    match actual() {
        Es => ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"],
        En => ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"],
        Pt => ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"],
        Fr => ["janv", "févr", "mars", "avr", "mai", "juin", "juil", "août", "sept", "oct", "nov", "déc"],
        De => ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"],
        It => ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"],
    }
}

/// Desde el domingo.
pub fn dias_largo() -> [&'static str; 7] {
    match actual() {
        Es => ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"],
        En => ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"],
        Pt => ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"],
        Fr => ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"],
        De => ["Sonntag", "Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag"],
        It => ["domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato"],
    }
}

pub fn dias() -> [&'static str; 7] {
    match actual() {
        Es => ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"],
        En => ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"],
        Pt => ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"],
        Fr => ["dim", "lun", "mar", "mer", "jeu", "ven", "sam"],
        De => ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"],
        It => ["dom", "lun", "mar", "mer", "gio", "ven", "sab"],
    }
}

pub fn dias_corto() -> [&'static str; 7] {
    match actual() {
        Es => ["DO", "LU", "MA", "MI", "JU", "VI", "SA"],
        En => ["SU", "MO", "TU", "WE", "TH", "FR", "SA"],
        Pt => ["DO", "SE", "TE", "QA", "QI", "SX", "SÁ"],
        Fr => ["DI", "LU", "MA", "ME", "JE", "VE", "SA"],
        De => ["SO", "MO", "DI", "MI", "DO", "FR", "SA"],
        It => ["DO", "LU", "MA", "ME", "GI", "VE", "SA"],
    }
}

/// «31 de diciembre».
pub fn dia_y_mes(dia: impl std::fmt::Display, mes: &str) -> String {
    match actual() {
        Es | Pt => format!("{dia} de {mes}"),
        En => format!("{mes} {dia}"),
        Fr | It => format!("{dia} {mes}"),
        De => format!("{dia}. {mes}"),
    }
}

/// «jueves, 31 de diciembre». `mes`: de 1 a 12.
pub fn fecha(semana: usize, dia: impl std::fmt::Display, mes: usize) -> String {
    let (s, d) = (dias_largo()[semana % 7], dia_y_mes(dia, meses_largo()[mes.clamp(1, 12) - 1]));
    if matches!(actual(), Fr | It) { format!("{s} {d}") } else { format!("{s}, {d}") }
}

/// «31 dic».
pub fn fecha_corta(dia: impl std::fmt::Display, mes: usize) -> String {
    let m = meses()[mes.clamp(1, 12) - 1];
    match actual() {
        En => format!("{m} {dia}"),
        De => format!("{dia}. {m}"),
        _ => format!("{dia} {m}"),
    }
}

/// «31 de diciembre de 2026».
pub fn fecha_con_ano(dia: impl std::fmt::Display, mes: usize, ano: impl std::fmt::Display) -> String {
    let d = dia_y_mes(dia, meses_largo()[mes.clamp(1, 12) - 1]);
    match actual() {
        Es | Pt => format!("{d} de {ano}"),
        En => format!("{d}, {ano}"),
        _ => format!("{d} {ano}"),
    }
}

/// «diciembre de 2026».
pub fn mes_y_ano(mes: &str, ano: impl std::fmt::Display) -> String {
    if matches!(actual(), Es | Pt) { format!("{mes} de {ano}") } else { format!("{mes} {ano}") }
}

/// Un número con las comas y los puntos de cada idioma. Sin decir cuántos decimales, los que tenga y como mucho dos.
pub fn decimal(n: f64, decimales: Option<usize>) -> String {
    let mut t = format!("{:.*}", decimales.unwrap_or(2), n.abs());
    if decimales.is_none() {
        t = t.trim_end_matches('0').trim_end_matches('.').into();
    }
    let (miles, coma) = match actual() {
        En => (",", "."),
        Fr => ("\u{202f}", ","),
        _ => (".", ","),
    };
    let (entero, resto) = t.split_once('.').unwrap_or((&t, ""));
    let mut s = String::from(if n < 0.0 && t.contains(|c: char| c.is_ascii_digit() && c != '0') { "-" } else { "" });
    for (i, c) in entero.chars().enumerate() {
        // Los de cuatro cifras van seguidos, como los años.
        if i > 0 && entero.len() > 4 && (entero.len() - i) % 3 == 0 {
            s += miles;
        }
        s.push(c);
    }
    if resto.is_empty() { s } else { s + coma + resto }
}

/// Uno ya escrito, con punto: en inglés se queda así y en los demás lleva coma.
pub fn con_coma(t: String) -> String {
    if actual() == En { t } else { t.replace('.', ",") }
}

/// Un número del 0 al 59, en letras.
pub fn numero(n: u32) -> String {
    let (n, d, u) = (n as usize % 60, (n as usize % 60) / 10, n as usize % 10);
    match actual() {
        Es => {
            const V: [&str; 30] = [
                "cero", "uno", "dos", "tres", "cuatro", "cinco", "seis", "siete", "ocho", "nueve", "diez", "once", "doce", "trece", "catorce", "quince", "dieciséis",
                "diecisiete", "dieciocho", "diecinueve", "veinte", "veintiuno", "veintidós", "veintitrés", "veinticuatro", "veinticinco", "veintiséis", "veintisiete", "veintiocho", "veintinueve",
            ];
            con_decenas(&V, &["treinta", "cuarenta", "cincuenta"], 30, n, |d, u| format!("{d} y {u}"))
        }
        En => {
            const V: [&str; 20] = [
                "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen",
            ];
            con_decenas(&V, &["twenty", "thirty", "forty", "fifty"], 20, n, |d, u| format!("{d}-{u}"))
        }
        Pt => {
            const V: [&str; 20] = [
                "zero", "um", "dois", "três", "quatro", "cinco", "seis", "sete", "oito", "nove", "dez", "onze", "doze", "treze", "catorze", "quinze", "dezesseis", "dezessete", "dezoito", "dezenove",
            ];
            con_decenas(&V, &["vinte", "trinta", "quarenta", "cinquenta"], 20, n, |d, u| format!("{d} e {u}"))
        }
        Fr => {
            const V: [&str; 20] = [
                "zéro", "un", "deux", "trois", "quatre", "cinq", "six", "sept", "huit", "neuf", "dix", "onze", "douze", "treize", "quatorze", "quinze", "seize", "dix-sept", "dix-huit", "dix-neuf",
            ];
            con_decenas(&V, &["vingt", "trente", "quarante", "cinquante"], 20, n, |d, u| if u == "un" { format!("{d} et un") } else { format!("{d}-{u}") })
        }
        De => {
            const V: [&str; 20] = [
                "null", "eins", "zwei", "drei", "vier", "fünf", "sechs", "sieben", "acht", "neun", "zehn", "elf", "zwölf", "dreizehn", "vierzehn", "fünfzehn", "sechzehn", "siebzehn", "achtzehn", "neunzehn",
            ];
            con_decenas(&V, &["zwanzig", "dreißig", "vierzig", "fünfzig"], 20, n, |d, u| format!("{}und{d}", if u == "eins" { "ein" } else { u }))
        }
        It => {
            const V: [&str; 20] = [
                "zero", "uno", "due", "tre", "quattro", "cinque", "sei", "sette", "otto", "nove", "dieci", "undici", "dodici", "tredici", "quattordici", "quindici", "sedici", "diciassette", "diciotto", "diciannove",
            ];
            if n < 20 {
                return V[n].into();
            }
            let decena = ["venti", "trenta", "quaranta", "cinquanta"][d - 2];
            match u {
                0 => decena.into(),
                // Ante vocal se pierde la última: ventuno, ventotto.
                1 | 8 => format!("{}{}", &decena[..decena.len() - 1], V[u]),
                3 => format!("{decena}tré"),
                _ => format!("{decena}{}", V[u]),
            }
        }
    }
}

fn con_decenas(sueltos: &[&str], decenas: &[&str], desde: usize, n: usize, unir: impl Fn(&str, &str) -> String) -> String {
    match sueltos.get(n) {
        Some(t) => t.to_string(),
        None if n % 10 == 0 => decenas[(n - desde) / 10].into(),
        None => unir(decenas[(n - desde) / 10], sueltos[n % 10]),
    }
}

/// La hora como se dice, en tres trozos: «Son las», «diez», «y media».
pub fn hora_dicha(hora: u32, minuto: u32) -> [String; 3] {
    let (h, n) = ((hora + 11) % 12 + 1, numero(minuto));
    let t = |a: &str, b: String, c: String| [a.into(), b, c];
    match actual() {
        Es => t(
            if h == 1 { "Es la" } else { "Son las" },
            if h == 1 { "una".into() } else { numero(h) },
            match minuto {
                0 => "en punto".into(),
                15 => "y cuarto".into(),
                30 => "y media".into(),
                _ => format!("y {n}"),
            },
        ),
        En => t("It’s", numero(h), if minuto == 0 { "o’clock".into() } else if minuto < 10 { format!("oh {n}") } else { n }),
        Pt => t(
            if h == 1 { "É" } else { "São" },
            match h {
                1 => "uma".into(),
                2 => "duas".into(),
                _ => numero(h),
            },
            match minuto {
                0 => "em ponto".into(),
                30 => "e meia".into(),
                _ => format!("e {n}"),
            },
        ),
        Fr => t(
            "Il est",
            if h == 1 { "une heure".into() } else { format!("{} heures", numero(h)) },
            match minuto {
                0 => "pile".into(),
                15 => "et quart".into(),
                30 => "et demie".into(),
                // Los minutos son femeninos.
                _ if minuto % 10 == 1 && minuto != 11 => format!("{n}e"),
                _ => n,
            },
        ),
        De => t("Es ist", format!("{} Uhr", if h == 1 { "ein".into() } else { numero(h) }), if minuto == 0 { "genau".into() } else { n }),
        It => t(
            if h == 1 { "È" } else { "Sono le" },
            if h == 1 { "l’una".into() } else { numero(h) },
            match minuto {
                0 => "in punto".into(),
                15 => "e un quarto".into(),
                30 => "e mezza".into(),
                _ => format!("e {n}"),
            },
        ),
    }
}

/// Para `win.rs`, que comparte con el Personalizador las dos versiones a mano.
pub fn t(es: &'static str, en: &'static str) -> &'static str {
    match di(es) {
        x if x == es && actual() != Es => en,
        x => x,
    }
}

// En las pruebas, cada hilo tiene el suyo, y no estorba a los demás. `LENGUA` lo elige para las fotos.
#[cfg(test)]
thread_local! {
    static SUYA: std::cell::Cell<Lengua> = std::cell::Cell::new(std::env::var("LENGUA").ok().and_then(|q| TODAS.iter().find(|x| x.1 == q.replace("xx", "en"))).map_or(Es, |x| x.0));
}

#[cfg(test)]
pub fn actual() -> Lengua {
    SUYA.get()
}

#[cfg(test)]
pub fn cambiar(l: Lengua) -> Lengua {
    SUYA.replace(l)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_traduce_y_no_dos_veces() {
        cambiar(Pt);
        assert_eq!((di("Apagar"), di("Borrar")), ("Desligar", "Apagar"));
        assert_eq!((di(di("Borrar")), di("Un programa cualquiera")), ("Apagar", "Un programa cualquiera"));
        cambiar(Es);
        assert_eq!(di("Apagar"), "Apagar");
    }

    #[test]
    fn la_misma_palabra_puede_ser_dos_cosas() {
        cambiar(De);
        assert_eq!((di("Espacio"), di_de("Espacio", "tecla"), di_de("Encendido", "aparato"), di_de("Papel", "tecla")), ("Weltraum", "Leertaste", "Ein", "Papier"));
        cambiar(Es);
        assert_eq!(di_de("Espacio", "tecla"), "Espacio");
    }

    #[test]
    fn las_frases_conservan_sus_valores() {
        let v = |n: &str, b: u8| [crate::frase!("Está al {b} %. Conecta el cargador."), crate::frase!("{n} ya lo usa otro programa."), crate::frase!("{} de {}", 3, 12), crate::frase!("Batería {} %{} · rueda: brillo", b, "")];
        assert_eq!(v("Ctrl + A", 9), ["Está al 9 %. Conecta el cargador.", "Ctrl + A ya lo usa otro programa.", "3 de 12", "Batería 9 % · rueda: brillo"]);
        cambiar(En);
        assert_eq!(v("Ctrl + A", 9), ["It’s at 9%. Plug in the charger.", "Another program already uses Ctrl + A.", "3 of 12", "Battery 9% · wheel: brightness"]);
        cambiar(De);
        assert_eq!(crate::frase!("Cambió {} y {z}", "el tema, la barra", z = "el fondo"), "Geändert: el tema, la barra und el fondo");
    }

    #[test]
    fn todos_los_idiomas_tienen_lo_mismo() {
        let claves = |l| {
            let mut v: Vec<_> = diccionario(l).unwrap().por.keys().copied().collect();
            v.sort();
            v
        };
        let en = claves(En);
        assert!(en.len() > 900);
        for l in [Pt, Fr, De, It] {
            assert_eq!(claves(l), en, "{l:?}");
        }
        for l in [En, Pt, Fr, De, It] {
            for (es, otra) in &diccionario(l).unwrap().por {
                let ((_, a), (_, b)) = (partes(es), partes(otra));
                assert_eq!(a.len(), b.len(), "{l:?}: {es}");
                assert!(!otra.trim().is_empty());
                assert_eq!(es.starts_with(' ') && !otra.starts_with(','), otra.starts_with(' '), "{l:?}: {es}");
            }
        }
    }

    /// Todo lo que el código pide traducir está traducido.
    #[test]
    fn no_falta_ninguna() {
        fn mirar(d: &std::path::Path, faltan: &mut Vec<String>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    mirar(&p, faltan);
                } else if p.file_name().is_some_and(|n| n != "idioma.rs") {
                    let t = std::fs::read_to_string(&p).unwrap();
                    for abre in ["di(\"", "frase!(\""] {
                        for (i, _) in t.match_indices(abre) {
                            // Un salto de línea escapado se come lo que sangra la siguiente.
                            let queda = &t[i + abre.len()..];
                            let mut antes = ' ';
                            let fin = queda.find(|c| { let f = c == '"' && antes != '\\'; antes = c; f }).unwrap();
                            let clave = queda[..fin].split("\\\n").enumerate().map(|(k, x)| if k == 0 { x } else { x.trim_start() }).collect::<String>().replace("\\n", "\n");
                            if !diccionario(En).unwrap().por.contains_key(clave.as_str()) {
                                faltan.push(format!("{}: {clave}", p.display()));
                            }
                        }
                    }
                }
            }
        }
        let mut faltan = vec![];
        mirar(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut faltan);
        assert!(faltan.is_empty(), "{faltan:#?}");
    }

    #[test]
    fn la_hora_se_dice_bien() {
        let d = |l, h, m| {
            cambiar(l);
            hora_dicha(h, m).join(" ")
        };
        assert_eq!((d(Es, 13, 0), d(Es, 22, 30), d(Es, 3, 45)), ("Es la una en punto".into(), "Son las diez y media".into(), "Son las tres y cuarenta y cinco".into()));
        assert_eq!((d(En, 13, 0), d(En, 22, 5), d(En, 3, 45)), ("It’s one o’clock".into(), "It’s ten oh five".into(), "It’s three forty-five".into()));
        assert_eq!((d(Pt, 14, 30), d(Pt, 1, 21)), ("São duas e meia".into(), "É uma e vinte e um".into()));
        assert_eq!((d(Fr, 13, 15), d(Fr, 10, 21), d(Fr, 9, 11)), ("Il est une heure et quart".into(), "Il est dix heures vingt et une".into(), "Il est neuf heures onze".into()));
        assert_eq!((d(De, 13, 0), d(De, 10, 31)), ("Es ist ein Uhr genau".into(), "Es ist zehn Uhr einunddreißig".into()));
        assert_eq!((d(It, 13, 0), d(It, 10, 28), d(It, 9, 33)), ("È l’una in punto".into(), "Sono le dieci e ventotto".into(), "Sono le nove e trentatré".into()));
    }

    #[test]
    fn las_fechas_siguen_su_orden() {
        let d = |l| {
            cambiar(l);
            [fecha(4, 31, 12), mes_y_ano(meses_largo()[7], 2026), fecha_corta(1, 8), fecha_con_ano(2, 1, 2027)]
        };
        assert_eq!(d(Es), ["jueves, 31 de diciembre", "agosto de 2026", "1 ago", "2 de enero de 2027"]);
        assert_eq!(d(En), ["Thursday, December 31", "August 2026", "Aug 1", "January 2, 2027"]);
        assert_eq!(d(Fr), ["jeudi 31 décembre", "août 2026", "1 août", "2 janvier 2027"]);
        assert_eq!(d(De), ["Donnerstag, 31. Dezember", "August 2026", "1. Aug", "2. Januar 2027"]);
    }
}
