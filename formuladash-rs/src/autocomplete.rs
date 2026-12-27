use crate::ast::*;

#[derive(Clone, Debug)]
pub struct Suggestion {
    pub preview: String,
    pub desc: String,
    pub frag: Vec<Elem>,
}

fn n(node: Node) -> Elem { Elem::Node(Box::new(node)) }
fn t(s: &str) -> Elem { Elem::Text(s.to_string()) }
fn paren(body: Vec<Elem>) -> Elem { n(Node::Paren { l: '(', r: ')', body: normalize_cont(body) }) }
fn frac(num: Vec<Elem>, den: Vec<Elem>) -> Elem { n(Node::Frac { num: normalize_cont(num), den: normalize_cont(den) }) }
fn sqrt(body: Vec<Elem>) -> Elem { n(Node::Sqrt { body: normalize_cont(body) }) }
fn sup(base: Vec<Elem>, sp: Vec<Elem>) -> Elem { n(Node::Sup { base: normalize_cont(base), sup: normalize_cont(sp) }) }
fn sub(base: Vec<Elem>, sb: Vec<Elem>) -> Elem { n(Node::Sub { base: normalize_cont(base), sub: normalize_cont(sb) }) }
fn func(name: &str, arg: Vec<Elem>, base: Option<Vec<Elem>>) -> Elem {
    n(Node::Func { name: name.into(), base: base.map(normalize_cont), arg: normalize_cont(arg) })
}
fn big(kind: BigOpKind, lo: Vec<Elem>, hi: Vec<Elem>, body: Vec<Elem>) -> Elem {
    n(Node::BigOp { kind, lo: normalize_cont(lo), hi: normalize_cont(hi), body: normalize_cont(body) })
}
fn lim(sb: Vec<Elem>, body: Vec<Elem>) -> Elem {
    n(Node::Lim { sub: normalize_cont(sb), body: normalize_cont(body) })
}

struct Entry {
    keys: &'static [&'static str],
    preview: &'static str,
    desc: &'static str,
    build: fn() -> Vec<Elem>,
}

