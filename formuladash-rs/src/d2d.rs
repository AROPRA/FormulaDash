// Direct2D 1.1 + DirectWrite (Google Font: Google Sans / Noto Sans SC / Roboto) + WIC PNG Engine
use std::collections::HashMap;
use std::cell::RefCell;

use windows::core::HSTRING;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_POINT_2F, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1HwndRenderTarget,
    ID2D1RenderTarget, ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_CAP_STYLE_ROUND, D2D1_DASH_STYLE_CUSTOM, D2D1_EXTEND_MODE_CLAMP,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT,
    D2D1_STROKE_STYLE_PROPERTIES,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_PARAGRAPH_ALIGNMENT_FAR, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppPBGRA,
    IWICBitmap, IWICImagingFactory, WICBitmapCacheOnDemand, WICBitmapDitherTypeNone,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnLoad, WICRect,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Com::IStream;

pub const LOGO_PNG_BYTES: &[u8] = include_bytes!("../../build/app_logo.png");

// Aurora Porcelain Palette (Direct2D sRGB float colors)
pub const C_BG: D2D1_COLOR_F = rgb(0xF5, 0xF7, 0xFC);
pub const C_TITLE_BG: D2D1_COLOR_F = rgb(0xEB, 0xF0, 0xFA);
pub const C_PANEL: D2D1_COLOR_F = rgb(0xFF, 0xFF, 0xFF);
pub const C_BORDER: D2D1_COLOR_F = rgb(0xD5, 0xDF, 0xEE);
pub const C_TEXT: D2D1_COLOR_F = rgb(0x1E, 0x29, 0x3B);
pub const C_MUTED: D2D1_COLOR_F = rgb(0x64, 0x74, 0x8B);
pub const C_SUBTLE: D2D1_COLOR_F = rgb(0x94, 0xA3, 0xB8);
pub const C_ACCENT: D2D1_COLOR_F = rgb(0x35, 0x63, 0xE9);
pub const C_VIOLET: D2D1_COLOR_F = rgb(0x6D, 0x5D, 0xFC);
pub const C_VIOLET_SOFT: D2D1_COLOR_F = rgb(0xF0, 0xED, 0xFF);
pub const C_GREEN: D2D1_COLOR_F = rgb(0x0F, 0x9D, 0x6E);
pub const C_WARN: D2D1_COLOR_F = rgb(0xD9, 0x77, 0x06);
pub const C_WHITE: D2D1_COLOR_F = rgb(0xFF, 0xFF, 0xFF);
pub const C_TRANSPARENT: D2D1_COLOR_F = rgba(0, 0, 0, 0.0);

pub const fn rgb(r: u8, g: u8, b: u8) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a: 1.0 }
}

