// 60fps Direct2D 1:1 Equal-Aspect Square-Grid Function Plotter Window
use std::cell::RefCell;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{ID2D1HwndRenderTarget, ID2D1RenderTarget, D2D1_ELLIPSE};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW,
    RegisterClassW, SetWindowLongPtrW, GWLP_USERDATA, IDC_ARROW,
    WM_CLOSE, WM_DESTROY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_SIZE, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use crate::d2d::*;
use crate::expr_eval::Expr;
use crate::win32_ops::*;

struct GraphState {
    hwnd: HWND,
    rt: ID2D1HwndRenderTarget,
    title: String,
    expr: Expr,
    x_min: f64,
    x_max: f64,
    y_center: f64,
    equal_aspect: bool,
    show_grid: bool,
    dragging: bool,
    drag_last: (f32, f32),
    hover_pt: Option<(f32, f32)>,
    hover_btn: Option<usize>,
    status: String,
    btn_rects: Vec<D2D_RECT_F>,
    plot_rc: D2D_RECT_F,
}

thread_local! {
    static GRAPH_GFX: RefCell<Option<*const Gfx>> = const { RefCell::new(None) };
}

fn nice_step(span: f64, target_ticks: f64) -> f64 {
    let raw = (span / target_ticks).max(1e-9);
    let p = 10.0f64.powf(raw.log10().floor());
    let n = raw / p;
    let m = if n < 1.5 { 1.0 } else if n < 3.5 { 2.0 } else if n < 7.5 { 5.0 } else { 10.0 };
    m * p
}

