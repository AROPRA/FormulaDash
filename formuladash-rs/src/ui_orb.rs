// True Per-Pixel Alpha Layered Breathing Auto-Snap Floating Orb (UpdateLayeredWindow + Direct2D)
use std::cell::RefCell;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1RenderTarget, D2D1_ELLIPSE, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT,
};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::Graphics::Imaging::{GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand, WICRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW,
    RegisterClassW, SetTimer, SetWindowLongPtrW, SetWindowPos,
    TrackPopupMenu, UpdateLayeredWindow, CS_DBLCLKS, GWLP_USERDATA, IDC_HAND, MF_SEPARATOR,
    MF_STRING, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, TPM_RETURNCMD,
    ULW_ALPHA, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::d2d::*;
use crate::win32_ops::*;

const TIMER_BREATHE: usize = 1;
const TIMER_SNAP: usize = 2;

pub enum OrbAction {
    Expand,
    OpenEditor,
    Quit,
    SavePos(i32, i32),
}

struct OrbState {
    hwnd: HWND,
    size: i32,
    phase: f32,
    hover: bool,
    dragging: bool,
    moved: bool,
    drag_off: (i32, i32),
    press_pt: (i32, i32),
    snap_from: (i32, i32),
    snap_to: (i32, i32),
    snap_step: u32,
    on_action: Box<dyn Fn(OrbAction)>,
}

thread_local! {
    static ORB_GFX: RefCell<Option<*const Gfx>> = const { RefCell::new(None) };
}

fn lerp_c(a: (u8, u8, u8), b: (u8, u8, u8), t: f32, alpha: f32) -> windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
    rgba(
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t) as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t) as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t) as u8,
        alpha,
    )
}

fn render_orb(st: &OrbState) {
    ORB_GFX.with(|cell| {
        let Some(ptr) = *cell.borrow() else { return };
        let gfx = unsafe { &*ptr };
        let sz = st.size as u32;
        unsafe {
            let Ok(bmp) = gfx.wic.CreateBitmap(sz, sz, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand) else { return };
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                dpiX: 96.0, dpiY: 96.0, ..Default::default()
            };
            let Ok(rt): Result<ID2D1RenderTarget, _> = gfx.d2d.CreateWicBitmapRenderTarget(&bmp, &props) else { return };
            rt.BeginDraw();
            rt.Clear(Some(&C_TRANSPARENT));

            let cx = sz as f32 * 0.5;
            let cy = cx;
            let rb = sz as f32 * 0.30;
            let p = 0.5 + 0.5 * st.phase.sin();

            // Outer soft per-pixel alpha breathing glow (ZERO jagged edges!)
            let s = sz as f32 / 76.0;
            let r_aura = rb + (4.0 + 7.5 * p) * s;
            let c_aura = lerp_c((96, 150, 255), if st.hover { (138, 108, 255) } else { (124, 106, 246) }, p, 0.22 + 0.14 * p);
            let b_aura = brush(&rt, c_aura);
            rt.FillEllipse(&D2D1_ELLIPSE { point: pt_f(cx, cy), radiusX: r_aura, radiusY: r_aura }, &b_aura);

            let r_halo = rb + (2.0 + 3.8 * p) * s;
            let c_halo = lerp_c((120, 170, 255), (146, 126, 255), p, 0.32 + 0.16 * p);
            let b_halo = brush(&rt, c_halo);
            rt.FillEllipse(&D2D1_ELLIPSE { point: pt_f(cx, cy), radiusX: r_halo, radiusY: r_halo }, &b_halo);

            // Porcelain orb body + crisp ring + Σ emblem
            let body_col = if st.hover { rgb(245, 248, 255) } else { C_WHITE };
            let edge_col = if st.hover { C_VIOLET } else { C_ACCENT };
            let b_body = brush(&rt, body_col);
            let b_edge = brush(&rt, edge_col);
            let ell = D2D1_ELLIPSE { point: pt_f(cx, cy), radiusX: rb, radiusY: rb };
            rt.FillEllipse(&ell, &b_body);
            rt.DrawEllipse(&ell, &b_edge, 2.2 * s, None);

            let rc = D2D_RECT_F { left: cx - rb, top: cy - rb, right: cx + rb, bottom: cy + rb };
            draw_text_in(gfx, &rt, "Σ", rc, FontKind::Math, rb * 1.15, 700, edge_col, 1, 1);

            let _ = rt.EndDraw(None, None);

            // Push PBGRA pixels via UpdateLayeredWindow
            let stride = sz * 4;
            let mut pixels = vec![0u8; (stride * sz) as usize];
            let wrc = WICRect { X: 0, Y: 0, Width: sz as i32, Height: sz as i32 };
            if bmp.CopyPixels(&wrc, stride, &mut pixels).is_err() { return; }

            let screen_dc = GetDC(HWND::default());
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: sz as i32,
                    biHeight: -(sz as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            if let Ok(hbmp) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                if !bits.is_null() {
                    std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());
                    let old = SelectObject(mem_dc, hbmp);
                    let size_pt = SIZE { cx: sz as i32, cy: sz as i32 };
                    let src_pt = POINT { x: 0, y: 0 };
                    let bf = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    };
                    let _ = UpdateLayeredWindow(st.hwnd, screen_dc, None, Some(&size_pt), mem_dc, Some(&src_pt), COLORREF(0), Some(&bf), ULW_ALPHA);
                    SelectObject(mem_dc, old);
                }
                let _ = DeleteObject(hbmp);
            }
            let _ = DeleteDC(mem_dc);
            ReleaseDC(HWND::default(), screen_dc);
        }
    });
}

