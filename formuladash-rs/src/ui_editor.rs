// Native Direct2D WYSIWYG Formula Editor Window (Google Font + Docked Scrollable Autocomplete + Matrix/Cases + Office Tricolor Import)
use std::cell::RefCell;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F, D2D_SIZE_U};
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::Ime::ImmAssociateContext;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowLongPtrW,
    KillTimer, LoadCursorW, RegisterClassW, SetTimer, SetWindowLongPtrW,
    GWLP_USERDATA, IDC_ARROW, SM_CXSCREEN, SM_CYSCREEN, WM_CHAR, WM_CLOSE, WM_DESTROY, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_SIZE, WM_TIMER, WNDCLASSW,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use crate::ast::*;
use crate::autocomplete::*;
use crate::d2d::*;
use crate::expr_eval::*;
use crate::math_layout::*;
use crate::symbols::*;
use crate::ui_graph::open_graph_window;
use crate::win32_ops::*;

const TIMER_BLINK: usize = 10;

const ROW_STRUCT: &[(&str, &str)] = &[
    ("√", "sqrt"), ("分数", "frac"), ("xⁿ", "sup"), ("xₙ", "sub"), ("∑", "sum"), ("∫", "int"),
    ("log", "log"), ("ln", "ln"), ("sin", "sin"), ("cos", "cos"), ("tan", "tan"), ("|x|", "abs"),
    ("( )", "paren"), ("矩阵", "pick_matrix"),
];
const ROW_MORE: &[(&str, &str)] = &[
    ("x²", "x2"), ("x³", "x3"), ("xₙˣ", "subsup"), ("1/x", "inv"), ("eˣ", "expx"), ("10ˣ", "10x"),
    ("lim", "lim"), ("∏", "prod"), ("[ ]", "bracket"), ("方程组", "pick_cases"),
    ("arcsin", "arcsin"), ("arccos", "arccos"), ("arctan", "arctan"), ("行列式", "pick_det"),
];
const CALC_KEYS: &[&[(&str, &str, usize)]] = &[
    &[("←", "nav:left", 1), ("→", "nav:right", 1), ("↑", "nav:up", 1), ("↓", "nav:down", 1)],
    &[("退格", "bksp", 1), ("删除", "del", 1), ("清空", "clear", 2)],
    &[("7", "ch:7", 1), ("8", "ch:8", 1), ("9", "ch:9", 1), ("÷", "ch:÷", 1)],
    &[("4", "ch:4", 1), ("5", "ch:5", 1), ("6", "ch:6", 1), ("×", "ch:×", 1)],
    &[("1", "ch:1", 1), ("2", "ch:2", 1), ("3", "ch:3", 1), ("−", "ch:-", 1)],
    &[("0", "ch:0", 1), (".", "ch:.", 1), ("=", "ch:=", 1), ("+", "ch:+", 1)],
    &[("π", "ch:π", 1), ("e", "ch:e", 1), ("(", "ch:(", 1), (")", "ch:)", 1)],
];

const IMG_MODES: &[&str] = &["图片: 黑字白底", "图片: 黑字透明", "图片: 白字透明"];

#[derive(Clone, PartialEq)]
enum PickerMode {
    None,
    Matrix { env: MatrixEnv },
    Cases,
}

#[allow(dead_code)]
#[derive(Clone)]
struct HitBtn {
    rc: D2D_RECT_F,
    action: String,
    label: String,
    tone: BtnTone,
    font_kind: FontKind,
    font_size: f32,
    av: Option<u8>,
}

struct EditorState {
    hwnd: HWND,
    rt: ID2D1HwndRenderTarget,
    model: EditorModel,
    cats: Vec<Category>,
    sym_tab: usize,
    sym_scroll: f32,
    ac_enabled: bool,
    ac_items: Vec<Suggestion>,
    ac_tok_len: usize,
    ac_idx: usize,
    ac_scroll: f32,
    img_mode: usize,
    blink_on: bool,
    topmost: bool,
    shift_insert: bool,
    last_target_fn: Box<dyn Fn() -> (HWND, String)>,
    status: String,
    status_col: D2D1_COLOR_F,
    picker: PickerMode,
    graph_hwnds: Vec<HWND>,

    // Per-frame interactive layout caches
    hover_pt: (f32, f32),
    paper_rc: D2D_RECT_F,
    ac_list_rc: D2D_RECT_F,
    sym_grid_rc: D2D_RECT_F,
    paper_ox: f32,
    paper_oy: f32,
    last_layout: Option<LayoutOut>,
    btns: Vec<HitBtn>,
    tab_rects: Vec<(D2D_RECT_F, usize)>,
    ac_row_rects: Vec<(D2D_RECT_F, usize)>,
    picker_btns: Vec<(D2D_RECT_F, String, String, BtnTone)>,
    picker_panel_rc: D2D_RECT_F,
}

thread_local! {
    static ED_GFX: RefCell<Option<*const Gfx>> = const { RefCell::new(None) };
}

fn script_av(t: &str) -> Option<u8> {
    let mut it = t.chars();
    let ch = it.next()?;
    if it.next().is_some() { return None; }
    let cp = ch as u32;
    if (0x2080..=0x209C).contains(&cp) || (0x1D62..=0x1D6A).contains(&cp) || cp == 0x2C7C {
        return Some(2); // bottom
    }
    if (0x2070..=0x207F).contains(&cp) || matches!(cp, 0xB2 | 0xB3 | 0xB9)
        || (0x02B0..=0x02FF).contains(&cp) || (0x1D2C..=0x1D6A).contains(&cp)
        || (0x1D9B..=0x1DBF).contains(&cp)
    {
        return Some(0); // top
    }
    None
}

