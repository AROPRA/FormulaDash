// FormulaDash-RS Structured Formula AST + LaTeX & Office OMML Serializers + Cursor/Undo Engine

#[derive(Clone, Debug, PartialEq)]
pub enum BigOpKind {
    Int,
    Sum,
    Prod,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MatrixEnv {
    BMatrix, // [ ]
    PMatrix, // ( )
    VMatrix, // | |
    BraceMatrix, // { }
}

impl MatrixEnv {
    pub fn brackets(&self) -> (&'static str, &'static str) {
        match self {
            MatrixEnv::BMatrix => ("[", "]"),
            MatrixEnv::PMatrix => ("(", ")"),
            MatrixEnv::VMatrix => ("|", "|"),
            MatrixEnv::BraceMatrix => ("{", "}"),
        }
    }
    pub fn latex_env(&self) -> &'static str {
        match self {
            MatrixEnv::BMatrix => "bmatrix",
            MatrixEnv::PMatrix => "pmatrix",
            MatrixEnv::VMatrix => "vmatrix",
            MatrixEnv::BraceMatrix => "Bmatrix",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Frac { num: Container, den: Container },
    Sqrt { body: Container },
    Sup { base: Container, sup: Container },
    Sub { base: Container, sub: Container },
    SupSub { base: Container, sub: Container, sup: Container },
    BigOp { kind: BigOpKind, lo: Container, hi: Container, body: Container },
    Lim { sub: Container, body: Container },
    Func { name: String, base: Option<Container>, arg: Container },
    Paren { l: char, r: char, body: Container },
    Matrix { rows: usize, cols: usize, env: MatrixEnv, cells: Vec<Container> },
    Cases { rows: Vec<Container> },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Elem {
    Text(String),
    Node(Box<Node>),
}

/// Strictly alternating: [Text, Node, Text, Node, ..., Text] (even indices are Text, odd indices are Node).
pub type Container = Vec<Elem>;

pub fn empty_cont() -> Container {
    vec![Elem::Text(String::new())]
}

pub fn text_cont(s: impl Into<String>) -> Container {
    vec![Elem::Text(s.into())]
}

pub fn normalize_cont(items: Vec<Elem>) -> Container {
    let mut out = vec![Elem::Text(String::new())];
    for it in items {
        match it {
            Elem::Text(s) => {
                if let Some(Elem::Text(last)) = out.last_mut() {
                    last.push_str(&s);
                }
            }
            Elem::Node(n) => {
                out.push(Elem::Node(n));
                out.push(Elem::Text(String::new()));
            }
        }
    }
    out
}

pub fn is_placeholder(c: &Container) -> bool {
    c.len() == 1 && matches!(&c[0], Elem::Text(s) if s.is_empty())
}

impl Node {
    pub fn child_count(&self) -> usize {
        match self {
            Node::Frac { .. } => 2,
            Node::Sqrt { .. } => 1,
            Node::Sup { .. } | Node::Sub { .. } => 2,
            Node::SupSub { .. } => 3,
            Node::BigOp { .. } => 3,
            Node::Lim { .. } => 2,
            Node::Func { base, .. } => if base.is_some() { 2 } else { 1 },
            Node::Paren { .. } => 1,
            Node::Matrix { cells, .. } => cells.len(),
            Node::Cases { rows } => rows.len(),
        }
    }

    pub fn child(&self, slot: usize) -> Option<&Container> {
        match self {
            Node::Frac { num, den } => [num, den].get(slot).copied(),
            Node::Sqrt { body } => if slot == 0 { Some(body) } else { None },
            Node::Sup { base, sup } => [base, sup].get(slot).copied(),
            Node::Sub { base, sub } => [base, sub].get(slot).copied(),
            Node::SupSub { base, sub, sup } => [base, sub, sup].get(slot).copied(),
            Node::BigOp { lo, hi, body, .. } => [lo, hi, body].get(slot).copied(),
            Node::Lim { sub, body } => [sub, body].get(slot).copied(),
            Node::Func { base, arg, .. } => match (base, slot) {
                (Some(b), 0) => Some(b),
                (Some(_), 1) | (None, 0) => Some(arg),
                _ => None,
            },
            Node::Paren { body, .. } => if slot == 0 { Some(body) } else { None },
            Node::Matrix { cells, .. } => cells.get(slot),
            Node::Cases { rows } => rows.get(slot),
        }
    }

    pub fn child_mut(&mut self, slot: usize) -> Option<&mut Container> {
        match self {
            Node::Frac { num, den } => match slot { 0 => Some(num), 1 => Some(den), _ => None },
            Node::Sqrt { body } => if slot == 0 { Some(body) } else { None },
            Node::Sup { base, sup } => match slot { 0 => Some(base), 1 => Some(sup), _ => None },
            Node::Sub { base, sub } => match slot { 0 => Some(base), 1 => Some(sub), _ => None },
            Node::SupSub { base, sub, sup } => match slot { 0 => Some(base), 1 => Some(sub), 2 => Some(sup), _ => None },
            Node::BigOp { lo, hi, body, .. } => match slot { 0 => Some(lo), 1 => Some(hi), 2 => Some(body), _ => None },
            Node::Lim { sub, body } => match slot { 0 => Some(sub), 1 => Some(body), _ => None },
            Node::Func { base, arg, .. } => match (base, slot) {
                (Some(b), 0) => Some(b),
                (Some(_), 1) | (None, 0) => Some(arg),
                _ => None,
            },
            Node::Paren { body, .. } => if slot == 0 { Some(body) } else { None },
            Node::Matrix { cells, .. } => cells.get_mut(slot),
            Node::Cases { rows } => rows.get_mut(slot),
        }
    }

    pub fn new_matrix(rows: usize, cols: usize, env: MatrixEnv) -> Self {
        let r = rows.clamp(1, 6);
        let c = cols.clamp(1, 6);
        Node::Matrix { rows: r, cols: c, env, cells: vec![empty_cont(); r * c] }
    }

    pub fn new_cases(rows: usize, first: Option<Container>) -> Self {
        let r = rows.clamp(2, 6);
        let mut v = vec![empty_cont(); r];
        if let Some(f) = first {
            v[0] = f;
        }
        Node::Cases { rows: v }
    }
}

/// Path element: (node_index_in_parent_container, child_slot_index_in_node)
pub type Path = Vec<(usize, usize)>;

#[derive(Clone, Debug, PartialEq)]
pub struct Cursor {
    pub path: Path,
    pub seg: usize, // even index into container (always Elem::Text)
    pub pos: usize, // char index (NOT byte index!)
}

impl Cursor {
    pub fn start() -> Self {
        Self { path: Vec::new(), seg: 0, pos: 0 }
    }
}

#[derive(Clone, Debug)]
pub struct EditorModel {
    pub root: Container,
    pub cur: Cursor,
    pub sel: Option<(usize, usize)>, // char range in current text segment
    pub sel_anchor: Option<usize>,
    undo: Vec<(Container, Cursor)>,
    redo: Vec<(Container, Cursor)>,
}

impl Default for EditorModel {
    fn default() -> Self {
        Self {
            root: empty_cont(),
            cur: Cursor::start(),
            sel: None,
            sel_anchor: None,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }
}

pub fn resolve_cont<'a>(root: &'a Container, path: &[(usize, usize)]) -> Option<&'a Container> {
    let mut cur = root;
    for &(ni, slot) in path {
        match cur.get(ni) {
            Some(Elem::Node(n)) => cur = n.child(slot)?,
            _ => return None,
        }
    }
    Some(cur)
}

pub fn resolve_cont_mut<'a>(root: &'a mut Container, path: &[(usize, usize)]) -> Option<&'a mut Container> {
    let mut cur = root;
    for &(ni, slot) in path {
        match cur.get_mut(ni) {
            Some(Elem::Node(n)) => cur = n.child_mut(slot)?,
            _ => return None,
        }
    }
    Some(cur)
}

