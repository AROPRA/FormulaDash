// Native Direct2D Borderless Main Panel (Zero-Focus Paste + Google Font + Cat Logo + Search + Pill Tabs + Floating Orb)
use std::cell::RefCell;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1HwndRenderTarget, ID2D1RenderTarget, D2D1_ELLIPSE};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetSystemMetrics,
    GetWindowLongPtrW, GetWindowRect, KillTimer, LoadCursorW, PostQuitMessage,
    RegisterClassW, SetTimer, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWLP_USERDATA, IDC_ARROW, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WM_CHAR, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SIZE, WM_TIMER,
    WNDCLASSW, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE,
};

use crate::ast::*;
use crate::d2d::*;
use crate::math_layout::*;
use crate::symbols::*;
use crate::ui_editor::*;
use crate::ui_orb::*;
use crate::win32_ops::*;

const TIMER_POLL: usize = 20;

struct MainState {
    hwnd: HWND,
    rt: ID2D1HwndRenderTarget,
    logo: Option<ID2D1Bitmap>,
    cats: Vec<Category>,
    data: UserData,
    tab_idx: usize, // 0=收藏, 1..=cats.len(), last=自定义
    search: String,
    typing: bool,
    scroll: f32,
    hover_pt: (f32, f32),
    dragging: bool,
    drag_off: (i32, i32),
    last_target: HWND,
    last_title: String,
    hot_down: bool,
    status: String,
    status_col: windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F,
    editor_hwnd: HWND,
    orb: Option<FloatingOrb>,

    // Hitboxes
    title_rc: D2D_RECT_F,
    search_rc: D2D_RECT_F,
    grid_rc: D2D_RECT_F,
    title_btns: Vec<(D2D_RECT_F, String, String, BtnTone)>,
    tab_rects: Vec<(D2D_RECT_F, usize)>,
    cell_rects: Vec<(D2D_RECT_F, SymbolItem)>,
}

thread_local! {
    static MAIN_GFX: RefCell<Option<*const Gfx>> = const { RefCell::new(None) };
    static MAIN_STATE_PTR: RefCell<*mut MainState> = const { RefCell::new(std::ptr::null_mut()) };
}

