// Pure-Rust AST -> Single-variable real math expression compiler & evaluator for 60fps 1:1 Graph Plotter
use crate::ast::*;
use std::f64::consts::{E, PI};

pub fn ast_to_expr_string(c: &Container) -> String {
    fn cont_s(c: &Container) -> String {
        let mut o = String::new();
        for el in c {
            match el {
                Elem::Text(s) => {
                    for ch in s.chars() {
                        match ch {
                            '×' | '·' => o.push('*'),
                            '÷' => o.push('/'),
                            '−' => o.push('-'),
                            'π' => o.push_str("(pi)"),
                            '⁰' => o.push_str("^0"), '¹' => o.push_str("^1"), '²' => o.push_str("^2"),
                            '³' => o.push_str("^3"), '⁴' => o.push_str("^4"), '⁵' => o.push_str("^5"),
                            '⁶' => o.push_str("^6"), '⁷' => o.push_str("^7"), '⁸' => o.push_str("^8"),
                            '⁹' => o.push_str("^9"),
                            _ => o.push(ch),
                        }
                    }
                }
                Elem::Node(n) => match n.as_ref() {
                    Node::Frac { num, den } => o.push_str(&format!("(({})/({}))", cont_s(num), cont_s(den))),
                    Node::Sqrt { body } => o.push_str(&format!("sqrt({})", cont_s(body))),
                    Node::Sup { base, sup } => o.push_str(&format!("(({})^({}))", cont_s(base), cont_s(sup))),
                    Node::Sub { base, .. } => o.push_str(&cont_s(base)),
                    Node::SupSub { base, sup, .. } => o.push_str(&format!("(({})^({}))", cont_s(base), cont_s(sup))),
                    Node::Func { name, base, arg } => {
                        if name == "log" {
                            if let Some(b) = base {
                                let bs = cont_s(b);
                                if !bs.trim().is_empty() {
                                    o.push_str(&format!("(ln({})/ln({}))", cont_s(arg), bs));
                                    continue;
                                }
                            }
                        }
                        o.push_str(&format!("{name}({})", cont_s(arg)));
                    }
                    Node::Paren { l, body, .. } => {
                        if *l == '|' {
                            o.push_str(&format!("abs({})", cont_s(body)));
                        } else {
                            o.push_str(&format!("({})", cont_s(body)));
                        }
                    }
                    _ => {}
                },
            }
        }
        o
    }
    let raw = cont_s(c);
    // Strip leading "y =" or "f(x) ="
    if let Some(pos) = raw.find('=') {
        let lhs = raw[..pos].trim();
        let rhs = raw[pos + 1..].trim();
        if lhs == "y" || lhs == "f(x)" || lhs == "g(x)" || lhs == "h(x)" {
            return rhs.to_string();
        }
    }
    raw
}

#[derive(Clone, Debug)]
enum Tok {
    Num(f64),
    Var,
    Ident(String),
    Plus, Minus, Star, Slash, Caret,
    LParen, RParen,
}