fn char_to_byte(s: &str, ci: usize) -> usize {
    s.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(s.len())
}

fn char_len(s: &str) -> usize {
    s.chars().count()
}

impl EditorModel {
    pub fn snapshot(&mut self) {
        self.undo.push((self.root.clone(), self.cur.clone()));
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some((r, c)) = self.undo.pop() {
            self.redo.push((self.root.clone(), self.cur.clone()));
            self.root = r;
            self.cur = c;
            self.sel = None;
            self.sel_anchor = None;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some((r, c)) = self.redo.pop() {
            self.undo.push((self.root.clone(), self.cur.clone()));
            self.root = r;
            self.cur = c;
            self.sel = None;
            self.sel_anchor = None;
            true
        } else {
            false
        }
    }

    pub fn clear(&mut self) {
        self.snapshot();
        self.root = empty_cont();
        self.cur = Cursor::start();
        self.sel = None;
        self.sel_anchor = None;
    }

    pub fn cur_text(&self) -> &str {
        resolve_cont(&self.root, &self.cur.path)
            .and_then(|c| c.get(self.cur.seg))
            .and_then(|e| match e { Elem::Text(s) => Some(s.as_str()), _ => None })
            .unwrap_or("")
    }

    pub fn collect_leaves(&self) -> Vec<(Path, usize)> {
        fn walk(c: &Container, p: &Path, out: &mut Vec<(Path, usize)>) {
            for (i, el) in c.iter().enumerate() {
                match el {
                    Elem::Text(_) => out.push((p.clone(), i)),
                    Elem::Node(n) => {
                        for slot in 0..n.child_count() {
                            if let Some(sub) = n.child(slot) {
                                let mut np = p.clone();
                                np.push((i, slot));
                                walk(sub, &np, out);
                            }
                        }
                    }
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.root, &Vec::new(), &mut out);
        out
    }

    pub fn fix_cursor(&mut self) {
        let leaves = self.collect_leaves();
        if !leaves.iter().any(|(p, i)| *p == self.cur.path && *i == self.cur.seg) {
            self.cur = Cursor::start();
        }
        let len = char_len(self.cur_text());
        if self.cur.pos > len {
            self.cur.pos = len;
        }
    }

    fn delete_selection_inner(&mut self) {
        if let Some((a, b)) = self.sel.take() {
            self.sel_anchor = None;
            if let Some(cont) = resolve_cont_mut(&mut self.root, &self.cur.path) {
                if let Some(Elem::Text(s)) = cont.get_mut(self.cur.seg) {
                    let ba = char_to_byte(s, a);
                    let bb = char_to_byte(s, b);
                    s.replace_range(ba..bb, "");
                    self.cur.pos = a;
                }
            }
        }
    }

    pub fn insert_text(&mut self, txt: &str) {
        if txt.is_empty() {
            return;
        }
        self.snapshot();
        self.delete_selection_inner();
        let added = char_len(txt);
        if let Some(cont) = resolve_cont_mut(&mut self.root, &self.cur.path) {
            if let Some(Elem::Text(s)) = cont.get_mut(self.cur.seg) {
                let bp = char_to_byte(s, self.cur.pos);
                s.insert_str(bp, txt);
                self.cur.pos += added;
            }
        }
    }

    pub fn backspace(&mut self) {
        if self.sel.is_some() {
            self.snapshot();
            self.delete_selection_inner();
            return;
        }
        if self.cur.pos > 0 {
            self.snapshot();
            if let Some(cont) = resolve_cont_mut(&mut self.root, &self.cur.path) {
                if let Some(Elem::Text(s)) = cont.get_mut(self.cur.seg) {
                    let b0 = char_to_byte(s, self.cur.pos - 1);
                    let b1 = char_to_byte(s, self.cur.pos);
                    s.replace_range(b0..b1, "");
                    self.cur.pos -= 1;
                }
            }
        } else if self.cur.seg >= 2 {
            // Delete the node immediately before this text segment and merge adjacent texts
            self.snapshot();
            let seg = self.cur.seg;
            if let Some(cont) = resolve_cont_mut(&mut self.root, &self.cur.path) {
                let left = match &cont[seg - 2] { Elem::Text(t) => t.clone(), _ => String::new() };
                let right = match &cont[seg] { Elem::Text(t) => t.clone(), _ => String::new() };
                let new_pos = char_len(&left);
                cont.drain((seg - 2)..seg);
                cont[seg - 2] = Elem::Text(left + &right);
                self.cur.seg = seg - 2;
                self.cur.pos = new_pos;
            }
        }
    }

    pub fn delete(&mut self) {
        if self.sel.is_some() {
            self.snapshot();
            self.delete_selection_inner();
            return;
        }
        let clen = char_len(self.cur_text());
        if self.cur.pos < clen {
            self.snapshot();
            if let Some(cont) = resolve_cont_mut(&mut self.root, &self.cur.path) {
                if let Some(Elem::Text(s)) = cont.get_mut(self.cur.seg) {
                    let b0 = char_to_byte(s, self.cur.pos);
                    let b1 = char_to_byte(s, self.cur.pos + 1);
                    s.replace_range(b0..b1, "");
                }
            }
        } else {
            let seg = self.cur.seg;
            let can_merge = resolve_cont(&self.root, &self.cur.path)
                .map(|c| seg + 2 < c.len())
                .unwrap_or(false);
            if can_merge {
                self.snapshot();
                if let Some(cont) = resolve_cont_mut(&mut self.root, &self.cur.path) {
                    let left = match &cont[seg] { Elem::Text(t) => t.clone(), _ => String::new() };
                    let right = match &cont[seg + 2] { Elem::Text(t) => t.clone(), _ => String::new() };
                    cont.drain((seg + 1)..=(seg + 2));
                    cont[seg] = Elem::Text(left + &right);
                }
            }
        }
    }

    pub fn move_h(&mut self, delta: i32, extend: bool) {
        let clen = char_len(self.cur_text());
        if extend {
            let anchor = self.sel_anchor.unwrap_or(self.cur.pos);
            let np = (self.cur.pos as i32 + delta).clamp(0, clen as i32) as usize;
            self.sel_anchor = Some(anchor);
            self.cur.pos = np;
            self.sel = if np == anchor { None } else { Some((anchor.min(np), anchor.max(np))) };
            return;
        }
        if let Some((a, b)) = self.sel.take() {
            self.sel_anchor = None;
            self.cur.pos = if delta < 0 { a } else { b };
            return;
        }
        if delta < 0 && self.cur.pos > 0 {
            self.cur.pos -= 1;
        } else if delta > 0 && self.cur.pos < clen {
            self.cur.pos += 1;
        } else {
            let leaves = self.collect_leaves();
            if let Some(idx) = leaves.iter().position(|(p, i)| *p == self.cur.path && *i == self.cur.seg) {
                let ni = idx as i32 + delta;
                if ni >= 0 && (ni as usize) < leaves.len() {
                    let (np, ns) = leaves[ni as usize].clone();
                    self.cur.path = np;
                    self.cur.seg = ns;
                    self.cur.pos = if delta < 0 { char_len(self.cur_text()) } else { 0 };
                }
            }
        }
    }

    pub fn move_v(&mut self, delta: i32) {
        let Some(&(ni, slot)) = self.cur.path.last() else { return };
        let parent_path = self.cur.path[..self.cur.path.len() - 1].to_vec();
        let target_slot = {
            let Some(pcont) = resolve_cont(&self.root, &parent_path) else { return };
            let Some(Elem::Node(node)) = pcont.get(ni) else { return };
            match node.as_ref() {
                Node::Frac { .. } => if delta < 0 && slot == 1 { Some(0) } else if delta > 0 && slot == 0 { Some(1) } else { None },
                Node::BigOp { .. } => if delta < 0 && slot == 0 { Some(1) } else if delta > 0 && slot == 1 { Some(0) } else { None },
                Node::Lim { .. } => if delta < 0 && slot == 0 { Some(1) } else if delta > 0 && slot == 1 { Some(0) } else { None },
                Node::Sup { .. } => if delta < 0 && slot == 0 { Some(1) } else if delta > 0 && slot == 1 { Some(0) } else { None },
                Node::Sub { .. } => if delta > 0 && slot == 0 { Some(1) } else if delta < 0 && slot == 1 { Some(0) } else { None },
                Node::SupSub { .. } => match (delta < 0, slot) {
                    (true, 1) => Some(0),
                    (true, 0) => Some(2),
                    (false, 2) => Some(0),
                    (false, 0) => Some(1),
                    _ => None,
                },
                Node::Func { base: Some(_), .. } => if delta < 0 && slot == 0 { Some(1) } else if delta > 0 && slot == 1 { Some(0) } else { None },
                Node::Matrix { rows, cols, .. } => {
                    let r = (slot / cols) as i32 + delta;
                    let c = slot % cols;
                    if r >= 0 && (r as usize) < *rows { Some((r as usize) * cols + c) } else { None }
                }
                Node::Cases { rows } => {
                    let r = slot as i32 + delta;
                    if r >= 0 && (r as usize) < rows.len() { Some(r as usize) } else { None }
                }
                _ => None,
            }
        };
        if let Some(ts) = target_slot {
            self.cur.path.last_mut().unwrap().1 = ts;
            self.cur.seg = 0;
            self.cur.pos = self.cur.pos.min(char_len(self.cur_text()));
            self.sel = None;
            self.sel_anchor = None;
        }
    }

    pub fn next_empty(&mut self, delta: i32) {
        let leaves = self.collect_leaves();
        if leaves.is_empty() { return; }
        let cur_idx = leaves.iter().position(|(p, i)| *p == self.cur.path && *i == self.cur.seg).unwrap_or(0);
        let n = leaves.len();
        for step in 1..=n {
            let j = ((cur_idx as i32 + delta * step as i32).rem_euclid(n as i32)) as usize;
            let (ref p, seg) = leaves[j];
            if let Some(c) = resolve_cont(&self.root, p) {
                if is_placeholder(c) {
                    self.cur = Cursor { path: p.clone(), seg, pos: 0 };
                    self.sel = None;
                    self.sel_anchor = None;
                    return;
                }
            }
        }
    }

    pub fn cases_enter(&mut self) -> bool {
        let Some(&(ni, slot)) = self.cur.path.last() else { return false };
        let parent_path = self.cur.path[..self.cur.path.len() - 1].to_vec();
        let (rows_len, is_cases) = {
            let Some(pcont) = resolve_cont(&self.root, &parent_path) else { return false };
            match pcont.get(ni) {
                Some(Elem::Node(n)) => match n.as_ref() {
                    Node::Cases { rows } => (rows.len(), true),
                    _ => (0, false),
                },
                _ => (0, false),
            }
        };
        if !is_cases { return false; }
        if slot + 1 < rows_len {
            self.cur.path.last_mut().unwrap().1 = slot + 1;
            self.cur.seg = 0;
            self.cur.pos = char_len(self.cur_text());
            self.sel = None;
            return true;
        }
        if rows_len < 6 {
            self.snapshot();
            if let Some(pcont) = resolve_cont_mut(&mut self.root, &parent_path) {
                if let Some(Elem::Node(n)) = pcont.get_mut(ni) {
                    if let Node::Cases { rows } = n.as_mut() {
                        rows.push(empty_cont());
                        self.cur.path.last_mut().unwrap().1 = rows.len() - 1;
                        self.cur.seg = 0;
                        self.cur.pos = 0;
                        self.sel = None;
                        return true;
                    }
                }
            }
        }
        false
    }

    fn find_first_empty_deep(cont: &Container, path: &Path, lo: usize, hi: usize) -> Option<Path> {
        for idx in lo..hi.min(cont.len()) {
            if let Elem::Node(n) = &cont[idx] {
                for slot in 0..n.child_count() {
                    if let Some(sub) = n.child(slot) {
                        let mut sp = path.clone();
                        sp.push((idx, slot));
                        if is_placeholder(sub) {
                            return Some(sp);
                        }
                        if let Some(found) = Self::find_first_empty_deep(sub, &sp, 0, sub.len()) {
                            return Some(found);
                        }
                    }
                }
            }
        }
        None
    }

    pub fn splice_fragment(&mut self, replace_chars_before: usize, frag: Vec<Elem>) {
        self.snapshot();
        self.sel = None;
        self.sel_anchor = None;
        let path = self.cur.path.clone();
        let seg = self.cur.seg;
        let pos = self.cur.pos;
        let a = pos.saturating_sub(replace_chars_before);
        let (prefix, suffix) = {
            let s = self.cur_text();
            let ba = char_to_byte(s, a);
            let bp = char_to_byte(s, pos);
            (s[..ba].to_string(), s[bp..].to_string())
        };
        let suffix_chars = char_len(&suffix);
        let mut items = Vec::with_capacity(frag.len() + 2);
        items.push(Elem::Text(prefix));
        items.extend(frag);
        items.push(Elem::Text(suffix));
        let rep = normalize_cont(items);
        let rep_len = rep.len();
        let last_len = match rep.last() { Some(Elem::Text(t)) => char_len(t), _ => 0 };

        if let Some(cont) = resolve_cont_mut(&mut self.root, &path) {
            cont.splice(seg..=seg, rep);
            if let Some(ph) = Self::find_first_empty_deep(cont, &path, seg, seg + rep_len) {
                self.cur = Cursor { path: ph, seg: 0, pos: 0 };
            } else {
                self.cur = Cursor {
                    path,
                    seg: seg + rep_len - 1,
                    pos: last_len.saturating_sub(suffix_chars),
                };
            }
        }
    }

    pub fn insert_node(&mut self, node: Node) {
        let sel_replace = if let Some((a, b)) = self.sel.take() {
            self.sel_anchor = None;
            self.cur.pos = b;
            b - a
        } else {
            0
        };
        self.splice_fragment(sel_replace, vec![Elem::Node(Box::new(node))]);
    }

    pub fn apply_template(&mut self, kind: &str) {
        let selected: Option<String> = self.sel.map(|(a, b)| {
            let s = self.cur_text();
            s[char_to_byte(s, a)..char_to_byte(s, b)].to_string()
        });
        let body = selected.as_deref().map(text_cont).unwrap_or_else(empty_cont);
        match kind {
            "frac" => self.insert_node(Node::Frac { num: body, den: empty_cont() }),
            "inv" => self.insert_node(Node::Frac { num: text_cont("1"), den: empty_cont() }),
            "sqrt" => self.insert_node(Node::Sqrt { body }),
            "sup" | "sub" | "subsup" | "x2" | "x3" => {
                if selected.is_some() {
                    let node = match kind {
                        "sup" => Node::Sup { base: body, sup: empty_cont() },
                        "x2" => Node::Sup { base: body, sup: text_cont("2") },
                        "x3" => Node::Sup { base: body, sup: text_cont("3") },
                        "sub" => Node::Sub { base: body, sub: empty_cont() },
                        _ => Node::SupSub { base: body, sub: empty_cont(), sup: empty_cont() },
                    };
                    self.insert_node(node);
                } else {
                    // Wrap previous char if any
                    let prev_ch: Option<char> = if self.cur.pos > 0 {
                        let s = self.cur_text();
                        let b0 = char_to_byte(s, self.cur.pos - 1);
                        let b1 = char_to_byte(s, self.cur.pos);
                        s[b0..b1].chars().next()
                    } else {
                        None
                    };
                    let base = prev_ch.map(|c| text_cont(c.to_string())).unwrap_or_else(empty_cont);
                    let rep_n = if prev_ch.is_some() { 1 } else { 0 };
                    let node = match kind {
                        "sup" => Node::Sup { base, sup: empty_cont() },
                        "x2" => Node::Sup { base, sup: text_cont("2") },
                        "x3" => Node::Sup { base, sup: text_cont("3") },
                        "sub" => Node::Sub { base, sub: empty_cont() },
                        _ => Node::SupSub { base, sub: empty_cont(), sup: empty_cont() },
                    };
                    self.splice_fragment(rep_n, vec![Elem::Node(Box::new(node))]);
                }
            }
            "expx" => self.insert_node(Node::Sup { base: text_cont("e"), sup: empty_cont() }),
            "10x" => self.insert_node(Node::Sup { base: text_cont("10"), sup: empty_cont() }),
            "int" => self.insert_node(Node::BigOp { kind: BigOpKind::Int, lo: empty_cont(), hi: empty_cont(), body }),
            "sum" => self.insert_node(Node::BigOp { kind: BigOpKind::Sum, lo: empty_cont(), hi: empty_cont(), body }),
            "prod" => self.insert_node(Node::BigOp { kind: BigOpKind::Prod, lo: empty_cont(), hi: empty_cont(), body }),
            "lim" => self.insert_node(Node::Lim { sub: empty_cont(), body }),
            "log" => self.insert_node(Node::Func { name: "log".into(), base: Some(empty_cont()), arg: body }),
            "ln" | "sin" | "cos" | "tan" | "arcsin" | "arccos" | "arctan" => {
                self.insert_node(Node::Func { name: kind.into(), base: None, arg: body });
            }
            "paren" => self.insert_node(Node::Paren { l: '(', r: ')', body }),
            "bracket" => self.insert_node(Node::Paren { l: '[', r: ']', body }),
            "brace" => self.insert_node(Node::Paren { l: '{', r: '}', body }),
            "abs" => self.insert_node(Node::Paren { l: '|', r: '|', body }),
            "matrix2" => self.insert_node(Node::new_matrix(2, 2, MatrixEnv::BMatrix)),
            "det2" => self.insert_node(Node::new_matrix(2, 2, MatrixEnv::VMatrix)),
            "cases2" => self.insert_node(Node::new_cases(2, selected.map(text_cont))),
            _ => {}
        }
    }

    pub fn trailing_ac_token(&self) -> Option<String> {
        if self.sel.is_some() {
            return None;
        }
        let s = self.cur_text();
        let before = &s[..char_to_byte(s, self.cur.pos)];
        // Match trailing \[A-Za-z]+ or [A-Za-z0-9]+
        let bytes = before.as_bytes();
        let mut i = bytes.len();
        while i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            i -= 1;
        }
        if i == bytes.len() {
            return None;
        }
        if i > 0 && bytes[i - 1] == b'\\' {
            i -= 1;
        }
        Some(before[i..].to_string())
    }
}

// ============================================================================
// LaTeX Serializer (smart command spacing, full physics/EE Unicode map)
// ============================================================================
fn unicode_to_latex(ch: char) -> Option<&'static str> {
    Some(match ch {
        'α' => r"\alpha", 'β' => r"\beta", 'γ' => r"\gamma", 'δ' => r"\delta",
        'ε' => r"\epsilon", 'ϵ' => r"\varepsilon", 'ζ' => r"\zeta", 'η' => r"\eta",
        'θ' => r"\theta", 'ϑ' => r"\vartheta", 'ι' => r"\iota", 'κ' => r"\kappa",
        'λ' => r"\lambda", 'μ' => r"\mu", 'ν' => r"\nu", 'ξ' => r"\xi",
        'π' => r"\pi", 'ρ' => r"\rho", 'σ' => r"\sigma", 'τ' => r"\tau",
        'υ' => r"\upsilon", 'φ' => r"\phi", 'ϕ' => r"\varphi", 'χ' => r"\chi",
        'ψ' => r"\psi", 'ω' => r"\omega",
        'Γ' => r"\Gamma", 'Δ' | '∆' => r"\Delta", 'Θ' => r"\Theta", 'Λ' => r"\Lambda",
        'Ξ' => r"\Xi", 'Π' => r"\Pi", 'Σ' => r"\Sigma", 'Φ' => r"\Phi", 'Ψ' => r"\Psi", 'Ω' => r"\Omega",
        '×' => r"\times", '÷' => r"\div", '±' => r"\pm", '∓' => r"\mp",
        '≠' => r"\neq", '≈' => r"\approx", '≡' => r"\equiv", '≤' => r"\le", '≥' => r"\ge",
        '≪' => r"\ll", '≫' => r"\gg", '∝' => r"\propto", '∼' | '∿' => r"\sim", '≃' => r"\simeq", '≅' => r"\cong",
        '∞' => r"\infty", '∑' => r"\sum", '∏' => r"\prod", '∫' => r"\int", '∮' => r"\oint",
        '∬' => r"\iint", '∭' => r"\iiint", '∯' => r"\oiint", '∂' => r"\partial", '∇' => r"\nabla",
        'ℏ' => r"\hbar", 'Å' => r"\mathrm{\AA}", '°' => r"^{\circ}", '℃' => r"^{\circ}\mathrm{C}",
        '·' => r"\cdot", '∘' => r"\circ", '⊗' => r"\otimes", '⊕' => r"\oplus", '∅' => r"\emptyset",
        '∈' => r"\in", '∉' => r"\notin", '∋' => r"\ni", '⊂' => r"\subset", '⊃' => r"\supset",
        '⊆' => r"\subseteq", '⊇' => r"\supseteq", '∪' => r"\cup", '∩' => r"\cap", '∖' => r"\setminus",
        'ℝ' => r"\mathbb{R}", 'ℂ' => r"\mathbb{C}", 'ℕ' => r"\mathbb{N}", 'ℤ' => r"\mathbb{Z}",
        'ℚ' => r"\mathbb{Q}", 'ℙ' => r"\mathbb{P}", 'ℍ' => r"\mathbb{H}", 'ℵ' => r"\aleph",
        '→' => r"\to", '←' => r"\leftarrow", '↑' => r"\uparrow", '↓' => r"\downarrow",
        '↔' => r"\leftrightarrow", '⇒' => r"\Rightarrow", '⇐' => r"\Leftarrow", '⇔' => r"\Leftrightarrow",
        '⟶' => r"\longrightarrow", '⟹' => r"\Longrightarrow", '⟺' => r"\Longleftrightarrow", '↦' => r"\mapsto",
        '¬' => r"\neg", '∧' => r"\wedge", '∨' => r"\vee", '⊤' => r"\top", '⊥' => r"\perp",
        '∀' => r"\forall", '∃' => r"\exists", '∄' => r"\nexists", '∴' => r"\therefore", '∵' => r"\because",
        '†' => r"\dagger", '∥' => r"\parallel", '∠' => r"\angle", '′' => "'", '″' => "''", '−' => "-",
        '⁰' => "^{0}", '¹' => "^{1}", '²' => "^{2}", '³' => "^{3}", '⁴' => "^{4}",
        '⁵' => "^{5}", '⁶' => "^{6}", '⁷' => "^{7}", '⁸' => "^{8}", '⁹' => "^{9}",
        '⁺' => "^{+}", '⁻' => "^{-}", 'ⁿ' => "^{n}", 'ⁱ' => "^{i}", 'ᵀ' => "^{T}",
        '₀' => "_{0}", '₁' => "_{1}", '₂' => "_{2}", '₃' => "_{3}", '₄' => "_{4}",
        '₅' => "_{5}", '₆' => "_{6}", '₇' => "_{7}", '₈' => "_{8}", '₉' => "_{9}",
        'ₙ' => "_{n}", 'ᵢ' => "_{i}", 'ⱼ' => "_{j}", 'ₖ' => "_{k}", 'ₓ' => "_{x}",
        _ => return None,
    })
}

pub fn text_to_latex(s: &str) -> String {
    let mut out = String::new();
    let mut prev_was_cmd = false;
    for ch in s.chars() {
        if let Some(rep) = unicode_to_latex(ch) {
            if prev_was_cmd && rep.as_bytes().first().is_some_and(|b| b.is_ascii_alphabetic()) {
                out.push(' ');
            }
            out.push_str(rep);
            prev_was_cmd = rep.starts_with('\\') && rep.as_bytes().last().is_some_and(|b| b.is_ascii_alphabetic());
        } else {
            if prev_was_cmd && ch.is_ascii_alphabetic() {
                out.push(' ');
            }
            out.push(ch);
            prev_was_cmd = false;
        }
    }
    out
}

pub fn node_to_latex(n: &Node) -> String {
    match n {
        Node::Frac { num, den } => format!(r"\frac{{{}}}{{{}}}", container_to_latex(num), container_to_latex(den)),
        Node::Sqrt { body } => format!(r"\sqrt{{{}}}", container_to_latex(body)),
        Node::Sup { base, sup } => {
            let b = container_to_latex(base);
            let s = container_to_latex(sup);
            if s.is_empty() { b } else { format!("{b}^{{{s}}}") }
        }
        Node::Sub { base, sub } => {
            let b = container_to_latex(base);
            let s = container_to_latex(sub);
            if s.is_empty() { b } else { format!("{b}_{{{s}}}") }
        }
        Node::SupSub { base, sub, sup } => {
            let mut s = container_to_latex(base);
            let sb = container_to_latex(sub);
            let sp = container_to_latex(sup);
            if !sb.is_empty() { s.push_str(&format!("_{{{sb}}}")); }
            if !sp.is_empty() { s.push_str(&format!("^{{{sp}}}")); }
            s
        }
        Node::BigOp { kind, lo, hi, body } => {
            let sym = match kind { BigOpKind::Int => r"\int", BigOpKind::Sum => r"\sum", BigOpKind::Prod => r"\prod" };
            let mut s = sym.to_string();
            let l = container_to_latex(lo);
            let h = container_to_latex(hi);
            let b = container_to_latex(body);
            if !l.is_empty() { s.push_str(&format!("_{{{l}}}")); }
            if !h.is_empty() { s.push_str(&format!("^{{{h}}}")); }
            if !b.is_empty() { s.push_str(r"\,"); s.push_str(&b); }
            s
        }
        Node::Lim { sub, body } => {
            let mut s = r"\lim".to_string();
            let sb = container_to_latex(sub);
            let b = container_to_latex(body);
            if !sb.is_empty() { s.push_str(&format!("_{{{sb}}}")); }
            if !b.is_empty() { s.push_str(r"\,"); s.push_str(&b); }
            s
        }
        Node::Func { name, base, arg } => {
            let mut s = format!(r"\{name}");
            if let Some(b) = base {
                let bs = container_to_latex(b);
                if !bs.is_empty() { s.push_str(&format!("_{{{bs}}}")); }
            }
            format!(r"{s}\left({}\right)", container_to_latex(arg))
        }
        Node::Paren { l, r, body } => {
            let ls = if *l == '{' { r"\left\{" } else { "" };
            let rs = if *r == '}' { r"\right\}" } else { "" };
            let lb = if ls.is_empty() { format!(r"\left{l}") } else { ls.to_string() };
            let rb = if rs.is_empty() { format!(r"\right{r}") } else { rs.to_string() };
            format!("{lb}{}{rb}", container_to_latex(body))
        }
        Node::Matrix { rows, cols, env, cells } => {
            let mut rs = Vec::with_capacity(*rows);
            for r in 0..*rows {
                let mut cs = Vec::with_capacity(*cols);
                for c in 0..*cols {
                    cs.push(container_to_latex(&cells[r * cols + c]));
                }
                rs.push(cs.join(" & "));
            }
            format!(r"\begin{{{0}}}{1}\end{{{0}}}", env.latex_env(), rs.join(r" \\ "))
        }
        Node::Cases { rows } => {
            let rs: Vec<String> = rows.iter().map(container_to_latex).collect();
            format!(r"\begin{{cases}}{}\end{{cases}}", rs.join(r" \\ "))
        }
    }
}

pub fn container_to_latex(c: &Container) -> String {
    let mut out = String::new();
    for el in c {
        match el {
            Elem::Text(s) => out.push_str(&text_to_latex(s)),
            Elem::Node(n) => out.push_str(&node_to_latex(n)),
        }
    }
    out
}

// ============================================================================
// Office Native OMML (<m:oMath>) + Flat OPC XML Builder (for Word & WPS)
// ============================================================================
fn xml_esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(ch),
        }
    }
    o
}