enum VisualTemplate {
    Ast(Container, &'static str),
    NthRoot(&'static str),
    Accent(&'static str, &'static str, &'static str), // (base, kind: vec/hat/bar/dot/bf/rm, tag)
}

fn match_visual_template(text: &str) -> Option<VisualTemplate> {
    let n = |nd: Node| vec![Elem::Text(String::new()), Elem::Node(Box::new(nd)), Elem::Text(String::new())];
    match text {
        r"\frac{}{}" => Some(VisualTemplate::Ast(
            n(Node::Frac { num: text_cont("a"), den: text_cont("b") }),
            "分数",
        )),
        r"\sqrt{}" => Some(VisualTemplate::Ast(
            n(Node::Sqrt { body: text_cont("x") }),
            "根号",
        )),
        r"\sqrt[{}]{}" => Some(VisualTemplate::NthRoot("n次根")),
        "^{}" => Some(VisualTemplate::Ast(
            n(Node::Sup { base: text_cont("x"), sup: text_cont("n") }),
            "上标",
        )),
        "_{}" => Some(VisualTemplate::Ast(
            n(Node::Sub { base: text_cont("x"), sub: text_cont("n") }),
            "下标",
        )),
        "_{}^{}" => Some(VisualTemplate::Ast(
            n(Node::SupSub { base: text_cont("x"), sub: text_cont("i"), sup: text_cont("n") }),
            "上下标",
        )),
        r"\sum_{}^{}" => Some(VisualTemplate::Ast(
            n(Node::BigOp { kind: BigOpKind::Sum, lo: text_cont("i=1"), hi: text_cont("n"), body: text_cont("aᵢ") }),
            "求和",
        )),
        r"\prod_{}^{}" => Some(VisualTemplate::Ast(
            n(Node::BigOp { kind: BigOpKind::Prod, lo: text_cont("i=1"), hi: text_cont("n"), body: text_cont("aᵢ") }),
            "求积",
        )),
        r"\int_{}^{}" => Some(VisualTemplate::Ast(
            n(Node::BigOp { kind: BigOpKind::Int, lo: text_cont("a"), hi: text_cont("b"), body: text_cont("f(x)") }),
            "定积分",
        )),
        r"\lim_{}{}" => Some(VisualTemplate::Ast(
            n(Node::Lim { sub: text_cont("x→0"), body: text_cont("f(x)") }),
            "极限",
        )),
        r"\mathbf{}" => Some(VisualTemplate::Accent("x", "bf", "粗体")),
        r"\mathrm{}" => Some(VisualTemplate::Accent("d", "rm", "正体")),
        r"\vec{}" => Some(VisualTemplate::Accent("a", "vec", "向量")),
        r"\hat{}" => Some(VisualTemplate::Accent("x", "hat", "帽子")),
        r"\bar{}" => Some(VisualTemplate::Accent("x", "bar", "平均")),
        r"\dot{}" => Some(VisualTemplate::Accent("x", "dot", "导数点")),
        r"\log_{}" => Some(VisualTemplate::Ast(
            n(Node::Sub { base: text_cont("log"), sub: text_cont("a") }),
            "对数",
        )),
        r"\begin{bmatrix}a&b\\c&d\end{bmatrix}" => Some(VisualTemplate::Ast(
            n(Node::Matrix {
                rows: 2,
                cols: 2,
                env: MatrixEnv::BMatrix,
                cells: vec![text_cont("a"), text_cont("b"), text_cont("c"), text_cont("d")],
            }),
            "矩阵",
        )),
        r"\begin{cases}x,&x>0\\0,&\text{else}\end{cases}" => Some(VisualTemplate::Ast(
            n(Node::Cases {
                rows: vec![text_cont("x, x>0"), text_cont("0, else")],
            }),
            "分段",
        )),
        // 常用组合里带 LaTeX 语法的也顺手渲染成美观公式
        "e^{iπ}" => Some(VisualTemplate::Ast(
            n(Node::Sup { base: text_cont("e"), sup: text_cont("iπ") }),
            "",
        )),
        "∑_{i=1}^{n}" => Some(VisualTemplate::Ast(
            n(Node::BigOp { kind: BigOpKind::Sum, lo: text_cont("i=1"), hi: text_cont("n"), body: empty_cont() }),
            "",
        )),
        "∫_0^∞" => Some(VisualTemplate::Ast(
            n(Node::BigOp { kind: BigOpKind::Int, lo: text_cont("0"), hi: text_cont("∞"), body: empty_cont() }),
            "",
        )),
        "lim_{x→0}" => Some(VisualTemplate::Ast(
            n(Node::Lim { sub: text_cont("x→0"), body: empty_cont() }),
            "",
        )),
        _ => None,
    }
}

fn draw_visual_template_btn(
    gfx: &Gfx,
    rt: &ID2D1RenderTarget,
    rc: D2D_RECT_F,
    vt: &VisualTemplate,
    hover: bool,
    show_tag: bool,
) {
    draw_glass_card_bg(rt, rc, BtnTone::Blue, hover, 8.0);
    let clip = D2D_RECT_F {
        left: rc.left + 2.0,
        top: rc.top + 2.0,
        right: (rc.right - 2.0).max(rc.left + 2.0),
        bottom: (rc.bottom - 2.0).max(rc.top + 2.0),
    };
    unsafe {
        rt.PushAxisAlignedClip(&clip, windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    }

    let tag = match vt {
        VisualTemplate::Ast(_, t) | VisualTemplate::NthRoot(t) | VisualTemplate::Accent(_, _, t) => *t,
    };
    let has_tag = show_tag && !tag.is_empty();
    let tag_w = if has_tag { 42.0 } else { 0.0 };
    let math_rc = D2D_RECT_F {
        left: rc.left + 6.0,
        top: rc.top + 3.0,
        right: (rc.right - tag_w - 4.0).max(rc.left + 12.0),
        bottom: (rc.bottom - 3.0).max(rc.top + 12.0),
    };
    let mw = (math_rc.right - math_rc.left).max(12.0);
    let mh = (math_rc.bottom - math_rc.top).max(12.0);
    let mcx = (math_rc.left + math_rc.right) * 0.5;
    let mcy = (math_rc.top + math_rc.bottom) * 0.5;

    match vt {
        VisualTemplate::Ast(cont, _) => {
            let ctx = LayoutCtx { gfx, cur: None, sel: None, show_placeholders: false };
            let mut sz = if has_tag { 16.0 } else { 13.5 };
            let mut lay = ctx.layout(cont, sz);
            let lh = (lay.asc + lay.desc).max(1.0);
            let scale_w = (mw - 4.0) / lay.w.max(1.0);
            let scale_h = (mh - 4.0) / lh;
            let k = scale_w.min(scale_h).min(1.0);
            if k < 0.96 {
                sz = (sz * k).max(8.0);
                lay = ctx.layout(cont, sz);
            }
            let ox = mcx - lay.w * 0.5;
            let oy = mcy - (lay.asc + lay.desc) * 0.5;
            paint_layout(gfx, rt, &lay, ox, oy, C_TEXT);
        }
        VisualTemplate::NthRoot(_) => {
            let ctx = LayoutCtx { gfx, cur: None, sel: None, show_placeholders: false };
            let cont = vec![Elem::Text(String::new()), Elem::Node(Box::new(Node::Sqrt { body: text_cont("x") })), Elem::Text(String::new())];
            let lay = ctx.layout(&cont, 16.5);
            let ox = mcx - lay.w * 0.5 + 3.0;
            let oy = mcy - (lay.asc + lay.desc) * 0.5 + 1.0;
            paint_layout(gfx, rt, &lay, ox, oy, C_TEXT);
            draw_text_in(gfx, rt, "n", rect_f(ox - 5.0, oy - 3.0, 12.0, 12.0), FontKind::MathIt, 10.5, 400, C_ACCENT, 1, 1);
        }
        VisualTemplate::Accent(base, kind, _) => {
            let b_ink = brush(rt, C_TEXT);
            let b_acc = brush(rt, C_ACCENT);
            match *kind {
                "bf" => {
                    draw_text_in(gfx, rt, base, math_rc, FontKind::Math, 19.0, 700, C_TEXT, 1, 1);
                }
                "rm" => {
                    draw_text_in(gfx, rt, base, math_rc, FontKind::Math, 19.0, 400, C_TEXT, 1, 1);
                }
                _ => {
                    let base_rc = D2D_RECT_F { top: math_rc.top + 5.0, ..math_rc };
                    draw_text_in(gfx, rt, base, base_rc, FontKind::MathIt, 18.5, 400, C_TEXT, 1, 1);
                    let ay = mcy - 7.2;
                    unsafe {
                        match *kind {
                            "vec" => {
                                rt.DrawLine(pt_f(mcx - 7.0, ay), pt_f(mcx + 7.0, ay), &b_acc, 1.5, &gfx.round_style);
                                rt.DrawLine(pt_f(mcx + 3.5, ay - 3.0), pt_f(mcx + 7.2, ay), &b_acc, 1.5, &gfx.round_style);
                                rt.DrawLine(pt_f(mcx + 3.5, ay + 3.0), pt_f(mcx + 7.2, ay), &b_acc, 1.5, &gfx.round_style);
                            }
                            "hat" => {
                                rt.DrawLine(pt_f(mcx - 5.5, ay + 2.0), pt_f(mcx, ay - 3.0), &b_acc, 1.5, &gfx.round_style);
                                rt.DrawLine(pt_f(mcx, ay - 3.0), pt_f(mcx + 5.5, ay + 2.0), &b_acc, 1.5, &gfx.round_style);
                            }
                            "bar" => {
                                rt.DrawLine(pt_f(mcx - 6.5, ay), pt_f(mcx + 6.5, ay), &b_acc, 1.6, &gfx.round_style);
                            }
                            "dot" => {
                                rt.FillEllipse(&D2D1_ELLIPSE { point: pt_f(mcx, ay), radiusX: 1.9, radiusY: 1.9 }, &b_ink);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    if has_tag {
        // Subtle vertical divider + muted Google Font label
        let b_sep = brush(rt, rgba(148, 163, 184, 0.28));
        unsafe {
            rt.DrawLine(pt_f(rc.right - tag_w - 2.0, rc.top + 11.0), pt_f(rc.right - tag_w - 2.0, rc.bottom - 11.0), &b_sep, 1.0, None);
        }
        draw_text_in(
            gfx, rt, tag,
            D2D_RECT_F { left: rc.right - tag_w, top: rc.top, right: rc.right - 6.0, bottom: rc.bottom },
            FontKind::Ui, 10.5, 500, C_MUTED, 1, 1,
        );
    }

    unsafe {
        rt.PopAxisAlignedClip();
    }
}

fn script_av(t: &str) -> Option<u8> {
    let mut it = t.chars();
    let ch = it.next()?;
    if it.next().is_some() { return None; }
    let cp = ch as u32;
    if (0x2080..=0x209C).contains(&cp) || (0x1D62..=0x1D6A).contains(&cp) || cp == 0x2C7C { return Some(2); }
    if (0x2070..=0x207F).contains(&cp) || matches!(cp, 0xB2 | 0xB3 | 0xB9)
        || (0x02B0..=0x02FF).contains(&cp) || (0x1D2C..=0x1D6A).contains(&cp) || (0x1D9B..=0x1DBF).contains(&cp)
    {
        return Some(0);
    }
    None
}

impl MainState {
    fn tab_names(&self) -> Vec<&'static str> {
        let mut v = vec!["收藏"];
        for c in &self.cats { v.push(c.name); }
        v
    }

    fn current_items(&self) -> Vec<SymbolItem> {
        let q = self.search.trim().to_ascii_lowercase();
        if !q.is_empty() {
            let mut out = Vec::new();
            for c in &self.cats {
                for it in &c.items {
                    if it.text.to_ascii_lowercase().contains(&q) || it.label.to_ascii_lowercase().contains(&q) {
                        out.push(it.clone());
                    }
                }
            }
            return out;
        }
        if self.tab_idx == 0 {
            let mut out = Vec::new();
            for fav in &self.data.favorites {
                let found = self.cats.iter().flat_map(|c| c.items.iter()).find(|it| &it.text == fav);
                if let Some(it) = found {
                    out.push(it.clone());
                } else {
                    out.push(SymbolItem { text: fav.clone(), label: "收藏".into(), back: 0 });
                }
            }
            out
        } else {
            self.cats.get(self.tab_idx - 1).map(|c| c.items.clone()).unwrap_or_default()
        }
    }

    fn apply_topmost(&mut self) {
        let on = self.data.topmost;
        set_noactivate(self.hwnd, on && !self.typing, true);
        set_topmost(self.hwnd, on);
        if !on {
            force_foreground(self.hwnd);
        }
        if let Some(ref orb) = self.orb {
            orb.set_topmost(on);
        }
        if is_valid_window(self.editor_hwnd) {
            editor_apply_topmost(self.editor_hwnd, on);
        }
    }

    fn enter_typing(&mut self) {
        if self.typing { return; }
        self.typing = true;
        set_noactivate(self.hwnd, false, true);
        force_foreground(self.hwnd);
        self.status = "输入关键字搜索，回车或 Esc 返回零抢焦模式".into();
        self.status_col = C_ACCENT;
    }

    fn leave_typing(&mut self) {
        if !self.typing { return; }
        self.typing = false;
        set_noactivate(self.hwnd, self.data.topmost, true);
        if self.data.topmost && is_valid_window(self.last_target) {
            force_foreground(self.last_target);
        }
        self.status = "左键一键输入 · 右键收藏/取消收藏 · Ctrl+Alt+K 唤起".into();
        self.status_col = C_MUTED;
    }

    fn save_pos(&mut self) {
        if is_iconic(self.hwnd) { return; }
        let mut wr = RECT::default();
        unsafe { let _ = GetWindowRect(self.hwnd, &mut wr); }
        if wr.left > -10000 && wr.top > -10000 {
            self.data.pos = Some((wr.left, wr.top));
            self.data.save();
        }
    }

    fn collapse_to_orb(&mut self) {
        self.search.clear();
        self.typing = false;
        self.save_pos();
        let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let mut wr = RECT::default();
        unsafe { let _ = GetWindowRect(self.hwnd, &mut wr); }
        let (ox, oy) = self.data.orb_pos.unwrap_or_else(|| {
            let x = if wr.right - 38 < sw / 2 { 6 } else { sw - 76 - 6 };
            (x, wr.top.clamp(20, (sh - 130).max(20)))
        });
        unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); }
        MAIN_GFX.with(|cell| {
            if let Some(g) = *cell.borrow() {
                let gfx = unsafe { &*g };
                let orb = FloatingOrb::create(gfx, ox, oy, self.data.topmost, |act| {
                    MAIN_STATE_PTR.with(|p| {
                        let ptr = *p.borrow();
                        if ptr.is_null() { return; }
                        let st = unsafe { &mut *ptr };
                        match act {
                            OrbAction::Expand => st.expand_from_orb(),
                            OrbAction::OpenEditor => { st.expand_from_orb(); st.open_editor(); }
                            OrbAction::Quit => st.quit(),
                            OrbAction::SavePos(x, y) => { st.data.orb_pos = Some((x, y)); st.data.save(); }
                        }
                    });
                });
                self.orb = Some(orb);
            }
        });
        if is_valid_window(self.last_target) {
            force_foreground(self.last_target);
        }
    }

    fn expand_from_orb(&mut self) {
        if let Some(orb) = self.orb.take() {
            let (ox, oy, osz) = orb.pos();
            self.data.orb_pos = Some((ox, oy));
            self.data.save();
            orb.close();
            let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
            let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
            let mut wr = RECT::default();
            unsafe { let _ = GetWindowRect(self.hwnd, &mut wr); }
            let ww = (wr.right - wr.left).max(460);
            let wh = (wr.bottom - wr.top).max(380);
            let nx = if ox < sw / 2 { ox } else { ox + osz - ww }.clamp(8, (sw - ww - 8).max(8));
            let ny = oy.clamp(12, (sh - wh - 48).max(12));
            unsafe {
                let _ = SetWindowPos(self.hwnd, HWND::default(), nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.apply_topmost();
            round_corners(self.hwnd);
            let _ = unsafe { InvalidateRect(self.hwnd, None, false) };
            if self.data.topmost && is_valid_window(self.last_target) {
                force_foreground(self.last_target);
            }
        }
    }

    fn open_editor(&mut self) {
        if is_valid_window(self.editor_hwnd) {
            force_foreground(self.editor_hwnd);
            return;
        }
        MAIN_GFX.with(|cell| {
            if let Some(g) = *cell.borrow() {
                let gfx = unsafe { &*g };
                let top = self.data.topmost;
                let si = self.data.shift_insert;
                self.editor_hwnd = open_editor_window(gfx, top, si, || {
                    MAIN_STATE_PTR.with(|p| {
                        let ptr = *p.borrow();
                        if ptr.is_null() { (HWND::default(), String::new()) }
                        else {
                            let st = unsafe { &*ptr };
                            (st.last_target, st.last_title.clone())
                        }
                    })
                });
            }
        });
    }

    fn paste_symbol(&mut self, item: &SymbolItem) {
        if !set_clipboard_text(&item.text) {
            self.status = "剪贴板被占用，请重试".into();
            self.status_col = C_WARN;
            return;
        }
        if !self.data.auto_paste {
            self.status = format!("已复制：{}", item.text);
            self.status_col = C_GREEN;
            return;
        }
        if self.typing {
            self.leave_typing();
        }
        if !is_valid_window(self.last_target) {
            self.status = format!("已复制：{}（请先点目标输入框）", item.text);
            self.status_col = C_WARN;
            return;
        }
        if unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() } != self.last_target {
            force_foreground(self.last_target);
            std::thread::sleep(std::time::Duration::from_millis(90));
        }
        send_paste(self.data.shift_insert);
        if item.back > 0 {
            send_left(item.back);
        }
        let short: String = self.last_title.chars().take(22).collect();
        self.status = format!("已粘贴到「{short}」：{}", item.text);
        self.status_col = C_GREEN;
    }

    fn quit(&mut self) {
        if let Some(orb) = self.orb.take() {
            orb.close();
        }
        self.save_pos();
        if is_valid_window(self.editor_hwnd) {
            unsafe { let _ = DestroyWindow(self.editor_hwnd); }
        }
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_POLL);
            let _ = DestroyWindow(self.hwnd);
            PostQuitMessage(0);
        }
    }
}

fn paint_main(st: &mut MainState) {
    MAIN_GFX.with(|cell| {
        let Some(ptr) = *cell.borrow() else { return };
        let gfx = unsafe { &*ptr };
        let (cw, ch, w, h, dpi) = client_size_dip(st.hwnd);
        st.title_btns.clear();
        st.tab_rects.clear();
        st.cell_rects.clear();

        unsafe {
            st.rt.SetDpi(dpi, dpi);
            let _ = st.rt.Resize(&D2D_SIZE_U { width: cw, height: ch });
            st.rt.BeginDraw();
            st.rt.Clear(Some(&C_BG));

            // 1. Titlebar (with 猫猫探头2 rounded logo on top-left, NO version in top-left!)
            st.title_rc = rect_f(0.0, 0.0, w, 40.0);
            let b_tb = brush(&st.rt, C_TITLE_BG);
            st.rt.FillRectangle(&st.title_rc, &b_tb);
            if let Some(ref bmp) = st.logo {
                draw_bitmap(&st.rt, bmp, rect_f(6.0, 3.0, 34.0, 34.0));
            }
            draw_text_in(gfx, &st.rt, "FormulaDash", rect_f(44.0, 0.0, 120.0, 40.0), FontKind::Ui, 14.0, 700, C_TEXT, 0, 1);

            let top_lbl = if st.data.topmost { "取消置顶" } else { "置顶" };
            let mode_lbl = if st.data.auto_paste { "自动粘贴" } else { "仅复制" };
            let tbtns = [
                ("×", "quit", BtnTone::Nav, 26.0),
                ("—", "min", BtnTone::Nav, 26.0),
                ("收起", "orb", BtnTone::Nav, 42.0),
                (mode_lbl, "mode", BtnTone::Nav, 62.0),
                (top_lbl, "top", BtnTone::Nav, 62.0),
                ("✦ 编辑区", "editor", BtnTone::Accent, 72.0),
            ];
            let mut rx = w - 8.0;
            for &(lbl, act, tone, bw) in &tbtns {
                rx -= bw;
                let rc = rect_f(rx, 7.0, bw, 26.0);
                let hov = pt_in_rect(st.hover_pt.0, st.hover_pt.1, rc);
                draw_glass_btn(gfx, &st.rt, rc, lbl, tone, hov, FontKind::Ui, 11.5, 7.0, None);
                st.title_btns.push((rc, act.into(), lbl.into(), tone));
                rx -= 4.0;
            }
            let b_div = brush(&st.rt, C_BORDER);
            st.rt.DrawLine(pt_f(0.0, 40.0), pt_f(w, 40.0), &b_div, 1.0, None);

            // 2. Search Bar
            st.search_rc = rect_f(10.0, 48.0, w - 20.0, 30.0);
            fill_rrect(&st.rt, st.search_rc, 8.0, C_PANEL);
            stroke_rrect(&st.rt, st.search_rc, 8.0, if st.typing { C_ACCENT } else { C_BORDER }, if st.typing { 1.4 } else { 1.0 });
            draw_text_in(gfx, &st.rt, "⌕", rect_f(16.0, 48.0, 22.0, 30.0), FontKind::Ui, 14.0, 400, C_MUTED, 1, 1);
            if st.search.is_empty() {
                draw_text_in(gfx, &st.rt, "搜索符号或模板：积分 / alpha / 物理 / 电气 …", rect_f(38.0, 48.0, w - 58.0, 30.0), FontKind::Ui, 11.5, 400, C_SUBTLE, 0, 1);
            } else {
                let show = if st.typing { format!("{}|", st.search) } else { st.search.clone() };
                draw_text_in(gfx, &st.rt, &show, rect_f(38.0, 48.0, w - 58.0, 30.0), FontKind::Ui, 12.0, 400, C_TEXT, 0, 1);
            }

            // 3. Pill Tabs (perfectly aligned 2×5 equal-width pill grid, edge-to-edge!)
            let names = st.tab_names();
            let tab_cols = 5usize;
            let tab_gap = 5.0f32;
            let tab_h = 25.0f32;
            let tab_w = (w - 20.0 - tab_gap * (tab_cols as f32 - 1.0)) / tab_cols as f32;
            let tab_y0 = 84.0f32;
            let tab_rows = (names.len() + tab_cols - 1) / tab_cols;
            for (i, &nm) in names.iter().enumerate() {
                let tr = i / tab_cols;
                let tc = i % tab_cols;
                let tx = 10.0 + tc as f32 * (tab_w + tab_gap);
                let ty = tab_y0 + tr as f32 * (tab_h + tab_gap);
                let trc = rect_f(tx, ty, tab_w, tab_h);
                let active = st.search.is_empty() && i == st.tab_idx;
                let hov = pt_in_rect(st.hover_pt.0, st.hover_pt.1, trc);
                let bg = if active {
                    C_PANEL
                } else if hov {
                    rgb(0xE1, 0xEA, 0xFA)
                } else {
                    C_TITLE_BG
                };
                fill_rrect(&st.rt, trc, 7.0, bg);
                if active {
                    stroke_rrect(&st.rt, trc, 7.0, C_ACCENT, 1.2);
                } else if hov {
                    stroke_rrect(&st.rt, trc, 7.0, C_BORDER, 1.0);
                }
                draw_text_in(
                    gfx, &st.rt, nm, trc, FontKind::Ui, 11.5,
                    if active { 600 } else { 400 },
                    if active { C_ACCENT } else { C_MUTED },
                    1, 1,
                );
                st.tab_rects.push((trc, i));
            }

            // 4. Scrollable Symbol / Visual Template Grid
            let gy = tab_y0 + tab_rows as f32 * (tab_h + tab_gap) + 3.0;
            let gh = (h - gy - 30.0).max(80.0);
            st.grid_rc = rect_f(10.0, gy, w - 20.0, gh);
            let items = st.current_items();
            let is_tpl_tab = st.tab_idx == st.cats.len() && st.search.is_empty();
            let cols = if is_tpl_tab { 3usize } else { 7usize };
            let gap = 5.0f32;
            let cw_btn = (w - 20.0 - gap * (cols as f32 - 1.0)) / cols as f32;
            let ch_btn = if is_tpl_tab { 52.0f32 } else { 36.0f32 };
            let total_rows = (items.len() + cols - 1) / cols;
            let total_h = total_rows as f32 * (ch_btn + gap);
            st.scroll = st.scroll.clamp(0.0, (total_h - gh).max(0.0));

            st.rt.PushAxisAlignedClip(&st.grid_rc, windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            for (idx, it) in items.iter().enumerate() {
                let r = idx / cols;
                let c = idx % cols;
                let bx = 10.0 + c as f32 * (cw_btn + gap);
                let by = gy + r as f32 * (ch_btn + gap) - st.scroll;
                if by + ch_btn < gy || by > gy + gh { continue; }
                let rc = rect_f(bx, by, cw_btn, ch_btn);
                let hov = pt_in_rect(st.hover_pt.0, st.hover_pt.1, rc) && pt_in_rect(st.hover_pt.0, st.hover_pt.1, st.grid_rc);
                if let Some(vt) = match_visual_template(&it.text) {
                    draw_visual_template_btn(gfx, &st.rt, rc, &vt, hov, is_tpl_tab);
                } else {
                    let av = script_av(&it.text);
                    let cnt = it.text.chars().count();
                    let fk = if cnt > 5 { FontKind::Code } else { FontKind::Math };
                    let fsz = if av.is_some() { 19.0 } else if cnt > 8 { 10.0 } else if cnt > 3 { 12.0 } else { 16.5 };
                    draw_glass_btn(gfx, &st.rt, rc, &it.text, BtnTone::Blue, hov, fk, fsz, 8.0, av);
                }
                st.cell_rects.push((rc, it.clone()));
            }
            st.rt.PopAxisAlignedClip();

            // 5. Footer Status + V1.2 (ONLY V1.2 on bottom-right, zero author text!)
            let fy = h - 26.0;
            st.rt.DrawLine(pt_f(10.0, fy - 2.0), pt_f(w - 10.0, fy - 2.0), &b_div, 1.0, None);
            draw_text_in(gfx, &st.rt, &st.status, rect_f(10.0, fy, w - 62.0, 22.0), FontKind::Ui, 10.5, 400, st.status_col, 0, 1);
            draw_text_in(gfx, &st.rt, "V1.2", rect_f(w - 52.0, fy, 42.0, 22.0), FontKind::Ui, 10.5, 400, C_SUBTLE, 2, 1);

            // Outer 1px border
            let b_out = brush(&st.rt, C_BORDER);
            st.rt.DrawRectangle(&rect_f(0.5, 0.5, w - 1.0, h - 1.0), &b_out, 1.0, None);

            let _ = st.rt.EndDraw(None, None);
        }
    });
}

unsafe extern "system" fn main_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut MainState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_PAINT => {
            let mut ps = Default::default();
            let _ = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            paint_main(st);
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            if wp.0 == TIMER_POLL {
                if let Some((fg, title)) = foreground_other_window() {
                    st.last_target = fg;
                    st.last_title = title;
                }
                let hk = is_hotkey_ctrl_alt_k();
                if hk && !st.hot_down {
                    if st.orb.is_some() {
                        st.expand_from_orb();
                    } else if is_iconic(hwnd) {
                        restore_window(hwnd);
                        st.apply_topmost();
                        st.enter_typing();
                    } else {
                        st.save_pos();
                        minimize_window(hwnd);
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                }
                st.hot_down = hk;
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lp_to_dip(hwnd, lp);
            if st.dragging {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let _ = SetWindowPos(hwnd, HWND::default(), pt.x - st.drag_off.0, pt.y - st.drag_off.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            } else {
                st.hover_pt = (x, y);
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16;
            st.scroll = (st.scroll + if delta > 0 { -38.0 } else { 38.0 }).max(0.0);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lp_to_dip(hwnd, lp);

            if let Some((_, act, _, _)) = st.title_btns.iter().find(|(rc, _, _, _)| pt_in_rect(x, y, *rc)).cloned() {
                match act.as_str() {
                    "quit" => { st.quit(); return LRESULT(0); }
                    "min" => {
                        st.leave_typing();
                        st.save_pos();
                        minimize_window(hwnd);
                        if is_valid_window(st.last_target) { force_foreground(st.last_target); }
                    }
                    "orb" => { st.collapse_to_orb(); return LRESULT(0); }
                    "mode" => {
                        st.data.auto_paste = !st.data.auto_paste;
                        st.data.save();
                        st.status = if st.data.auto_paste { "点击符号自动粘贴到当前窗口".into() } else { "仅复制到剪贴板，需手动 Ctrl+V".into() };
                        st.status_col = C_ACCENT;
                    }
                    "top" => {
                        st.data.topmost = !st.data.topmost;
                        st.apply_topmost();
                        st.status = if st.data.topmost { "已开启全程置顶".into() } else { "已取消置顶（遵循原生窗口堆叠）".into() };
                        st.status_col = C_ACCENT;
                    }
                    "editor" => st.open_editor(),
                    _ => {}
                }
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }

            if pt_in_rect(x, y, st.title_rc) {
                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                let mut wr = RECT::default();
                let _ = GetWindowRect(hwnd, &mut wr);
                st.dragging = true;
                st.drag_off = (pt.x - wr.left, pt.y - wr.top);
                SetCapture(hwnd);
                return LRESULT(0);
            }

            if pt_in_rect(x, y, st.search_rc) {
                st.enter_typing();
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }

            if let Some(&(_, ti)) = st.tab_rects.iter().find(|(rc, _)| pt_in_rect(x, y, *rc)) {
                st.tab_idx = ti;
                st.search.clear();
                st.scroll = 0.0;
                st.leave_typing();
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }

            if let Some((_, it)) = st.cell_rects.iter().find(|(rc, _)| pt_in_rect(x, y, *rc)).cloned() {
                st.paste_symbol(&it);
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if st.dragging {
                st.dragging = false;
                let _ = ReleaseCapture();
                st.save_pos();
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (x, y) = lp_to_dip(hwnd, lp);
            if let Some((_, it)) = st.cell_rects.iter().find(|(rc, _)| pt_in_rect(x, y, *rc)).cloned() {
                if let Some(pos) = st.data.favorites.iter().position(|f| f == &it.text) {
                    st.data.favorites.remove(pos);
                    st.status = format!("已取消收藏：{}", it.text);
                } else {
                    st.data.favorites.push(it.text.clone());
                    st.status = format!("已加入收藏：{}", it.text);
                }
                st.status_col = C_ACCENT;
                st.data.save();
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if st.typing {
                let vk = wp.0 as u32;
                match vk {
                    0x08 => { st.search.pop(); st.scroll = 0.0; }
                    0x0D => st.leave_typing(),
                    0x1B => { st.search.clear(); st.scroll = 0.0; st.leave_typing(); }
                    _ => {}
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if st.typing {
                if let Some(ch) = char::from_u32(wp.0 as u32) {
                    if !ch.is_control() {
                        st.search.push(ch);
                        st.scroll = 0.0;
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            MAIN_STATE_PTR.with(|p| *p.borrow_mut() = std::ptr::null_mut());
            drop(Box::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn create_main_window(gfx: &Gfx) -> HWND {
    MAIN_GFX.with(|c| *c.borrow_mut() = Some(gfx as *const Gfx));
    let cls = to_wide("FormulaDashRSMain");
    let hinst = unsafe { GetModuleHandleW(None).unwrap() };
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(main_wnd_proc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
    }

    let data = UserData::load();
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let dpi = system_dpi();
    let w = dip_to_px(480.0, dpi).min(sw - 20);
    let h = dip_to_px(420.0, dpi).min(sh - 40);
    let (x, y) = data.pos
        .map(|(px, py)| (px.clamp(0, (sw - w - 8).max(0)), py.clamp(0, (sh - 120).max(0))))
        .unwrap_or(((sw - w - 36).max(10), 64));

    let title = to_wide("FormulaDash");
    let prev_fg = foreground_other_window();
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_APPWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            PCWSTR(cls.as_ptr()), PCWSTR(title.as_ptr()),
            WS_POPUP | WS_VISIBLE,
            x, y, w, h, None, None, hinst, None,
        ).expect("CreateWindowExW main")
    };
    enable_taskbar_minimize(hwnd);
    apply_window_icon(hwnd);
    round_corners(hwnd);

    let (cw, ch) = client_size(hwnd);
    let rt = gfx.create_hwnd_rt(hwnd, cw, ch);
    let logo = gfx.load_logo_bitmap(&rt);
    let cats = build_categories();
    let tab_idx = if data.favorites.is_empty() { 1 } else { 0 };
    let (last_target, last_title) = prev_fg.unwrap_or((HWND::default(), String::new()));

    let boxed = Box::new(MainState {
        hwnd, rt, logo, cats, data, tab_idx,
        search: String::new(), typing: false, scroll: 0.0,
        hover_pt: (-1.0, -1.0), dragging: false, drag_off: (0, 0),
        last_target, last_title, hot_down: false,
        status: format!("谷歌体已启用 ({}) · 左键一键输入 · 右键收藏", gfx.ui_font),
        status_col: C_MUTED, editor_hwnd: HWND::default(), orb: None,
        title_rc: D2D_RECT_F::default(), search_rc: D2D_RECT_F::default(), grid_rc: D2D_RECT_F::default(),
        title_btns: Vec::new(), tab_rects: Vec::new(), cell_rects: Vec::new(),
    });
    let ptr = Box::into_raw(boxed);
    MAIN_STATE_PTR.with(|p| *p.borrow_mut() = ptr);
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
        SetTimer(hwnd, TIMER_POLL, 80, None);
    }
    hwnd
}

pub fn render_templates_preview_png(gfx: &Gfx) -> Option<Vec<u8>> {
    let w = 480.0f32;
    let h = 500.0f32;
    let cats = build_categories();
    let names: Vec<&str> = std::iter::once("收藏").chain(cats.iter().map(|c| c.name)).collect();
    let tpl_items = &cats.last()?.items;
    let (_, _, _, png) = gfx.render_offscreen_png((w * 1.5) as u32, (h * 1.5) as u32, |rt| {
        unsafe {
            rt.SetDpi(144.0, 144.0);
            rt.Clear(Some(&C_BG));
        }
        // 2x5 tabs
        let tab_cols = 5usize;
        let tab_gap = 5.0f32;
        let tab_h = 25.0f32;
        let tab_w = (w - 20.0 - tab_gap * (tab_cols as f32 - 1.0)) / tab_cols as f32;
        let tab_y0 = 12.0f32;
        for (i, &nm) in names.iter().enumerate() {
            let tr = i / tab_cols;
            let tc = i % tab_cols;
            let trc = rect_f(10.0 + tc as f32 * (tab_w + tab_gap), tab_y0 + tr as f32 * (tab_h + tab_gap), tab_w, tab_h);
            let active = i == names.len() - 1;
            fill_rrect(rt, trc, 7.0, if active { C_PANEL } else { C_TITLE_BG });
            if active { stroke_rrect(rt, trc, 7.0, C_ACCENT, 1.2); }
            draw_text_in(gfx, rt, nm, trc, FontKind::Ui, 11.5, if active { 600 } else { 400 }, if active { C_ACCENT } else { C_MUTED }, 1, 1);
        }
        let gy = tab_y0 + 2.0 * (tab_h + tab_gap) + 5.0;
        let cols = 3usize;
        let gap = 5.0f32;
        let cw_btn = (w - 20.0 - gap * (cols as f32 - 1.0)) / cols as f32;
        let ch_btn = 52.0f32;
        for (idx, it) in tpl_items.iter().enumerate() {
            let r = idx / cols;
            let c = idx % cols;
            let rc = rect_f(10.0 + c as f32 * (cw_btn + gap), gy + r as f32 * (ch_btn + gap), cw_btn, ch_btn);
            if rc.bottom > h - 6.0 { break; }
            if let Some(vt) = match_visual_template(&it.text) {
                draw_visual_template_btn(gfx, rt, rc, &vt, false, true);
            }
        }
    })?;
    Some(png)
}