fn fmt_tick(v: f64) -> String {
    if v.abs() < 1e-9 { return "0".into(); }
    if v.abs() >= 1e5 || v.abs() < 1e-3 {
        return format!("{v:.1e}");
    }
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn draw_plot_contents(
    gfx: &Gfx,
    rt: &ID2D1RenderTarget,
    st: &GraphState,
    rc: D2D_RECT_F,
    interactive: bool,
) {
    let pw = (rc.right - rc.left).max(10.0) as f64;
    let ph = (rc.bottom - rc.top).max(10.0) as f64;
    let x_span = (st.x_max - st.x_min).max(1e-6);
    let y_span = if st.equal_aspect { x_span * (ph / pw) } else { x_span * 0.72 };
    let y_min = st.y_center - y_span * 0.5;
    let y_max = st.y_center + y_span * 0.5;

    let to_x = |x: f64| rc.left + ((x - st.x_min) / x_span) as f32 * (pw as f32);
    let to_y = |y: f64| rc.bottom - ((y - y_min) / y_span) as f32 * (ph as f32);

    fill_rrect(rt, rc, 10.0, C_WHITE);
    unsafe { rt.PushAxisAlignedClip(&rc, windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); }

    let step = nice_step(x_span, 9.0);
    let y_step = if st.equal_aspect { step } else { nice_step(y_span, 6.0) };

    if st.show_grid {
        let bg = brush(rt, rgb(0xE6, 0xED, 0xF7));
        let mut x = (st.x_min / step).ceil() * step;
        while x <= st.x_max + step * 0.01 {
            let sx = to_x(x);
            unsafe { rt.DrawLine(pt_f(sx, rc.top), pt_f(sx, rc.bottom), &bg, 1.0, None); }
            x += step;
        }
        let mut y = (y_min / y_step).ceil() * y_step;
        while y <= y_max + y_step * 0.01 {
            let sy = to_y(y);
            unsafe { rt.DrawLine(pt_f(rc.left, sy), pt_f(rc.right, sy), &bg, 1.0, None); }
            y += y_step;
        }
    }

    // Axes
    let ba = brush(rt, rgb(0x8E, 0xA0, 0xBA));
    if y_min <= 0.0 && y_max >= 0.0 {
        let y0 = to_y(0.0);
        unsafe { rt.DrawLine(pt_f(rc.left, y0), pt_f(rc.right, y0), &ba, 1.5, None); }
    }
    if st.x_min <= 0.0 && st.x_max >= 0.0 {
        let x0 = to_x(0.0);
        unsafe { rt.DrawLine(pt_f(x0, rc.top), pt_f(x0, rc.bottom), &ba, 1.5, None); }
    }

    // Curve (2401 samples with smart asymptote discontinuity break!)
    let b_glow = brush(rt, rgba(53, 99, 233, 0.16));
    let b_line = brush(rt, C_ACCENT);
    let n = 2400usize;
    let jump_limit = y_span * 1.4;
    let mut prev: Option<(f32, f32, f64)> = None;
    for i in 0..=n {
        let x = st.x_min + x_span * (i as f64 / n as f64);
        let y = st.expr.eval(x);
        if y.is_finite() && (y - st.y_center).abs() < y_span * 6.0 {
            let sx = to_x(x);
            let sy = to_y(y);
            if let Some((px, py, py_val)) = prev {
                if (y - py_val).abs() < jump_limit {
                    unsafe {
                        rt.DrawLine(pt_f(px, py), pt_f(sx, sy), &b_glow, 6.0, &gfx.round_style);
                        rt.DrawLine(pt_f(px, py), pt_f(sx, sy), &b_line, 2.2, &gfx.round_style);
                    }
                }
            }
            prev = Some((sx, sy, y));
        } else {
            prev = None;
        }
    }

    // Hover crosshair & live readout
    if interactive {
        if let Some((mx, my)) = st.hover_pt {
            if pt_in_rect(mx, my, rc) {
                let hx = st.x_min + ((mx - rc.left) as f64 / pw) * x_span;
                let hy = st.expr.eval(hx);
                if hy.is_finite() {
                    let sy = to_y(hy);
                    let bc = brush(rt, C_VIOLET);
                    unsafe {
                        rt.DrawLine(pt_f(mx, rc.top), pt_f(mx, rc.bottom), &bc, 1.1, &gfx.dash_style);
                        if sy >= rc.top && sy <= rc.bottom {
                            rt.DrawLine(pt_f(rc.left, sy), pt_f(rc.right, sy), &bc, 1.1, &gfx.dash_style);
                            let ell = D2D1_ELLIPSE { point: pt_f(mx, sy), radiusX: 4.8, radiusY: 4.8 };
                            let bw = brush(rt, C_WHITE);
                            let ba2 = brush(rt, C_ACCENT);
                            rt.FillEllipse(&ell, &bw);
                            rt.DrawEllipse(&ell, &ba2, 2.2, None);
                        }
                    }
                    let tag = format!("x = {:.3},  y = {:.3}", hx, hy);
                    let trc = rect_f(rc.right - 210.0, rc.top + 8.0, 200.0, 24.0);
                    fill_rrect(rt, trc, 6.0, rgba(255, 255, 255, 0.90));
                    stroke_rrect(rt, trc, 6.0, C_BORDER, 1.0);
                    draw_text_in(gfx, rt, &tag, trc, FontKind::Code, 11.5, 600, C_ACCENT, 1, 1);
                }
            }
        }
    }

    unsafe { rt.PopAxisAlignedClip(); }
    stroke_rrect(rt, rc, 10.0, C_BORDER, 1.2);

    // Axis ticks outside plot box
    let mut x = (st.x_min / step).ceil() * step;
    while x <= st.x_max + step * 0.01 {
        let sx = to_x(x);
        if sx >= rc.left + 14.0 && sx <= rc.right - 14.0 {
            draw_text_in(gfx, rt, &fmt_tick(x), rect_f(sx - 28.0, rc.bottom + 3.0, 56.0, 18.0), FontKind::Ui, 10.5, 400, C_MUTED, 1, 0);
        }
        x += step;
    }
    let mut y = (y_min / y_step).ceil() * y_step;
    while y <= y_max + y_step * 0.01 {
        let sy = to_y(y);
        if sy >= rc.top + 8.0 && sy <= rc.bottom - 8.0 {
            draw_text_in(gfx, rt, &fmt_tick(y), rect_f(rc.left - 54.0, sy - 9.0, 48.0, 18.0), FontKind::Ui, 10.5, 400, C_MUTED, 2, 1);
        }
        y += y_step;
    }
}

fn paint_graph(st: &mut GraphState) {
    GRAPH_GFX.with(|cell| {
        let Some(ptr) = *cell.borrow() else { return };
        let gfx = unsafe { &*ptr };
        let (cw, ch, w, h, dpi) = client_size_dip(st.hwnd);
        unsafe {
            st.rt.SetDpi(dpi, dpi);
            let _ = st.rt.Resize(&D2D_SIZE_U { width: cw, height: ch });
            st.rt.BeginDraw();
            st.rt.Clear(Some(&C_BG));

            // Top Toolbar
            let labels = [
                if st.equal_aspect { "1:1 等比: 开" } else { "1:1 等比: 关" },
                if st.show_grid { "网格: 开" } else { "网格: 关" },
                "重置视野",
                "复制图像",
                "保存 PNG",
            ];
            let tones = [
                if st.equal_aspect { BtnTone::Sakura } else { BtnTone::Nav },
                if st.show_grid { BtnTone::Sakura } else { BtnTone::Nav },
                BtnTone::Blue,
                BtnTone::Accent,
                BtnTone::Blue,
            ];
            st.btn_rects.clear();
            let mut bx = 14.0f32;
            for (i, &lbl) in labels.iter().enumerate() {
                let bw = (gfx.measure_text(lbl, FontKind::Ui, 12.0, 500).0 + 22.0).max(74.0);
                let rc = rect_f(bx, 10.0, bw, 28.0);
                draw_glass_btn(gfx, &st.rt, rc, lbl, tones[i], st.hover_btn == Some(i), FontKind::Ui, 12.0, 7.0, None);
                st.btn_rects.push(rc);
                bx += bw + 7.0;
            }
            draw_text_in(gfx, &st.rt, &st.title, rect_f(bx + 8.0, 10.0, (w - bx - 22.0).max(40.0), 28.0), FontKind::Math, 14.0, 500, C_TEXT, 2, 1);

            st.plot_rc = D2D_RECT_F { left: 58.0, top: 48.0, right: (w - 18.0).max(120.0), bottom: (h - 46.0).max(120.0) };
            draw_plot_contents(gfx, &st.rt, st, st.plot_rc, true);

            // Footer
            let status_txt = if st.status.is_empty() { "滚轮以鼠标为中心缩放 · 左键拖动平移 · 悬停显示精确坐标" } else { &st.status };
            draw_text_in(gfx, &st.rt, status_txt, rect_f(16.0, h - 24.0, w - 70.0, 20.0), FontKind::Ui, 11.0, 400, C_MUTED, 0, 1);
            draw_text_in(gfx, &st.rt, "V1.2", rect_f(w - 56.0, h - 24.0, 42.0, 20.0), FontKind::Ui, 10.5, 400, C_SUBTLE, 2, 1);

            let _ = st.rt.EndDraw(None, None);
        }
    });
}

fn export_graph_png(st: &GraphState) -> Option<(u32, u32, Vec<u8>, Vec<u8>)> {
    GRAPH_GFX.with(|cell| {
        let ptr = (*cell.borrow())?;
        let gfx = unsafe { &*ptr };
        gfx.render_offscreen_png(960, 620, |rt| {
            unsafe { rt.Clear(Some(&C_WHITE)); }
            draw_plot_contents(gfx, rt, st, D2D_RECT_F { left: 66.0, top: 26.0, right: 936.0, bottom: 582.0 }, false);
        })
    })
}

unsafe extern "system" fn graph_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut GraphState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_PAINT => {
            let mut ps = Default::default();
            let _ = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            paint_graph(st);
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lp_to_dip(hwnd, lp);
            if st.dragging {
                let dx = (x - st.drag_last.0) as f64;
                let dy = (y - st.drag_last.1) as f64;
                st.drag_last = (x, y);
                let pw = (st.plot_rc.right - st.plot_rc.left).max(10.0) as f64;
                let ph = (st.plot_rc.bottom - st.plot_rc.top).max(10.0) as f64;
                let x_span = st.x_max - st.x_min;
                let y_span = if st.equal_aspect { x_span * (ph / pw) } else { x_span * 0.72 };
                let shift_x = -dx / pw * x_span;
                st.x_min += shift_x;
                st.x_max += shift_x;
                st.y_center += dy / ph * y_span;
                let _ = InvalidateRect(hwnd, None, false);
            } else {
                st.hover_pt = Some((x, y));
                st.hover_btn = st.btn_rects.iter().position(|r| pt_in_rect(x, y, *r));
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lp_to_dip(hwnd, lp);
            if let Some(bi) = st.btn_rects.iter().position(|r| pt_in_rect(x, y, *r)) {
                match bi {
                    0 => { st.equal_aspect = !st.equal_aspect; }
                    1 => { st.show_grid = !st.show_grid; }
                    2 => { st.x_min = -10.0; st.x_max = 10.0; st.y_center = 0.0; }
                    3 => {
                        if let Some((w, h, rgba, png)) = export_graph_png(st) {
                            if set_clipboard_image(w, h, &rgba, (255, 255, 255), &png) {
                                st.status = "图像已复制，可直接 Ctrl+V 粘贴到任意支持图片的软件".into();
                            }
                        }
                    }
                    4 => {
                        if let Some(path) = save_png_dialog(hwnd, "graph.png") {
                            if let Some((_, _, _, png)) = export_graph_png(st) {
                                if std::fs::write(&path, png).is_ok() {
                                    st.status = format!("已保存图像到 {path}");
                                }
                            }
                        }
                    }
                    _ => {}
                }
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if pt_in_rect(x, y, st.plot_rc) {
                st.dragging = true;
                st.drag_last = (x, y);
                SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if st.dragging {
                st.dragging = false;
                let _ = ReleaseCapture();
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16;
            let factor = if delta > 0 { 0.82 } else { 1.22 };
            let pw = (st.plot_rc.right - st.plot_rc.left).max(10.0) as f64;
            let x_span = st.x_max - st.x_min;
            let frac = st.hover_pt.map(|(mx, _)| ((mx - st.plot_rc.left) as f64 / pw).clamp(0.0, 1.0)).unwrap_or(0.5);
            let anchor = st.x_min + frac * x_span;
            let new_span = (x_span * factor).clamp(1e-4, 1e6);
            st.x_min = anchor - frac * new_span;
            st.x_max = st.x_min + new_span;
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn open_graph_window(gfx: &Gfx, title: &str, expr: Expr, topmost: bool) -> HWND {
    GRAPH_GFX.with(|c| *c.borrow_mut() = Some(gfx as *const Gfx));
    let cls = to_wide("FormulaDashRSGraph");
    let hinst = unsafe { GetModuleHandleW(None).unwrap() };
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(graph_wnd_proc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
    let wtitle = to_wide(&format!("FormulaDash · 函数图像  {title}"));
    let dpi = system_dpi();
    let gw = dip_to_px(820.0, dpi);
    let gh = dip_to_px(560.0, dpi);
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(), PCWSTR(cls.as_ptr()), PCWSTR(wtitle.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            140, 90, gw, gh, None, None, hinst, None,
        ).expect("CreateWindowExW graph")
    };
    let (cw, ch) = client_size(hwnd);
    let rt = gfx.create_hwnd_rt(hwnd, cw, ch);
    let boxed = Box::new(GraphState {
        hwnd, rt, title: title.to_string(), expr,
        x_min: -10.0, x_max: 10.0, y_center: 0.0,
        equal_aspect: true, show_grid: true, dragging: false, drag_last: (0.0, 0.0),
        hover_pt: None, hover_btn: None, status: String::new(),
        btn_rects: Vec::new(), plot_rc: D2D_RECT_F::default(),
    });
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(boxed) as isize);
    }
    apply_window_icon(hwnd);
    tint_caption(hwnd, 0xEBF0FA, 0x1E293B);
    set_topmost(hwnd, topmost);
    force_foreground(hwnd);
    hwnd
}
