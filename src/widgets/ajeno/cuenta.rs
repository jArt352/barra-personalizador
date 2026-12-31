//! Lo que va entre llaves en un complemento: `{hora}`, `{datos.rate | 2}` o `{musica.sonando ? 'Sonando' : 'En pausa'}`.
//! Son cuentas sobre datos y nada más: no hay forma de abrir, escribir ni ejecutar algo desde aquí.

use crate::idioma;

/// Lo más largo que puede ser una cuenta, y cuánto pueden meterse unas en otras.
const LARGO: usize = 400;
const HONDO: u32 = 24;
/// Lo que se llega a escribir de un dato.
const LETRAS: usize = 400;
/// Lo que se pone cuando aún no hay dato.
pub const FALTA: &str = "—";

#[derive(Clone, Debug, PartialEq)]
pub enum Valor {
    Nada,
    Num(f64),
    Texto(String),
    /// Los de una gráfica.
    Lista(Vec<f64>),
}

impl Valor {
    pub fn num(&self) -> Option<f64> {
        match self {
            Valor::Num(n) => Some(*n),
            // Muchos servicios dan los números entre comillas.
            Valor::Texto(t) => t.trim().parse().ok(),
            _ => None,
        }
        .filter(|n: &f64| n.is_finite())
    }

    pub fn si(&self) -> bool {
        match self {
            Valor::Nada => false,
            Valor::Num(n) => *n != 0.0,
            Valor::Texto(t) => !t.is_empty(),
            Valor::Lista(v) => !v.is_empty(),
        }
    }
}

