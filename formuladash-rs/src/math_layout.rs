// Native DirectWrite + Direct2D WYSIWYG Math Box Layout & Offscreen 3x Supersampled PNG Renderer
use std::collections::HashMap;

use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::ID2D1RenderTarget;

use crate::ast::*;
use crate::d2d::*;

#[derive(Clone, Debug)]
pub struct SlotHit {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
    pub xs: Vec<f32>, // x position of each caret index 0..=char_len
}

#[derive(Clone)]
pub enum DrawOp {
    Text { x: f32, y_top: f32, w: f32, h: f32, text: String, kind: FontKind, size: f32 },
    Line { x1: f32, y1: f32, x2: f32, y2: f32, w: f32 },
    Poly { pts: Vec<(f32, f32)>, w: f32 },
    SelRect { rc: D2D_RECT_F },
    Placeholder { rc: D2D_RECT_F },
}

pub struct LayoutOut {
    pub w: f32,
    pub asc: f32,
    pub desc: f32,
    pub ops: Vec<DrawOp>,
    pub hits: HashMap<(Path, usize), SlotHit>,
}

struct MathBox {
    w: f32,
    asc: f32,
    desc: f32,
    draw: Box<dyn Fn(f32, f32, &mut Vec<DrawOp>, &mut HashMap<(Path, usize), SlotHit>)>,
}

impl MathBox {
    fn h(&self) -> f32 { self.asc + self.desc }
}

pub struct LayoutCtx<'a> {
    pub gfx: &'a Gfx,
    pub cur: Option<&'a Cursor>,
    pub sel: Option<(usize, usize)>,
    pub show_placeholders: bool,
}

impl<'a> LayoutCtx<'a> {
    pub fn layout(&self, root: &Container, base_size: f32) -> LayoutOut {
        let mb = self.layout_cont(root, base_size, &Vec::new());
        let mut ops = Vec::new();
        let mut hits = HashMap::new();
        (mb.draw)(0.0, mb.asc, &mut ops, &mut hits);
        LayoutOut { w: mb.w, asc: mb.asc, desc: mb.desc, ops, hits }
    }

    fn text_metrics(&self, text: &str, kind: FontKind, size: f32) -> (f32, f32, f32, Vec<f32>) {
        // Compute cumulative caret positions using DirectWrite measure_text
        let (_, h) = self.gfx.measure_text(if text.is_empty() { "x" } else { text }, kind, size, 400);
        let asc = h * 0.76;
        let desc = h * 0.24;
        let mut xs = Vec::with_capacity(text.chars().count() + 1);
        xs.push(0.0);
        let mut prefix = String::new();
        for ch in text.chars() {
            prefix.push(ch);
            let (pw, _) = self.gfx.measure_text(&prefix, kind, size, 400);
            xs.push(pw);
        }
        let w = *xs.last().unwrap_or(&0.0);
        (w, asc, desc, xs)
    }

