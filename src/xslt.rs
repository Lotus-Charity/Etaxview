//! Bộ xử lý XSLT 1.0, đủ cho toàn bộ mẫu hiển thị của cơ quan thuế.
use crate::js::Js;
use crate::xml::{Doc, Id, Kind};
use crate::xpath::{self, Cx, Env, Expr, NodeRef, Value};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub const XSL: &str = "http://www.w3.org/1999/XSL/Transform";

type Body = Rc<Vec<Ins>>;

enum AvtPart {
    Lit(String),
    Ex(Expr),
}
type Avt = Vec<AvtPart>;

struct Sort {
    sel: Expr,
    num: bool,
    desc: bool,
}
struct Param {
    name: Rc<str>,
    sel: Option<Expr>,
    body: Body,
}
type Name3 = (Rc<str>, Rc<str>, Rc<str>);
enum Ins {
    Text(String),
    ValueOf(Expr),
    If(Expr, Body),
    Choose(Vec<(Option<Expr>, Body)>),
    ForEach(Expr, Vec<Sort>, Body),
    Call(String, Vec<Param>),
    Apply(Option<Expr>, String, Vec<Sort>, Vec<Param>),
    Var(Param),
    ParamDef(Param),
    Elem(Name3, Vec<(Name3, Avt)>, Body),
    Element(Avt, Body),
    Attribute(Avt, Body),
    Copy(Body),
    CopyOf(Expr),
    Number { value: Option<Expr>, any: bool, count: Option<Expr>, format: Avt },
    Comment,
    Message,
}

struct Template {
    doc: Rc<Doc>,
    id: Id,
    body: OnceCell<Body>,
}
struct Rule {
    pat: Expr,
    prio: f64,
    mode: String,
    tpl: Rc<Template>,
}
struct DecFmt {
    dec: char,
    grp: char,
}

pub struct Sheet {
    named: HashMap<String, Rc<Template>>,
    rules: Vec<Rule>,
    globals: HashMap<String, Param>,
    keys: Vec<(String, Expr, Expr)>,
    decfmt: HashMap<String, DecFmt>,
    scripts: Vec<String>,
}

/// Đọc tệp mẫu theo đường dẫn đã chuẩn hoá.
pub trait Loader {
    fn load(&self, path: &str) -> Option<String>;
}

pub fn norm_path(base: &str, href: &str) -> String {
    let h = href.replace('\\', "/");
    let mut v: Vec<&str> = base.split('/').collect();
    v.pop();
    for p in h.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                v.pop();
            }
            p => v.push(p),
        }
    }
    v.join("/").to_lowercase()
}

fn expr(d: &Doc, id: Id, s: &str) -> Result<Expr, String> {
    xpath::parse(s, &|p| d.lookup_ns(id, p))
}

fn avt(d: &Doc, id: Id, s: &str) -> Result<Avt, String> {
    let mut v = vec![];
    let mut lit = String::new();
    let mut it = s.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        match c {
            '{' if it.peek().map(|x| x.1) == Some('{') => {
                it.next();
                lit.push('{');
            }
            '}' => {
                if it.peek().map(|x| x.1) == Some('}') {
                    it.next();
                }
                lit.push('}');
            }
            '{' => {
                let mut q = None;
                let mut end = None;
                for (k, c) in it.by_ref() {
                    match (q, c) {
                        (None, '}') => {
                            end = Some(k);
                            break;
                        }
                        (None, '"' | '\'') => q = Some(c),
                        (Some(x), c) if x == c => q = None,
                        _ => {}
                    }
                }
                let Some(e) = end else { return Err("Thiếu } trong thuộc tính".into()) };
                if !lit.is_empty() {
                    v.push(AvtPart::Lit(std::mem::take(&mut lit)));
                }
                v.push(AvtPart::Ex(expr(d, id, &s[i + 1..e])?));
            }
            c => lit.push(c),
        }
    }
    if !lit.is_empty() {
        v.push(AvtPart::Lit(lit));
    }
    Ok(v)
}

impl Sheet {
    pub fn compile(path: &str, loader: &dyn Loader) -> Result<Sheet, String> {
        let mut s = Sheet { named: Default::default(), rules: vec![], globals: Default::default(), keys: vec![], decfmt: Default::default(), scripts: vec![] };
        let mut seen = vec![];
        s.add(&norm_path("", path), loader, &mut seen)?;
        Ok(s)
    }

