//! Lo que está sonando en el equipo, convertido en alturas de barra para dibujarlo.
//!
//! Solo se escucha la salida de los altavoces (nunca el micrófono) y solo mientras alguien lo dibuja: al dejar de
//! pedirlo, el hilo termina. Del sonido no se guarda nada; de cada trozo quedan unas pocas alturas y se olvida.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};

pub const BANDAS: usize = 48;
const TROZO: usize = 2048;
/// Sin que nadie lo pida este rato, se deja de escuchar.
const PACIENCIA: Duration = Duration::from_secs(4);

#[derive(Clone, Copy)]
struct Oido {
    niveles: [f32; BANDAS],
    /// Lo mismo, sin suavizar: para quien lleva su propio ritmo.
    crudos: [f32; BANDAS],
    pedido: Option<Instant>,
    en_marcha: bool,
}

static OIDO: Mutex<Oido> = Mutex::new(Oido { niveles: [0.0; BANDAS], crudos: [0.0; BANDAS], pedido: None, en_marcha: false });

fn tomar() -> MutexGuard<'static, Oido> {
    OIDO.lock().unwrap_or_else(|e| e.into_inner())
}

/// De graves a agudos, entre 0 y 1: suavizados, y tal como llegan. Empieza a escuchar si no lo estaba haciendo.
pub fn niveles() -> ([f32; BANDAS], [f32; BANDAS]) {
    let mut o = tomar();
    o.pedido = Some(Instant::now());
    if !o.en_marcha {
        o.en_marcha = std::thread::Builder::new().name("oido".into()).stack_size(256 * 1024).spawn(hilo).is_ok();
    }
    (o.niveles, o.crudos)
}

fn hilo() {
    unsafe {
        let com = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        // Si se cambia de altavoces se vuelve a abrir; si no hay ninguno, se espera.
        while se_pide() {
            if escuchar().is_err() {
                olvidar(0.0);
                std::thread::sleep(Duration::from_millis(900));
            }
        }
        if com {
            CoUninitialize();
        }
    }
}

/// Si ya no hace falta, lo deja apuntado sin soltar la llave: así quien lo pida justo después arranca otro.
fn se_pide() -> bool {
    let mut o = tomar();
    let si = o.pedido.is_some_and(|t| t.elapsed() < PACIENCIA);
    if !si {
        (o.en_marcha, o.niveles, o.crudos) = (false, [0.0; BANDAS], [0.0; BANDAS]);
    }
    si
}

fn olvidar(queda: f32) {
    let mut o = tomar();
    o.crudos = [0.0; BANDAS];
    o.niveles.iter_mut().for_each(|v| *v *= queda);
}

unsafe fn escuchar() -> windows::core::Result<()> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let quien = || -> windows::core::Result<String> {
        let id = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.GetId()?;
        let t = id.to_string().unwrap_or_default();
        CoTaskMemFree(Some(id.0 as *const _));
        Ok(t)
    };
    let este = quien()?;
    let c: IAudioClient = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
    let f = c.GetMixFormat()?;
    let forma: WAVEFORMATEX = f.read_unaligned();
    let abierto = c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None);
    CoTaskMemFree(Some(f as *const _));
    abierto?;
    let l: IAudioCaptureClient = c.GetService()?;
    c.Start()?;
    let (canales, hz, bits) = ({ forma.nChannels }.max(1) as usize, { forma.nSamplesPerSec } as f32, { forma.wBitsPerSample });
    let mut cola = vec![0.0f32; TROZO];
    let mut mirado = Instant::now();
    let mut callado = 0u32;
    let mut tope = 0.25f32;
    let r = loop {
        if !se_pide() {
            break Ok(());
        }
        if mirado.elapsed().as_secs() >= 2 {
            mirado = Instant::now();
            if quien().ok().as_ref() != Some(&este) {
                break Ok(());
            }
        }
        let mut oido = false;
        let leido = loop {
            match l.GetNextPacketSize() {
                Ok(0) => break Ok(()),
                Err(e) => break Err(e),
                Ok(_) => {}
            }
            let (mut p, mut n, mut como) = (std::ptr::null_mut(), 0, 0);
            if let Err(e) = l.GetBuffer(&mut p, &mut n, &mut como, None, None) {
                break Err(e);
            }
            let n = n as usize;
            // Con más de lo que cabe, basta lo último.
            let de = n.saturating_sub(TROZO);
            cola.drain(..(n - de).min(cola.len()));
            let mudo = como & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            for i in de..n {
                let v: f32 = match bits {
                    _ if mudo => 0.0,
                    32 => (0..canales).map(|k| (p as *const f32).add(i * canales + k).read_unaligned()).sum(),
                    16 => (0..canales).map(|k| (p as *const i16).add(i * canales + k).read_unaligned() as f32 / 32768.0).sum(),
                    _ => 0.0,
                };
                oido |= v.abs() > 0.0002;
                cola.push(v / canales as f32);
            }
            let _ = l.ReleaseBuffer(n as u32);
        };
        if let Err(e) = leido {
            break Err(e);
        }
        if oido {
            callado = 0;
            let v = bandas(&cola, hz);
            // Se ajusta al volumen al que se escucha: bajito también se mueve.
            let alto = v.iter().copied().fold(0.0, f32::max);
            tope = if alto > tope { alto } else { (tope * 0.996).max(0.18) };
            let v = v.map(|v| (v / tope).clamp(0.0, 1.0));
            let mut o = tomar();
            o.crudos = v;
            for (a, v) in o.niveles.iter_mut().zip(v) {
                *a = if v > *a { *a + (v - *a) * 0.62 } else { (*a - 0.055).max(v) };
            }
        } else {
            callado += 1;
            olvidar(if callado > 40 { 0.0 } else { 0.80 });
        }
        // Mientras no suena nada, se mira de vez en cuando.
        std::thread::sleep(Duration::from_millis(if callado > 40 { 160 } else { 30 }));
    };
    let _ = c.Stop();
    r
}