    fn layout_cont(&self, cont: &Container, size: f32, path: &Path) -> MathBox {
        let is_ph = is_placeholder(cont) && !path.is_empty();
        if is_ph {
            let pw = (size * 0.68).max(10.0);
            let ph = size * 1.15;
            let asc = ph * 0.76;
            let desc = ph * 0.24;
            let p_cl = path.clone();
            let show_ph = self.show_placeholders;
            return MathBox {
                w: pw,
                asc,
                desc,
                draw: Box::new(move |x, y, ops, hits| {
                    let rc = D2D_RECT_F { left: x + 1.0, top: y - asc + 2.0, right: x + pw - 1.0, bottom: y + desc - 2.0 };
                    if show_ph {
                        ops.push(DrawOp::Placeholder { rc });
                    }
                    hits.insert((p_cl.clone(), 0), SlotHit {
                        x1: x, y1: y - asc, x2: x + pw, y2: y + desc, xs: vec![x + pw * 0.5],
                    });
                }),
            };
        }

        let mut parts: Vec<MathBox> = Vec::with_capacity(cont.len());
        let (_, line_h) = self.gfx.measure_text("x", FontKind::Math, size, 400);
        let mut max_asc = line_h * 0.76;
        let mut max_desc = line_h * 0.24;
        let mut total_w = 0.0f32;

        for (i, el) in cont.iter().enumerate() {
            let b = match el {
                Elem::Text(s) => {
                    let (w, asc, desc, rel_xs) = self.text_metrics(s, FontKind::Math, size);
                    let p_cl = path.clone();
                    let text_cl = s.clone();
                    let is_cur_seg = self.cur.is_some_and(|c| c.path == *path && c.seg == i);
                    let sel_range = if is_cur_seg { self.sel } else { None };
                    MathBox {
                        w,
                        asc,
                        desc,
                        draw: Box::new(move |x, y, ops, hits| {
                            let abs_xs: Vec<f32> = rel_xs.iter().map(|rx| x + rx).collect();
                            if let Some((a, b)) = sel_range {
                                if a < b && b < abs_xs.len() {
                                    ops.push(DrawOp::SelRect {
                                        rc: D2D_RECT_F { left: abs_xs[a], top: y - asc, right: abs_xs[b], bottom: y + desc },
                                    });
                                }
                            }
                            if !text_cl.is_empty() {
                                ops.push(DrawOp::Text {
                                    x, y_top: y - asc, w: w + 8.0, h: asc + desc + 4.0,
                                    text: text_cl.clone(), kind: FontKind::Math, size,
                                });
                            }
                            hits.insert((p_cl.clone(), i), SlotHit {
                                x1: x, y1: y - asc, x2: x + w.max(2.0), y2: y + desc, xs: abs_xs,
                            });
                        }),
                    }
                }
                Elem::Node(node) => self.layout_node(node, size, path, i),
            };
            max_asc = max_asc.max(b.asc);
            max_desc = max_desc.max(b.desc);
            total_w += b.w;
            parts.push(b);
        }

        MathBox {
            w: total_w,
            asc: max_asc,
            desc: max_desc,
            draw: Box::new(move |x, y, ops, hits| {
                let mut cx = x;
                for p in &parts {
                    (p.draw)(cx, y, ops, hits);
                    cx += p.w;
                }
            }),
        }
    }