/// De dónde salen los datos.
pub trait Fuente {
    fn ruta(&self, pasos: &[String]) -> Valor;
    /// Año, mes y día.
    fn hoy(&self) -> (i64, i64, i64);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Mas,
    Menos,
    Por,
    Entre,
    Resto,
    Menor,
    Mayor,
    MenorIgual,
    MayorIgual,
    Igual,
    Distinto,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Funcion {
    /// Los días que faltan hasta una fecha.
    Dias,
    /// La fecha de hoy, más esos días.
    Fecha,
    /// El trozo número n de un texto separado por barras, comas o espacios.
    Parte,
    Min,
    Max,
    /// 1 si no hay dato, aunque sea cero.
    Falta,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Cuenta {
    Num(f64),
    Texto(String),
    Ruta(Vec<String>),
    Dos(Op, Box<Cuenta>, Box<Cuenta>),
    No(Box<Cuenta>),
    Segun(Box<[Cuenta; 3]>),
    Hace(Funcion, Vec<Cuenta>),
}

/// Las palabras de aquí se entienden con tilde y sin ella.
fn llano(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

struct Lector<'a> {
    t: &'a [char],
    i: usize,
    hondo: u32,
}

type Leida<T> = Result<T, String>;

impl Lector<'_> {
    fn blancos(&mut self) {
        while self.t.get(self.i).is_some_and(|c| c.is_whitespace()) {
            self.i += 1;
        }
    }

    fn ve(&mut self) -> Option<char> {
        self.blancos();
        self.t.get(self.i).copied()
    }

    fn come(&mut self, s: &str) -> bool {
        self.blancos();
        let si = s.chars().enumerate().all(|(n, c)| self.t.get(self.i + n) == Some(&c));
        self.i += if si { s.chars().count() } else { 0 };
        si
    }

    fn pide(&mut self, s: &str) -> Leida<()> {
        if self.come(s) { Ok(()) } else { Err(crate::frase!("Falta «{s}»")) }
    }

    fn entera(&mut self) -> Leida<Cuenta> {
        self.hondo += 1;
        if self.hondo > HONDO {
            return Err(crate::di("Hay demasiados paréntesis").into());
        }
        let a = self.compara()?;
        let r = if self.come("?") {
            let b = self.entera()?;
            self.pide(":")?;
            Cuenta::Segun(Box::new([a, b, self.entera()?]))
        } else {
            a
        };
        self.hondo -= 1;
        Ok(r)
    }

    fn compara(&mut self) -> Leida<Cuenta> {
        let a = self.suma()?;
        for (s, o) in [("<=", Op::MenorIgual), (">=", Op::MayorIgual), ("!=", Op::Distinto), ("==", Op::Igual), ("<", Op::Menor), (">", Op::Mayor), ("=", Op::Igual)] {
            if self.come(s) {
                return Ok(Cuenta::Dos(o, a.into(), self.suma()?.into()));
            }
        }
        Ok(a)
    }

    fn suma(&mut self) -> Leida<Cuenta> {
        let mut a = self.producto()?;
        loop {
            let o = if self.come("+") { Op::Mas } else if self.come("-") { Op::Menos } else { return Ok(a) };
            a = Cuenta::Dos(o, a.into(), self.producto()?.into());
        }
    }

    fn producto(&mut self) -> Leida<Cuenta> {
        let mut a = self.uno()?;
        loop {
            let o = if self.come("*") { Op::Por } else if self.come("/") { Op::Entre } else if self.come("%") { Op::Resto } else { return Ok(a) };
            a = Cuenta::Dos(o, a.into(), self.uno()?.into());
        }
    }

    fn uno(&mut self) -> Leida<Cuenta> {
        let mut niega = vec![];
        loop {
            match self.ve() {
                Some('-') => niega.push(false),
                Some('!') => niega.push(true),
                _ => break,
            }
            self.i += 1;
        }
        let mut a = self.pieza()?;
        for no in niega.into_iter().rev() {
            a = if no { Cuenta::No(a.into()) } else { Cuenta::Dos(Op::Menos, Cuenta::Num(0.0).into(), a.into()) };
        }
        Ok(a)
    }

    fn mientras(&mut self, f: impl Fn(char) -> bool) -> String {
        let de = self.i;
        while self.t.get(self.i).is_some_and(|c| f(*c)) {
            self.i += 1;
        }
        self.t[de..self.i].iter().collect()
    }

    fn entre_comillas(&mut self) -> Leida<String> {
        self.i += 1;
        let t = self.mientras(|c| c != '\'');
        self.i += 1;
        if self.i > self.t.len() { Err(crate::di("Hay unas comillas sin cerrar").into()) } else { Ok(t) }
    }

    fn pieza(&mut self) -> Leida<Cuenta> {
        match self.ve() {
            Some('(') => {
                self.i += 1;
                let a = self.entera()?;
                self.pide(")")?;
                Ok(a)
            }
            Some('\'') => Ok(Cuenta::Texto(self.entre_comillas()?)),
            Some(c) if c.is_ascii_digit() => {
                let t = self.mientras(|c| c.is_ascii_digit() || c == '.');
                t.parse().map(Cuenta::Num).map_err(|_| crate::frase!("«{t}» no es un número"))
            }
            Some(c) if c.is_alphabetic() => {
                let n = llano(&self.mientras(|c| c.is_alphanumeric() || c == '_'));
                if self.t.get(self.i) == Some(&'(') {
                    return self.funcion(&n);
                }
                let mut pasos = vec![n];
                while self.t.get(self.i) == Some(&'.') {
                    self.i += 1;
                    let p = match self.t.get(self.i) {
                        Some('\'') => self.entre_comillas()?,
                        Some('*') => {
                            self.i += 1;
                            "*".into()
                        }
                        _ => self.mientras(|c| c.is_alphanumeric() || c == '_'),
                    };
                    if p.is_empty() {
                        return Err(crate::frase!("Falta algo detrás de «{}.»", pasos.join(".")));
                    }
                    pasos.push(p);
                }
                Ok(Cuenta::Ruta(pasos))
            }
            Some(c) => Err(crate::frase!("No se entiende «{c}»")),
            None => Err(crate::di("Hay una cuenta sin terminar").into()),
        }
    }

    fn funcion(&mut self, n: &str) -> Leida<Cuenta> {
        let (f, cuantos) = match n {
            "dias" => (Funcion::Dias, 1),
            "fecha" => (Funcion::Fecha, 1),
            "parte" => (Funcion::Parte, 2),
            "falta" => (Funcion::Falta, 1),
            "min" => (Funcion::Min, 2),
            "max" => (Funcion::Max, 2),
            _ => return Err(crate::frase!("No existe «{n}»")),
        };
        self.i += 1;
        let mut v = vec![self.entera()?];
        while self.come(",") {
            v.push(self.entera()?);
        }
        self.pide(")")?;
        if v.len() == cuantos { Ok(Cuenta::Hace(f, v)) } else { Err(crate::frase!("«{n}» no lleva {} datos", v.len())) }
    }
}

impl Cuenta {
    /// Una sola, sin llaves ni formato.
    pub fn leer(t: &str) -> Leida<Self> {
        let v: Vec<char> = t.chars().collect();
        if v.len() > LARGO {
            return Err(crate::di("Hay una cuenta demasiado larga").into());
        }
        let mut l = Lector { t: &v, i: 0, hondo: 0 };
        let c = l.entera()?;
        match l.ve() {
            None => Ok(c),
            Some(q) => Err(crate::frase!("No se entiende «{q}»")),
        }
    }

