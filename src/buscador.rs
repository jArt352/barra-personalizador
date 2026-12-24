//! Lo que encuentra el lanzador: apps, cuentas, órdenes del sistema y, si no, internet.

use crate::Entrada;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Lo que se puede pedir al equipo desde el lanzador.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Orden {
    Apagar,
    Reiniciar,
    CerrarSesion,
    Suspender,
    Bloquear,
    Escritorio,
    Silencio,
    ConfigurarBarra,
    /// Algo que Windows sabe abrir: un programa, una carpeta o una página de Configuración.
    Abrir(&'static str),
}

pub struct Ficha {
    pub nombre: &'static str,
    pub detalle: &'static str,
    /// Otras palabras con las que se puede buscar.
    claves: &'static str,
    /// Dibujo en la letra de iconos de Windows.
    pub dibujo: char,
    pub orden: Orden,
}

impl Orden {
    /// Cierra lo que haya abierto: se pregunta antes.
    pub fn seria(self) -> bool {
        matches!(self, Orden::Apagar | Orden::Reiniciar | Orden::CerrarSesion)
    }
}

const fn f(nombre: &'static str, detalle: &'static str, claves: &'static str, dibujo: char, orden: Orden) -> Ficha {
    Ficha { nombre, detalle, claves, dibujo, orden }
}

pub const ORDENES: [Ficha; 20] = [
    f("Apagar", "Apaga el equipo", "shutdown power off", '\u{E7E8}', Orden::Apagar),
    f("Reiniciar", "Reinicia el equipo", "reboot restart", '\u{E777}', Orden::Reiniciar),
    f("Cerrar sesión", "Sale de tu cuenta de Windows", "logout sign out salir", '\u{F3B1}', Orden::CerrarSesion),
    f("Suspender", "Deja el equipo en reposo", "sleep dormir reposo", '\u{E708}', Orden::Suspender),
    f("Bloquear", "Pide la contraseña para volver", "lock", '\u{E72E}', Orden::Bloquear),
    f("Mostrar el escritorio", "Esconde todas las ventanas", "desktop minimizar", '\u{E7F4}', Orden::Escritorio),
    f("Silenciar", "Quita o devuelve el sonido", "mute volumen sonido", '\u{E74F}', Orden::Silencio),
    f("Configuración de la barra", "Posición, tamaño y fondo", "ajustes personalizador", '\u{E771}', Orden::ConfigurarBarra),
    f("Configuración de Windows", "Todos los ajustes", "ajustes settings", '\u{E713}', Orden::Abrir("ms-settings:")),
    f("Wi-Fi", "Ajustes de red", "wifi internet red conexion", '\u{E701}', Orden::Abrir("ms-settings:network-wifi")),
    f("Bluetooth", "Dispositivos conectados", "audifonos dispositivos", '\u{E702}', Orden::Abrir("ms-settings:bluetooth")),
    f("Pantalla", "Resolución, brillo y escala", "monitor display resolucion", '\u{E7F4}', Orden::Abrir("ms-settings:display")),
    f("Sonido", "Altavoces y micrófono", "audio volumen microfono", '\u{E767}', Orden::Abrir("ms-settings:sound")),
    f("Desinstalar un programa", "Aplicaciones instaladas", "aplicaciones quitar programas", '\u{E74D}', Orden::Abrir("ms-settings:appsfeatures")),
    f("Administrador de tareas", "Programas en marcha y consumo", "task manager procesos memoria", '\u{E9D9}', Orden::Abrir("taskmgr.exe")),
    f("Explorador de archivos", "Tus carpetas", "explorer carpetas", '\u{EC50}', Orden::Abrir("explorer.exe")),
    f("Descargas", "Carpeta", "downloads", '\u{E896}', Orden::Abrir("shell:Downloads")),
    f("Documentos", "Carpeta", "documents", '\u{E8B7}', Orden::Abrir("shell:Personal")),
    f("Papelera de reciclaje", "Lo que has borrado", "recycle basura", '\u{E74D}', Orden::Abrir("shell:RecycleBinFolder")),
    f("Recorte de pantalla", "Captura una parte", "captura screenshot recortes", '\u{E722}', Orden::Abrir("ms-screenclip:")),
];

#[derive(Clone, PartialEq, Debug)]
pub enum Hallado {
    /// Su sitio en la lista de apps.
    App(usize),
    Cuenta(String),
    Orden(usize),
    /// Una dirección que se ha escrito entera.
    Pagina(String),
    Internet(String),
}

/// Minúsculas y sin tildes, para que «musica» encuentre «Música».
pub fn llano(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Cuánto se parece `nombre` a lo escrito (ambos ya llanos). Nada si no encaja.
pub fn parecido(busca: &str, nombre: &str) -> Option<f32> {
    if busca.is_empty() {
        return Some(0.0);
    }
    // A igual parecido, antes el nombre más corto.
    let corto = 40.0 / (nombre.chars().count() as f32 + 40.0);
    if nombre == busca {
        return Some(1100.0);
    }
    if nombre.starts_with(busca) {
        return Some(1000.0 + corto);
    }
    let palabras: Vec<&str> = nombre.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect();
    if palabras.iter().any(|p| p.starts_with(busca)) {
        return Some(800.0 + corto);
    }
    // Iniciales: «vsc» es Visual Studio Code.
    let iniciales: String = palabras.iter().filter_map(|p| p.chars().next()).collect();
    if busca.chars().count() > 1 && iniciales.starts_with(busca) {
        return Some(700.0 + corto);
    }
    // Varias palabras a medias y en cualquier orden: «studio vis».
    let trozos: Vec<&str> = busca.split_whitespace().collect();
    if trozos.len() > 1 && trozos.iter().all(|t| palabras.iter().any(|p| p.starts_with(t))) {
        return Some(650.0 + corto);
    }
    if nombre.contains(busca) {
        return Some(500.0 + corto);
    }
    // Las letras en orden, aunque falte alguna: «sptfy». Tiene que empezar por la primera y no saltar demasiado.
    if busca.chars().count() < 3 || nombre.chars().next() != busca.chars().next() {
        return None;
    }
    let (mut resto, mut saltos) = (nombre.chars(), 0);
    for b in busca.chars().filter(|c| !c.is_whitespace()) {
        loop {
            match resto.next() {
                Some(n) if n == b => break,
                Some(_) => saltos += 1,
                None => return None,
            }
        }
    }
    (saltos <= busca.chars().count()).then(|| 200.0 - saltos as f32 + corto)
}

/// Qué apps se abren desde aquí y cuánto: las de siempre salen antes.
#[derive(Serialize, Deserialize, Default, Clone, PartialEq, Debug)]
pub struct Uso(HashMap<String, (u32, u64)>);

impl Uso {
    pub fn apuntar(&mut self, ruta: &str, ahora: u64) {
        let u = self.0.entry(ruta.to_lowercase()).or_default();
        *u = (u.0.saturating_add(1), ahora);
        // Con las cien últimas sobra.
        if self.0.len() > 100 {
            if let Some(vieja) = self.0.iter().min_by_key(|x| x.1 .1).map(|x| x.0.clone()) {
                self.0.remove(&vieja);
            }
        }
    }

    /// De 0 a 60: cuenta las veces, y pesa la mitad cada dos semanas sin usarla.
    fn peso(&self, ruta: &str, ahora: u64) -> f32 {
        let Some((veces, cuando)) = self.0.get(&ruta.to_lowercase()) else { return 0.0 };
        let dias = ahora.saturating_sub(*cuando) as f32 / 86_400.0;
        ((*veces as f32).ln_1p() * 20.0).min(60.0) * 0.5f32.powf(dias / 14.0)
    }
}

/// Lo que sale para lo escrito, de más a menos probable.
/// Sin escribir nada: las más usadas, luego las de la barra y luego todas.
pub fn buscar(escrito: &str, apps: &[Entrada], ancladas: &[Entrada], uso: &Uso, ahora: u64) -> Vec<Hallado> {
    let escrito = escrito.trim();
    let busca = llano(escrito);
    let mut v: Vec<(f32, Hallado)> = vec![];
    for (i, a) in apps.iter().enumerate() {
        let Some(p) = parecido(&busca, &llano(&a.nombre)) else { continue };
        let anclada = ancladas.iter().position(|x| x.ruta.eq_ignore_ascii_case(&a.ruta) || x.nombre.eq_ignore_ascii_case(&a.nombre));
        let suya = match anclada {
            Some(n) => 8.0 - (n as f32 * 0.1).min(6.0),
            None => 0.0,
        };
        v.push((p + uso.peso(&a.ruta, ahora) + suya, Hallado::App(i)));
    }
    if !busca.is_empty() {
        for (i, o) in ORDENES.iter().enumerate() {
            let nombre = parecido(&busca, &llano(o.nombre));
            // Por otra palabra también vale, pero menos.
            let clave = (busca.chars().count() > 2 && o.claves.split(' ').any(|c| c.starts_with(&busca))).then_some(450.0);
            // Una app que se llame igual va antes que la orden.
            if let Some(p) = [nombre.map(|p| p - 30.0), clave].into_iter().flatten().reduce(f32::max) {
                v.push((p, Hallado::Orden(i)));
            }
        }
    }
    // `sort_by` conserva el orden alfabético entre iguales.
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut r: Vec<Hallado> = v.into_iter().map(|x| x.1).collect();
    if let Some(c) = cuenta(escrito) {
        r.insert(0, Hallado::Cuenta(c));
    }
    if let Some(p) = pagina(escrito) {
        r.insert(0, Hallado::Pagina(p));
    }
    if !escrito.is_empty() {
        r.push(Hallado::Internet(escrito.to_string()));
    }
    r
}

/// Si lo escrito es una dirección, la dirección completa. Solo páginas web: nada de otros protocolos.
pub fn pagina(s: &str) -> Option<String> {
    if s.contains(char::is_whitespace) {
        return None;
    }
    let bajo = s.to_lowercase();
    if let Some(r) = bajo.strip_prefix("https://").or(bajo.strip_prefix("http://")) {
        return (r.len() > 3).then(|| s.to_string());
    }
    let sitio = bajo.split(['/', '?', '#']).next()?;
    let (antes, fin) = sitio.rsplit_once('.')?;
    let bien = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    const FINES: [&str; 26] = [
        "com", "org", "net", "io", "dev", "app", "ai", "es", "pe", "mx", "ar", "cl", "co", "ec", "bo", "uy", "ve", "gob", "edu", "gov", "tv", "me", "info",
        "br", "uk", "us",
    ];
    (FINES.contains(&fin) && antes.split('.').all(bien)).then(|| format!("https://{s}"))
}

/// Dirección para buscar algo en internet.
pub fn en_internet(s: &str) -> String {
    let mut r = String::from("https://www.google.com/search?q=");
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => r.push(b as char),
            b' ' => r.push('+'),
            _ => r.push_str(&format!("%{b:02X}")),
        }
    }
    r
}