pub const fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: r as f32 / 255.0, g: g as f32 / 255.0, b: b as f32 / 255.0, a }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum BtnTone {
    Blue,
    Nav,
    Sakura,
    Accent,
    Violet,
    Office, // 斜向 Word 蓝 → PPT 橙 → Excel 绿
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum FontKind {
    Ui,      // Google Font (Google Sans / Noto Sans SC / Roboto)
    Math,    // Cambria Math (italic or upright)
    MathIt,  // Cambria Math italic
    Code,    // Consolas / Ubuntu Sans Mono
}

pub struct Gfx {
    pub d2d: ID2D1Factory,
    pub dwrite: IDWriteFactory,
    pub wic: IWICImagingFactory,
    pub ui_font: String,
    pub math_font: String,
    pub code_font: String,
    pub dash_style: ID2D1StrokeStyle,
    pub round_style: ID2D1StrokeStyle,
    formats: RefCell<HashMap<(FontKind, i32, u16, u8, u8), IDWriteTextFormat>>,
}

fn find_installed_font(dwrite: &IDWriteFactory, candidates: &[&str]) -> String {
    unsafe {
        let mut coll: Option<IDWriteFontCollection> = None;
        if dwrite.GetSystemFontCollection(&mut coll, false).is_ok() {
            if let Some(coll) = coll {
                for &name in candidates {
                    let mut idx = 0u32;
                    let mut exists = windows::Win32::Foundation::BOOL(0);
                    if coll.FindFamilyName(&HSTRING::from(name), &mut idx, &mut exists).is_ok() && exists.as_bool() {
                        return name.to_string();
                    }
                }
            }
        }
    }
    candidates.last().unwrap_or(&"Microsoft YaHei UI").to_string()
}

impl Gfx {
    pub fn new() -> Self {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).expect("D2D1CreateFactory");
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).expect("DWriteCreateFactory");
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).expect("WIC");

            // 谷歌体优先：Google Sans -> Product Sans -> Noto Sans SC (思源黑体/谷歌体) -> Roboto -> 微软雅黑
            let ui_font = find_installed_font(&dwrite, &[
                "Google Sans", "Product Sans", "Noto Sans SC", "Roboto", "Microsoft YaHei UI",
            ]);
            let math_font = find_installed_font(&dwrite, &["Cambria Math", "Cambria", "Segoe UI Symbol"]);
            let code_font = find_installed_font(&dwrite, &["Ubuntu Sans Mono", "Consolas", "DejaVu Sans Mono"]);

            let dashes = [4.0f32, 3.0f32];
            let dash_style = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    dashStyle: D2D1_DASH_STYLE_CUSTOM,
                    ..Default::default()
                },
                Some(&dashes),
            ).expect("dash_style");

            let round_style = d2d.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    ..Default::default()
                },
                None,
            ).expect("round_style");

            Self {
                d2d, dwrite, wic, ui_font, math_font, code_font, dash_style, round_style,
                formats: RefCell::new(HashMap::new()),
            }
        }
    }

    pub fn create_hwnd_rt(&self, hwnd: HWND, w: u32, h: u32) -> ID2D1HwndRenderTarget {
        let dpi = window_dpi(hwnd);
        unsafe {
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                ..Default::default()
            };
            let hprops = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd,
                pixelSize: D2D_SIZE_U { width: w.max(1), height: h.max(1) },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            self.d2d.CreateHwndRenderTarget(&props, &hprops).expect("CreateHwndRenderTarget")
        }
    }

    /// align_h: 0=left, 1=center, 2=right; align_v: 0=top, 1=center, 2=bottom; weight: 400/500/600/700
    pub fn format(&self, kind: FontKind, size_px: f32, weight: u16, align_h: u8, align_v: u8) -> IDWriteTextFormat {
        let key = (kind, (size_px * 10.0) as i32, weight, align_h, align_v);
        if let Some(f) = self.formats.borrow().get(&key) {
            return f.clone();
        }
        let family = match kind {
            FontKind::Ui => &self.ui_font,
            FontKind::Math | FontKind::MathIt => &self.math_font,
            FontKind::Code => &self.code_font,
        };
        let w = match weight {
            700.. => DWRITE_FONT_WEIGHT_BOLD,
            600.. => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            500.. => DWRITE_FONT_WEIGHT_MEDIUM,
            _ => DWRITE_FONT_WEIGHT_NORMAL,
        };
        let style = if kind == FontKind::MathIt { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL };
        unsafe {
            let fmt = self.dwrite.CreateTextFormat(
                &HSTRING::from(family.as_str()),
                None,
                w,
                style,
                DWRITE_FONT_STRETCH_NORMAL,
                size_px.max(6.0),
                &HSTRING::from("zh-CN"),
            ).expect("CreateTextFormat");
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = fmt.SetTextAlignment(match align_h {
                1 => DWRITE_TEXT_ALIGNMENT_CENTER,
                2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            });
            let _ = fmt.SetParagraphAlignment(match align_v {
                1 => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                2 => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
                _ => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
            });
            self.formats.borrow_mut().insert(key, fmt.clone());
            fmt
        }
    }

    pub fn layout_text(&self, text: &str, kind: FontKind, size_px: f32, weight: u16) -> IDWriteTextLayout {
        let fmt = self.format(kind, size_px, weight, 0, 0);
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            self.dwrite.CreateTextLayout(&wide, &fmt, 4096.0, 4096.0).expect("CreateTextLayout")
        }
    }

    pub fn measure_text(&self, text: &str, kind: FontKind, size_px: f32, weight: u16) -> (f32, f32) {
        if text.is_empty() {
            return (0.0, size_px * 1.2);
        }
        let lay = self.layout_text(text, kind, size_px, weight);
        unsafe {
            let mut m = Default::default();
            if lay.GetMetrics(&mut m).is_ok() {
                (m.widthIncludingTrailingWhitespace, m.height)
            } else {
                (text.chars().count() as f32 * size_px * 0.6, size_px * 1.2)
            }
        }
    }

    pub fn load_logo_bitmap(&self, rt: &ID2D1RenderTarget) -> Option<ID2D1Bitmap> {
        unsafe {
            let stream = self.wic.CreateStream().ok()?;
            stream.InitializeFromMemory(LOGO_PNG_BYTES).ok()?;
            let dec = self.wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad).ok()?;
            let frame = dec.GetFrame(0).ok()?;
            let conv = self.wic.CreateFormatConverter().ok()?;
            conv.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).ok()?;
            rt.CreateBitmapFromWicBitmap(&conv, None).ok()
        }
    }

    /// Renders offscreen via Direct2D onto WICBitmap and returns (width, height, straight_rgba, png_bytes).
    pub fn render_offscreen_png<F>(&self, width: u32, height: u32, draw_fn: F) -> Option<(u32, u32, Vec<u8>, Vec<u8>)>
    where
        F: FnOnce(&ID2D1RenderTarget),
    {
        let w = width.max(4);
        let h = height.max(4);
        unsafe {
            let bmp: IWICBitmap = self.wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand).ok()?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                ..Default::default()
            };
            let rt: ID2D1RenderTarget = self.d2d.CreateWicBitmapRenderTarget(&bmp, &props).ok()?;
            rt.BeginDraw();
            rt.Clear(Some(&C_TRANSPARENT));
            draw_fn(&rt);
            let _ = rt.EndDraw(None, None);

            // Copy PBGRA pixels -> straight RGBA for CF_DIB & PNG
            let stride = w * 4;
            let mut pbgra = vec![0u8; (stride * h) as usize];
            let rc = WICRect { X: 0, Y: 0, Width: w as i32, Height: h as i32 };
            bmp.CopyPixels(&rc, stride, &mut pbgra).ok()?;

            let mut rgba = vec![0u8; pbgra.len()];
            for px in 0..(w * h) as usize {
                let i = px * 4;
                let (b, g, r, a) = (pbgra[i], pbgra[i + 1], pbgra[i + 2], pbgra[i + 3]);
                if a == 0 {
                    rgba[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
                } else if a == 255 {
                    rgba[i] = r; rgba[i + 1] = g; rgba[i + 2] = b; rgba[i + 3] = 255;
                } else {
                    let af = a as f32 / 255.0;
                    rgba[i] = ((r as f32 / af).min(255.0)) as u8;
                    rgba[i + 1] = ((g as f32 / af).min(255.0)) as u8;
                    rgba[i + 2] = ((b as f32 / af).min(255.0)) as u8;
                    rgba[i + 3] = a;
                }
            }

            // Encode PNG in memory via WIC
            let stream: IStream = CreateStreamOnHGlobal(windows::Win32::Foundation::HGLOBAL::default(), true).ok()?;
            let enc = self.wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null()).ok()?;
            enc.Initialize(&stream, windows::Win32::Graphics::Imaging::WICBitmapEncoderNoCache).ok()?;
            let mut frame = None;
            enc.CreateNewFrame(&mut frame, std::ptr::null_mut()).ok()?;
            let frame = frame?;
            frame.Initialize(None).ok()?;
            frame.SetSize(w, h).ok()?;
            let mut pfmt = GUID_WICPixelFormat32bppPBGRA;
            frame.SetPixelFormat(&mut pfmt).ok()?;
            frame.WriteSource(&bmp, std::ptr::null()).ok()?;
            frame.Commit().ok()?;
            enc.Commit().ok()?;

            let hglob = windows::Win32::System::Com::StructuredStorage::GetHGlobalFromStream(&stream).ok()?;
            let sz = GlobalSize(hglob);
            let ptr = GlobalLock(hglob);
            let png_bytes = if !ptr.is_null() && sz > 0 {
                std::slice::from_raw_parts(ptr as *const u8, sz).to_vec()
            } else {
                Vec::new()
            };
            let _ = GlobalUnlock(hglob);
            Some((w, h, rgba, png_bytes))
        }
    }
}