fn tokenize(src: &str) -> Result<Vec<Tok>, String> {
    let mut raw = Vec::new();
    let chs: Vec<char> = src.chars().collect();
    let mut i = 0;
    while i < chs.len() {
        let c = chs[i];
        if c.is_whitespace() { i += 1; continue; }
        if c.is_ascii_digit() || c == '.' {
            let st = i;
            while i < chs.len() && (chs[i].is_ascii_digit() || chs[i] == '.') { i += 1; }
            let num: f64 = chs[st..i].iter().collect::<String>().parse().map_err(|_| "数字格式无效")?;
            raw.push(Tok::Num(num));
        } else if c.is_ascii_alphabetic() {
            let st = i;
            while i < chs.len() && chs[i].is_ascii_alphabetic() { i += 1; }
            let id: String = chs[st..i].iter().collect();
            let low = id.to_ascii_lowercase();
            match low.as_str() {
                "x" | "t" => raw.push(Tok::Var),
                "pi" => raw.push(Tok::Num(PI)),
                "e" => raw.push(Tok::Num(E)),
                "sin"|"cos"|"tan"|"arcsin"|"arccos"|"arctan"|"asin"|"acos"|"atan"|
                "sinh"|"cosh"|"tanh"|"ln"|"log"|"sqrt"|"abs"|"exp" => raw.push(Tok::Ident(low)),
                _ => {
                    // Split implicit products like "ex" or "2x"
                    for ch in low.chars() {
                        match ch {
                            'x' | 't' => raw.push(Tok::Var),
                            'e' => raw.push(Tok::Num(E)),
                            _ => return Err(format!("暂不支持未知符号「{id}」绘图")),
                        }
                    }
                }
            }
        } else {
            match c {
                '+' => raw.push(Tok::Plus),
                '-' => raw.push(Tok::Minus),
                '*' => raw.push(Tok::Star),
                '/' => raw.push(Tok::Slash),
                '^' => raw.push(Tok::Caret),
                '(' | '[' => raw.push(Tok::LParen),
                ')' | ']' => raw.push(Tok::RParen),
                _ => return Err(format!("无法绘图字符「{c}」")),
            }
            i += 1;
        }
    }
    // Insert implicit multiplication (e.g. 2x -> 2*x, x(x+1) -> x*(x+1), 2sin(x) -> 2*sin(x))
    let mut out = Vec::with_capacity(raw.len() * 2);
    for tok in raw {
        if let Some(prev) = out.last() {
            let prev_val = matches!(prev, Tok::Num(_) | Tok::Var | Tok::RParen);
            let cur_val = matches!(tok, Tok::Num(_) | Tok::Var | Tok::LParen | Tok::Ident(_));
            if prev_val && cur_val {
                out.push(Tok::Star);
            }
        }
        out.push(tok);
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub enum Expr {
    Num(f64),
    Var,
    Neg(Box<Expr>),
    Bin(char, Box<Expr>, Box<Expr>),
    Call(String, Box<Expr>),
}

impl Expr {
    pub fn parse(src: &str) -> Result<Self, String> {
        let toks = tokenize(src)?;
        if toks.is_empty() { return Err("公式为空，无法生成图像".into()); }
        let mut p = Parser { toks, pos: 0 };
        let e = p.parse_add()?;
        if p.pos < p.toks.len() { return Err("公式语法不完整".into()); }
        Ok(e)
    }

    pub fn eval(&self, x: f64) -> f64 {
        match self {
            Expr::Num(v) => *v,
            Expr::Var => x,
            Expr::Neg(a) => -a.eval(x),
            Expr::Bin(op, a, b) => {
                let va = a.eval(x);
                let vb = b.eval(x);
                match op {
                    '+' => va + vb,
                    '-' => va - vb,
                    '*' => va * vb,
                    '/' => if vb.abs() < 1e-12 { f64::NAN } else { va / vb },
                    '^' => va.powf(vb),
                    _ => f64::NAN,
                }
            }
            Expr::Call(name, a) => {
                let v = a.eval(x);
                match name.as_str() {
                    "sin" => v.sin(),
                    "cos" => v.cos(),
                    "tan" => v.tan(),
                    "arcsin" | "asin" => v.asin(),
                    "arccos" | "acos" => v.acos(),
                    "arctan" | "atan" => v.atan(),
                    "sinh" => v.sinh(),
                    "cosh" => v.cosh(),
                    "tanh" => v.tanh(),
                    "ln" => if v > 0.0 { v.ln() } else { f64::NAN },
                    "log" => if v > 0.0 { v.log10() } else { f64::NAN },
                    "sqrt" => if v >= 0.0 { v.sqrt() } else { f64::NAN },
                    "abs" => v.abs(),
                    "exp" => v.exp(),
                    _ => f64::NAN,
                }
            }
        }
    }
}

struct Parser { toks: Vec<Tok>, pos: usize }
impl Parser {
    fn peek(&self) -> Option<&Tok> { self.toks.get(self.pos) }
    fn parse_add(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_mul()?;
        while let Some(t) = self.peek() {
            let op = match t { Tok::Plus => '+', Tok::Minus => '-', _ => break };
            self.pos += 1;
            left = Expr::Bin(op, Box::new(left), Box::new(self.parse_mul()?));
        }
        Ok(left)
    }
    fn parse_mul(&mut self) -> Result<Expr, String> {
        let mut left = self.parse_unary()?;
        while let Some(t) = self.peek() {
            let op = match t { Tok::Star => '*', Tok::Slash => '/', _ => break };
            self.pos += 1;
            left = Expr::Bin(op, Box::new(left), Box::new(self.parse_unary()?));
        }
        Ok(left)
    }
    fn parse_unary(&mut self) -> Result<Expr, String> {
        match self.peek() {
            Some(Tok::Plus) => { self.pos += 1; self.parse_unary() }
            Some(Tok::Minus) => { self.pos += 1; Ok(Expr::Neg(Box::new(self.parse_unary()?))) }
            _ => self.parse_pow(),
        }
    }
    fn parse_pow(&mut self) -> Result<Expr, String> {
        let base = self.parse_primary()?;
        if matches!(self.peek(), Some(Tok::Caret)) {
            self.pos += 1;
            let exp = self.parse_unary()?;
            return Ok(Expr::Bin('^', Box::new(base), Box::new(exp)));
        }
        Ok(base)
    }
    fn parse_primary(&mut self) -> Result<Expr, String> {
        match self.peek().cloned() {
            Some(Tok::Num(v)) => { self.pos += 1; Ok(Expr::Num(v)) }
            Some(Tok::Var) => { self.pos += 1; Ok(Expr::Var) }
            Some(Tok::Ident(name)) => {
                self.pos += 1;
                let arg = if matches!(self.peek(), Some(Tok::LParen)) {
                    self.pos += 1;
                    let e = self.parse_add()?;
                    if !matches!(self.peek(), Some(Tok::RParen)) { return Err("缺少右括号".into()); }
                    self.pos += 1;
                    e
                } else {
                    self.parse_unary()?
                };
                Ok(Expr::Call(name, Box::new(arg)))
            }
            Some(Tok::LParen) => {
                self.pos += 1;
                let e = self.parse_add()?;
                if !matches!(self.peek(), Some(Tok::RParen)) { return Err("缺少右括号".into()); }
                self.pos += 1;
                Ok(e)
            }
            _ => Err("公式不完整，无法生成一元函数图像".into()),
        }
    }
}