    fn add(&mut self, path: &str, loader: &dyn Loader, seen: &mut Vec<String>) -> Result<(), String> {
        if seen.iter().any(|x| x == path) {
            return Ok(());
        }
        seen.push(path.to_string());
        let src = loader.load(path).ok_or_else(|| format!("Không có mẫu hiển thị: {path}"))?;
        let d = Rc::new(crate::xml::parse(&src, true, true).map_err(|e| format!("Mẫu {path} hỏng: {e}"))?);
        let root = d.root_element().ok_or("Mẫu rỗng")?;
        for c in d.elements(root) {
            let n = d.n(c);
            if &*n.ns != XSL {
                if &*n.local == "script" {
                    self.scripts.push(d.text(c));
                }
                continue;
            }
            let at = |k: &str| d.attr(c, k);
            match &*n.local {
                "include" | "import" => {
                    if let Some(h) = at("href") {
                        // Thiếu tệp phụ thì vẫn hiển thị phần còn lại.
                        if let Err(e) = self.add(&norm_path(path, h), loader, seen) {
                            log(&e);
                        }
                    }
                }
                "template" => {
                    let t = Rc::new(Template { doc: d.clone(), id: c, body: OnceCell::new() });
                    if let Some(nm) = at("name") {
                        self.named.insert(nm.trim().to_string(), t.clone());
                    }
                    if let Some(m) = at("match") {
                        let mode = at("mode").unwrap_or("").to_string();
                        let mut alts = vec![];
                        split_union(expr(&d, c, m)?, &mut alts);
                        for pat in alts {
                            let prio = at("priority").and_then(|p| p.trim().parse().ok()).unwrap_or_else(|| default_prio(&pat));
                            self.rules.push(Rule { pat, prio, mode: mode.clone(), tpl: t.clone() });
                        }
                    }
                }
                "variable" | "param" => {
                    let p = param(&d, c)?;
                    self.globals.insert(p.name.to_string(), p);
                }
                "key" => {
                    if let (Some(n), Some(m), Some(u)) = (at("name"), at("match"), at("use")) {
                        self.keys.push((n.into(), expr(&d, c, m)?, expr(&d, c, u)?));
                    }
                }
                "decimal-format" => {
                    let ch = |k, df| at(k).and_then(|s| s.chars().next()).unwrap_or(df);
                    self.decfmt.insert(at("name").unwrap_or("").into(), DecFmt { dec: ch("decimal-separator", '.'), grp: ch("grouping-separator", ',') });
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Biến đổi tài liệu, trả về cây kết quả.
    pub fn transform(&self, src: Rc<Doc>) -> Result<Doc, String> {
        let root = NodeRef { doc: src, id: 0 };
        let js = match Js::new(&self.scripts) {
            Ok(j) => j,
            Err(e) => {
                log(&format!("Script trong mẫu lỗi: {e}"));
                Js::new(&[])?
            }
        };
        let rt = Rt { sh: self, js, root: root.clone(), cur: RefCell::new(root.clone()), vars: Default::default(), base: Cell::new(0), globals: Default::default(), keys: Default::default(), depth: Cell::new(0) };
        let mut out = Out { doc: Doc::new(), cur: 0 };
        rt.apply(&root, 1, 1, "", vec![], &mut out)?;
        Ok(out.doc)
    }
}

pub fn log(m: &str) {
    if std::env::var_os("ITAX_DEBUG").is_some() {
        eprintln!("[itax] {m}");
    }
}

fn split_union(e: Expr, v: &mut Vec<Expr>) {
    match e {
        Expr::Union(a, b) => {
            split_union(*a, v);
            split_union(*b, v);
        }
        e => v.push(e),
    }
}

fn default_prio(e: &Expr) -> f64 {
    use xpath::Test::*;
    match e {
        Expr::Path(false, None, s) if s.len() == 1 && s[0].preds.is_empty() => match s[0].test {
            Name(..) | Pi(Some(_)) => 0.0,
            NsAny(_) => -0.25,
            _ => -0.5,
        },
        _ => 0.5,
    }
}

fn param(d: &Rc<Doc>, c: Id) -> Result<Param, String> {
    let sel = d.attr(c, "select").map(|s| expr(d, c, s)).transpose()?;
    Ok(Param { name: d.attr(c, "name").unwrap_or("").trim().into(), body: if sel.is_some() { Rc::new(vec![]) } else { body(d, c) }, sel })
}
fn params(d: &Rc<Doc>, c: Id) -> Result<Vec<Param>, String> {
    d.elements(c).filter(|&k| &*d.n(k).local == "with-param").map(|k| param(d, k)).collect()
}
fn sorts(d: &Rc<Doc>, c: Id) -> Result<Vec<Sort>, String> {
    d.elements(c)
        .filter(|&k| &*d.n(k).local == "sort" && &*d.n(k).ns == XSL)
        .map(|k| Ok(Sort { sel: expr(d, k, d.attr(k, "select").unwrap_or("."))?, num: d.attr(k, "data-type") == Some("number"), desc: d.attr(k, "order") == Some("descending") }))
        .collect()
}

fn body(d: &Rc<Doc>, id: Id) -> Body {
    let mut v = vec![];
    for &c in &d.n(id).children {
        match d.n(c).kind {
            Kind::Text => v.push(Ins::Text(d.n(c).value.clone())),
            Kind::Element => match ins(d, c) {
                Ok(Some(i)) => v.push(i),
                Ok(None) => {}
                // Một lệnh hỏng không làm mất cả tờ khai.
                Err(e) => log(&format!("Bỏ qua lệnh <{}>: {e}", d.qname(c))),
            },
            _ => {}
        }
    }
    Rc::new(v)
}

fn ins(d: &Rc<Doc>, c: Id) -> Result<Option<Ins>, String> {
    let n = d.n(c);
    if &*n.ns != XSL {
        let name = (n.prefix.clone(), n.local.clone(), n.ns.clone());
        let mut at = vec![];
        for &a in &n.attrs {
            let x = d.n(a);
            if &*x.ns == XSL {
                continue;
            }
            let v = avt(d, c, &x.value).unwrap_or_else(|_| vec![AvtPart::Lit(x.value.clone())]);
            at.push(((x.prefix.clone(), x.local.clone(), x.ns.clone()), v));
        }
        return Ok(Some(Ins::Elem(name, at, body(d, c))));
    }
    let need = |k: &str| d.attr(c, k).ok_or_else(|| format!("thiếu thuộc tính {k}"));
    Ok(Some(match &*n.local {
        "value-of" => Ins::ValueOf(expr(d, c, need("select")?)?),
        "text" => Ins::Text(d.text(c)),
        "if" => Ins::If(expr(d, c, need("test")?)?, body(d, c)),
        "choose" => {
            let mut v = vec![];
            for k in d.elements(c) {
                match &*d.n(k).local {
                    "when" => v.push((Some(expr(d, k, d.attr(k, "test").unwrap_or("false()"))?), body(d, k))),
                    "otherwise" => v.push((None, body(d, k))),
                    _ => {}
                }
            }
            Ins::Choose(v)
        }
        "for-each" => Ins::ForEach(expr(d, c, need("select")?)?, sorts(d, c)?, body(d, c)),
        "call-template" => Ins::Call(need("name")?.trim().to_string(), params(d, c)?),
        "apply-templates" => Ins::Apply(d.attr(c, "select").map(|s| expr(d, c, s)).transpose()?, d.attr(c, "mode").unwrap_or("").into(), sorts(d, c)?, params(d, c)?),
        "variable" => Ins::Var(param(d, c)?),
        "param" => Ins::ParamDef(param(d, c)?),
        "element" => Ins::Element(avt(d, c, need("name")?)?, body(d, c)),
        "attribute" => Ins::Attribute(avt(d, c, need("name")?)?, body(d, c)),
        "copy" => Ins::Copy(body(d, c)),
        "copy-of" => Ins::CopyOf(expr(d, c, need("select")?)?),
        "number" => Ins::Number {
            value: d.attr(c, "value").map(|s| expr(d, c, s)).transpose()?,
            any: d.attr(c, "level") == Some("any"),
            count: d.attr(c, "count").map(|s| expr(d, c, s)).transpose()?,
            format: avt(d, c, d.attr(c, "format").unwrap_or("1"))?,
        },
        "comment" => Ins::Comment,
        "message" => Ins::Message,
        "sort" | "with-param" | "processing-instruction" | "fallback" => return Ok(None),
        x => return Err(format!("chưa hỗ trợ xsl:{x}")),
    }))
}

struct Out {
    doc: Doc,
    cur: Id,
}

struct Rt<'a> {
    sh: &'a Sheet,
    js: Js,
    root: NodeRef,
    cur: RefCell<NodeRef>,
    vars: RefCell<Vec<(Rc<str>, Value)>>,
    base: Cell<usize>,
    globals: RefCell<HashMap<String, Option<Value>>>,
    keys: RefCell<HashMap<String, HashMap<String, Vec<NodeRef>>>>,
    depth: Cell<u32>,
}

impl Env for Rt<'_> {
    fn var(&self, name: &str) -> Result<Value, String> {
        {
            let v = self.vars.borrow();
            if let Some(x) = v[self.base.get()..].iter().rev().find(|x| &*x.0 == name) {
                return Ok(x.1.clone());
            }
        }
        if let Some(v) = self.globals.borrow().get(name) {
            return v.clone().ok_or_else(|| format!("Biến ${name} tham chiếu vòng"));
        }
        let Some(p) = self.sh.globals.get(name) else { return Err(format!("Biến ${name} chưa khai báo")) };
        self.globals.borrow_mut().insert(name.into(), None);
        let (b, c) = (self.base.replace(self.vars.borrow().len()), self.cur.replace(self.root.clone()));
        let v = self.param_value(p, &self.root, 1, 1);
        self.base.set(b);
        *self.cur.borrow_mut() = c;
        let v = v?;
        self.globals.borrow_mut().insert(name.into(), Some(v.clone()));
        Ok(v)
    }
    fn current(&self) -> NodeRef {
        self.cur.borrow().clone()
    }
    fn call(&self, name: &str, args: Vec<Value>, _cx: &Cx) -> Result<Value, String> {
        let s = |i: usize| args.get(i).map(|v: &Value| v.str()).unwrap_or_default();
        match name {
            "format-number" => return Ok(Value::Str(self.format_number(args.first().map(|v| v.num()).unwrap_or(f64::NAN), &s(1), &s(2)))),
            "key" => {
                let want: Vec<String> = match args.get(1) {
                    Some(Value::Nodes(v)) => v.iter().map(|n| n.text()).collect(),
                    _ => vec![s(1)],
                };
                return self.key(&s(0), &want);
            }
            "document" => return Ok(Value::Nodes(vec![])),
            "system-property" => return Ok(Value::Str(if s(0) == "xsl:version" { "1.0".into() } else { String::new() })),
            "element-available" => return Ok(Value::Bool(true)),
            _ => {}
        }
        let local = name.rsplit(':').next().unwrap_or(name);
        if local == "node-set" {
            return Ok(Value::Nodes(args.first().map(|v| v.nodes()).unwrap_or_default()));
        }
        if name == "function-available" {
            return Ok(Value::Bool(self.js.has(s(0).rsplit(':').next().unwrap_or(""))));
        }
        if cfg!(debug_assertions) && name.contains(':') && std::env::var_os("ITAX_STUB").is_some() {
            return Ok(Value::Str(format!("{local}({})", args.iter().map(|a| a.str()).collect::<Vec<_>>().join("|"))));
        }
        if name.contains(':') && self.js.has(local) {
            // MSXML dừng cả trang khi hàm gặp ô trống; ở đây ô đó để trống.
            return Ok(self.js.call(local, &args).unwrap_or_else(|e| {
                log(&format!("{name}: {e}"));
                Value::Str(String::new())
            }));
        }
        Err(format!("Không có hàm {name}"))
    }
}

impl Rt<'_> {
    fn ev(&self, e: &Expr, n: &NodeRef, pos: usize, size: usize) -> Result<Value, String> {
        *self.cur.borrow_mut() = n.clone();
        xpath::eval(e, &Cx { node: n, pos, size, env: self })
    }
    /// Lỗi trong một biểu thức cho kết quả rỗng thay vì hỏng cả trang.
    fn evs(&self, e: &Expr, n: &NodeRef, pos: usize, size: usize) -> Value {
        self.ev(e, n, pos, size).unwrap_or_else(|x| {
            log(&x);
            Value::Str(String::new())
        })
    }
    fn avt(&self, a: &Avt, n: &NodeRef, pos: usize, size: usize) -> String {
        let mut s = String::new();
        for p in a {
            match p {
                AvtPart::Lit(l) => s += l,
                AvtPart::Ex(e) => s += &self.evs(e, n, pos, size).str(),
            }
        }
        s
    }
    fn frag(&self, b: &Body, n: &NodeRef, pos: usize, size: usize) -> Result<Doc, String> {
        let mut o = Out { doc: Doc::new(), cur: 0 };
        self.run(b, n, pos, size, &mut o)?;
        Ok(o.doc)
    }
    fn param_value(&self, p: &Param, n: &NodeRef, pos: usize, size: usize) -> Result<Value, String> {
        match &p.sel {
            Some(e) => Ok(self.evs(e, n, pos, size)),
            None if p.body.is_empty() => Ok(Value::Str(String::new())),
            None => Ok(Value::Frag(Rc::new(self.frag(&p.body, n, pos, size)?))),
        }
    }

    fn call_tpl(&self, t: &Template, n: &NodeRef, pos: usize, size: usize, args: Vec<(Rc<str>, Value)>, out: &mut Out) -> Result<(), String> {
        if self.depth.get() > 1500 {
            return Err("Mẫu hiển thị gọi lồng quá sâu".into());
        }
        self.depth.set(self.depth.get() + 1);
        let b = t.body.get_or_init(|| body(&t.doc, t.id));
        let len = self.vars.borrow().len();
        let base = self.base.replace(len);
        // Tham số truyền vào giữ dưới tên "\0tên" để xsl:param nhận lại.
        self.vars.borrow_mut().extend(args.into_iter().map(|(k, v)| (Rc::from(format!("\0{k}")), v)));
        let r = self.run(b, n, pos, size, out);
        self.vars.borrow_mut().truncate(len);
        self.base.set(base);
        self.depth.set(self.depth.get() - 1);
        r
    }

    fn matches(&self, e: &Expr, n: &NodeRef) -> bool {
        // Mẫu khớp khi có tổ tiên (hoặc chính nút) mà tính biểu thức từ đó ra được nút này.
        if let Expr::Path(abs, None, s) = e {
            if *abs && s.is_empty() {
                return n.id == 0;
            }
            if s.len() == 1 && s[0].preds.is_empty() && !*abs {
                let k = n.n().kind;
                let want = if s[0].axis == xpath::Axis::Attribute { Kind::Attr } else { Kind::Element };
                if (k == Kind::Attr) != (want == Kind::Attr) || k == Kind::Root {
                    return false;
                }
                return xpath::test_node(&n.doc, n.id, &s[0].test, want);
            }
        }
        let mut a = n.clone();
        while a.id != 0 {
            a = NodeRef { doc: a.doc.clone(), id: a.n().parent };
            if let Ok(v) = xpath::eval(e, &Cx { node: &a, pos: 1, size: 1, env: self }) {
                if v.nodes().contains(n) {
                    return true;
                }
            }
        }
        false
    }

    fn apply(&self, n: &NodeRef, pos: usize, size: usize, mode: &str, args: Vec<(Rc<str>, Value)>, out: &mut Out) -> Result<(), String> {
        let mut best: Option<&Rule> = None;
        for r in self.sh.rules.iter().filter(|r| r.mode == mode) {
            if best.is_none_or(|b| r.prio >= b.prio) && self.matches(&r.pat, n) {
                best = Some(r);
            }
        }
        if let Some(r) = best {
            return self.call_tpl(&r.tpl, n, pos, size, args, out);
        }
        match n.n().kind {
            Kind::Root | Kind::Element => {
                let kids = n.n().children.clone();
                let size = kids.len();
                for (i, c) in kids.into_iter().enumerate() {
                    self.apply(&NodeRef { doc: n.doc.clone(), id: c }, i + 1, size, mode, vec![], out)?;
                }
            }
            Kind::Text | Kind::Attr => {
                let cur = out.cur;
                out.doc.add_text(cur, &n.n().value);
            }
            _ => {}
        }
        Ok(())
    }

    fn sorted(&self, v: Vec<NodeRef>, s: &[Sort]) -> Vec<NodeRef> {
        if s.is_empty() {
            return v;
        }
        let size = v.len();
        let mut k: Vec<(Vec<Value>, NodeRef)> = v
            .into_iter()
            .enumerate()
            .map(|(i, n)| {
                let ks = s
                    .iter()
                    .map(|s| {
                        let v = self.evs(&s.sel, &n, i + 1, size);
                        if s.num { Value::Num(v.num()) } else { Value::Str(v.str().to_lowercase()) }
                    })
                    .collect();
                (ks, n)
            })
            .collect();
        k.sort_by(|a, b| {
            for (i, s) in s.iter().enumerate() {
                let o = match (&a.0[i], &b.0[i]) {
                    (Value::Num(x), Value::Num(y)) => x.partial_cmp(y).unwrap_or_else(|| y.is_nan().cmp(&x.is_nan())),
                    (x, y) => x.str().cmp(&y.str()),
                };
                let o = if s.desc { o.reverse() } else { o };
                if o.is_ne() {
                    return o;
                }
            }
            std::cmp::Ordering::Equal
        });
        k.into_iter().map(|x| x.1).collect()
    }

    fn args(&self, ps: &[Param], n: &NodeRef, pos: usize, size: usize) -> Result<Vec<(Rc<str>, Value)>, String> {
        ps.iter().map(|p| Ok((p.name.clone(), self.param_value(p, n, pos, size)?))).collect()
    }

    fn run(&self, b: &Body, n: &NodeRef, pos: usize, size: usize, out: &mut Out) -> Result<(), String> {
        let len = self.vars.borrow().len();
        let r = self.run_in(b, n, pos, size, out);
        self.vars.borrow_mut().truncate(len);
        r
    }

    fn run_in(&self, b: &Body, n: &NodeRef, pos: usize, size: usize, out: &mut Out) -> Result<(), String> {
        for i in b.iter() {
            match i {
                Ins::Text(t) => out.doc.add_text(out.cur, t),
                Ins::ValueOf(e) => {
                    let s = self.evs(e, n, pos, size).str();
                    out.doc.add_text(out.cur, &s);
                }
                Ins::If(e, b) => {
                    if self.evs(e, n, pos, size).bool() {
                        self.run(b, n, pos, size, out)?;
                    }
                }
                Ins::Choose(v) => {
                    for (t, b) in v {
                        if t.as_ref().is_none_or(|t| self.evs(t, n, pos, size).bool()) {
                            self.run(b, n, pos, size, out)?;
                            break;
                        }
                    }
                }
                Ins::ForEach(e, s, b) => {
                    let v = self.sorted(self.evs(e, n, pos, size).nodes(), s);
                    let size = v.len();
                    for (i, x) in v.iter().enumerate() {
                        self.run(b, x, i + 1, size, out)?;
                    }
                }
                Ins::Call(name, ps) => match self.sh.named.get(name) {
                    Some(t) => {
                        let a = self.args(ps, n, pos, size)?;
                        self.call_tpl(t, n, pos, size, a, out)?;
                    }
                    None => log(&format!("Không có mẫu con '{name}'")),
                },
                Ins::Apply(e, mode, s, ps) => {
                    let v = match e {
                        Some(e) => self.evs(e, n, pos, size).nodes(),
                        None => n.n().children.iter().map(|&c| NodeRef { doc: n.doc.clone(), id: c }).collect(),
                    };
                    let v = self.sorted(v, s);
                    let a = self.args(ps, n, pos, size)?;
                    for (i, x) in v.iter().enumerate() {
                        self.apply(x, i + 1, v.len(), mode, a.clone(), out)?;
                    }
                }
                Ins::Var(p) => {
                    let v = self.param_value(p, n, pos, size)?;
                    self.vars.borrow_mut().push((p.name.clone(), v));
                }
                Ins::ParamDef(p) => {
                    let given = {
                        let v = self.vars.borrow();
                        v[self.base.get()..].iter().find(|x| x.0.strip_prefix('\0') == Some(&*p.name)).map(|x| x.1.clone())
                    };
                    let v = match given {
                        Some(v) => v,
                        None => self.param_value(p, n, pos, size)?,
                    };
                    self.vars.borrow_mut().push((p.name.clone(), v));
                }
                Ins::Elem((p, l, u), at, b) => {
                    let id = out.doc.add_element(out.cur, p, l, u);
                    for ((p, l, u), v) in at {
                        let s = self.avt(v, n, pos, size);
                        out.doc.set_attr(id, p, l, u, s);
                    }
                    let c = std::mem::replace(&mut out.cur, id);
                    self.run(b, n, pos, size, out)?;
                    out.cur = c;
                }
                Ins::Element(a, b) => {
                    let nm = self.avt(a, n, pos, size);
                    let (p, l) = nm.split_once(':').unwrap_or(("", &nm));
                    let id = out.doc.add_element(out.cur, &p.into(), &l.into(), &"".into());
                    let c = std::mem::replace(&mut out.cur, id);
                    self.run(b, n, pos, size, out)?;
                    out.cur = c;
                }
                Ins::Attribute(a, b) => {
                    let nm = self.avt(a, n, pos, size);
                    let v = self.frag(b, n, pos, size)?.text(0);
                    if out.doc.n(out.cur).kind == Kind::Element && out.doc.n(out.cur).children.is_empty() {
                        let l = nm.rsplit(':').next().unwrap_or(&nm);
                        out.doc.set_attr(out.cur, &"".into(), &l.into(), &"".into(), v);
                    }
                }
                Ins::Copy(b) => {
                    let x = n.n();
                    match x.kind {
                        Kind::Element => {
                            let id = out.doc.add_element(out.cur, &x.prefix, &x.local, &x.ns);
                            let c = std::mem::replace(&mut out.cur, id);
                            self.run(b, n, pos, size, out)?;
                            out.cur = c;
                        }
                        Kind::Root => self.run(b, n, pos, size, out)?,
                        _ => copy_node(n, out),
                    }
                }
                Ins::CopyOf(e) => match self.evs(e, n, pos, size) {
                    v @ (Value::Nodes(_) | Value::Frag(_)) => v.nodes().iter().for_each(|x| copy_node(x, out)),
                    v => out.doc.add_text(out.cur, &v.str()),
                },
                Ins::Number { value, any, count, format } => {
                    let k = match value {
                        Some(e) => self.evs(e, n, pos, size).num(),
                        None => self.number(n, *any, count.as_ref()) as f64,
                    };
                    let f = self.avt(format, n, pos, size);
                    out.doc.add_text(out.cur, &fmt_seq(k, &f));
                }
                Ins::Comment | Ins::Message => {}
            }
        }
        Ok(())
    }

    fn number(&self, n: &NodeRef, any: bool, count: Option<&Expr>) -> usize {
        let like = |x: &NodeRef| match count {
            Some(e) => self.matches(e, x),
            None => x.n().kind == n.n().kind && x.n().local == n.n().local && x.n().ns == n.n().ns,
        };
        if any {
            return (1..=n.id).filter(|&i| n.doc.n(i).kind != Kind::Attr && like(&NodeRef { doc: n.doc.clone(), id: i })).count();
        }
        let mut t = n.clone();
        while !like(&t) {
            if t.id == 0 {
                return 0;
            }
            t.id = t.n().parent;
        }
        let sib = &n.doc.n(t.n().parent).children;
        sib.iter().take_while(|&&c| c <= t.id).filter(|&&c| like(&NodeRef { doc: n.doc.clone(), id: c })).count()
    }

    fn key(&self, name: &str, want: &[String]) -> Result<Value, String> {
        if !self.keys.borrow().contains_key(name) {
            let mut m: HashMap<String, Vec<NodeRef>> = HashMap::new();
            for (_, pat, us) in self.sh.keys.iter().filter(|k| k.0 == name) {
                for id in 1..self.root.doc.nodes.len() as Id {
                    let n = NodeRef { doc: self.root.doc.clone(), id };
                    if self.matches(pat, &n) {
                        match xpath::eval(us, &Cx { node: &n, pos: 1, size: 1, env: self })? {
                            Value::Nodes(v) => v.iter().for_each(|x| m.entry(x.text()).or_default().push(n.clone())),
                            v => m.entry(v.str()).or_default().push(n),
                        }
                    }
                }
            }
            self.keys.borrow_mut().insert(name.into(), m);
        }
        let k = self.keys.borrow();
        let mut v: Vec<NodeRef> = want.iter().filter_map(|w| k[name].get(w)).flatten().cloned().collect();
        xpath::sort_doc(&mut v);
        Ok(Value::Nodes(v))
    }

    fn format_number(&self, x: f64, pat: &str, name: &str) -> String {
        let std = DecFmt { dec: '.', grp: ',' };
        let f = self.sh.decfmt.get(name).unwrap_or(&std);
        if x.is_nan() {
            return "NaN".into();
        }
        let (pos_p, neg_p) = pat.split_once(';').map(|(a, b)| (a, Some(b))).unwrap_or((pat, None));
        let neg = x < 0.0;
        let p = if neg { neg_p.unwrap_or(pos_p) } else { pos_p };
        let act = |c: char| c == '#' || c == '0' || c == f.dec || c == f.grp;
        let st = p.find(act).unwrap_or(p.len());
        let en = p.rfind(act).map(|i| i + p[i..].chars().next().unwrap().len_utf8()).unwrap_or(st);
        let (pre, core, suf) = (&p[..st], &pos_p[pos_p.find(act).unwrap_or(0)..pos_p.rfind(act).map(|i| i + 1).unwrap_or(0)], &p[en..]);
        let (ip, fp) = core.split_once(f.dec).unwrap_or((core, ""));
        let min_i = ip.matches('0').count();
        let grp = ip.rfind(f.grp).map(|i| ip[i..].chars().count() - 1).unwrap_or(0);
        let (min_f, max_f) = (fp.matches('0').count(), fp.chars().filter(|c| *c == '0' || *c == '#').count());
        let mut v = x.abs();
        if pre.contains('%') || suf.contains('%') {
            v *= 100.0;
        }
        // Làm tròn nửa lên trên chuỗi thập phân ngắn nhất để tránh sai số nhị phân.
        let s = round_dec(&format!("{v}"), max_f);
        let (mut i, mut fr) = s.split_once('.').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((s.clone(), String::new()));
        while fr.len() > min_f && fr.ends_with('0') {
            fr.pop();
        }
        while fr.len() < min_f {
            fr.push('0');
        }
        if i == "0" && min_i == 0 && !(fr.is_empty()) {
            i.clear();
        }
        while i.len() < min_i {
            i.insert(0, '0');
        }
        if grp > 0 {
            let n = i.len();
            i = i.chars().enumerate().flat_map(|(k, c)| if k > 0 && (n - k) % grp == 0 { vec![f.grp, c] } else { vec![c] }).collect();
        }
        let mut r = String::new();
        if neg && neg_p.is_none() {
            r.push('-');
        }
        r += pre;
        r += &i;
        if !fr.is_empty() {
            r.push(f.dec);
            r += &fr;
        }
        r + suf
    }
}

fn round_dec(s: &str, places: usize) -> String {
    let (i, f) = s.split_once('.').unwrap_or((s, ""));
    if f.len() <= places {
        return s.to_string();
    }
    let up = f.as_bytes()[places] >= b'5';
    let mut d: Vec<u8> = i.bytes().chain(f.bytes().take(places)).collect();
    if up {
        let mut k = d.len();
        loop {
            if k == 0 {
                d.insert(0, b'1');
                break;
            }
            k -= 1;
            if d[k] == b'9' {
                d[k] = b'0';
            } else {
                d[k] += 1;
                break;
            }
        }
    }
    let p = d.len() - places;
    let t = String::from_utf8(d).unwrap();
    if places == 0 { t } else { format!("{}.{}", &t[..p], &t[p..]) }
}

fn copy_node(n: &NodeRef, out: &mut Out) {
    let x = n.n();
    match x.kind {
        Kind::Root => x.children.iter().for_each(|&c| copy_node(&NodeRef { doc: n.doc.clone(), id: c }, out)),
        Kind::Element => {
            let id = out.doc.add_element(out.cur, &x.prefix, &x.local, &x.ns);
            let c = std::mem::replace(&mut out.cur, id);
            for &k in x.attrs.iter().chain(&x.children) {
                copy_node(&NodeRef { doc: n.doc.clone(), id: k }, out);
            }
            out.cur = c;
        }
        Kind::Attr => {
            if out.doc.n(out.cur).kind == Kind::Element {
                out.doc.set_attr(out.cur, &x.prefix, &x.local, &x.ns, x.value.clone())
            }
        }
        Kind::Text => out.doc.add_text(out.cur, &x.value),
        _ => {}
    }
}

fn fmt_seq(k: f64, f: &str) -> String {
    if !k.is_finite() || k < 1.0 {
        return xpath::num_to_str(k);
    }
    let n = k.round() as usize;
    let st = f.find(|c: char| c.is_alphanumeric()).unwrap_or(0);
    let en = f.rfind(|c: char| c.is_alphanumeric()).map(|i| i + 1).unwrap_or(0);
    let (pre, tok, suf) = if en == 0 { (f, "1", "") } else { (&f[..st], f.get(st..en).unwrap_or("1"), f.get(en..).unwrap_or("")) };
    let roman = |mut n: usize| {
        let mut s = String::new();
        for (v, r) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
            while n >= v {
                s += r;
                n -= v;
            }
        }
        s
    };
    let alpha = |mut n: usize| {
        let mut s = String::new();
        while n > 0 {
            n -= 1;
            s.insert(0, (b'A' + (n % 26) as u8) as char);
            n /= 26;
        }
        s
    };
    let t = match tok {
        "I" => roman(n),
        "i" => roman(n).to_lowercase(),
        "A" => alpha(n),
        "a" => alpha(n).to_lowercase(),
        t => format!("{n:0w$}", w = t.len()),
    };
    format!("{pre}{t}{suf}")
}