    fn layout_node(&self, node: &Node, size: f32, path: &Path, ni: usize) -> MathBox {
        let sub_sz = (size * 0.72).max(11.0);
        let axis = size * 0.28;
        let cp = |slot: usize| {
            let mut p = path.clone();
            p.push((ni, slot));
            p
        };

        match node {
            Node::Frac { num, den } => {
                let nb = self.layout_cont(num, (size * 0.90).max(12.0), &cp(0));
                let db = self.layout_cont(den, (size * 0.90).max(12.0), &cp(1));
                let pad = size * 0.20;
                let gap = size * 0.14;
                let w = nb.w.max(db.w) + pad * 2.0;
                let asc = axis + gap + nb.h();
                let desc = (gap + db.h() - axis).max(db.h() * 0.5);
                let lw = (size * 0.065).max(1.2);
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        let by = y - axis;
                        ops.push(DrawOp::Line { x1: x + 2.0, y1: by, x2: x + w - 2.0, y2: by, w: lw });
                        (nb.draw)(x + (w - nb.w) * 0.5, by - gap - nb.desc, ops, hits);
                        (db.draw)(x + (w - db.w) * 0.5, by + gap + db.asc, ops, hits);
                    }),
                }
            }
            Node::Sqrt { body } => {
                let bb = self.layout_cont(body, size, &cp(0));
                let hook_w = size * 0.58;
                let top_pad = size * 0.22;
                let w = hook_w + bb.w + size * 0.16;
                let asc = bb.asc + top_pad;
                let desc = bb.desc + 2.0;
                let lw = (size * 0.068).max(1.3);
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        let yt = y - asc + lw;
                        let yb = y + desc - 2.0;
                        let ym = y - axis * 0.4;
                        ops.push(DrawOp::Poly {
                            pts: vec![
                                (x + 1.0, ym + size * 0.10),
                                (x + hook_w * 0.25, ym),
                                (x + hook_w * 0.55, yb),
                                (x + hook_w, yt),
                                (x + w - 2.0, yt),
                            ],
                            w: lw,
                        });
                        (bb.draw)(x + hook_w + size * 0.06, y, ops, hits);
                    }),
                }
            }
            Node::Sup { base, sup } => {
                let bb = self.layout_cont(base, size, &cp(0));
                let sb = self.layout_cont(sup, sub_sz, &cp(1));
                let shift = (bb.asc * 0.55).max(size * 0.35);
                let w = bb.w + sb.w + 1.5;
                let asc = bb.asc.max(shift + sb.asc);
                let desc = bb.desc;
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        (bb.draw)(x, y, ops, hits);
                        (sb.draw)(x + bb.w + 1.0, y - shift, ops, hits);
                    }),
                }
            }
            Node::Sub { base, sub } => {
                let bb = self.layout_cont(base, size, &cp(0));
                let sb = self.layout_cont(sub, sub_sz, &cp(1));
                let shift = (bb.desc * 0.5 + size * 0.22).max(size * 0.26);
                let w = bb.w + sb.w + 1.5;
                let asc = bb.asc;
                let desc = bb.desc.max(shift + sb.desc);
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        (bb.draw)(x, y, ops, hits);
                        (sb.draw)(x + bb.w + 1.0, y + shift, ops, hits);
                    }),
                }
            }
            Node::SupSub { base, sub, sup } => {
                let bb = self.layout_cont(base, size, &cp(0));
                let sb = self.layout_cont(sub, sub_sz, &cp(1));
                let sp = self.layout_cont(sup, sub_sz, &cp(2));
                let up_s = (bb.asc * 0.55).max(size * 0.35);
                let dn_s = (bb.desc * 0.5 + size * 0.22).max(size * 0.26);
                let w = bb.w + sb.w.max(sp.w) + 2.0;
                let asc = bb.asc.max(up_s + sp.asc);
                let desc = bb.desc.max(dn_s + sb.desc);
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        (bb.draw)(x, y, ops, hits);
                        (sb.draw)(x + bb.w + 1.0, y + dn_s, ops, hits);
                        (sp.draw)(x + bb.w + 1.0, y - up_s, ops, hits);
                    }),
                }
            }
            Node::BigOp { kind, lo, hi, body } => {
                let sym = match kind { BigOpKind::Int => "∫", BigOpKind::Sum => "∑", BigOpKind::Prod => "∏" };
                let sym_sz = size * 1.65;
                let (sw, sh) = self.gfx.measure_text(sym, FontKind::Math, sym_sz, 400);
                let lb = self.layout_cont(lo, sub_sz, &cp(0));
                let hb = self.layout_cont(hi, sub_sz, &cp(1));
                let bb = self.layout_cont(body, size, &cp(2));
                let op_w = sw.max(lb.w).max(hb.w);
                let gap = 2.0;
                let op_asc = sh * 0.5 + axis + gap + hb.h();
                let op_desc = (sh * 0.5 - axis).max(0.0) + gap + lb.h();
                let w = op_w + size * 0.22 + bb.w;
                let asc = op_asc.max(bb.asc);
                let desc = op_desc.max(bb.desc);
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        let sy_top = y - axis - sh * 0.5;
                        ops.push(DrawOp::Text {
                            x: x + (op_w - sw) * 0.5, y_top: sy_top, w: sw + 8.0, h: sh + 4.0,
                            text: sym.to_string(), kind: FontKind::Math, size: sym_sz,
                        });
                        (hb.draw)(x + (op_w - hb.w) * 0.5, sy_top - gap - hb.desc, ops, hits);
                        (lb.draw)(x + (op_w - lb.w) * 0.5, sy_top + sh + gap + lb.asc, ops, hits);
                        (bb.draw)(x + op_w + size * 0.22, y, ops, hits);
                    }),
                }
            }
            Node::Lim { sub, body } => {
                let (lw, lh) = self.gfx.measure_text("lim", FontKind::Math, size, 400);
                let sb = self.layout_cont(sub, sub_sz, &cp(0));
                let bb = self.layout_cont(body, size, &cp(1));
                let head_w = lw.max(sb.w);
                let asc = (lh * 0.76).max(bb.asc);
                let desc = (lh * 0.24 + 2.0 + sb.h()).max(bb.desc);
                let w = head_w + size * 0.24 + bb.w;
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        ops.push(DrawOp::Text {
                            x: x + (head_w - lw) * 0.5, y_top: y - lh * 0.76, w: lw + 8.0, h: lh + 4.0,
                            text: "lim".into(), kind: FontKind::Math, size,
                        });
                        (sb.draw)(x + (head_w - sb.w) * 0.5, y + lh * 0.24 + 2.0 + sb.asc, ops, hits);
                        (bb.draw)(x + head_w + size * 0.24, y, ops, hits);
                    }),
                }
            }
            Node::Func { name, base, arg } => {
                let (nw, nh) = self.gfx.measure_text(name, FontKind::Math, size, 400);
                let base_box = base.as_ref().map(|b| self.layout_cont(b, sub_sz, &cp(0)));
                let arg_slot = if base.is_some() { 1 } else { 0 };
                let ab = self.layout_cont(arg, size, &cp(arg_slot));
                let bw = size * 0.34;
                let bh = ab.h().max(nh) + 4.0;
                let br_asc = bh * 0.5 + axis;
                let br_desc = bh - br_asc;
                let base_w = base_box.as_ref().map(|b| b.w + 1.0).unwrap_or(0.0);
                let w = nw + base_w + bw + ab.w + bw + 4.0;
                let asc = (nh * 0.76).max(br_asc).max(ab.asc);
                let desc = (nh * 0.24).max(br_desc).max(ab.desc)
                    .max(base_box.as_ref().map(|b| size * 0.25 + b.desc).unwrap_or(0.0));
                let nm = name.clone();
                let lw = (size * 0.065).max(1.2);
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        ops.push(DrawOp::Text {
                            x, y_top: y - nh * 0.76, w: nw + 6.0, h: nh + 4.0,
                            text: nm.clone(), kind: FontKind::Math, size,
                        });
                        let mut cx = x + nw;
                        if let Some(ref b) = base_box {
                            (b.draw)(cx, y + size * 0.25, ops, hits);
                            cx += b.w + 1.0;
                        }
                        let ty = y - br_asc;
                        let by = ty + bh;
                        push_bracket_ops(ops, cx, ty, by, bw, '(', true, lw);
                        (ab.draw)(cx + bw + 2.0, y, ops, hits);
                        push_bracket_ops(ops, cx + bw + ab.w + 4.0, ty, by, bw, ')', false, lw);
                    }),
                }
            }
            Node::Paren { l, r, body } => {
                let bb = self.layout_cont(body, size, &cp(0));
                let bw = if *l == '|' { size * 0.26 } else { size * 0.38 };
                let bh = bb.h() + 4.0;
                let asc = (bh * 0.5 + axis).max(bb.asc);
                let desc = (bh - (bh * 0.5 + axis)).max(bb.desc);
                let w = bw + bb.w + bw + 4.0;
                let (lc, rc) = (*l, *r);
                let lw = (size * 0.068).max(1.25);
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        let ty = y - asc;
                        let by = y + desc;
                        push_bracket_ops(ops, x, ty, by, bw, lc, true, lw);
                        (bb.draw)(x + bw + 2.0, y, ops, hits);
                        push_bracket_ops(ops, x + bw + bb.w + 4.0, ty, by, bw, rc, false, lw);
                    }),
                }
            }
            Node::Matrix { rows, cols, env, cells } => {
                let r_cnt = *rows;
                let c_cnt = *cols;
                let c_sz = (size * 0.88).max(12.0);
                let mut grid = Vec::with_capacity(r_cnt * c_cnt);
                for idx in 0..(r_cnt * c_cnt) {
                    grid.push(self.layout_cont(&cells[idx], c_sz, &cp(idx)));
                }
                let mut col_w = vec![14.0f32; c_cnt];
                let mut row_asc = vec![0.0f32; r_cnt];
                let mut row_desc = vec![0.0f32; r_cnt];
                for r in 0..r_cnt {
                    for c in 0..c_cnt {
                        let b = &grid[r * c_cnt + c];
                        col_w[c] = col_w[c].max(b.w);
                        row_asc[r] = row_asc[r].max(b.asc);
                        row_desc[r] = row_desc[r].max(b.desc);
                    }
                }
                let cgap = size * 0.65;
                let rgap = size * 0.32;
                let inner_w: f32 = col_w.iter().sum::<f32>() + cgap * (c_cnt.saturating_sub(1) as f32);
                let inner_h: f32 = (0..r_cnt).map(|r| row_asc[r] + row_desc[r]).sum::<f32>() + rgap * (r_cnt.saturating_sub(1) as f32);
                let pad_h = 6.0;
                let pad_v = 4.0;
                let bw = if *env == MatrixEnv::VMatrix { size * 0.32 } else { size * 0.50 };
                let bh = inner_h + pad_v * 2.0;
                let asc = bh * 0.5 + axis;
                let desc = bh - asc;
                let w = bw + pad_h + inner_w + pad_h + bw;
                let (lc, rc) = env.brackets();
                let lc_ch = lc.chars().next().unwrap_or('[');
                let rc_ch = rc.chars().next().unwrap_or(']');
                let lw = (size * 0.075).max(1.4);
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        let ty = y - asc;
                        let by = ty + bh;
                        push_bracket_ops(ops, x, ty, by, bw, lc_ch, true, lw);
                        push_bracket_ops(ops, x + w - bw, ty, by, bw, rc_ch, false, lw);
                        let mut ry = ty + pad_v;
                        for r in 0..r_cnt {
                            let base_y = ry + row_asc[r];
                            let mut cx = x + bw + pad_h;
                            for c in 0..c_cnt {
                                let b = &grid[r * c_cnt + c];
                                (b.draw)(cx + (col_w[c] - b.w) * 0.5, base_y, ops, hits);
                                cx += col_w[c] + cgap;
                            }
                            ry += row_asc[r] + row_desc[r] + rgap;
                        }
                    }),
                }
            }
            Node::Cases { rows } => {
                let r_cnt = rows.len();
                let c_sz = (size * 0.90).max(12.0);
                let mut rboxes = Vec::with_capacity(r_cnt);
                for (ri, rcont) in rows.iter().enumerate() {
                    rboxes.push(self.layout_cont(rcont, c_sz, &cp(ri)));
                }
                let inner_w = rboxes.iter().map(|b| b.w).fold(18.0f32, f32::max);
                let rgap = size * 0.34;
                let inner_h: f32 = rboxes.iter().map(|b| b.h()).sum::<f32>() + rgap * (r_cnt.saturating_sub(1) as f32);
                let pad_v = 4.0;
                let pad_h = 7.0;
                let bw = size * 0.58;
                let bh = inner_h + pad_v * 2.0;
                let asc = bh * 0.5 + axis;
                let desc = bh - asc;
                let w = bw + pad_h + inner_w + 4.0;
                let lw = (size * 0.075).max(1.45);
                MathBox {
                    w, asc, desc,
                    draw: Box::new(move |x, y, ops, hits| {
                        let ty = y - asc;
                        let by = ty + bh;
                        push_bracket_ops(ops, x, ty, by, bw, '{', true, lw);
                        let mut ry = ty + pad_v;
                        for b in &rboxes {
                            (b.draw)(x + bw + pad_h, ry + b.asc, ops, hits);
                            ry += b.h() + rgap;
                        }
                    }),
                }
            }
        }
    }
}