    /// Cada dato que mira.
    pub fn rutas(&self, f: &mut dyn FnMut(&[String])) {
        match self {
            Cuenta::Ruta(p) => f(p),
            Cuenta::Dos(_, a, b) => {
                a.rutas(f);
                b.rutas(f);
            }
            Cuenta::No(a) => a.rutas(f),
            Cuenta::Segun(v) => v.iter().for_each(|c| c.rutas(f)),
            Cuenta::Hace(_, v) => v.iter().for_each(|c| c.rutas(f)),
            Cuenta::Num(_) | Cuenta::Texto(_) => {}
        }
    }

    pub fn vale(&self, de: &dyn Fuente) -> Valor {
        let si = |b: bool| Valor::Num(b as u8 as f64);
        match self {
            Cuenta::Num(n) => Valor::Num(*n),
            Cuenta::Texto(t) => Valor::Texto(t.clone()),
            Cuenta::Ruta(p) => de.ruta(p),
            Cuenta::No(a) => si(!a.vale(de).si()),
            Cuenta::Segun(v) => v[if v[0].vale(de).si() { 1 } else { 2 }].vale(de),
            Cuenta::Dos(o @ (Op::Igual | Op::Distinto), a, b) => {
                let (a, b) = (a.vale(de), b.vale(de));
                let igual = match (a.num(), b.num()) {
                    (Some(a), Some(b)) => a == b,
                    _ => a == b,
                };
                si(igual == (*o == Op::Igual))
            }
            Cuenta::Dos(o, a, b) => {
                let (Some(a), Some(b)) = (a.vale(de).num(), b.vale(de).num()) else { return Valor::Nada };
                let n = match o {
                    Op::Mas => a + b,
                    Op::Menos => a - b,
                    Op::Por => a * b,
                    Op::Entre => a / b,
                    Op::Resto => a.rem_euclid(b),
                    Op::Menor => return si(a < b),
                    Op::Mayor => return si(a > b),
                    Op::MenorIgual => return si(a <= b),
                    Op::MayorIgual => return si(a >= b),
                    Op::Igual | Op::Distinto => return Valor::Nada,
                };
                if n.is_finite() { Valor::Num(n) } else { Valor::Nada }
            }
            Cuenta::Hace(f, v) => {
                let v: Vec<Valor> = v.iter().map(|c| c.vale(de)).collect();
                let hoy = || {
                    let (a, m, d) = de.hoy();
                    en_dias(a, m, d)
                };
                match (f, &v[..]) {
                    (Funcion::Falta, [v]) => si(*v == Valor::Nada),
                    (Funcion::Dias, [Valor::Texto(t)]) => leer_fecha(t).map_or(Valor::Nada, |d| Valor::Num((d - hoy()) as f64)),
                    (Funcion::Fecha, [n]) => n.num().map_or(Valor::Nada, |n| {
                        let (a, m, d) = de_dias(hoy() + n.clamp(-40_000.0, 40_000.0) as i64);
                        Valor::Texto(format!("{a:04}-{m:02}-{d:02}"))
                    }),
                    (Funcion::Parte, [Valor::Texto(t), n]) => {
                        let n = n.num().unwrap_or(0.0).max(0.0) as usize;
                        t.split(['/', ',', ' ']).filter(|p| !p.is_empty()).nth(n).map_or(Valor::Nada, |p| Valor::Texto(p.into()))
                    }
                    (Funcion::Min | Funcion::Max, [a, b]) => match (a.num(), b.num()) {
                        (Some(a), Some(b)) => Valor::Num(if *f == Funcion::Min { a.min(b) } else { a.max(b) }),
                        _ => Valor::Nada,
                    },
                    _ => Valor::Nada,
                }
            }
        }
    }
}

/// Los días desde el 1 de enero de 1970, y al revés.
pub fn en_dias(a: i64, m: i64, d: i64) -> i64 {
    let a = if m <= 2 { a - 1 } else { a };
    let era = a.div_euclid(400);
    let ano = a - era * 400;
    let dia = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + ano * 365 + ano / 4 - ano / 100 + dia - 719_468
}

fn de_dias(n: i64) -> (i64, i64, i64) {
    let n = n + 719_468;
    let era = n.div_euclid(146_097);
    let e = n - era * 146_097;
    let ano = (e - e / 1460 + e / 36_524 - e / 146_096) / 365;
    let dia = e - (365 * ano + ano / 4 - ano / 100);
    let m = (5 * dia + 2) / 153;
    let mes = if m < 10 { m + 3 } else { m - 9 };
    (ano + era * 400 + (mes <= 2) as i64, mes, dia - (153 * m + 2) / 5 + 1)
}

/// `2027-01-31` o `31/01/2027`; detrás puede llevar la hora.
fn leer_fecha(t: &str) -> Option<i64> {
    let t = t.trim().split(['T', ' ']).next()?;
    let v: Vec<i64> = t.split(['-', '/', '.']).map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let [a, m, d] = v[..] else { return None };
    let (a, d) = if a > 31 { (a, d) } else { (d, a) };
    let vale = (1..=9999).contains(&a) && (1..=12).contains(&m) && (1..=31).contains(&d);
    // El 31 de febrero no existe.
    Some(en_dias(a, m, d)).filter(|n| vale && de_dias(*n) == (a, m, d))
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Formato {
    decimales: Option<usize>,
    /// Con ceros delante, hasta estas cifras.
    ceros: usize,
    /// También los positivos llevan signo.
    signo: bool,
    mayusculas: bool,
    minusculas: bool,
}

impl Formato {
    fn leer(t: &str) -> Leida<Self> {
        let mut f = Formato::default();
        for p in t.split('|').map(|p| llano(p.trim())) {
            match p.as_str() {
                "00" => f.ceros = 2,
                "+" => f.signo = true,
                "mayusculas" => f.mayusculas = true,
                "minusculas" => f.minusculas = true,
                p => match p.parse::<usize>() {
                    Ok(n) if n <= 8 => f.decimales = Some(n),
                    _ => return Err(crate::frase!("No existe el formato «{p}»")),
                },
            }
        }
        Ok(f)
    }

    fn escribe(&self, v: &Valor) -> String {
        let pide = self.decimales.is_some() || self.ceros > 0 || self.signo;
        let v = match v {
            Valor::Texto(_) if pide => v.num().map_or_else(|| v.clone(), Valor::Num),
            v => v.clone(),
        };
        let t = match v {
            Valor::Nada | Valor::Lista(_) => return FALTA.into(),
            Valor::Num(n) if self.ceros > 0 => format!("{:0w$}", n.trunc() as i64, w = self.ceros),
            Valor::Num(n) => {
                let t = idioma::decimal(n, self.decimales);
                if self.signo && n > 0.0 { format!("+{t}") } else { t }
            }
            Valor::Texto(t) => t.chars().filter(|c| !c.is_control()).take(LETRAS).collect(),
        };
        match (self.mayusculas, self.minusculas) {
            (true, _) => t.to_uppercase(),
            (_, true) => t.to_lowercase(),
            _ => t,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Trozo {
    Fijo(String),
    Cuenta(Cuenta, Formato),
}

/// Un texto con huecos. `{{` es una llave de verdad.
#[derive(Clone, Debug, PartialEq)]
pub struct Plantilla(Vec<Trozo>);

/// Lo que no puede ir tal cual en una dirección.
fn codificar(t: &str) -> String {
    t.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Fuera de unas comillas.
fn hasta(t: &str, fin: char) -> Option<usize> {
    let mut dentro = false;
    t.char_indices().find(|(_, c)| {
        dentro ^= *c == '\'';
        !dentro && *c == fin
    }).map(|x| x.0)
}

impl Plantilla {
    pub fn leer(t: &str) -> Leida<Self> {
        let (mut v, mut fijo, mut queda) = (vec![], String::new(), t);
        while let Some(a) = queda.find('{') {
            fijo.push_str(&queda[..a]);
            queda = &queda[a + 1..];
            if let Some(q) = queda.strip_prefix('{') {
                fijo.push('{');
                queda = q;
                continue;
            }
            let b = hasta(queda, '}').ok_or_else(|| crate::di("Hay una llave sin cerrar").to_string())?;
            let dentro = &queda[..b];
            let (cuenta, formato) = match hasta(dentro, '|') {
                Some(n) => (&dentro[..n], Formato::leer(&dentro[n + 1..])?),
                None => (dentro, Formato::default()),
            };
            if !fijo.is_empty() {
                v.push(Trozo::Fijo(std::mem::take(&mut fijo)));
            }
            v.push(Trozo::Cuenta(Cuenta::leer(cuenta)?, formato));
            queda = &queda[b + 1..];
        }
        fijo.push_str(queda);
        if !fijo.is_empty() {
            v.push(Trozo::Fijo(fijo));
        }
        Ok(Plantilla(v))
    }

    /// Lo que va antes del primer hueco.
    pub fn empieza(&self) -> &str {
        match self.0.first() {
            Some(Trozo::Fijo(t)) => t,
            _ => "",
        }
    }

    pub fn rutas(&self, f: &mut dyn FnMut(&[String])) {
        for t in &self.0 {
            if let Trozo::Cuenta(c, _) = t {
                c.rutas(f);
            }
        }
    }

    pub fn texto(&self, de: &dyn Fuente) -> String {
        self.0
            .iter()
            .map(|t| match t {
                Trozo::Fijo(t) => t.clone(),
                Trozo::Cuenta(c, f) => f.escribe(&c.vale(de)),
            })
            .collect()
    }

    /// Como dirección: cada dato va escapado, y si falta alguno no hay dirección. Si toda ella es un dato, va tal cual.
    pub fn enlace(&self, de: &dyn Fuente) -> Option<String> {
        if let [Trozo::Cuenta(c, _)] = &self.0[..] {
            return if let Valor::Texto(t) = c.vale(de) { Some(t) } else { None };
        }
        let mut s = String::new();
        for t in &self.0 {
            match t {
                Trozo::Fijo(t) => s.push_str(t),
                Trozo::Cuenta(c, f) => match c.vale(de) {
                    Valor::Nada | Valor::Lista(_) => return None,
                    // Sin separadores de miles ni comas: lo lee una máquina.
                    Valor::Num(n) if *f == Formato::default() => s.push_str(&n.to_string()),
                    v => {
                        // La barra se deja: `persona/proyecto` son dos trozos de la dirección. Subir de carpeta, no.
                        let t = f.escribe(&v);
                        let v: Vec<String> = t.trim().split('/').filter(|p| !matches!(*p, "" | "." | "..")).map(codificar).collect();
                        if v.is_empty() {
                            return None;
                        }
                        s.push_str(&v.join("/"));
                    }
                },
            }
        }
        Some(s)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    struct F;
    impl Fuente for F {
        fn ruta(&self, p: &[String]) -> Valor {
            match p.join(".").as_str() {
                "hora" => Valor::Num(9.0),
                "ano" => Valor::Num(2027.0),
                "texto" => Valor::Texto("USD/PEN".into()),
                "raro" => Valor::Texto("../a b/ñ?x=1&y#z".into()),
                "datos.precio" => Valor::Texto("1234567.891".into()),
                "datos.con-guion" => Valor::Num(3.0),
                "datos.lista.0.x" => Valor::Num(0.5),
                "datos.url" => Valor::Texto("https://vorz.dev/a?b=1".into()),
                _ => Valor::Nada,
            }
        }
        fn hoy(&self) -> (i64, i64, i64) {
            (2026, 12, 31)
        }
    }

    fn t(p: &str) -> String {
        Plantilla::leer(p).unwrap().texto(&F)
    }

    #[test]
    fn cuentas() {
        crate::idioma::poner("es");
        assert_eq!(t("Son las {hora | 00}:05"), "Son las 09:05");
        assert_eq!(t("{1 + 2 * 3 - 4 / 2}"), "5");
        assert_eq!(t("{(1 + 2) * -3}"), "-9");
        assert_eq!(t("{año}"), "2027");
        assert_eq!(t("{datos.precio | 1}"), "1.234.567,9");
        assert_eq!(t("{datos.lista.0.x * 100 | + | 0} %"), "+50 %");
        assert_eq!(t("{datos.'con-guion'}"), "3");
        assert_eq!(t("{hora > 8 ? 'Día' : 'Noche'}"), "Día");
        assert_eq!(t("{hora >= 10 ? 'Día' : hora = 9 ? 'nueve | }' : 'Noche'}"), "nueve | }");
        assert_eq!(t("{datos.no_esta}"), "—");
        assert_eq!(t("{datos.no_esta * 2 | 1}"), "—");
        assert_eq!(t("{1 / 0}"), "—");
        assert_eq!(t("{!datos.no_esta}"), "1");
        assert_eq!(t("{{hora} {texto | minúsculas}"), "{hora} usd/pen");
        assert_eq!(t("{parte(texto, 1)}"), "PEN");
        assert_eq!(t("{parte(texto, 0) = 'USD'}"), "1");
        assert_eq!(t("{min(hora, 4)}{max(hora, 4)}"), "49");
        assert_eq!(t("{hora % 12}{falta(datos.no_esta)}{falta(hora - 9)}{hora - 9}"), "9100");
    }

    #[test]
    fn fechas() {
        assert_eq!((en_dias(1970, 1, 1), en_dias(2000, 3, 1), de_dias(11_017)), (0, 11_017, (2000, 3, 1)));
        for n in (-200_000..200_000).step_by(37) {
            let (a, m, d) = de_dias(n);
            assert_eq!(en_dias(a, m, d), n);
        }
        assert_eq!(t("{dias('2027-01-01')} {dias('25/12/2026')} {dias('2027-02-29')} {dias('mañana')}"), "1 -6 — —");
        assert_eq!(t("{fecha(-31)} {fecha(60)}"), "2026-11-30 2027-03-01");
    }

    #[test]
    fn enlaces() {
        let e = |p: &str| Plantilla::leer(p).unwrap().enlace(&F);
        assert_eq!(e("https://x.dev/{texto}?h={hora}&a={ano}").as_deref(), Some("https://x.dev/USD/PEN?h=9&a=2027"));
        // Un dato no puede añadir parámetros, subir de carpeta ni cambiar de sitio.
        assert_eq!(e("https://x.dev/{raro}").as_deref(), Some("https://x.dev/a%20b/%C3%B1%3Fx%3D1%26y%23z"));
        assert_eq!(e("https://x.dev/{datos.no_esta}"), None);
        assert_eq!(e("{datos.url}").as_deref(), Some("https://vorz.dev/a?b=1"));
    }

    #[test]
    fn lo_que_no_se_entiende_se_dice() {
        for (p, dice) in [("{hora", "llave"), ("{}", "sin terminar"), ("{hora +}", "sin terminar"), ("{hora $ 2}", "$"), ("{borrar('c:')}", "borrar"), ("{dias()}", ")"), ("{dias(1, 2)}", "dias"), ("{'abc}", "llave"), ("{hora | raro}", "raro"), ("{datos.}", "datos."), ("{1.2.3}", "1.2.3")] {
            let e = Plantilla::leer(p).unwrap_err();
            assert!(e.contains(dice), "{p}: {e}");
        }
        assert!(Cuenta::leer(&format!("{}1{}", "(".repeat(200), ")".repeat(200))).is_err());
        assert!(Cuenta::leer(&"1+".repeat(300)).is_err());
    }
}