/// Định dạng số kiểu Việt Nam cho các ô class="number" (common.js của bản gốc).
fn fmt_vn(s: &str) -> Option<String> {
    let t = s.trim();
    let (neg, t) = t.strip_prefix('-').map(|x| (true, x)).unwrap_or((false, t));
    let (i, f) = t.split_once('.').map(|(a, b)| (a, Some(b))).unwrap_or((t, None));
    if i.is_empty() || !i.bytes().all(|c| c.is_ascii_digit()) || f.is_some_and(|f| !f.bytes().all(|c| c.is_ascii_digit())) {
        return None;
    }
    let i = i.trim_start_matches('0');
    let i = if i.is_empty() { "0" } else { i };
    let mut o = String::new();
    for (k, c) in i.chars().enumerate() {
        if k > 0 && (i.len() - k) % 3 == 0 {
            o.push('.');
        }
        o.push(c);
    }
    if let Some(f) = f {
        o.push(',');
        o += f;
    }
    Some(if neg { format!("({o})") } else { o })
}

pub fn esc(s: &str, attr: bool) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o += "&amp;",
            '<' => o += "&lt;",
            '>' => o += "&gt;",
            '"' if attr => o += "&quot;",
            '\u{a0}' => o += "&nbsp;",
            c => o.push(c),
        }
    }
    o
}