fn push_bracket_ops(ops: &mut Vec<DrawOp>, bx: f32, ty: f32, by: f32, bw: f32, ch: char, is_left: bool, lw: f32) {
    match ch {
        '[' | ']' => {
            let xb = bx + bw * if is_left { 0.30 } else { 0.70 };
            let xt = xb + bw * if is_left { 0.55 } else { -0.55 };
            ops.push(DrawOp::Poly { pts: vec![(xt, ty), (xb, ty), (xb, by), (xt, by)], w: lw });
        }
        '|' => {
            let xb = bx + bw * 0.5;
            ops.push(DrawOp::Line { x1: xb, y1: ty, x2: xb, y2: by, w: lw });
        }
        '(' | ')' => {
            let xin = bx + bw * if is_left { 0.82 } else { 0.18 };
            let xout = bx + bw * if is_left { 0.20 } else { 0.80 };
            let mut pts = Vec::with_capacity(17);
            for st in 0..=16 {
                let u = st as f32 / 16.0;
                let yy = ty + (by - ty) * u;
                let xx = xin + (xout - xin) * (4.0 * u * (1.0 - u)).powf(0.65);
                pts.push((xx, yy));
            }
            ops.push(DrawOp::Poly { pts, w: lw });
        }
        '{' | '}' => {
            let xin = bx + bw * if is_left { 0.84 } else { 0.16 };
            let xmid = bx + bw * 0.50;
            let xout = bx + bw * if is_left { 0.14 } else { 0.86 };
            let ym = (ty + by) * 0.5;
            let rc = ((by - ty) * 0.12).clamp(3.0, 10.0);
            ops.push(DrawOp::Poly {
                pts: vec![
                    (xin, ty), (xmid, ty + rc), (xmid, ym - rc),
                    (xout, ym),
                    (xmid, ym + rc), (xmid, by - rc), (xin, by),
                ],
                w: lw,
            });
        }
        _ => {}
    }
}