fn omml_run(text: &str, normal: bool) -> String {
    if text.is_empty() {
        return String::new();
    }
    let rpr = if normal { "<m:rPr><m:nor/></m:rPr>" } else { "" };
    let wrpr = r#"<w:rPr><w:rFonts w:ascii="Cambria Math" w:hAnsi="Cambria Math"/></w:rPr>"#;
    format!("<m:r>{rpr}{wrpr}<m:t>{}</m:t></m:r>", xml_esc(text))
}

fn omml_slot(c: &Container) -> String {
    let inner = container_to_omml(c);
    if inner.is_empty() { omml_run("\u{25A1}", false) } else { inner }
}

pub fn node_to_omml(n: &Node) -> String {
    match n {
        Node::Frac { num, den } => format!("<m:f><m:num>{}</m:num><m:den>{}</m:den></m:f>", omml_slot(num), omml_slot(den)),
        Node::Sqrt { body } => format!(r#"<m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e>{}</m:e></m:rad>"#, omml_slot(body)),
        Node::Sup { base, sup } => format!("<m:sSup><m:e>{}</m:e><m:sup>{}</m:sup></m:sSup>", omml_slot(base), omml_slot(sup)),
        Node::Sub { base, sub } => format!("<m:sSub><m:e>{}</m:e><m:sub>{}</m:sub></m:sSub>", omml_slot(base), omml_slot(sub)),
        Node::SupSub { base, sub, sup } => format!(
            "<m:sSubSup><m:e>{}</m:e><m:sub>{}</m:sub><m:sup>{}</m:sup></m:sSubSup>",
            omml_slot(base), omml_slot(sub), omml_slot(sup)
        ),
        Node::BigOp { kind, lo, hi, body } => {
            let sym = match kind { BigOpKind::Int => "\u{222B}", BigOpKind::Sum => "\u{2211}", BigOpKind::Prod => "\u{220F}" };
            let l = container_to_omml(lo);
            let h = container_to_omml(hi);
            let mut hides = String::new();
            if l.is_empty() { hides.push_str(r#"<m:subHide m:val="1"/>"#); }
            if h.is_empty() { hides.push_str(r#"<m:supHide m:val="1"/>"#); }
            format!(
                r#"<m:nary><m:naryPr><m:chr m:val="{sym}"/><m:limLoc m:val="undOvr"/>{hides}</m:naryPr><m:sub>{l}</m:sub><m:sup>{h}</m:sup><m:e>{}</m:e></m:nary>"#,
                omml_slot(body)
            )
        }
        Node::Lim { sub, body } => {
            let sb = container_to_omml(sub);
            let lim_op = omml_run("lim", true);
            let head = if sb.is_empty() { lim_op } else { format!("<m:limLow><m:e>{lim_op}</m:e><m:lim>{sb}</m:lim></m:limLow>") };
            format!("{head}{}", container_to_omml(body))
        }
        Node::Func { name, base, arg } => {
            let mut fname = omml_run(name, true);
            if let Some(b) = base {
                let bs = container_to_omml(b);
                if !bs.is_empty() {
                    fname = format!("<m:sSub><m:e>{fname}</m:e><m:sub>{bs}</m:sub></m:sSub>");
                }
            }
            format!(r#"{fname}<m:d><m:dPr><m:begChr m:val="("/><m:endChr m:val=")"/></m:dPr><m:e>{}</m:e></m:d>"#, omml_slot(arg))
        }
        Node::Paren { l, r, body } => format!(
            r#"<m:d><m:dPr><m:begChr m:val="{}"/><m:endChr m:val="{}"/></m:dPr><m:e>{}</m:e></m:d>"#,
            xml_esc(&l.to_string()), xml_esc(&r.to_string()), omml_slot(body)
        ),
        Node::Matrix { rows, cols, env, cells } => {
            let (l, r) = env.brackets();
            let mut rows_xml = String::new();
            for ri in 0..*rows {
                rows_xml.push_str("<m:mr>");
                for ci in 0..*cols {
                    rows_xml.push_str(&format!("<m:e>{}</m:e>", omml_slot(&cells[ri * cols + ci])));
                }
                rows_xml.push_str("</m:mr>");
            }
            format!(
                r#"<m:d><m:dPr><m:begChr m:val="{}"/><m:endChr m:val="{}"/></m:dPr><m:e><m:m><m:mPr><m:mcs><m:mc><m:mcPr><m:count m:val="{cols}"/><m:mcJc m:val="center"/></m:mcPr></m:mc></m:mcs></m:mPr>{rows_xml}</m:m></m:e></m:d>"#,
                xml_esc(l), xml_esc(r)
            )
        }
        Node::Cases { rows } => {
            let mut rows_xml = String::new();
            for row in rows {
                rows_xml.push_str(&format!("<m:mr><m:e>{}</m:e></m:mr>", omml_slot(row)));
            }
            format!(
                r#"<m:d><m:dPr><m:begChr m:val="{{"/><m:endChr m:val=""/></m:dPr><m:e><m:m><m:mPr><m:mcs><m:mc><m:mcPr><m:count m:val="1"/><m:mcJc m:val="left"/></m:mcPr></m:mc></m:mcs></m:mPr>{rows_xml}</m:m></m:e></m:d>"#
            )
        }
    }
}

pub fn container_to_omml(c: &Container) -> String {
    let mut out = String::new();
    for el in c {
        match el {
            Elem::Text(s) => out.push_str(&omml_run(&s.replace('-', "\u{2212}"), false)),
            Elem::Node(n) => out.push_str(&node_to_omml(n)),
        }
    }
    out
}

pub fn build_word_omml_pkg(omml_inner: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<?mso-application progid="Word.Document"?>
<pkg:package xmlns:pkg="http://schemas.microsoft.com/office/2006/xmlPackage"><pkg:part pkg:name="/_rels/.rels" pkg:contentType="application/vnd.openxmlformats-package.relationships+xml"><pkg:xmlData><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships></pkg:xmlData></pkg:part><pkg:part pkg:name="/word/document.xml" pkg:contentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"><pkg:xmlData><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><w:body><w:p><m:oMath>{omml_inner}</m:oMath></w:p></w:body></w:document></pkg:xmlData></pkg:part></pkg:package>"#
    )
}