// ---------------------------------------------------------------- cuentas

/// El resultado de una cuenta como `12*(3+4)`, `15% de 80` o `2^10`. Nada si no es una cuenta.
pub fn cuenta(s: &str) -> Option<String> {
    let coma = s.contains(',') && !s.contains('.');
    let t = s.trim().trim_start_matches('=').to_lowercase().replace(',', ".").replace("% de ", "%*");
    let mut c = Cuenta { t: t.chars().filter(|c| !c.is_whitespace()).collect(), i: 0, hechas: 0 };
    let v = c.suma(0)?;
    if c.i != c.t.len() || (c.hechas == 0 && !s.trim().starts_with('=')) || !v.is_finite() {
        return None;
    }
    let r = numero(v);
    Some(if coma { r.replace('.', ",") } else { r })
}

/// Sin ceros de sobra ni restos como 0.30000000000000004.
fn numero(v: f64) -> String {
    if v != 0.0 && (v.abs() >= 1e15 || v.abs() < 1e-9) {
        return format!("{v:e}");
    }
    // Doce cifras en total.
    let enteras = (v.abs().max(1.0).log10().floor() as i32 + 1).max(1);
    let t = format!("{:.*}", (12 - enteras).clamp(0, 10) as usize, v);
    let t = if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t };
    if t == "-0" { "0".into() } else { t }
}

