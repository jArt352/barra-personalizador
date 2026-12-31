//! Lo que el compositor de Windows no sabe mover solo: los fotogramas de un GIF y la palabra que se canta. Se pintan
//! con la tarjeta gráfica en una superficie, y solo cuando cambian.

use std::io::BufReader;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result};
use windows::Foundation::Size;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::Win32::Foundation::{HMODULE, POINT};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{D2D1CreateDevice, ID2D1DeviceContext, D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_INTERPOLATION_MODE_LINEAR};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::{D3D11CreateDevice, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::{ICompositionDrawingSurfaceInterop, ICompositorInterop};
use windows::UI::Composition::{CompositionDrawingSurface, CompositionGraphicsDevice, Compositor};
use windows_numerics::{Matrix3x2, Vector2};

pub struct Lienzo {
    tarjeta: CompositionGraphicsDevice,
    letras: IDWriteFactory,
}

impl Lienzo {
    pub fn nuevo(c: &Compositor) -> Result<Self> {
        unsafe {
            let abrir = |tipo| {
                let mut d = None;
                D3D11CreateDevice(None, tipo, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, None)?;
                d.ok_or_else(windows::core::Error::empty)
            };
            // Sin una tarjeta que sirva, lo hace el procesador.
            let d = abrir(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| abrir(D3D_DRIVER_TYPE_WARP))?;
            let d = D2D1CreateDevice(&d.cast::<IDXGIDevice>()?, None)?;
            Ok(Self { tarjeta: c.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&d)?, letras: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? })
        }
    }

    pub fn superficie(&self, an: u32, al: u32) -> Result<CompositionDrawingSurface> {
        self.tarjeta.CreateDrawingSurface(Size { Width: an as f32, Height: al as f32 }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)
    }

    /// El texto, tan grande como quepa en `an` × `al` sin partir palabras.
    fn componer(&self, t: &str, an: f32, al: f32) -> Result<IDWriteTextLayout> {
        let t: Vec<u16> = t.encode_utf16().collect();
        let hacer = |tam: f32| unsafe {
            let f = self.letras.CreateTextFormat(w!("Segoe UI"), None, DWRITE_FONT_WEIGHT_BLACK, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, tam, w!("es"))?;
            f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            f.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, tam * 0.98, tam * 0.80)?;
            self.letras.CreateTextLayout(&t, &f, an, al)
        };
        let cabe = |l: &IDWriteTextLayout| unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            // Lo más estrecho que puede quedar es su palabra más larga.
            l.GetMetrics(&mut m).is_ok() && m.height <= al && l.DetermineMinWidth().is_ok_and(|w| w <= an)
        };
        let (mut a, mut b) = (12.0, al.max(13.0));
        while b - a > 2.0 {
            let m = (a + b) / 2.0;
            if cabe(&hacer(m)?) {
                a = m;
            } else {
                b = m;
            }
        }
        hacer(a)
    }

    /// Cambia lo escrito en la superficie, que mide `an` × `al`.
    pub fn escribir(&self, s: &CompositionDrawingSurface, t: &str, an: f32, al: f32) -> Result<()> {
        let l = self.componer(t, an, al)?;
        pintar(s, |d| unsafe {
            let b = d.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;
            d.DrawTextLayout(Vector2 { X: 0.0, Y: 0.0 }, &l, &b, D2D1_DRAW_TEXT_OPTIONS_NONE);
            Ok(())
        })
    }
}

fn pintar(s: &CompositionDrawingSurface, f: impl FnOnce(&ID2D1DeviceContext) -> Result<()>) -> Result<()> {
    unsafe {
        let s: ICompositionDrawingSurfaceInterop = s.cast()?;
        // Windows junta varias superficies en una: hay que pintar donde diga.
        let mut o = POINT::default();
        let d: ID2D1DeviceContext = s.BeginDraw(None, &mut o)?;
        d.SetDpi(96.0, 96.0);
        d.SetTransform(&Matrix3x2::translation(o.x as f32, o.y as f32));
        d.Clear(None);
        let r = f(&d);
        s.EndDraw()?;
        r
    }
}