// ============================================================================
// Stateless Direct2D Drawing Helpers
// ============================================================================
pub fn brush(rt: &ID2D1RenderTarget, color: D2D1_COLOR_F) -> ID2D1SolidColorBrush {
    unsafe { rt.CreateSolidColorBrush(&color, None).expect("brush") }
}

pub fn rect_f(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

pub fn pt_f(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

pub fn fill_rrect(rt: &ID2D1RenderTarget, rc: D2D_RECT_F, r: f32, col: D2D1_COLOR_F) {
    let b = brush(rt, col);
    unsafe { rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc, radiusX: r, radiusY: r }, &b); }
}

pub fn stroke_rrect(rt: &ID2D1RenderTarget, rc: D2D_RECT_F, r: f32, col: D2D1_COLOR_F, w: f32) {
    let b = brush(rt, col);
    unsafe { rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rc, radiusX: r, radiusY: r }, &b, w, None); }
}

pub fn draw_text_in(
    gfx: &Gfx,
    rt: &ID2D1RenderTarget,
    text: &str,
    rc: D2D_RECT_F,
    kind: FontKind,
    size: f32,
    weight: u16,
    col: D2D1_COLOR_F,
    ah: u8,
    av: u8,
) {
    let fmt = gfx.format(kind, size, weight, ah, av);
    let b = brush(rt, col);
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        rt.DrawText(&wide, &fmt, &rc, &b, Default::default(), windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL);
    }
}