struct Cuenta {
    t: Vec<char>,
    i: usize,
    hechas: u32,
}

impl Cuenta {
    fn ve(&self) -> Option<char> {
        self.t.get(self.i).copied()
    }

    fn come(&mut self, c: &[char]) -> Option<char> {
        let v = self.ve().filter(|v| c.contains(v))?;
        self.i += 1;
        Some(v)
    }

    fn suma(&mut self, hondo: u32) -> Option<f64> {
        // Mil paréntesis seguidos no son una cuenta, y desbordarían la pila.
        if hondo > 40 {
            return None;
        }
        let mut a = self.producto(hondo)?;
        while let Some(c) = self.come(&['+', '-', '−']) {
            let b = self.producto(hondo)?;
            a = if c == '+' { a + b } else { a - b };
            self.hechas += 1;
        }
        Some(a)
    }

    fn producto(&mut self, hondo: u32) -> Option<f64> {
        let mut a = self.potencia(hondo)?;
        while let Some(c) = self.come(&['*', 'x', '×', '·', '/', '÷', ':']) {
            let b = self.potencia(hondo)?;
            a = if matches!(c, '/' | '÷' | ':') { a / b } else { a * b };
            self.hechas += 1;
        }
        Some(a)
    }

    fn potencia(&mut self, hondo: u32) -> Option<f64> {
        if hondo > 40 {
            return None;
        }
        if self.come(&['-', '−']).is_some() {
            return Some(-self.potencia(hondo + 1)?);
        }
        let mut a = self.valor(hondo)?;
        while self.come(&['%']).is_some() {
            a /= 100.0;
            self.hechas += 1;
        }
        if self.come(&['^']).is_some() {
            a = a.powf(self.potencia(hondo + 1)?);
            self.hechas += 1;
        }
        Some(a)
    }