fn static_entries() -> Vec<Entry> {
    vec![
        // Functions & Trig
        Entry { keys: &["sin", "sine"], preview: "sin(□)", desc: "正弦函数", build: || vec![func("sin", vec![], None)] },
        Entry { keys: &["sin", "sinx"], preview: "sin(x)", desc: "正弦 sin(x)", build: || vec![func("sin", vec![t("x")], None)] },
        Entry { keys: &["sin", "sin2"], preview: "sin²(x)", desc: "正弦平方", build: || vec![sup(vec![t("sin")], vec![t("2")]), paren(vec![t("x")])] },
        Entry { keys: &["sin", "trig"], preview: "sin²x + cos²x = 1", desc: "三角恒等式", build: || vec![sup(vec![t("sin")], vec![t("2")]), t("x + "), sup(vec![t("cos")], vec![t("2")]), t("x = 1")] },
        Entry { keys: &["cos", "cosine"], preview: "cos(□)", desc: "余弦函数", build: || vec![func("cos", vec![], None)] },
        Entry { keys: &["cos", "cosx"], preview: "cos(x)", desc: "余弦 cos(x)", build: || vec![func("cos", vec![t("x")], None)] },
        Entry { keys: &["tan", "tg"], preview: "tan(□)", desc: "正切函数", build: || vec![func("tan", vec![], None)] },
        Entry { keys: &["tan", "tanx"], preview: "tan(x)", desc: "正切 tan(x)", build: || vec![func("tan", vec![t("x")], None)] },
        Entry { keys: &["arcsin", "asin"], preview: "arcsin(□)", desc: "反正弦", build: || vec![func("arcsin", vec![], None)] },
        Entry { keys: &["arccos", "acos"], preview: "arccos(□)", desc: "反余弦", build: || vec![func("arccos", vec![], None)] },
        Entry { keys: &["arctan", "atan"], preview: "arctan(□)", desc: "反正切", build: || vec![func("arctan", vec![], None)] },
        Entry { keys: &["log"], preview: "log_□(□)", desc: "对数函数", build: || vec![func("log", vec![], Some(vec![]))] },
        Entry { keys: &["log", "log2"], preview: "log₂(x)", desc: "以2为底对数", build: || vec![func("log", vec![t("x")], Some(vec![t("2")]))] },
        Entry { keys: &["ln", "lnx"], preview: "ln(□)", desc: "自然对数", build: || vec![func("ln", vec![], None)] },
        Entry { keys: &["ln", "lnx"], preview: "ln(x)", desc: "自然对数 ln(x)", build: || vec![func("ln", vec![t("x")], None)] },
        Entry { keys: &["exp", "ex"], preview: "e^x", desc: "自然指数", build: || vec![sup(vec![t("e")], vec![t("x")])] },
        Entry { keys: &["exp", "ex"], preview: "e^□", desc: "e 的幂次", build: || vec![sup(vec![t("e")], vec![])] },
        Entry { keys: &["exp", "ex", "gauss"], preview: "e^(-x²)", desc: "高斯指数", build: || vec![sup(vec![t("e")], vec![t("-"), sup(vec![t("x")], vec![t("2")])])] },
        Entry { keys: &["exp", "ex", "euler"], preview: "e^(iπ) + 1 = 0", desc: "欧拉恒等式", build: || vec![sup(vec![t("e")], vec![t("iπ")]), t(" + 1 = 0")] },
        Entry { keys: &["euler"], preview: "e^(iθ) = cosθ + i sinθ", desc: "欧拉公式", build: || vec![sup(vec![t("e")], vec![t("iθ")]), t(" = "), func("cos", vec![t("θ")], None), t(" + i"), func("sin", vec![t("θ")], None)] },

        // Calculus
        Entry { keys: &["lim", "limit"], preview: "lim_{x→0} □", desc: "x趋于0极限", build: || vec![lim(vec![t("x→0")], vec![])] },
        Entry { keys: &["lim", "limit"], preview: "lim_{x→∞} □", desc: "x趋于∞极限", build: || vec![lim(vec![t("x→∞")], vec![])] },
        Entry { keys: &["lim", "limit"], preview: "lim_{n→∞} □", desc: "数列极限", build: || vec![lim(vec![t("n→∞")], vec![])] },
        Entry { keys: &["lim", "limit"], preview: "lim_{□} □", desc: "自定义极限", build: || vec![lim(vec![], vec![])] },
        Entry { keys: &["lim"], preview: "lim_{x→0} sin(x)/x = 1", desc: "重要极限", build: || vec![lim(vec![t("x→0")], vec![frac(vec![func("sin", vec![t("x")], None)], vec![t("x")])]), t(" = 1")] },
        Entry { keys: &["sum", "sigma"], preview: "∑_{i=1}^{n} □", desc: "1到n求和", build: || vec![big(BigOpKind::Sum, vec![t("i=1")], vec![t("n")], vec![])] },
        Entry { keys: &["sum"], preview: "∑_{k=0}^{∞} □", desc: "无穷级数", build: || vec![big(BigOpKind::Sum, vec![t("k=0")], vec![t("∞")], vec![])] },
        Entry { keys: &["sum"], preview: "∑_{□}^{□} □", desc: "自定义求和", build: || vec![big(BigOpKind::Sum, vec![], vec![], vec![])] },
        Entry { keys: &["int", "jifen"], preview: "∫_{□}^{□} □", desc: "定积分模板", build: || vec![big(BigOpKind::Int, vec![], vec![], vec![])] },
        Entry { keys: &["int", "jifen"], preview: "∫_{a}^{b} f(x) dx", desc: "区间定积分", build: || vec![big(BigOpKind::Int, vec![t("a")], vec![t("b")], vec![t("f"), paren(vec![t("x")]), t("dx")])] },
        Entry { keys: &["int", "gauss"], preview: "∫_{-∞}^{∞} e^(-x²) dx = √π", desc: "高斯积分", build: || vec![big(BigOpKind::Int, vec![t("-∞")], vec![t("∞")], vec![sup(vec![t("e")], vec![t("-"), sup(vec![t("x")], vec![t("2")])]), t("dx")]), t(" = "), sqrt(vec![t("π")])] },
        Entry { keys: &["prod"], preview: "∏_{i=1}^{n} □", desc: "1到n连乘", build: || vec![big(BigOpKind::Prod, vec![t("i=1")], vec![t("n")], vec![])] },
        Entry { keys: &["dydx", "dy", "diff"], preview: "dy / dx", desc: "一阶导数", build: || vec![frac(vec![t("dy")], vec![t("dx")])] },
        Entry { keys: &["dydx", "dy", "d2y"], preview: "d²y / dx²", desc: "二阶导数", build: || vec![frac(vec![sup(vec![t("d")], vec![t("2")]), t("y")], vec![t("d"), sup(vec![t("x")], vec![t("2")])])] },
        Entry { keys: &["dx", "diff"], preview: "d/dx □", desc: "求导算子", build: || vec![frac(vec![t("d")], vec![t("dx")]), t(" ")] },
        Entry { keys: &["dx", "dy", "partial", "par"], preview: "∂y / ∂x", desc: "偏导数", build: || vec![frac(vec![t("∂y")], vec![t("∂x")])] },

        // Fractions, Roots, Cases, Matrices
        Entry { keys: &["frac", "div"], preview: "□ / □", desc: "分式模板", build: || vec![frac(vec![], vec![])] },
        Entry { keys: &["1x", "inv"], preview: "1 / x", desc: "倒数 1/x", build: || vec![frac(vec![t("1")], vec![t("x")])] },
        Entry { keys: &["1x", "inv"], preview: "1 / □", desc: "倒数模板", build: || vec![frac(vec![t("1")], vec![])] },
        Entry { keys: &["sqrt", "gen"], preview: "√□", desc: "平方根", build: || vec![sqrt(vec![])] },
        Entry { keys: &["sqrt"], preview: "√(x² + y²)", desc: "欧氏距离", build: || vec![sqrt(vec![sup(vec![t("x")], vec![t("2")]), t(" + "), sup(vec![t("y")], vec![t("2")])])] },
        Entry { keys: &["sqrt", "quad", "abc"], preview: "(-b ± √(b²-4ac)) / 2a", desc: "二次求根公式", build: || vec![frac(vec![t("-b ± "), sqrt(vec![sup(vec![t("b")], vec![t("2")]), t(" - 4ac")])], vec![t("2a")])] },
        Entry { keys: &["abs"], preview: "|□|", desc: "绝对值", build: || vec![n(Node::Paren { l: '|', r: '|', body: empty_cont() })] },
        Entry { keys: &["cases", "fcz", "eqs", "sys"], preview: "{ 2行方程组", desc: "大括号2行方程组", build: || vec![n(Node::new_cases(2, None))] },
        Entry { keys: &["cases", "fcz", "eqs", "sys"], preview: "{ 3行方程组", desc: "大括号3行方程组", build: || vec![n(Node::new_cases(3, None))] },
        Entry { keys: &["cases", "fcz", "piece"], preview: "f(x) = { 分段函数", desc: "分段函数", build: || vec![t("f"), paren(vec![t("x")]), t(" = "), n(Node::new_cases(2, None))] },
        Entry { keys: &["mat", "matrix", "bmat"], preview: "[ 2×2 矩阵 ]", desc: "2×2 方括号矩阵", build: || vec![n(Node::new_matrix(2, 2, MatrixEnv::BMatrix))] },
        Entry { keys: &["mat", "matrix", "bmat"], preview: "[ 3×3 矩阵 ]", desc: "3×3 方括号矩阵", build: || vec![n(Node::new_matrix(3, 3, MatrixEnv::BMatrix))] },
        Entry { keys: &["mat", "pmat"], preview: "( 2×2 矩阵 )", desc: "2×2 圆括号矩阵", build: || vec![n(Node::new_matrix(2, 2, MatrixEnv::PMatrix))] },
        Entry { keys: &["det", "vmat", "mat"], preview: "| 2×2 行列式 |", desc: "2×2 行列式", build: || vec![n(Node::new_matrix(2, 2, MatrixEnv::VMatrix))] },
        Entry { keys: &["det", "vmat"], preview: "| 3×3 行列式 |", desc: "3×3 行列式", build: || vec![n(Node::new_matrix(3, 3, MatrixEnv::VMatrix))] },
        Entry { keys: &["vec", "mat"], preview: "[ 2×1 列向量 ]", desc: "二维列向量", build: || vec![n(Node::new_matrix(2, 1, MatrixEnv::BMatrix))] },
        Entry { keys: &["10x"], preview: "10^x", desc: "10的x次幂", build: || vec![sup(vec![t("10")], vec![t("x")])] },
        Entry { keys: &["pyth", "a2"], preview: "a² + b² = c²", desc: "勾股定理", build: || vec![sup(vec![t("a")], vec![t("2")]), t(" + "), sup(vec![t("b")], vec![t("2")]), t(" = "), sup(vec![t("c")], vec![t("2")])] },
        Entry { keys: &["quad", "ax2"], preview: "ax² + bx + c = 0", desc: "一元二次方程", build: || vec![t("a"), sup(vec![t("x")], vec![t("2")]), t(" + bx + c = 0")] },

        // Greek, Physics, EE & Common Symbols
        Entry { keys: &["alpha"], preview: "α", desc: "alpha", build: || vec![t("α")] },
        Entry { keys: &["beta"], preview: "β", desc: "beta", build: || vec![t("β")] },
        Entry { keys: &["gamma"], preview: "γ", desc: "gamma", build: || vec![t("γ")] },
        Entry { keys: &["gamma"], preview: "Γ", desc: "大写 Gamma", build: || vec![t("Γ")] },
        Entry { keys: &["delta"], preview: "δ", desc: "delta", build: || vec![t("δ")] },
        Entry { keys: &["delta"], preview: "Δ", desc: "增量 Delta", build: || vec![t("Δ")] },
        Entry { keys: &["epsilon", "eps"], preview: "ε", desc: "epsilon", build: || vec![t("ε")] },
        Entry { keys: &["eps0"], preview: "ε₀", desc: "真空介电常数", build: || vec![sub(vec![t("ε")], vec![t("0")])] },
        Entry { keys: &["theta"], preview: "θ", desc: "theta", build: || vec![t("θ")] },
        Entry { keys: &["lambda", "lam"], preview: "λ", desc: "lambda", build: || vec![t("λ")] },
        Entry { keys: &["mu"], preview: "μ", desc: "mu", build: || vec![t("μ")] },
        Entry { keys: &["mu0"], preview: "μ₀", desc: "真空磁导率", build: || vec![sub(vec![t("μ")], vec![t("0")])] },
        Entry { keys: &["pi"], preview: "π", desc: "圆周率 pi", build: || vec![t("π")] },
        Entry { keys: &["pi"], preview: "2π", desc: "2π", build: || vec![t("2π")] },
        Entry { keys: &["rho"], preview: "ρ", desc: "rho", build: || vec![t("ρ")] },
        Entry { keys: &["sigma"], preview: "σ", desc: "sigma", build: || vec![t("σ")] },
        Entry { keys: &["sigma"], preview: "Σ", desc: "大写 Sigma", build: || vec![t("Σ")] },
        Entry { keys: &["tau"], preview: "τ", desc: "tau", build: || vec![t("τ")] },
        Entry { keys: &["phi"], preview: "φ", desc: "phi", build: || vec![t("φ")] },
        Entry { keys: &["phi"], preview: "Φ", desc: "磁通 Phi", build: || vec![t("Φ")] },
        Entry { keys: &["psi"], preview: "ψ", desc: "psi", build: || vec![t("ψ")] },
        Entry { keys: &["omega"], preview: "ω", desc: "omega", build: || vec![t("ω")] },
        Entry { keys: &["omega", "ohm"], preview: "Ω", desc: "欧姆 Omega", build: || vec![t("Ω")] },
        Entry { keys: &["ohm"], preview: "kΩ", desc: "千欧 kΩ", build: || vec![t("kΩ")] },
        Entry { keys: &["hbar", "hb"], preview: "ℏ", desc: "约化普朗克常数", build: || vec![t("ℏ")] },
        Entry { keys: &["hbar", "hb"], preview: "ℏω", desc: "光子能量", build: || vec![t("ℏω")] },
        Entry { keys: &["jw", "jomega"], preview: "jω", desc: "复频域 jω", build: || vec![t("jω")] },
        Entry { keys: &["jw", "jomega"], preview: "jωL", desc: "感抗 jωL", build: || vec![t("jωL")] },
        Entry { keys: &["jw", "jomega"], preview: "1 / (jωC)", desc: "容抗 1/(jωC)", build: || vec![frac(vec![t("1")], vec![t("jωC")])] },
        Entry { keys: &["ang", "pha"], preview: "∠", desc: "相角 / 角度", build: || vec![t("∠")] },
        Entry { keys: &["ang", "pha"], preview: "U∠φ", desc: "电压相量", build: || vec![t("U∠φ")] },
        Entry { keys: &["ang", "pha"], preview: "I∠θ", desc: "电流相量", build: || vec![t("I∠θ")] },
        Entry { keys: &["para", "bing"], preview: "∥", desc: "并联 / 平行", build: || vec![t("∥")] },
        Entry { keys: &["para", "bing"], preview: "R₁ ∥ R₂", desc: "电阻并联", build: || vec![sub(vec![t("R")], vec![t("1")]), t(" ∥ "), sub(vec![t("R")], vec![t("2")])] },
        Entry { keys: &["ac"], preview: "∿", desc: "交流电 AC", build: || vec![t("∿")] },
        Entry { keys: &["iiint"], preview: "∭", desc: "三重积分", build: || vec![t("∭")] },
        Entry { keys: &["oiint"], preview: "∯", desc: "闭曲面积分", build: || vec![t("∯")] },
        Entry { keys: &["inf", "infty"], preview: "∞", desc: "无穷大", build: || vec![t("∞")] },
        Entry { keys: &["pm"], preview: "±", desc: "正负号", build: || vec![t("±")] },
        Entry { keys: &["neq", "ne"], preview: "≠", desc: "不等于", build: || vec![t("≠")] },
        Entry { keys: &["leq", "le"], preview: "≤", desc: "小于等于", build: || vec![t("≤")] },
        Entry { keys: &["geq", "ge"], preview: "≥", desc: "大于等于", build: || vec![t("≥")] },
        Entry { keys: &["approx", "ap"], preview: "≈", desc: "约等于", build: || vec![t("≈")] },
        Entry { keys: &["to", "arr"], preview: "→", desc: "趋近 / 映射", build: || vec![t("→")] },
        Entry { keys: &["in"], preview: "∈", desc: "属于", build: || vec![t("∈")] },
        Entry { keys: &["partial", "par"], preview: "∂", desc: "偏导符号", build: || vec![t("∂")] },
        Entry { keys: &["nabla", "grad"], preview: "∇", desc: "梯度算子", build: || vec![t("∇")] },
    ]
}