#[cfg(debug_assertions)]
pub fn to_xml(d: &Doc) -> String {
    fn go(d: &Doc, id: Id, o: &mut String) {
        let n = d.n(id);
        match n.kind {
            Kind::Text => *o += &esc(&n.value, false).replace("&nbsp;", "\u{a0}"),
            Kind::Element => {
                *o += &format!("<{}", n.local);
                for &a in &n.attrs {
                    *o += &format!(" {}=\"{}\"", d.n(a).local, esc(&d.n(a).value, true).replace("&nbsp;", "\u{a0}"));
                }
                o.push('>');
                n.children.iter().for_each(|&c| go(d, c, o));
                *o += &format!("</{}>", n.local);
            }
            _ => {}
        }
    }
    let mut o = String::from("<R>");
    d.n(0).children.iter().for_each(|&c| go(d, c, &mut o));
    o + "</R>"
}

const VOID: &[&str] = &["area", "base", "basefont", "br", "col", "frame", "hr", "img", "input", "isindex", "link", "meta", "param"];

pub fn to_html(d: &Doc) -> String {
    let mut o = String::new();
    for &c in &d.n(0).children {
        ser(d, c, &mut o);
    }
    o
}

fn ser(d: &Doc, id: Id, o: &mut String) {
    let n = d.n(id);
    match n.kind {
        Kind::Text => *o += &esc(&n.value, false),
        Kind::Element => {
            let lname = n.local.to_ascii_lowercase();
            // Nội dung hồ sơ không được mang mã chạy hay tải tài nguyên ngoài.
            if matches!(lname.as_str(), "script" | "link" | "meta" | "iframe" | "object" | "embed" | "base") {
                return;
            }
            let q = d.qname(id);
            o.push('<');
            *o += &q;
            for &a in &n.attrs {
                if d.n(a).local.to_ascii_lowercase().starts_with("on") {
                    continue;
                }
                o.push(' ');
                *o += &d.qname(a);
                *o += "=\"";
                *o += &esc(&d.n(a).value, true);
                o.push('"');
            }
            o.push('>');
            if VOID.contains(&lname.as_str()) {
                return;
            }
            if lname == "style" {
                *o += &d.text(id).replace("</", "<\\/");
            } else {
                let num = d.attr(id, "class").is_some_and(|c| c.split_whitespace().any(|x| x == "number")).then(|| fmt_vn(&d.text(id))).flatten();
                match num {
                    Some(t) => *o += &t,
                    None => n.children.iter().for_each(|&c| ser(d, c, o)),
                }
            }
            *o += "</";
            *o += &q;
            o.push('>');
        }
        _ => {}
    }
}

#[cfg(test)]
mod t {
    use super::*;
    #[test]
    fn so() {
        assert_eq!(fmt_vn("1234567").unwrap(), "1.234.567");
        assert_eq!(fmt_vn("-1500.25").unwrap(), "(1.500,25)");
        assert_eq!(fmt_vn("0").unwrap(), "0");
        assert_eq!(fmt_vn("abc"), None);
        assert_eq!(round_dec("99.995", 2), "100.00");
        assert_eq!(fmt_seq(4.0, "I"), "IV");
    }
}