    fn valor(&mut self, hondo: u32) -> Option<f64> {
        if hondo > 40 {
            return None;
        }
        if self.come(&['√']).is_some() {
            self.hechas += 1;
            return Some(self.valor(hondo + 1)?.sqrt());
        }
        for raiz in ["raiz", "raíz", "sqrt"] {
            if self.t[self.i..].starts_with(&raiz.chars().collect::<Vec<_>>()) {
                self.i += 4;
                self.hechas += 1;
                return Some(self.valor(hondo + 1)?.sqrt());
            }
        }
        if self.come(&['(']).is_some() {
            let v = self.suma(hondo + 1)?;
            self.come(&[')'])?;
            return Some(v);
        }
        let ini = self.i;
        while self.ve().is_some_and(|c| c.is_ascii_digit() || c == '.') {
            self.i += 1;
        }
        self.t[ini..self.i].iter().collect::<String>().parse().ok()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn apps(v: &[&str]) -> Vec<Entrada> {
        v.iter().map(|n| Entrada { nombre: n.to_string(), ruta: format!(r"C:\{n}.lnk") }).collect()
    }

    fn primera(escrito: &str, a: &[Entrada]) -> String {
        match buscar(escrito, a, &[], &Uso::default(), 0).remove(0) {
            Hallado::App(i) => a[i].nombre.clone(),
            Hallado::Orden(i) => format!(">{}", ORDENES[i].nombre),
            Hallado::Cuenta(c) => format!("={c}"),
            Hallado::Pagina(p) => p,
            Hallado::Internet(p) => format!("?{p}"),
        }
    }

    #[test]
    fn encuentra_lo_que_se_espera() {
        let a = apps(&["Microsoft Edge", "Música", "Spotify", "Visual Studio Code", "Visual Studio Installer", "WhatsApp", "Word"]);
        for (e, r) in [
            ("spo", "Spotify"),
            ("sptfy", "Spotify"),
            ("musica", "Música"),
            ("code", "Visual Studio Code"),
            ("vsc", "Visual Studio Code"),
            ("studio vis", "Visual Studio Code"),
            ("edge", "Microsoft Edge"),
            ("wor", "Word"),
            ("apagar", ">Apagar"),
            ("sesion", ">Cerrar sesión"),
            ("restart", ">Reiniciar"),
            ("wifi", ">Wi-Fi"),
            ("2+2", "=4"),
            ("github.com", "https://github.com"),
            ("receta de ceviche", "?receta de ceviche"),
        ] {
            assert_eq!(primera(e, &a), r, "al escribir «{e}»");
        }
    }

    #[test]
    fn siempre_se_puede_buscar_en_internet() {
        let v = buscar("spo", &apps(&["Spotify"]), &[], &Uso::default(), 0);
        assert_eq!(v.last(), Some(&Hallado::Internet("spo".into())));
        assert_eq!(en_internet("año + café"), "https://www.google.com/search?q=a%C3%B1o+%2B+caf%C3%A9");
    }

    #[test]
    fn sin_escribir_salen_las_mas_usadas_y_las_de_la_barra() {
        let a = apps(&["Bloc", "Calc", "Paint", "Word"]);
        let mut u = Uso::default();
        u.apuntar(&a[3].ruta, 1000);
        let v = buscar("", &a, &[a[2].clone()], &u, 1000);
        assert_eq!(v, [3, 2, 0, 1].map(Hallado::App));
        // Lo usado decide entre parecidos, pero no gana a un nombre que encaja mejor.
        let b = apps(&["Paint", "Paint 3D", "Repaint"]);
        let mut u = Uso::default();
        (0..50).for_each(|_| u.apuntar(&b[2].ruta, 1000));
        assert_eq!(buscar("pain", &b, &[], &u, 1000)[0], Hallado::App(0));
    }

    #[test]
    fn hace_cuentas() {
        for (e, r) in [
            ("12*(3+4)", "84"),
            ("0.1+0.2", "0.3"),
            ("1,5*3", "4,5"),
            ("15% de 80", "12"),
            ("2^10", "1024"),
            ("-2^2", "-4"),
            ("10/4", "2.5"),
            ("1/3", "0.3333333333"),
            ("raiz(81)+1", "10"),
            ("3 x 4", "12"),
            ("=7", "7"),
            ("999999*999999", "999998000001"),
        ] {
            assert_eq!(cuenta(e).as_deref(), Some(r), "{e}");
        }
        for e in ["7", "", "2+", "hola", "1/0", "(2+3", "2024", "x", "1.2.3+1", "-5", "7zip", "%"] {
            assert_eq!(cuenta(e), None, "{e}");
        }
        assert_eq!(cuenta(&"(".repeat(5000)), None);
        assert_eq!(cuenta(&format!("1{}", "^1".repeat(5000))), None);
        assert_eq!(cuenta(&format!("{}1", "-".repeat(5000))), None);
        assert_eq!(cuenta(&format!("{}4", "√".repeat(5000))), None);
    }

    #[test]
    fn solo_abre_paginas_de_verdad() {
        assert_eq!(pagina("youtube.com/watch?v=1").as_deref(), Some("https://youtube.com/watch?v=1"));
        assert_eq!(pagina("https://www.gob.pe").as_deref(), Some("https://www.gob.pe"));
        for e in ["notas.txt", "node.js", "file:///c:/x.exe", "javascript:alert(1)", "a b.com", ".com", "hola", r"\\equipo\c.com"] {
            assert_eq!(pagina(e), None, "{e}");
        }
    }

    #[test]
    fn el_uso_no_crece_sin_fin() {
        let mut u = Uso::default();
        (0..500).for_each(|i| u.apuntar(&format!("a{i}"), i));
        assert_eq!(u.0.len(), 100);
        assert!(u.peso("a499", 499) > u.peso("a499", 499 + 86_400 * 30));
    }

    #[test]
    fn apagar_y_parecidos_preguntan_antes() {
        let v: Vec<&str> = ORDENES.iter().filter(|o| o.orden.seria()).map(|o| o.nombre).collect();
        assert_eq!(v, ["Apagar", "Reiniciar", "Cerrar sesión"]);
    }
}
