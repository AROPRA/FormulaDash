use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct SymbolItem {
    pub text: String,
    pub label: String,
    pub back: usize,
}

#[derive(Clone, Debug)]
pub struct Category {
    pub name: &'static str,
    pub items: Vec<SymbolItem>,
}

fn s(text: &str, label: &str, back: usize) -> SymbolItem {
    SymbolItem {
        text: text.to_string(),
        label: label.to_string(),
        back,
    }
}

pub fn build_categories() -> Vec<Category> {
    vec![
        Category {
            name: "常用",
            items: vec![
                s("×", "乘号 times multiply 乘", 0),
                s("÷", "除号 divide 除", 0),
                s("±", "正负号 plus minus 正负", 0),
                s("∓", "负正号", 0),
                s("≠", "不等于 not equal neq", 0),
                s("≈", "约等于 approximate", 0),
                s("≡", "恒等于 equivalent 全等", 0),
                s("≤", "小于等于 leq", 0),
                s("≥", "大于等于 geq", 0),
                s("≪", "远小于", 0),
                s("≫", "远大于", 0),
                s("∝", "正比于 proportional", 0),
                s("≃", "渐近等于", 0),
                s("≅", "全同 congruent", 0),
                s("∞", "无穷 infinity 无限", 0),
                s("∑", "求和 sum", 0),
                s("∏", "求积 product", 0),
                s("∫", "积分 integral", 0),
                s("∮", "环路积分 contour", 0),
                s("∬", "二重积分", 0),
                s("∭", "三重积分 体积分 iiint", 0),
                s("∯", "闭曲面积分 高斯定理 oiint", 0),
                s("∂", "偏导 partial", 0),
                s("∇", "nabla 梯度 del", 0),
                s("∆", "增量 delta", 0),
                s("ℏ", "约化普朗克常数 hbar 量子", 0),
                s("Å", "埃 angstrom 波长", 0),
                s("°", "度 degree 角度", 0),
                s("℃", "摄氏度", 0),
                s("∠", "相角 角 angle 相量", 0),
                s("∥", "并联 平行 parallel 电阻并联", 0),
                s("⊥", "垂直 接地 perpendicular", 0),
                s("∿", "交流电 AC 正弦波", 0),
                s("·", "点乘 dot", 0),
                s("∘", "复合 compose", 0),
                s("⊗", "张量积 tensor", 0),
                s("⊕", "直和 xor", 0),
                s("∅", "空集 empty set", 0),
                s("!", "阶乘 factorial", 0),
            ],
        },
        Category {
            name: "希腊字母",
            items: vec![
                s("α", "alpha 阿尔法", 0), s("β", "beta 贝塔", 0), s("γ", "gamma 伽马", 0),
                s("δ", "delta 德尔塔", 0), s("ε", "epsilon 艾普西龙", 0), s("ζ", "zeta 泽塔", 0),
                s("η", "eta 艾塔", 0), s("θ", "theta 西塔", 0), s("ι", "iota 约塔", 0),
                s("κ", "kappa 卡帕", 0), s("λ", "lambda 拉姆达", 0), s("μ", "mu 缪", 0),
                s("ν", "nu 纽", 0), s("ξ", "xi 克西", 0), s("π", "pi 派", 0),
                s("ρ", "rho 柔", 0), s("σ", "sigma 西格玛", 0), s("τ", "tau 陶", 0),
                s("υ", "upsilon 宇普西龙", 0), s("φ", "phi 斐", 0), s("χ", "chi 希", 0),
                s("ψ", "psi 普西", 0), s("ω", "omega 欧米伽", 0), s("ϑ", "vartheta 变体theta", 0),
                s("Γ", "Gamma 大写伽马", 0), s("Δ", "Delta 大写德尔塔 增量", 0), s("Θ", "Theta 大写西塔", 0),
                s("Λ", "Lambda 大写拉姆达", 0), s("Ξ", "Xi 大写克西", 0), s("Π", "Pi 大写派", 0),
                s("Σ", "Sigma 大写西格玛 求和", 0), s("Φ", "Phi 大写斐", 0), s("Ψ", "Psi 大写普西", 0),
                s("Ω", "Omega 大写欧米伽 欧姆", 0),
            ],
        },
        Category {
            name: "上标",
            items: vec![
                s("⁰", "上标0", 0), s("¹", "上标1 一次", 0), s("²", "上标2 平方 square", 0),
                s("³", "上标3 立方 cube", 0), s("⁴", "上标4", 0), s("⁵", "上标5", 0),
                s("⁶", "上标6", 0), s("⁷", "上标7", 0), s("⁸", "上标8", 0), s("⁹", "上标9", 0),
                s("⁺", "上标正号", 0), s("⁻", "上标负号 minus", 0), s("⁼", "上标等号", 0),
                s("⁽", "上标左括号", 0), s("⁾", "上标右括号", 0), s("ⁿ", "上标n 次方", 0),
                s("ⁱ", "上标i", 0), s("ᵀ", "上标T 转置 transpose", 0),
                s("ᵃ", "上标a", 0), s("ᵇ", "上标b", 0), s("ᶜ", "上标c", 0), s("ᵈ", "上标d", 0),
                s("ᵉ", "上标e", 0), s("ᶠ", "上标f", 0), s("ᵍ", "上标g", 0), s("ʰ", "上标h", 0),
                s("ʲ", "上标j", 0), s("ᵏ", "上标k", 0), s("ˡ", "上标l", 0), s("ᵐ", "上标m", 0),
                s("ᵒ", "上标o", 0), s("ᵖ", "上标p", 0), s("ʳ", "上标r", 0), s("ˢ", "上标s", 0),
                s("ᵗ", "上标t", 0), s("ᵘ", "上标u", 0), s("ᵛ", "上标v", 0), s("ʷ", "上标w", 0),
                s("ˣ", "上标x", 0), s("ʸ", "上标y", 0), s("ᶻ", "上标z", 0),
            ],
        },
        Category {
            name: "下标",
            items: vec![
                s("₀", "下标0", 0), s("₁", "下标1", 0), s("₂", "下标2", 0), s("₃", "下标3", 0),
                s("₄", "下标4", 0), s("₅", "下标5", 0), s("₆", "下标6", 0), s("₇", "下标7", 0),
                s("₈", "下标8", 0), s("₉", "下标9", 0), s("₊", "下标加号", 0), s("₋", "下标减号", 0),
                s("₌", "下标等号", 0), s("₍", "下标左括号", 0), s("₎", "下标右括号", 0),
                s("ₐ", "下标a", 0), s("ₑ", "下标e", 0), s("ₕ", "下标h", 0), s("ᵢ", "下标i", 0),
                s("ⱼ", "下标j", 0), s("ₖ", "下标k", 0), s("ₗ", "下标l", 0), s("ₘ", "下标m", 0),
                s("ₙ", "下标n", 0), s("ₒ", "下标o", 0), s("ₚ", "下标p", 0), s("ᵣ", "下标r", 0),
                s("ₛ", "下标s", 0), s("ₜ", "下标t", 0), s("ᵤ", "下标u", 0), s("ᵥ", "下标v", 0),
                s("ₓ", "下标x", 0),
            ],
        },
        Category {
            name: "箭头逻辑",
            items: vec![
                s("→", "箭头 arrow 右 to 趋于", 0), s("←", "左箭头 left", 0), s("↑", "上箭头 up", 0),
                s("↓", "下箭头 down", 0), s("↔", "左右箭头 双向", 0), s("⇒", "推出 implies", 0),
                s("⇐", "左双箭头", 0), s("⇔", "等价 iff", 0), s("⟶", "长箭头", 0),
                s("⟹", "长双箭头", 0), s("⟺", "长等价箭头", 0), s("↦", "映射 mapsto", 0),
                s("↗", "右上箭头", 0), s("↘", "右下箭头", 0), s("⇀", "向量箭头", 0),
                s("¬", "非 not", 0), s("∧", "与 and", 0), s("∨", "或 or", 0),
                s("⊕", "异或 xor", 0), s("⊙", "同或", 0), s("⊤", "真 top", 0),
                s("⊥", "假 bottom 垂直", 0), s("⊢", "推导 entails", 0), s("⊨", "逻辑蕴涵", 0),
                s("∀", "任意 forall", 0), s("∃", "存在 exists", 0), s("∄", "不存在", 0),
                s("∴", "所以 therefore", 0), s("∵", "因为 because", 0), s(":=", "定义为", 0),
                s("≔", "定义为", 0), s("†", "伪逆 dagger 共轭转置", 0),
            ],
        },
        Category {
            name: "集合数域",
            items: vec![
                s("∈", "属于 in", 0), s("∉", "不属于 notin", 0), s("∋", "包含元素", 0),
                s("⊂", "真子集 subset", 0), s("⊃", "真包含", 0), s("⊆", "子集 包含于", 0),
                s("⊇", "包含", 0), s("∪", "并集 union", 0), s("∩", "交集 intersection", 0),
                s("∖", "差集", 0), s("∅", "空集", 0), s("ℝ", "实数 real", 0),
                s("ℂ", "复数 complex", 0), s("ℕ", "自然数 natural", 0), s("ℤ", "整数 integer", 0),
                s("ℚ", "有理数 rational", 0), s("ℙ", "素数 概率 P", 0), s("ℍ", "四元数", 0),
                s("ℵ", "阿列夫 aleph", 0), s("𝔼", "期望 expectation", 0), s("ℒ", "拉普拉斯 Laplace", 0),
                s("ℋ", "哈密顿量", 0), s("ℱ", "傅里叶 Fourier", 0),
            ],
        },
        Category {
            name: "分数",
            items: vec![
                s("½", "二分之一", 0), s("⅓", "三分之一", 0), s("⅔", "三分之二", 0),
                s("¼", "四分之一", 0), s("¾", "四分之三", 0), s("⅕", "五分之一", 0),
                s("⅖", "五分之二", 0), s("⅗", "五分之三", 0), s("⅘", "五分之四", 0),
                s("⅙", "六分之一", 0), s("⅚", "六分之五", 0), s("⅛", "八分之一", 0),
                s("⅜", "八分之三", 0), s("⅝", "八分之五", 0), s("⅞", "八分之七", 0),
                s("⅐", "七分之一", 0), s("⅑", "九分之一", 0), s("⅒", "十分之一", 0),
            ],
        },
        Category {
            name: "常用组合",
            items: vec![
                s("x²", "x平方 square", 0), s("xⁿ", "x的n次方", 0), s("xⁱ", "x的i次方", 0),
                s("xₙ", "x下标n", 0), s("aᵢ", "a下标i", 0), s("aᵢⱼ", "a下标ij", 0),
                s("e^{iπ}", "欧拉公式 euler", 0), s("10⁻³", "十的负三次方", 0), s("H₂O", "水", 0),
                s("CO₂", "二氧化碳", 0), s("cm⁻¹", "波数", 0), s("Δx", "增量 delta x", 0),
                s("∂f/∂x", "偏导", 0), s("∂²f/∂x²", "二阶偏导", 0), s("∇²", "拉普拉斯算子", 0),
                s("∇·", "散度 divergence", 0), s("∇×", "旋度 curl", 0), s("f(x)", "函数", 0),
                s("f′", "一阶导数", 0), s("f″", "二阶导数", 0), s("dx/dt", "导数", 0),
                s("Aᵀ", "转置 transpose", 0), s("A⁻¹", "逆矩阵", 0), s("x̄", "均值 mean", 0),
                s("σ²", "方差 variance", 0), s("∑_{i=1}^{n}", "求和 sum", 0), s("∫_0^∞", "定积分", 0),
                s("lim_{x→0}", "极限 limit", 0), s("√(x)", "根号 sqrt", 0), s("⌊x⌋", "向下取整", 0),
                s("⌈x⌉", "向上取整", 0), s("‖x‖", "范数 norm", 0), s("⟨a,b⟩", "内积", 0),
                s("|x|", "绝对值 abs", 0), s("P(A|B)", "条件概率", 0), s("E[X]", "期望", 0),
                s("O(n)", "大O 复杂度", 0), s("Ω(n)", "大Omega", 0), s("Θ(n)", "大Theta", 0),
                s("ℝⁿ", "n维实数空间", 0), s("∠", "角 angle", 0), s("⊥", "垂直", 0), s("∥", "平行", 0),
                s("ℏω", "光子能量 hbar omega", 0), s("ε₀", "真空介电常数 eps0", 0), s("μ₀", "真空磁导率 mu0", 0),
                s("eV", "电子伏特", 0), s("μm", "微米", 0), s("jω", "复频域 电气相量 jw", 0),
                s("jωL", "感抗 电气", 0), s("1/(jωC)", "容抗 电气", 0), s("U∠φ", "电压相量", 0),
                s("I∠θ", "电流相量", 0), s("R₁∥R₂", "电阻并联", 0), s("kΩ", "千欧", 0),
                s("MΩ", "兆欧", 0), s("μF", "微法 电容", 0), s("mH", "毫亨 电感", 0),
            ],
        },
        Category {
            name: "公式模板",
            items: vec![
                s(r"\frac{}{}", "分数 frac", 3), s(r"\sqrt{}", "根号 sqrt", 1),
                s(r"\sqrt[{}]{}", "n次方根", 4), s("^{}", "上标", 1), s("_{}", "下标", 1),
                s("_{}^{}", "上下标", 4), s(r"\sum_{}^{}", "求和 sum", 4),
                s(r"\prod_{}^{}", "求积 prod", 5), s(r"\int_{}^{}", "定积分 int", 4),
                s(r"\lim_{}{}", "极限 limit", 3), s(r"\mathbf{}", "粗体", 1),
                s(r"\mathrm{}", "正体", 1), s(r"\vec{}", "向量 vector", 1),
                s(r"\hat{}", "帽子 hat", 1), s(r"\bar{}", "平均 bar", 1),
                s(r"\dot{}", "导数点 dot", 1), s(r"\log_{}", "对数 log", 1),
                s(r"\begin{bmatrix}a&b\\c&d\end{bmatrix}", "矩阵 bmatrix", 0),
                s(r"\begin{cases}x,&x>0\\0,&\text{else}\end{cases}", "分段函数 cases", 0),
            ],
        },
    ]
}