fn dynamic_suggestions(tok: &str) -> Vec<Suggestion> {
    let mut out = Vec::new();
    let chs: Vec<char> = tok.chars().collect();
    if chs.len() == 2 {
        let (c0, c1) = (chs[0], chs[1]);
        // Function shorthand: fx, gx, hx, yx, px, qx, ft, xt, yt, fn
        if matches!(c0, 'f'|'g'|'h'|'p'|'q'|'y'|'F'|'G'|'H'|'P') && matches!(c1, 'x'|'t'|'y'|'n') {
            let f = c0.to_string();
            let v = c1.to_string();
            out.push(Suggestion { preview: format!("{f}({v})"), desc: "公式函数体".into(), frag: vec![t(&f), paren(vec![t(&v)])] });
            out.push(Suggestion { preview: format!("{f}({v}) = "), desc: "函数定义式".into(), frag: vec![t(&f), paren(vec![t(&v)]), t(" = ")] });
            out.push(Suggestion { preview: format!("{f}′({v})"), desc: "一阶导数".into(), frag: vec![t(&format!("{f}′")), paren(vec![t(&v)])] });
            out.push(Suggestion { preview: format!("{f}″({v})"), desc: "二阶导数".into(), frag: vec![t(&format!("{f}″")), paren(vec![t(&v)])] });
            out.push(Suggestion { preview: format!("∫ {f}({v}) d{v}"), desc: "不定积分".into(), frag: vec![t("∫"), t(&f), paren(vec![t(&v)]), t(&format!(" d{v}"))] });
            out.push(Suggestion { preview: format!("∫_a^b {f}({v}) d{v}"), desc: "区间定积分".into(), frag: vec![big(BigOpKind::Int, vec![t("a")], vec![t("b")], vec![t(&f), paren(vec![t(&v)]), t(&format!("d{v}"))])] });
            out.push(Suggestion { preview: format!("lim_{{{v}→0}} {f}({v})"), desc: "函数极限".into(), frag: vec![lim(vec![t(&format!("{v}→0"))], vec![t(&f), paren(vec![t(&v)])])] });
            out.push(Suggestion { preview: format!("d{f}({v}) / d{v}"), desc: "导数分式".into(), frag: vec![frac(vec![t("d"), t(&f), paren(vec![t(&v)])], vec![t(&format!("d{v}"))])] });
            return out;
        }
        // Power shorthand: x2, x3, a2..
        if c0.is_ascii_alphabetic() && matches!(c1, '2'..='9') {
            let b = c0.to_string();
            let p = c1.to_string();
            let sup_c = match c1 { '2'=>'²','3'=>'³','4'=>'⁴','5'=>'⁵','6'=>'⁶','7'=>'⁷','8'=>'⁸',_=>'⁹' };
            out.push(Suggestion { preview: format!("{b}{sup_c}"), desc: format!("{b}的{p}次方"), frag: vec![sup(vec![t(&b)], vec![t(&p)])] });
            out.push(Suggestion { preview: format!("{b}_{p}"), desc: format!("下标 {b}_{p}"), frag: vec![sub(vec![t(&b)], vec![t(&p)])] });
            if c0 == 'x' && c1 == '2' {
                out.push(Suggestion { preview: "x² + y² = r²".into(), desc: "圆方程".into(), frag: vec![sup(vec![t("x")], vec![t("2")]), t(" + "), sup(vec![t("y")], vec![t("2")]), t(" = "), sup(vec![t("r")], vec![t("2")])] });
            }
            return out;
        }
        if c0.is_ascii_alphabetic() && matches!(c1, '0'|'1') {
            let b = c0.to_string();
            let d = c1.to_string();
            out.push(Suggestion { preview: format!("{b}_{d}"), desc: format!("下标 {b}_{d}"), frag: vec![sub(vec![t(&b)], vec![t(&d)])] });
            out.push(Suggestion { preview: format!("{b}^{d}"), desc: format!("上标 {b}^{d}"), frag: vec![sup(vec![t(&b)], vec![t(&d)])] });
            return out;
        }
        if c0.is_ascii_alphabetic() && matches!(c1, 'n'|'i'|'j'|'k') {
            let low = tok.to_ascii_lowercase();
            if !matches!(low.as_str(), "in"|"ln"|"an"|"on"|"pi"|"si"|"fi") {
                let b = c0.to_string();
                let s = c1.to_string();
                out.push(Suggestion { preview: format!("{b}^{s}"), desc: format!("上标 {b}^{s}"), frag: vec![sup(vec![t(&b)], vec![t(&s)])] });
                out.push(Suggestion { preview: format!("{b}_{s}"), desc: format!("下标 {b}_{s}"), frag: vec![sub(vec![t(&b)], vec![t(&s)])] });
                return out;
            }
        }
    } else if chs.len() == 3 {
        let (c0, c1, c2) = (chs[0], chs[1], chs[2]);
        if matches!(c0, 'f'|'g'|'h'|'p'|'q'|'F'|'G'|'H') && matches!(c1, 'x'|'y'|'t') && matches!(c2, 'y'|'z'|'s') {
            let f = c0.to_string();
            let a = c1.to_string();
            let b = c2.to_string();
            out.push(Suggestion { preview: format!("{f}({a}, {b})"), desc: "二元函数".into(), frag: vec![t(&f), paren(vec![t(&format!("{a}, {b}"))])] });
            out.push(Suggestion { preview: format!("{f}({a}, {b}) = "), desc: "二元定义".into(), frag: vec![t(&f), paren(vec![t(&format!("{a}, {b}"))]), t(" = ")] });
            out.push(Suggestion { preview: format!("∂{f}/∂{a}"), desc: "偏导数".into(), frag: vec![frac(vec![t(&format!("∂{f}"))], vec![t(&format!("∂{a}"))])] });
            return out;
        }
    }
    out
}

pub fn suggest_formulas(raw_token: &str, limit: usize) -> Vec<Suggestion> {
    if raw_token.is_empty() {
        return Vec::new();
    }
    let slash = raw_token.starts_with('\\');
    let tok = if slash { &raw_token[1..] } else { raw_token };
    if tok.is_empty() || (!slash && tok.len() < 2) {
        return Vec::new();
    }
    let low = tok.to_ascii_lowercase();
    let mut res = Vec::new();
    let mut push_uniq = |item: Suggestion| {
        if res.len() < limit && !res.iter().any(|r: &Suggestion| r.preview == item.preview) {
            res.push(item);
        }
    };

    if !slash {
        for item in dynamic_suggestions(tok) {
            push_uniq(item);
        }
    }
    let entries = static_entries();
    for e in &entries {
        if e.keys.iter().any(|&k| k == low) {
            push_uniq(Suggestion { preview: e.preview.into(), desc: e.desc.into(), frag: (e.build)() });
        }
    }
    for e in &entries {
        if e.keys.iter().any(|&k| k.starts_with(&low)) {
            push_uniq(Suggestion { preview: e.preview.into(), desc: e.desc.into(), frag: (e.build)() });
        }
    }
    res
}