impl EditorState {
    fn update_ac(&mut self) {
        if !self.ac_enabled {
            self.ac_items.clear();
            self.ac_tok_len = 0;
            return;
        }
        if let Some(tok) = self.model.trailing_ac_token() {
            let items = suggest_formulas(&tok, 12);
            self.ac_tok_len = if items.is_empty() { 0 } else { tok.chars().count() };
            self.ac_items = items;
            self.ac_idx = 0;
            self.ac_scroll = 0.0;
        } else {
            self.ac_items.clear();
            self.ac_tok_len = 0;
        }
    }

    fn hide_ac(&mut self) {
        self.ac_items.clear();
        self.ac_tok_len = 0;
        self.ac_idx = 0;
    }

    fn commit_ac(&mut self, idx: usize) {
        if idx < self.ac_items.len() && self.ac_tok_len > 0 {
            let frag = self.ac_items[idx].frag.clone();
            let tlen = self.ac_tok_len;
            self.hide_ac();
            self.model.splice_fragment(tlen, frag);
            self.blink_on = true;
        }
    }

    fn ensure_ac_visible(&mut self) {
        let row_h = 24.0f32;
        let view_h = (self.ac_list_rc.bottom - self.ac_list_rc.top).max(24.0);
        let ry = self.ac_idx as f32 * row_h;
        if ry < self.ac_scroll {
            self.ac_scroll = ry;
        } else if ry + row_h > self.ac_scroll + view_h {
            self.ac_scroll = (ry + row_h - view_h).max(0.0);
        }
    }

    fn say(&mut self, msg: impl Into<String>, col: D2D1_COLOR_F) {
        self.status = msg.into();
        self.status_col = col;
    }

    fn do_action(&mut self, gfx: &Gfx, act: &str) {
        if let Some(rest) = act.strip_prefix("tpl:") {
            self.hide_ac();
            match rest {
                "pick_matrix" => { self.picker = PickerMode::Matrix { env: MatrixEnv::BMatrix }; return; }
                "pick_det" => { self.picker = PickerMode::Matrix { env: MatrixEnv::VMatrix }; return; }
                "pick_cases" => { self.picker = PickerMode::Cases; return; }
                _ => self.model.apply_template(rest),
            }
        } else if let Some(rest) = act.strip_prefix("ch:") {
            self.model.insert_text(rest);
            self.update_ac();
        } else if let Some(rest) = act.strip_prefix("sym:") {
            self.hide_ac();
            self.model.insert_text(rest);
        } else if let Some(rest) = act.strip_prefix("nav:") {
            self.hide_ac();
            match rest {
                "left" => self.model.move_h(-1, false),
                "right" => self.model.move_h(1, false),
                "up" => self.model.move_v(-1),
                "down" => self.model.move_v(1),
                _ => {}
            }
        } else {
            match act {
                "bksp" => { self.model.backspace(); self.update_ac(); }
                "del" => { self.hide_ac(); self.model.delete(); }
                "clear" => { self.hide_ac(); self.model.clear(); }
                "toggle_ac" => {
                    self.ac_enabled = !self.ac_enabled;
                    if !self.ac_enabled { self.hide_ac(); } else { self.update_ac(); }
                }
                "copy_latex" => {
                    let tex = container_to_latex(&self.model.root).trim().to_string();
                    if tex.is_empty() {
                        self.say("编辑区是空的", C_WARN);
                    } else if set_clipboard_text(&tex) {
                        self.say("已复制 LaTeX 公式，可直接 Ctrl+V 粘贴", C_GREEN);
                    } else {
                        self.say("剪贴板被占用，请重试", C_WARN);
                    }
                }
                "import_office" => {
                    let tex = container_to_latex(&self.model.root).trim().to_string();
                    if tex.is_empty() {
                        self.say("编辑区是空的", C_WARN);
                        return;
                    }
                    let omml = container_to_omml(&self.model.root);
                    let (pw, ph, rgba, png, bg) = render_formula_png(gfx, &self.model.root, self.img_mode)
                        .unwrap_or((0, 0, Vec::new(), Vec::new(), (255, 255, 255)));
                    let (ok, msg) = insert_to_office(&omml, pw, ph, &rgba, bg, &png, self.shift_insert);
                    self.say(msg, if ok { C_GREEN } else { C_WARN });
                }
                "copy_png" => {
                    if is_placeholder(&self.model.root) {
                        self.say("编辑区是空的，输入任意内容即可导出图片", C_WARN);
                        return;
                    }
                    if let Some((w, h, rgba, png, bg)) = render_formula_png(gfx, &self.model.root, self.img_mode) {
                        if set_clipboard_image(w, h, &rgba, bg, &png) {
                            self.say("已复制为高清 PNG，在任意支持图片的窗口 Ctrl+V 即可粘贴", C_GREEN);
                        } else {
                            self.say("剪贴板被占用，请重试", C_WARN);
                        }
                    }
                }
                "paste_png" => {
                    if is_placeholder(&self.model.root) {
                        self.say("编辑区是空的，输入任意内容即可导出图片", C_WARN);
                        return;
                    }
                    if let Some((w, h, rgba, png, bg)) = render_formula_png(gfx, &self.model.root, self.img_mode) {
                        if !set_clipboard_image(w, h, &rgba, bg, &png) {
                            self.say("剪贴板被占用，请重试", C_WARN);
                            return;
                        }
                        let (target, title) = (self.last_target_fn)();
                        if !is_valid_window(target) {
                            self.say("图片已复制。先点一下目标窗口，再按 Ctrl+V 粘贴", C_WARN);
                            return;
                        }
                        force_foreground(target);
                        std::thread::sleep(std::time::Duration::from_millis(200));
                        send_paste(self.shift_insert);
                        let short: String = title.chars().take(28).collect();
                        self.say(format!("已将高清公式图粘贴到「{short}」"), C_GREEN);
                    }
                }
                "save_png" => {
                    if is_placeholder(&self.model.root) {
                        self.say("编辑区是空的", C_WARN);
                        return;
                    }
                    if let Some(path) = save_png_dialog(self.hwnd, "formula.png") {
                        if let Some((_, _, _, png, _)) = render_formula_png(gfx, &self.model.root, self.img_mode) {
                            if std::fs::write(&path, png).is_ok() {
                                self.say(format!("已保存 PNG：{path}"), C_GREEN);
                            }
                        }
                    }
                }
                "plot_graph" => {
                    let expr_s = ast_to_expr_string(&self.model.root);
                    match Expr::parse(&expr_s) {
                        Ok(expr) => {
                            let gh = open_graph_window(gfx, &expr_s, expr, self.topmost);
                            self.graph_hwnds.push(gh);
                            self.say(format!("已生成 1:1 函数图像：y = {expr_s}"), C_GREEN);
                        }
                        Err(e) => self.say(format!("无法绘图：{e}"), C_WARN),
                    }
                }
                "cycle_mode" => {
                    self.img_mode = (self.img_mode + 1) % IMG_MODES.len();
                }
                _ => {}
            }
        }
        self.blink_on = true;
    }