pub fn paint_layout(
    gfx: &Gfx,
    rt: &ID2D1RenderTarget,
    layout: &LayoutOut,
    ox: f32,
    oy: f32,
    ink: D2D1_COLOR_F,
) {
    let b_ink = brush(rt, ink);
    let b_sel = brush(rt, rgb(0xDB, 0xEA, 0xFE));
    let b_ph = brush(rt, rgb(0x94, 0xA3, 0xB8));

    unsafe {
        for op in &layout.ops {
            match op {
                DrawOp::SelRect { rc } => {
                    let r = D2D_RECT_F { left: rc.left + ox, top: rc.top + oy, right: rc.right + ox, bottom: rc.bottom + oy };
                    rt.FillRectangle(&r, &b_sel);
                }
                DrawOp::Placeholder { rc } => {
                    let r = D2D_RECT_F { left: rc.left + ox, top: rc.top + oy, right: rc.right + ox, bottom: rc.bottom + oy };
                    rt.DrawRectangle(&r, &b_ph, 1.1, &gfx.dash_style);
                }
                DrawOp::Text { x, y_top, w, h, text, kind, size } => {
                    let rc = D2D_RECT_F { left: x + ox, top: y_top + oy, right: x + ox + w, bottom: y_top + oy + h };
                    draw_text_in(gfx, rt, text, rc, *kind, *size, 400, ink, 0, 0);
                }
                DrawOp::Line { x1, y1, x2, y2, w } => {
                    rt.DrawLine(pt_f(x1 + ox, y1 + oy), pt_f(x2 + ox, y2 + oy), &b_ink, *w, &gfx.round_style);
                }
                DrawOp::Poly { pts, w } => {
                    for pair in pts.windows(2) {
                        rt.DrawLine(
                            pt_f(pair[0].0 + ox, pair[0].1 + oy),
                            pt_f(pair[1].0 + ox, pair[1].1 + oy),
                            &b_ink, *w, &gfx.round_style,
                        );
                    }
                }
            }
        }
    }
}