/// Un GIF, que se va leyendo según se ve: nunca está entero en la memoria.
pub struct Gif {
    ruta: String,
    cuadros: image::Frames<'static>,
    pub s: CompositionDrawingSurface,
    tam: (u32, u32),
    pub toca: Instant,
    /// Los que ha dado esta vuelta. Con uno solo no hay nada que mover.
    dados: u32,
}

fn leer(ruta: &str) -> Option<((u32, u32), image::Frames<'static>)> {
    use image::{AnimationDecoder, ImageDecoder};
    let d = image::codecs::gif::GifDecoder::new(BufReader::new(std::fs::File::open(ruta).ok()?)).ok()?;
    Some((d.dimensions(), d.into_frames()))
}

/// Lo que se ve cada cuadro. Los que piden menos de lo que se puede distinguir van a la velocidad de los navegadores.
pub fn dura(d: image::Delay) -> Duration {
    let d = Duration::from(d);
    if d < Duration::from_millis(20) { Duration::from_millis(100) } else { d }
}

impl Gif {
    pub fn nuevo(l: &Lienzo, ruta: &str) -> Option<Self> {
        let (tam, cuadros) = leer(ruta)?;
        let mut g = Self { ruta: ruta.into(), cuadros, s: l.superficie(tam.0, tam.1).ok()?, tam, toca: Instant::now(), dados: 0 };
        g.avanzar().then_some(g)
    }

    /// Pone el siguiente cuadro, y el primero después del último.
    pub fn avanzar(&mut self) -> bool {
        let c = match self.cuadros.next() {
            Some(Ok(c)) => c,
            // Estaba cortado o tiene un cuadro solo: se queda como esté.
            _ if self.dados < 2 => {
                self.toca = Instant::now() + Duration::from_secs(3600);
                return self.dados > 0;
            }
            _ => {
                let Some((_, mut q)) = leer(&self.ruta) else { return false };
                let Some(Ok(c)) = q.next() else { return false };
                (self.cuadros, self.dados) = (q, 0);
                c
            }
        };
        self.dados += 1;
        // Si el equipo ha estado ocupado no se corre para alcanzarlo.
        self.toca = (self.toca + dura(c.delay())).max(Instant::now());
        let mut px = c.into_buffer().into_raw();
        for p in px.chunks_exact_mut(4) {
            let a = p[3] as u32;
            let m = |v: u8| ((v as u32 * a + 127) / 255) as u8;
            (p[0], p[1], p[2]) = (m(p[2]), m(p[1]), m(p[0]));
        }
        let (w, h) = self.tam;
        pintar(&self.s, |d| unsafe {
            let q = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
            let b = d.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as *const _), w * 4, &q)?;
            d.DrawBitmap(&b, Some(&D2D_RECT_F { left: 0.0, top: 0.0, right: w as f32, bottom: h as f32 }), 1.0, D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            Ok(())
        })
        .is_ok()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn un_gif_se_lee_cuadro_a_cuadro() {
        let f = std::env::temp_dir().join(format!("vorz-gif-{}.gif", std::process::id()));
        let mut e = image::codecs::gif::GifEncoder::new(std::fs::File::create(&f).unwrap());
        for (i, ms) in [40u32, 10, 300].into_iter().enumerate() {
            let c = image::RgbaImage::from_pixel(8, 6, image::Rgba([80 * i as u8, 10, 200, 255]));
            e.encode_frame(image::Frame::from_parts(c, 0, 0, image::Delay::from_numer_denom_ms(ms, 1))).unwrap();
        }
        drop(e);
        let (tam, v) = leer(&f.to_string_lossy()).unwrap();
        let d: Vec<u128> = v.map(|c| dura(c.unwrap().delay()).as_millis()).collect();
        assert_eq!((tam, d), ((8, 6), vec![40, 100, 300]));
        std::fs::remove_file(&f).unwrap();
        assert!(leer(&f.to_string_lossy()).is_none());
    }
}