    fn do_picker_action(&mut self, act: &str) {
        if act == "close" {
            self.picker = PickerMode::None;
            return;
        }
        if let Some(env_s) = act.strip_prefix("env:") {
            let env = match env_s {
                "p" => MatrixEnv::PMatrix,
                "v" => MatrixEnv::VMatrix,
                "B" => MatrixEnv::BraceMatrix,
                _ => MatrixEnv::BMatrix,
            };
            self.picker = PickerMode::Matrix { env };
            return;
        }
        if let Some(dim) = act.strip_prefix("mat:") {
            let mut it = dim.split('x');
            if let (Some(r), Some(c)) = (it.next().and_then(|v| v.parse().ok()), it.next().and_then(|v| v.parse().ok())) {
                let env = match &self.picker { PickerMode::Matrix { env } => env.clone(), _ => MatrixEnv::BMatrix };
                self.picker = PickerMode::None;
                self.model.insert_node(Node::new_matrix(r, c, env));
            }
            return;
        }
        if let Some(rs) = act.strip_prefix("cases:") {
            if let Ok(r) = rs.parse::<usize>() {
                self.picker = PickerMode::None;
                self.model.insert_node(Node::new_cases(r, None));
            }
            return;
        }
        if act == "brace_plain" {
            self.picker = PickerMode::None;
            self.model.apply_template("brace");
        }
    }
}