pub fn draw_glass_card_bg(
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    tone: BtnTone,
    hover: bool,
    radius: f32,
) -> (D2D1_COLOR_F, bool) {
    let (fg, edge, bold) = match tone {
        BtnTone::Blue => (C_TEXT, if hover { rgb(0x93, 0xB4, 0xFD) } else { C_BORDER }, false),
        BtnTone::Nav => (C_MUTED, if hover { rgb(0x9C, 0xB2, 0xD6) } else { C_BORDER }, false),
        BtnTone::Sakura => (rgb(0x4F, 0x46, 0xE5), if hover { rgb(0x94, 0x8B, 0xF5) } else { rgb(0xCE, 0xCA, 0xF8) }, false),
        BtnTone::Accent => (C_WHITE, rgb(0x28, 0x52, 0xCC), true),
        BtnTone::Violet => (C_WHITE, rgb(0x4C, 0x38, 0xD0), true),
        BtnTone::Office => (C_WHITE, rgb(0x24, 0x4A, 0x7E), true),
    };

    unsafe {
        let rr = D2D1_ROUNDED_RECT { rect: rc, radiusX: radius, radiusY: radius };
        if tone == BtnTone::Office {
            // 斜向三色渐变：Word 蓝 -> PPT 橙 -> Excel 绿
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: if hover { rgb(40, 110, 212) } else { rgb(24, 90, 189) } },
                D2D1_GRADIENT_STOP { position: 0.50, color: if hover { rgb(232, 95, 50) } else { rgb(214, 78, 36) } },
                D2D1_GRADIENT_STOP { position: 1.0, color: if hover { rgb(42, 150, 86) } else { rgb(29, 128, 72) } },
            ];
            if let Ok(sc) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let lp = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: pt_f(rc.left, rc.top),
                    endPoint: pt_f(rc.right, rc.bottom + (rc.bottom - rc.top) * 0.35),
                };
                if let Ok(gb) = rt.CreateLinearGradientBrush(&lp, None, &sc) {
                    rt.FillRoundedRectangle(&rr, &gb);
                }
            }
        } else {
            let (top, bot) = match (tone, hover) {
                (BtnTone::Blue, false) => (rgb(255, 255, 255), rgb(246, 249, 254)),
                (BtnTone::Blue, true) => (rgb(238, 244, 255), rgb(226, 236, 255)),
                (BtnTone::Nav, false) => (rgb(248, 250, 253), rgb(238, 243, 249)),
                (BtnTone::Nav, true) => (rgb(235, 241, 252), rgb(223, 233, 248)),
                (BtnTone::Sakura, false) => (rgb(248, 247, 255), rgb(236, 234, 255)),
                (BtnTone::Sakura, true) => (rgb(238, 235, 255), rgb(223, 219, 255)),
                (BtnTone::Accent, false) => (rgb(78, 125, 248), rgb(50, 96, 226)),
                (BtnTone::Accent, true) => (rgb(92, 138, 252), rgb(62, 108, 236)),
                (BtnTone::Violet, false) => (rgb(124, 106, 246), rgb(92, 72, 228)),
                (BtnTone::Violet, true) => (rgb(138, 121, 250), rgb(106, 86, 238)),
                _ => (C_PANEL, C_PANEL),
            };
            let stops = [
                D2D1_GRADIENT_STOP { position: 0.0, color: top },
                D2D1_GRADIENT_STOP { position: 1.0, color: bot },
            ];
            if let Ok(sc) = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) {
                let lp = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: pt_f(rc.left, rc.top),
                    endPoint: pt_f(rc.left, rc.bottom),
                };
                if let Ok(gb) = rt.CreateLinearGradientBrush(&lp, None, &sc) {
                    rt.FillRoundedRectangle(&rr, &gb);
                }
            }
        }
        // Subtle glossy inner highlight & outer border
        let hi_a = if matches!(tone, BtnTone::Accent | BtnTone::Violet | BtnTone::Office) { 0.35 } else { 0.72 };
        let b_hi = brush(rt, rgba(255, 255, 255, hi_a));
        let inner = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: rc.left + 1.0, top: rc.top + 1.0, right: rc.right - 1.0, bottom: rc.bottom - 1.0 },
            radiusX: (radius - 1.0).max(1.0),
            radiusY: (radius - 1.0).max(1.0),
        };
        rt.DrawRoundedRectangle(&inner, &b_hi, 1.0, None);
        let b_ed = brush(rt, edge);
        rt.DrawRoundedRectangle(&rr, &b_ed, 1.0, None);
    }
    (fg, bold)
}