#[derive(Clone, Debug)]
pub struct UserData {
    pub favorites: Vec<String>,
    pub custom: Vec<SymbolItem>,
    pub auto_paste: bool,
    pub topmost: bool,
    pub shift_insert: bool,
    pub pos: Option<(i32, i32)>,
    pub orb_pos: Option<(i32, i32)>,
}

impl Default for UserData {
    fn default() -> Self {
        Self {
            favorites: vec![
                "×".into(), "÷".into(), "±".into(), "≠".into(), "≈".into(), "≤".into(), "≥".into(),
                "∞".into(), "∑".into(), "∫".into(), "π".into(), "α".into(), "β".into(), "θ".into(),
                "²".into(), "³".into(), "→".into(), "∈".into(), "ℏ".into(), "∠".into(), "∥".into(),
            ],
            custom: Vec::new(),
            auto_paste: true,
            topmost: true,
            shift_insert: false,
            pos: None,
            orb_pos: None,
        }
    }
}

fn data_file_path() -> PathBuf {
    let base = std::env::var("APPDATA").unwrap_or_else(|_| ".".into());
    PathBuf::from(base).join("FormulaPad").join("data_rs.txt")
}

impl UserData {
    pub fn load() -> Self {
        let mut d = Self::default();
        let Ok(txt) = fs::read_to_string(data_file_path()) else {
            return d;
        };
        let mut favs = Vec::new();
        let mut has_fav = false;
        for line in txt.lines() {
            if let Some(rest) = line.strip_prefix("auto_paste=") {
                d.auto_paste = rest.trim() == "1";
            } else if let Some(rest) = line.strip_prefix("shift_insert=") {
                d.shift_insert = rest.trim() == "1";
            } else if let Some(rest) = line.strip_prefix("pos=") {
                let mut it = rest.split(',');
                if let (Some(x), Some(y)) = (it.next().and_then(|v| v.parse().ok()), it.next().and_then(|v| v.parse().ok())) {
                    d.pos = Some((x, y));
                }
            } else if let Some(rest) = line.strip_prefix("orb_pos=") {
                let mut it = rest.split(',');
                if let (Some(x), Some(y)) = (it.next().and_then(|v| v.parse().ok()), it.next().and_then(|v| v.parse().ok())) {
                    d.orb_pos = Some((x, y));
                }
            } else if let Some(rest) = line.strip_prefix("fav=") {
                has_fav = true;
                if !rest.is_empty() {
                    favs.push(rest.to_string());
                }
            } else if let Some(rest) = line.strip_prefix("custom=") {
                let parts: Vec<&str> = rest.splitn(3, '\t').collect();
                if !parts.is_empty() && !parts[0].is_empty() {
                    let lbl = parts.get(1).copied().unwrap_or("");
                    let back = parts.get(2).and_then(|v| v.parse().ok()).unwrap_or(0);
                    d.custom.push(s(parts[0], lbl, back));
                }
            }
        }
        if has_fav {
            d.favorites = favs;
        }
        d.topmost = true; // 启动默认置顶，与 V1.2 一致
        d
    }

    pub fn save(&self) {
        let path = data_file_path();
        if let Some(p) = path.parent() {
            let _ = fs::create_dir_all(p);
        }
        let mut out = String::new();
        out.push_str(&format!("auto_paste={}\n", if self.auto_paste { 1 } else { 0 }));
        out.push_str(&format!("shift_insert={}\n", if self.shift_insert { 1 } else { 0 }));
        if let Some((x, y)) = self.pos {
            out.push_str(&format!("pos={x},{y}\n"));
        }
        if let Some((x, y)) = self.orb_pos {
            out.push_str(&format!("orb_pos={x},{y}\n"));
        }
        for f in &self.favorites {
            out.push_str(&format!("fav={f}\n"));
        }
        for c in &self.custom {
            out.push_str(&format!("custom={}\t{}\t{}\n", c.text.replace('\t', " "), c.label.replace('\t', " "), c.back));
        }
        let _ = fs::write(path, out);
    }
}