fn paint_editor(st: &mut EditorState) {
    ED_GFX.with(|cell| {
        let Some(ptr) = *cell.borrow() else { return };
        let gfx = unsafe { &*ptr };
        let (cw, ch, w, h, dpi) = client_size_dip(st.hwnd);
        st.btns.clear();
        st.tab_rects.clear();
        st.ac_row_rects.clear();
        st.picker_btns.clear();

        unsafe {
            st.rt.SetDpi(dpi, dpi);
            let _ = st.rt.Resize(&D2D_SIZE_U { width: cw, height: ch });
            st.rt.BeginDraw();
            st.rt.Clear(Some(&C_BG));

            let pad = 10.0f32;
            let gap = 4.0f32;

            // 1. Two rows of 14 lavender structure keys
            let cols = 14usize;
            let kw = ((w - pad * 2.0 - gap * (cols as f32 - 1.0)) / cols as f32).max(40.0);
            let kh = 30.0f32;
            for (ri, row) in [ROW_STRUCT, ROW_MORE].iter().enumerate() {
                let y = 10.0 + ri as f32 * (kh + gap);
                for (ci, &(lbl, spec)) in row.iter().enumerate() {
                    let rc = rect_f(pad + ci as f32 * (kw + gap), y, kw, kh);
                    let fk = if lbl.chars().any(|c| c as u32 > 0x2E80) || lbl.len() > 3 { FontKind::Ui } else { FontKind::Math };
                    let fsz = if fk == FontKind::Ui { 11.5 } else { 15.0 };
                    let hov = st.picker == PickerMode::None && pt_in_rect(st.hover_pt.0, st.hover_pt.1, rc);
                    draw_glass_btn(gfx, &st.rt, rc, lbl, BtnTone::Sakura, hov, fk, fsz, 7.0, None);
                    st.btns.push(HitBtn { rc, action: format!("tpl:{spec}"), label: lbl.into(), tone: BtnTone::Sakura, font_kind: fk, font_size: fsz, av: None });
                }
            }

            // 2. Hint row + Autocomplete toggle
            let hy = 10.0 + 2.0 * (kh + gap) + 2.0;
            draw_text_in(
                gfx, &st.rt,
                "手打 fx / sin / sum / cases / mat 右侧自动联想（↑↓ 选 · Enter 确认）· 方程组内回车加行 · Ctrl+Z/Y 撤销",
                rect_f(pad + 2.0, hy, w - 120.0, 22.0), FontKind::Ui, 11.0, 400, C_MUTED, 0, 1,
            );
            let ac_btn_rc = rect_f(w - pad - 82.0, hy, 82.0, 22.0);
            let ac_lbl = if st.ac_enabled { "✦ 联想: 开" } else { "联想: 关" };
            let ac_hov = st.picker == PickerMode::None && pt_in_rect(st.hover_pt.0, st.hover_pt.1, ac_btn_rc);
            draw_glass_btn(gfx, &st.rt, ac_btn_rc, ac_lbl, if st.ac_enabled { BtnTone::Sakura } else { BtnTone::Nav }, ac_hov, FontKind::Ui, 11.0, 6.0, None);
            st.btns.push(HitBtn { rc: ac_btn_rc, action: "toggle_ac".into(), label: ac_lbl.into(), tone: BtnTone::Nav, font_kind: FontKind::Ui, font_size: 11.0, av: None });

            // 3. Middle area: WYSIWYG Paper | Docked Scrollable Autocomplete | 4x7 Calc
            let mid_y = hy + 26.0;
            let calc_w = 212.0f32;
            let ac_w = 226.0f32;
            let calc_bh = 30.0f32;
            let calc_gap = 4.0f32;
            let mid_h = 7.0 * calc_bh + 6.0 * calc_gap;
            let paper_w = (w - pad * 2.0 - calc_w - ac_w - 16.0).max(240.0);

            // 3a. WYSIWYG White Paper
            st.paper_rc = rect_f(pad, mid_y, paper_w, mid_h);
            fill_rrect(&st.rt, st.paper_rc, 10.0, C_WHITE);
            stroke_rrect(&st.rt, st.paper_rc, 10.0, C_ACCENT, 1.3);

            st.model.fix_cursor();
            let lctx = LayoutCtx { gfx, cur: Some(&st.model.cur), sel: st.model.sel, show_placeholders: true };
            let lay = lctx.layout(&st.model.root, 24.0);
            let ox = if lay.w + 28.0 <= paper_w { st.paper_rc.left + (paper_w - lay.w) * 0.5 } else { st.paper_rc.left + 14.0 };
            let oy = st.paper_rc.top + ((mid_h - (lay.asc + lay.desc)) * 0.5).max(12.0);
            st.paper_ox = ox;
            st.paper_oy = oy;

            rt_clip(&st.rt, st.paper_rc);
            if is_placeholder(&st.model.root) {
                draw_text_in(gfx, &st.rt, "直接打字输入公式，或点击上方紫色结构键", st.paper_rc, FontKind::Ui, 13.0, 400, C_SUBTLE, 1, 1);
            }
            paint_layout(gfx, &st.rt, &lay, ox, oy, C_TEXT);

            // Blinking cursor
            if st.blink_on {
                if let Some(hit) = lay.hits.get(&(st.model.cur.path.clone(), st.model.cur.seg)) {
                    let p = st.model.cur.pos.min(hit.xs.len().saturating_sub(1));
                    let cx = hit.xs[p] + ox;
                    let b_cur = brush(&st.rt, C_ACCENT);
                    st.rt.DrawLine(pt_f(cx, hit.y1 + oy + 2.0), pt_f(cx, hit.y2 + oy - 2.0), &b_cur, 2.0, None);
                }
            }
            st.rt.PopAxisAlignedClip();
            st.last_layout = Some(lay);

            // 3b. Docked Scrollable Autocomplete Panel (compact 24px rows + blue dashed selection box!)
            let ac_x = st.paper_rc.right + 8.0;
            let ac_rc = rect_f(ac_x, mid_y, ac_w, mid_h);
            fill_rrect(&st.rt, ac_rc, 10.0, C_PANEL);
            stroke_rrect(&st.rt, ac_rc, 10.0, C_BORDER, 1.1);
            let hdr_rc = rect_f(ac_x + 1.0, mid_y + 1.0, ac_w - 2.0, 23.0);
            fill_rrect(&st.rt, hdr_rc, 8.0, C_TITLE_BG);
            draw_text_in(gfx, &st.rt, "✦ 智能联想", rect_f(ac_x + 8.0, mid_y + 1.0, 110.0, 23.0), FontKind::Ui, 11.0, 600, C_ACCENT, 0, 1);
            let cnt_txt = if !st.ac_enabled { "已关闭".into() } else if st.ac_items.is_empty() { "待输入".into() } else { format!("{} 项", st.ac_items.len()) };
            draw_text_in(gfx, &st.rt, &cnt_txt, rect_f(ac_x + ac_w - 72.0, mid_y + 1.0, 64.0, 23.0), FontKind::Ui, 10.5, 400, C_MUTED, 2, 1);

            st.ac_list_rc = rect_f(ac_x + 3.0, mid_y + 26.0, ac_w - 6.0, mid_h - 46.0);
            rt_clip(&st.rt, st.ac_list_rc);
            if st.ac_items.is_empty() {
                let idle = if !st.ac_enabled { "智能联想已关闭" } else { "打字自动联想：\nfx · x2 · sin · sum\nint · cases · mat · pi\nhbar · jw · ang" };
                let fmt = gfx.format(FontKind::Ui, 11.0, 400, 0, 0);
                let _ = fmt.SetWordWrapping(windows::Win32::Graphics::DirectWrite::DWRITE_WORD_WRAPPING_WRAP);
                let b_idle = brush(&st.rt, C_SUBTLE);
                let wide: Vec<u16> = idle.encode_utf16().collect();
                let irc = rect_f(st.ac_list_rc.left + 8.0, st.ac_list_rc.top + 10.0, ac_w - 22.0, 120.0);
                st.rt.DrawText(&wide, &fmt, &irc, &b_idle, Default::default(), windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL);
            } else {
                let row_h = 24.0f32;
                let total_h = st.ac_items.len() as f32 * row_h;
                let view_h = st.ac_list_rc.bottom - st.ac_list_rc.top;
                st.ac_scroll = st.ac_scroll.clamp(0.0, (total_h - view_h).max(0.0));
                for (i, item) in st.ac_items.iter().enumerate() {
                    let ry = st.ac_list_rc.top + i as f32 * row_h - st.ac_scroll;
                    if ry + row_h < st.ac_list_rc.top || ry > st.ac_list_rc.bottom { continue; }
                    let rrc = rect_f(st.ac_list_rc.left + 1.0, ry + 1.0, ac_w - 10.0, row_h - 2.0);
                    let sel = i == st.ac_idx;
                    if sel {
                        fill_rrect(&st.rt, rrc, 5.0, rgb(0xF4, 0xF8, 0xFF));
                        let b_ac = brush(&st.rt, C_ACCENT);
                        st.rt.DrawRectangle(&rrc, &b_ac, 1.3, &gfx.dash_style);
                    }
                    draw_text_in(gfx, &st.rt, &item.preview, rect_f(rrc.left + 6.0, rrc.top, rrc.right - rrc.left - 74.0, row_h - 2.0),
                                 FontKind::Math, 12.5, 400, if sel { C_ACCENT } else { C_TEXT }, 0, 1);
                    draw_text_in(gfx, &st.rt, &item.desc, rect_f(rrc.right - 72.0, rrc.top, 66.0, row_h - 2.0),
                                 FontKind::Ui, 10.0, 400, if sel { C_TEXT } else { C_MUTED }, 2, 1);
                    st.ac_row_rects.push((rrc, i));
                }
            }
            st.rt.PopAxisAlignedClip();
            draw_text_in(gfx, &st.rt, "↑↓ 选 · Enter 确认 · 滚轮翻页", rect_f(ac_x + 2.0, ac_rc.bottom - 19.0, ac_w - 4.0, 18.0), FontKind::Ui, 10.0, 400, C_SUBTLE, 1, 1);

            // 3c. 4x7 Calculator Keypad
            let calc_x = ac_rc.right + 8.0;
            let cw_unit = (calc_w - calc_gap * 3.0) / 4.0;
            for (ri, row) in CALC_KEYS.iter().enumerate() {
                let mut ci = 0usize;
                for &(lbl, spec, span) in *row {
                    let bx = calc_x + ci as f32 * (cw_unit + calc_gap);
                    let bw = cw_unit * span as f32 + calc_gap * (span - 1) as f32;
                    let rc = rect_f(bx, mid_y + ri as f32 * (calc_bh + calc_gap), bw, calc_bh);
                    let tone = if ri < 2 { BtnTone::Nav } else { BtnTone::Blue };
                    let fk = if lbl.chars().any(|c| c as u32 > 0x2E80) { FontKind::Ui } else { FontKind::Math };
                    let hov = st.picker == PickerMode::None && pt_in_rect(st.hover_pt.0, st.hover_pt.1, rc);
                    draw_glass_btn(gfx, &st.rt, rc, lbl, tone, hov, fk, if fk == FontKind::Ui { 11.5 } else { 14.5 }, 7.0, None);
                    st.btns.push(HitBtn { rc, action: spec.into(), label: lbl.into(), tone, font_kind: fk, font_size: 13.0, av: None });
                    ci += span;
                }
            }

            // 4. Live LaTeX Preview Bar
            let ly = mid_y + mid_h + 8.0;
            let lrc = rect_f(pad, ly, w - pad * 2.0, 28.0);
            fill_rrect(&st.rt, lrc, 7.0, C_PANEL);
            stroke_rrect(&st.rt, lrc, 7.0, C_BORDER, 1.0);
            let tag_rc = rect_f(pad + 1.0, ly + 1.0, 56.0, 26.0);
            fill_rrect(&st.rt, tag_rc, 6.0, C_VIOLET_SOFT);
            draw_text_in(gfx, &st.rt, "LaTeX", tag_rc, FontKind::Ui, 11.0, 600, C_VIOLET, 1, 1);
            let tex = container_to_latex(&st.model.root);
            draw_text_in(gfx, &st.rt, &tex, rect_f(pad + 66.0, ly, w - pad * 2.0 - 74.0, 28.0), FontKind::Code, 12.0, 400, C_TEXT, 0, 1);

            // 5. Symbol Tabs + Right-side Purple Non-Editable Note
            let ty = ly + 34.0;
            let mut tx = pad;
            for (i, cat) in st.cats.iter().enumerate() {
                let tw = gfx.measure_text(cat.name, FontKind::Ui, 11.5, 500).0 + 18.0;
                let trc = rect_f(tx, ty, tw, 24.0);
                let active = i == st.sym_tab;
                fill_rrect(&st.rt, trc, 6.0, if active { C_PANEL } else { C_TITLE_BG });
                if active { stroke_rrect(&st.rt, trc, 6.0, C_ACCENT, 1.1); }
                draw_text_in(gfx, &st.rt, cat.name, trc, FontKind::Ui, 11.5, if active { 600 } else { 400 }, if active { C_ACCENT } else { C_MUTED }, 1, 1);
                st.tab_rects.push((trc, i));
                tx += tw + 4.0;
            }
            draw_text_in(
                gfx, &st.rt,
                "※ 此区为纯符号（不可编辑空位），如需可编辑 ∑ / ∫ / ∏ 等请点上方紫色按键",
                rect_f(tx + 6.0, ty, (w - pad - tx - 8.0).max(80.0), 24.0),
                FontKind::Ui, 10.5, 400, C_VIOLET, 2, 1,
            );

            // 6. Scrollable 13-col Symbol Grid
            let gy = ty + 29.0;
            let bottom_y = h - 66.0;
            let gh = (bottom_y - gy - 6.0).max(60.0);
            st.sym_grid_rc = rect_f(pad, gy, w - pad * 2.0, gh);
            rt_clip(&st.rt, st.sym_grid_rc);
            if let Some(cat) = st.cats.get(st.sym_tab) {
                let scols = 13usize;
                let sgap = 4.0f32;
                let sw = (w - pad * 2.0 - sgap * (scols as f32 - 1.0)) / scols as f32;
                let sh = 32.0f32;
                let total_rows = (cat.items.len() + scols - 1) / scols;
                let total_gh = total_rows as f32 * (sh + sgap);
                st.sym_scroll = st.sym_scroll.clamp(0.0, (total_gh - gh).max(0.0));
                for (idx, it) in cat.items.iter().enumerate() {
                    let r = idx / scols;
                    let c = idx % scols;
                    let bx = pad + c as f32 * (sw + sgap);
                    let by = gy + r as f32 * (sh + sgap) - st.sym_scroll;
                    if by + sh < gy || by > gy + gh { continue; }
                    let rc = rect_f(bx, by, sw, sh);
                    let av = script_av(&it.text);
                    let fsz = if av.is_some() { 18.0 } else if it.text.chars().count() > 4 { 10.5 } else if it.text.chars().count() > 2 { 12.0 } else { 15.5 };
                    let hov = st.picker == PickerMode::None && pt_in_rect(st.hover_pt.0, st.hover_pt.1, rc) && pt_in_rect(st.hover_pt.0, st.hover_pt.1, st.sym_grid_rc);
                    draw_glass_btn(gfx, &st.rt, rc, &it.text, BtnTone::Blue, hov, FontKind::Math, fsz, 7.0, av);
                    st.btns.push(HitBtn { rc, action: format!("sym:{}", it.text), label: it.text.clone(), tone: BtnTone::Blue, font_kind: FontKind::Math, font_size: fsz, av });
                }
            }
            st.rt.PopAxisAlignedClip();

            // 7. Bottom Action Bar (with diagonal Office tricolor button!)
            let by = h - 62.0;
            let actions = [
                ("复制 LaTeX", "copy_latex", BtnTone::Blue),
                ("导入 Office", "import_office", BtnTone::Office),
                ("复制 PNG", "copy_png", BtnTone::Blue),
                ("一键粘贴图片", "paste_png", BtnTone::Accent),
                ("保存 PNG", "save_png", BtnTone::Blue),
                ("✦ 生成图像", "plot_graph", BtnTone::Violet),
            ];
            let mut ax = pad;
            for &(lbl, act, tone) in &actions {
                let bw = gfx.measure_text(lbl, FontKind::Ui, 12.0, 600).0 + 24.0;
                let rc = rect_f(ax, by, bw, 30.0);
                let hov = st.picker == PickerMode::None && pt_in_rect(st.hover_pt.0, st.hover_pt.1, rc);
                draw_glass_btn(gfx, &st.rt, rc, lbl, tone, hov, FontKind::Ui, 12.0, 7.0, None);
                st.btns.push(HitBtn { rc, action: act.into(), label: lbl.into(), tone, font_kind: FontKind::Ui, font_size: 12.0, av: None });
                ax += bw + 6.0;
            }
            let mlbl = IMG_MODES[st.img_mode % IMG_MODES.len()];
            let mw = gfx.measure_text(mlbl, FontKind::Ui, 11.5, 400).0 + 22.0;
            let mrc = rect_f(w - pad - mw, by, mw, 30.0);
            let mhov = st.picker == PickerMode::None && pt_in_rect(st.hover_pt.0, st.hover_pt.1, mrc);
            draw_glass_btn(gfx, &st.rt, mrc, mlbl, BtnTone::Nav, mhov, FontKind::Ui, 11.5, 7.0, None);
            st.btns.push(HitBtn { rc: mrc, action: "cycle_mode".into(), label: mlbl.into(), tone: BtnTone::Nav, font_kind: FontKind::Ui, font_size: 11.5, av: None });

            // 8. Footer Status + V1.2
            let fy = h - 25.0;
            let b_div = brush(&st.rt, C_BORDER);
            st.rt.DrawLine(pt_f(pad, fy - 2.0), pt_f(w - pad, fy - 2.0), &b_div, 1.0, None);
            draw_text_in(gfx, &st.rt, &st.status, rect_f(pad, fy, w - 70.0, 22.0), FontKind::Ui, 11.0, 400, st.status_col, 0, 1);
            draw_text_in(gfx, &st.rt, "V1.2", rect_f(w - pad - 44.0, fy, 44.0, 22.0), FontKind::Ui, 10.5, 400, C_SUBTLE, 2, 1);

            // 9. Inline Matrix / Cases Picker Popover (sleek glass card overlay!)
            if st.picker != PickerMode::None {
                let dim = brush(&st.rt, rgba(15, 23, 42, 0.22));
                st.rt.FillRectangle(&rect_f(0.0, 0.0, w, h), &dim);
                let (pw, ph) = match st.picker { PickerMode::Matrix { .. } => (360.0, 210.0), _ => (400.0, 145.0) };
                let prc = rect_f((w - pw) * 0.5, (h - ph) * 0.5 - 30.0, pw, ph);
                st.picker_panel_rc = prc;
                fill_rrect(&st.rt, prc, 12.0, C_PANEL);
                stroke_rrect(&st.rt, prc, 12.0, C_ACCENT, 1.4);

                match &st.picker {
                    PickerMode::Matrix { env } => {
                        draw_text_in(gfx, &st.rt, "插入矩阵 / 行列式", rect_f(prc.left + 14.0, prc.top + 10.0, 200.0, 22.0), FontKind::Ui, 13.0, 600, C_TEXT, 0, 1);
                        let envs = [("[ ] 方括号", "env:b", MatrixEnv::BMatrix), ("( ) 圆括号", "env:p", MatrixEnv::PMatrix), ("| | 行列式", "env:v", MatrixEnv::VMatrix), ("{ } 花括号", "env:B", MatrixEnv::BraceMatrix)];
                        let mut ex = prc.left + 14.0;
                        for (lbl, act, ev) in envs {
                            let rc = rect_f(ex, prc.top + 40.0, 79.0, 26.0);
                            let tn = if *env == ev { BtnTone::Sakura } else { BtnTone::Blue };
                            let hov = pt_in_rect(st.hover_pt.0, st.hover_pt.1, rc);
                            draw_glass_btn(gfx, &st.rt, rc, lbl, tn, hov, FontKind::Ui, 11.0, 6.0, None);
                            st.picker_btns.push((rc, act.into(), lbl.into(), tn));
                            ex += 84.0;
                        }
                        let dims = [[(2,2),(2,3),(3,2),(3,3)], [(1,2),(1,3),(2,1),(3,1)]];
                        for (ri, rset) in dims.iter().enumerate() {
                            for (ci, &(rr, cc)) in rset.iter().enumerate() {
                                let rc = rect_f(prc.left + 14.0 + ci as f32 * 84.0, prc.top + 80.0 + ri as f32 * 38.0, 78.0, 30.0);
                                let lbl = format!("{rr} × {cc}");
                                let hov = pt_in_rect(st.hover_pt.0, st.hover_pt.1, rc);
                                draw_glass_btn(gfx, &st.rt, rc, &lbl, BtnTone::Blue, hov, FontKind::Ui, 12.0, 6.0, None);
                                st.picker_btns.push((rc, format!("mat:{rr}x{cc}"), lbl, BtnTone::Blue));
                            }
                        }
                        let crc = rect_f(prc.right - 74.0, prc.bottom - 38.0, 60.0, 26.0);
                        draw_glass_btn(gfx, &st.rt, crc, "取消", BtnTone::Nav, pt_in_rect(st.hover_pt.0, st.hover_pt.1, crc), FontKind::Ui, 11.5, 6.0, None);
                        st.picker_btns.push((crc, "close".into(), "取消".into(), BtnTone::Nav));
                    }
                    PickerMode::Cases => {
                        draw_text_in(gfx, &st.rt, "大括号方程组 / 分段函数（方程内按 Enter 可继续加行）", rect_f(prc.left + 14.0, prc.top + 10.0, pw - 28.0, 22.0), FontKind::Ui, 12.0, 600, C_TEXT, 0, 1);
                        for (i, rr) in [2usize, 3, 4, 5].iter().enumerate() {
                            let rc = rect_f(prc.left + 14.0 + i as f32 * 94.0, prc.top + 44.0, 88.0, 32.0);
                            let lbl = format!("{{ {rr}行方程组");
                            draw_glass_btn(gfx, &st.rt, rc, &lbl, BtnTone::Blue, pt_in_rect(st.hover_pt.0, st.hover_pt.1, rc), FontKind::Ui, 11.5, 6.0, None);
                            st.picker_btns.push((rc, format!("cases:{rr}"), lbl, BtnTone::Blue));
                        }
                        let brc = rect_f(prc.left + 14.0, prc.bottom - 40.0, 108.0, 28.0);
                        draw_glass_btn(gfx, &st.rt, brc, "{ } 普通花括号", BtnTone::Sakura, pt_in_rect(st.hover_pt.0, st.hover_pt.1, brc), FontKind::Ui, 11.5, 6.0, None);
                        st.picker_btns.push((brc, "brace_plain".into(), "{ } 普通花括号".into(), BtnTone::Sakura));
                        let crc = rect_f(prc.right - 74.0, prc.bottom - 40.0, 60.0, 28.0);
                        draw_glass_btn(gfx, &st.rt, crc, "取消", BtnTone::Nav, pt_in_rect(st.hover_pt.0, st.hover_pt.1, crc), FontKind::Ui, 11.5, 6.0, None);
                        st.picker_btns.push((crc, "close".into(), "取消".into(), BtnTone::Nav));
                    }
                    PickerMode::None => {}
                }
            }

            let _ = st.rt.EndDraw(None, None);
        }
    });
}