unsafe extern "system" fn orb_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut OrbState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_TIMER => {
            if wp.0 == TIMER_BREATHE {
                st.phase = (st.phase + 0.13) % std::f32::consts::TAU;
                render_orb(st);
            } else if wp.0 == TIMER_SNAP {
                st.snap_step += 1;
                let steps = 12u32;
                let t = 1.0 - (1.0 - st.snap_step as f32 / steps as f32).powi(3);
                let nx = (st.snap_from.0 as f32 + (st.snap_to.0 - st.snap_from.0) as f32 * t).round() as i32;
                let ny = (st.snap_from.1 as f32 + (st.snap_to.1 - st.snap_from.1) as f32 * t).round() as i32;
                let _ = SetWindowPos(hwnd, HWND::default(), nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                if st.snap_step >= steps {
                    let _ = KillTimer(hwnd, TIMER_SNAP);
                    (st.on_action)(OrbAction::SavePos(st.snap_to.0, st.snap_to.1));
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let _ = KillTimer(hwnd, TIMER_SNAP);
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let mut wr = windows::Win32::Foundation::RECT::default();
            let _ = GetWindowRect(hwnd, &mut wr);
            st.dragging = true;
            st.moved = false;
            st.press_pt = (pt.x, pt.y);
            st.drag_off = (pt.x - wr.left, pt.y - wr.top);
            SetCapture(hwnd);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if st.dragging {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                if (pt.x - st.press_pt.0).abs() > 3 || (pt.y - st.press_pt.1).abs() > 3 {
                    st.moved = true;
                }
                let _ = SetWindowPos(hwnd, HWND::default(), pt.x - st.drag_off.0, pt.y - st.drag_off.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            } else if !st.hover {
                st.hover = true;
                render_orb(st);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if st.hover {
                st.hover = false;
                render_orb(st);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if st.dragging {
                st.dragging = false;
                let _ = ReleaseCapture();
                if st.moved {
                    let mut wr = windows::Win32::Foundation::RECT::default();
                    let _ = GetWindowRect(hwnd, &mut wr);
                    let sw = GetSystemMetrics(SM_CXSCREEN);
                    let sh = GetSystemMetrics(SM_CYSCREEN);
                    let tx = if wr.left + st.size / 2 < sw / 2 { 6 } else { sw - st.size - 6 };
                    let ty = wr.top.clamp(20, (sh - st.size - 56).max(20));
                    st.snap_from = (wr.left, wr.top);
                    st.snap_to = (tx, ty);
                    st.snap_step = 0;
                    SetTimer(hwnd, TIMER_SNAP, 15, None);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            st.dragging = false;
            let _ = ReleaseCapture();
            (st.on_action)(OrbAction::Expand);
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if let Ok(menu) = CreatePopupMenu() {
                let s1 = to_wide("展开主面板（双击）");
                let s2 = to_wide("打开公式编辑区");
                let s3 = to_wide("退出 FormulaDash");
                let _ = AppendMenuW(menu, MF_STRING, 1, PCWSTR(s1.as_ptr()));
                let _ = AppendMenuW(menu, MF_STRING, 2, PCWSTR(s2.as_ptr()));
                let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                let _ = AppendMenuW(menu, MF_STRING, 3, PCWSTR(s3.as_ptr()));
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let cmd = TrackPopupMenu(menu, TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, None).0;
                let _ = DestroyMenu(menu);
                match cmd {
                    1 => (st.on_action)(OrbAction::Expand),
                    2 => (st.on_action)(OrbAction::OpenEditor),
                    3 => (st.on_action)(OrbAction::Quit),
                    _ => {}
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub struct FloatingOrb {
    pub hwnd: HWND,
    state_ptr: *mut OrbState,
}

impl FloatingOrb {
    pub fn create(
        gfx: &Gfx,
        x: i32,
        y: i32,
        topmost: bool,
        on_action: impl Fn(OrbAction) + 'static,
    ) -> Self {
        ORB_GFX.with(|c| *c.borrow_mut() = Some(gfx as *const Gfx));
        let cls = to_wide("FormulaDashRSOrb");
        let hinst = unsafe { GetModuleHandleW(None).unwrap() };
        unsafe {
            let wc = WNDCLASSW {
                style: CS_DBLCLKS,
                lpfnWndProc: Some(orb_wnd_proc),
                hInstance: hinst.into(),
                hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(),
                lpszClassName: PCWSTR(cls.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&wc);
        }
        let size = dip_to_px(76.0, system_dpi());
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
            | if topmost { WS_EX_TOPMOST } else { Default::default() };
        let hwnd = unsafe {
            CreateWindowExW(
                ex, PCWSTR(cls.as_ptr()), PCWSTR::null(),
                WS_POPUP | WS_VISIBLE,
                x, y, size, size, None, None, hinst, None,
            ).expect("CreateWindowExW orb")
        };
        let boxed = Box::new(OrbState {
            hwnd, size, phase: 0.0, hover: false, dragging: false, moved: false,
            drag_off: (0, 0), press_pt: (0, 0), snap_from: (x, y), snap_to: (x, y), snap_step: 0,
            on_action: Box::new(on_action),
        });
        let ptr = Box::into_raw(boxed);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
            render_orb(&*ptr);
            SetTimer(hwnd, TIMER_BREATHE, 45, None);
        }
        Self { hwnd, state_ptr: ptr }
    }

    pub fn pos(&self) -> (i32, i32, i32) {
        let mut wr = windows::Win32::Foundation::RECT::default();
        unsafe { let _ = GetWindowRect(self.hwnd, &mut wr); }
        (wr.left, wr.top, wr.right - wr.left)
    }

    pub fn set_topmost(&self, on: bool) {
        set_topmost(self.hwnd, on);
    }

    pub fn close(self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_BREATHE);
            let _ = KillTimer(self.hwnd, TIMER_SNAP);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
            drop(Box::from_raw(self.state_ptr));
        }
    }
}