/// La fuerza de cada tramo de tonos, en una escala parecida a la del oído.
fn bandas(v: &[f32], hz: f32) -> [f32; BANDAS] {
    let mut re = [0.0f32; TROZO];
    let mut im = [0.0f32; TROZO];
    for (i, s) in v.iter().rev().take(TROZO).enumerate() {
        re[i] = s * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (TROZO - 1) as f32).cos());
    }
    fourier(&mut re, &mut im);
    let corte = |i: usize| 45.0 * (14_000.0f32 / 45.0).powf(i as f32 / BANDAS as f32) * TROZO as f32 / hz;
    std::array::from_fn(|i| {
        let (a, b) = (corte(i), corte(i + 1));
        let de = (a.floor() as usize).clamp(1, TROZO / 2 - 1);
        let hasta = (b.ceil() as usize).clamp(de + 1, TROZO / 2);
        let m = (de..hasta).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max) * 4.0 / TROZO as f32;
        // Los agudos llevan menos fuerza: se les sube un poco para que se vean.
        let db = 20.0 * (m + 1e-6).log10() + 14.0 * i as f32 / BANDAS as f32;
        ((db + 58.0) / 58.0).clamp(0.0, 1.0).powf(1.5)
    })
}

/// La transformada rápida de Fourier de siempre, sobre el mismo sitio.
fn fourier(re: &mut [f32; TROZO], im: &mut [f32; TROZO]) {
    let bits = TROZO.trailing_zeros();
    for i in 0..TROZO {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut n = 2;
    while n <= TROZO {
        let (s, c) = (-std::f32::consts::TAU / n as f32).sin_cos();
        for de in (0..TROZO).step_by(n) {
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            for k in de..de + n / 2 {
                let q = k + n / 2;
                let (tr, ti) = (re[q] * wr - im[q] * wi, re[q] * wi + im[q] * wr);
                (re[q], im[q]) = (re[k] - tr, im[k] - ti);
                (re[k], im[k]) = (re[k] + tr, im[k] + ti);
                (wr, wi) = (wr * c - wi * s, wr * s + wi * c);
            }
        }
        n *= 2;
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn cada_tono_cae_en_su_sitio() {
        let tono = |f: f32| (0..TROZO).map(|i| 0.5 * (std::f32::consts::TAU * f * i as f32 / 48_000.0).sin()).collect::<Vec<_>>();
        let alta = |f| {
            let v = bandas(&tono(f), 48_000.0);
            (0..BANDAS).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap()
        };
        let v = [alta(80.0), alta(440.0), alta(2_000.0), alta(9_000.0)];
        assert!(v.is_sorted() && v[0] < 9 && v[3] > 38, "{v:?}");
        assert!((v[1] as i32 - 19).abs() <= 2, "{v:?}");
        assert!(bandas(&[0.0; TROZO], 48_000.0).iter().all(|v| *v < 0.01));
    }

    /// Lo que suena ahora en este equipo. Solo dice alturas.
    #[test]
    #[ignore]
    fn en_este_equipo() {
        for _ in 0..12 {
            println!("{:?}", niveles().0.map(|v| (v * 9.0) as u8));
            std::thread::sleep(Duration::from_millis(250));
        }
        std::thread::sleep(PACIENCIA + Duration::from_secs(1));
        assert!(!tomar().en_marcha);
    }
}