/// High-res offscreen Direct2D formula PNG export (3 modes: 0=黑字白底, 1=黑字透明, 2=白字透明).
pub fn render_formula_png(gfx: &Gfx, root: &Container, mode: usize) -> Option<(u32, u32, Vec<u8>, Vec<u8>, (u8, u8, u8))> {
    let base_sz = 46.0f32; // ~2.5x print sharpness!
    let lctx = LayoutCtx { gfx, cur: None, sel: None, show_placeholders: true };
    let lay = lctx.layout(root, base_sz);
    let pad = 22.0f32;
    let w = (lay.w + pad * 2.0).ceil().max(48.0) as u32;
    let h = (lay.asc + lay.desc + pad * 2.0).ceil().max(48.0) as u32;

    let (ink, fill_bg, clip_bg) = match mode % 3 {
        0 => (rgb(17, 24, 39), Some(C_WHITE), (255, 255, 255)),
        1 => (rgb(17, 24, 39), None, (255, 255, 255)),
        _ => (C_WHITE, None, (31, 33, 37)),
    };

    let (rw, rh, rgba, png) = gfx.render_offscreen_png(w, h, |rt| {
        if let Some(bgc) = fill_bg {
            unsafe { rt.Clear(Some(&bgc)); }
        }
        paint_layout(gfx, rt, &lay, pad, pad, ink);
    })?;
    Some((rw, rh, rgba, png, clip_bg))
}