pub fn draw_glass_btn(
    gfx: &Gfx,
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    label: &str,
    tone: BtnTone,
    hover: bool,
    font_kind: FontKind,
    font_size: f32,
    radius: f32,
    av_override: Option<u8>,
) {
    let (fg, bold) = draw_glass_card_bg(rt, rc, tone, hover, radius);

    let clip = D2D_RECT_F {
        left: rc.left + 2.0,
        top: rc.top + 1.0,
        right: (rc.right - 2.0).max(rc.left + 2.0),
        bottom: (rc.bottom - 1.0).max(rc.top + 1.0),
    };
    let mut trc = rc;
    let av = av_override.unwrap_or(1);
    if av == 0 { trc.top += 2.0; }
    if av == 2 { trc.bottom -= 2.0; }
    unsafe {
        rt.PushAxisAlignedClip(&clip, windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }
    draw_text_in(gfx, rt, label, trc, font_kind, font_size, if bold { 600 } else { 400 }, fg, 1, av);
    unsafe {
        rt.PopAxisAlignedClip();
    }
}

pub fn draw_bitmap(rt: &ID2D1RenderTarget, bmp: &ID2D1Bitmap, rc: D2D_RECT_F) {
    unsafe {
        rt.DrawBitmap(bmp, Some(&rc), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
    }
}

pub fn pt_in_rect(x: f32, y: f32, rc: D2D_RECT_F) -> bool {
    x >= rc.left && x <= rc.right && y >= rc.top && y <= rc.bottom
}

pub fn system_dpi() -> f32 {
    let d = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() };
    if d >= 72 { d as f32 } else { 96.0 }
}

pub fn window_dpi(hwnd: HWND) -> f32 {
    let d = unsafe { windows::Win32::UI::HiDpi::GetDpiForWindow(hwnd) };
    if d >= 72 { d as f32 } else { system_dpi() }
}

pub fn dip_to_px(dip: f32, dpi: f32) -> i32 {
    (dip * dpi / 96.0).round() as i32
}

pub fn lp_to_dip(hwnd: HWND, lp: LPARAM) -> (f32, f32) {
    let scale = 96.0 / window_dpi(hwnd);
    let x = (lp.0 & 0xFFFF) as i16 as f32 * scale;
    let y = ((lp.0 >> 16) & 0xFFFF) as i16 as f32 * scale;
    (x, y)
}

pub fn client_size(hwnd: HWND) -> (u32, u32) {
    let mut r = RECT::default();
    unsafe { let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut r); }
    ((r.right - r.left).max(1) as u32, (r.bottom - r.top).max(1) as u32)
}

pub fn client_size_dip(hwnd: HWND) -> (u32, u32, f32, f32, f32) {
    let (cw, ch) = client_size(hwnd);
    let dpi = window_dpi(hwnd);
    let scale = 96.0 / dpi;
    (cw, ch, cw as f32 * scale, ch as f32 * scale, dpi)
}