fn rt_clip(rt: &ID2D1HwndRenderTarget, rc: D2D_RECT_F) {
    unsafe { rt.PushAxisAlignedClip(&rc, windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); }
}

unsafe extern "system" fn editor_wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    let st = &mut *ptr;
    match msg {
        WM_PAINT => {
            let mut ps = Default::default();
            let _ = windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
            paint_editor(st);
            let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_SIZE => {
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            if wp.0 == TIMER_BLINK {
                st.blink_on = !st.blink_on;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lp_to_dip(hwnd, lp);
            st.hover_pt = (x, y);
            if st.picker == PickerMode::None {
                for &(rc, idx) in &st.ac_row_rects {
                    if pt_in_rect(x, y, rc) {
                        st.ac_idx = idx;
                        break;
                    }
                }
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as i16;
            let step = if delta > 0 { -28.0 } else { 28.0 };
            if pt_in_rect(st.hover_pt.0, st.hover_pt.1, st.ac_list_rc) {
                st.ac_scroll = (st.ac_scroll + step).max(0.0);
            } else if pt_in_rect(st.hover_pt.0, st.hover_pt.1, st.sym_grid_rc) {
                st.sym_scroll = (st.sym_scroll + step * 1.4).max(0.0);
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lp_to_dip(hwnd, lp);
            if st.picker != PickerMode::None {
                if let Some((_, act, _, _)) = st.picker_btns.iter().find(|(rc, _, _, _)| pt_in_rect(x, y, *rc)).cloned() {
                    st.do_picker_action(&act);
                } else if !pt_in_rect(x, y, st.picker_panel_rc) {
                    st.picker = PickerMode::None;
                }
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if let Some(&(_, idx)) = st.ac_row_rects.iter().find(|(rc, _)| pt_in_rect(x, y, *rc)) {
                st.commit_ac(idx);
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if let Some(&(_, ti)) = st.tab_rects.iter().find(|(rc, _)| pt_in_rect(x, y, *rc)) {
                st.sym_tab = ti;
                st.sym_scroll = 0.0;
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if let Some(btn) = st.btns.iter().find(|b| pt_in_rect(x, y, b.rc)).cloned() {
                ED_GFX.with(|c| {
                    if let Some(g) = *c.borrow() {
                        st.do_action(&*g, &btn.action);
                    }
                });
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if pt_in_rect(x, y, st.paper_rc) {
                st.hide_ac();
                if let Some(ref lay) = st.last_layout {
                    let rx = x - st.paper_ox;
                    let ry = y - st.paper_oy;
                    let mut best: Option<(f32, Path, usize, usize)> = None;
                    for ((p, seg), hit) in &lay.hits {
                        let dx = (hit.x1 - rx).max(0.0).max(rx - hit.x2);
                        let dy = (hit.y1 - ry).max(0.0).max(ry - hit.y2);
                        let dist = dx + dy * 3.0;
                        let pos = hit.xs.iter().enumerate()
                            .min_by(|a, b| (a.1 - rx).abs().partial_cmp(&(b.1 - rx).abs()).unwrap_or(std::cmp::Ordering::Equal))
                            .map(|(i, _)| i).unwrap_or(0);
                        if best.as_ref().is_none_or(|b| dist < b.0) {
                            best = Some((dist, p.clone(), *seg, pos));
                        }
                    }
                    if let Some((_, p, seg, pos)) = best {
                        st.model.cur = Cursor { path: p, seg, pos };
                        st.model.sel = None;
                        st.blink_on = true;
                    }
                }
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wp.0 as u32;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;

            if st.picker != PickerMode::None {
                if vk == 0x1B { st.picker = PickerMode::None; let _ = InvalidateRect(hwnd, None, false); }
                return LRESULT(0);
            }
            if !st.ac_items.is_empty() && !ctrl {
                match vk {
                    0x26 => { // Up
                        let n = st.ac_items.len();
                        st.ac_idx = (st.ac_idx + n - 1) % n;
                        st.ensure_ac_visible();
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                    0x28 => { // Down
                        st.ac_idx = (st.ac_idx + 1) % st.ac_items.len();
                        st.ensure_ac_visible();
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                    0x0D | 0x09 => { // Enter or Tab
                        st.commit_ac(st.ac_idx);
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                    0x1B => { // Esc
                        st.hide_ac();
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                    _ => {}
                }
            }
            if ctrl {
                match vk {
                    0x5A => { st.hide_ac(); st.model.undo(); } // Z
                    0x59 => { st.hide_ac(); st.model.redo(); } // Y
                    0x41 => { // A
                        let n = st.model.cur_text().chars().count();
                        st.model.sel = if n > 0 { Some((0, n)) } else { None };
                    }
                    _ => {}
                }
            } else {
                match vk {
                    0x25 => { st.hide_ac(); st.model.move_h(-1, shift); }
                    0x27 => { st.hide_ac(); st.model.move_h(1, shift); }
                    0x26 => { st.model.move_v(-1); }
                    0x28 => { st.model.move_v(1); }
                    0x08 => { st.model.backspace(); st.update_ac(); }
                    0x2E => { st.hide_ac(); st.model.delete(); }
                    0x09 => { st.hide_ac(); st.model.next_empty(if shift { -1 } else { 1 }); }
                    0x0D => { st.hide_ac(); st.model.cases_enter(); }
                    0x24 => { st.hide_ac(); st.model.cur = Cursor::start(); }
                    _ => {}
                }
            }
            st.blink_on = true;
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_CHAR => {
            if st.picker != PickerMode::None { return LRESULT(0); }
            let code = wp.0 as u32;
            if let Some(ch) = char::from_u32(code) {
                if !ch.is_control() {
                    if ch == '^' {
                        st.hide_ac();
                        st.model.apply_template("sup");
                    } else if ch == '_' {
                        st.hide_ac();
                        st.model.apply_template("sub");
                    } else {
                        st.model.insert_text(&ch.to_string());
                        st.update_ac();
                    }
                    st.blink_on = true;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = KillTimer(hwnd, TIMER_BLINK);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn open_editor_window(
    gfx: &Gfx,
    topmost: bool,
    shift_insert: bool,
    last_target_fn: impl Fn() -> (HWND, String) + 'static,
) -> HWND {
    ED_GFX.with(|c| *c.borrow_mut() = Some(gfx as *const Gfx));
    let cls = to_wide("FormulaDashRSEditor");
    let hinst = unsafe { GetModuleHandleW(None).unwrap() };
    unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(editor_wnd_proc),
            hInstance: hinst.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(cls.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);
    }
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    let dpi = system_dpi();
    let w = dip_to_px(940.0, dpi).min(sw - 40);
    let h = dip_to_px(640.0, dpi).min(sh - 60);
    let x = ((sw - w) / 2).max(10);
    let y = ((sh - h) / 2).max(10);
    let title = to_wide("FormulaDash · 公式编辑区");
    let hwnd = unsafe {
        CreateWindowExW(
            Default::default(), PCWSTR(cls.as_ptr()), PCWSTR(title.as_ptr()),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            x, y, w, h, None, None, hinst, None,
        ).expect("CreateWindowExW editor")
    };
    let (cw, ch) = client_size(hwnd);
    let rt = gfx.create_hwnd_rt(hwnd, cw, ch);
    let all_cats = build_categories();
    let sym_cats: Vec<Category> = all_cats.into_iter()
        .filter(|c| matches!(c.name, "常用" | "希腊字母" | "上标" | "下标" | "箭头逻辑" | "集合数域" | "常用组合"))
        .collect();

    let boxed = Box::new(EditorState {
        hwnd, rt, model: EditorModel::default(), cats: sym_cats,
        sym_tab: 0, sym_scroll: 0.0, ac_enabled: true, ac_items: Vec::new(), ac_tok_len: 0,
        ac_idx: 0, ac_scroll: 0.0, img_mode: 0, blink_on: true, topmost, shift_insert,
        last_target_fn: Box::new(last_target_fn),
        status: "直接打字或点按键拼装公式 · 支持一键导入 Word / WPS / PPT / Excel".into(),
        status_col: C_MUTED, picker: PickerMode::None, graph_hwnds: Vec::new(),
        hover_pt: (-1.0, -1.0), paper_rc: D2D_RECT_F::default(), ac_list_rc: D2D_RECT_F::default(),
        sym_grid_rc: D2D_RECT_F::default(), paper_ox: 0.0, paper_oy: 0.0, last_layout: None,
        btns: Vec::new(), tab_rects: Vec::new(), ac_row_rects: Vec::new(),
        picker_btns: Vec::new(), picker_panel_rc: D2D_RECT_F::default(),
    });
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(boxed) as isize);
        let _ = ImmAssociateContext(hwnd, windows::Win32::UI::Input::Ime::HIMC::default());
        SetTimer(hwnd, TIMER_BLINK, 530, None);
    }
    apply_window_icon(hwnd);
    tint_caption(hwnd, 0xEBF0FA, 0x1E293B);
    set_topmost(hwnd, topmost);
    force_foreground(hwnd);
    hwnd
}

pub fn editor_apply_topmost(hwnd: HWND, on: bool) {
    if !is_valid_window(hwnd) { return; }
    set_topmost(hwnd, on);
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EditorState;
        if !ptr.is_null() {
            let st = &mut *ptr;
            st.topmost = on;
            for &gh in &st.graph_hwnds {
                if is_valid_window(gh) {
                    set_topmost(gh, on);
                }
            }
        }
    }
}
