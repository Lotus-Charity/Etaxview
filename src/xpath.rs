//! XPath 1.0.
use crate::xml::{Doc, Id, Kind};
use std::rc::Rc;

#[derive(Clone)]
pub struct NodeRef {
    pub doc: Rc<Doc>,
    pub id: Id,
}
impl PartialEq for NodeRef {
    fn eq(&self, o: &Self) -> bool {
        self.id == o.id && Rc::ptr_eq(&self.doc, &o.doc)
    }
}
impl NodeRef {
    pub fn n(&self) -> &crate::xml::Node {
        self.doc.n(self.id)
    }
    pub fn text(&self) -> String {
        self.doc.text(self.id)
    }
    fn at(&self, id: Id) -> NodeRef {
        NodeRef { doc: self.doc.clone(), id }
    }
    fn key(&self) -> (usize, Id) {
        (Rc::as_ptr(&self.doc) as usize, self.id)
    }
}

#[derive(Clone)]
pub enum Value {
    Num(f64),
    Str(String),
    Bool(bool),
    Nodes(Vec<NodeRef>),
    Frag(Rc<Doc>),
}

pub fn num_to_str(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n.is_infinite() {
        if n > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else if n == 0.0 {
        "0".into()
    } else {
        format!("{n}")
    }
}
pub fn str_to_num(s: &str) -> f64 {
    let t = s.trim_matches([' ', '\t', '\r', '\n']);
    let b = t.strip_prefix('-').unwrap_or(t);
    if b.is_empty() || b == "." || !b.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return f64::NAN;
    }
    t.parse().unwrap_or(f64::NAN)
}

impl Value {
    pub fn str(&self) -> String {
        match self {
            Value::Num(n) => num_to_str(*n),
            Value::Str(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            Value::Nodes(v) => v.first().map(|n| n.text()).unwrap_or_default(),
            Value::Frag(d) => d.text(0),
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            Value::Num(n) => *n,
            Value::Bool(b) => *b as u8 as f64,
            _ => str_to_num(&self.str()),
        }
    }
    pub fn bool(&self) -> bool {
        match self {
            Value::Num(n) => *n != 0.0 && !n.is_nan(),
            Value::Bool(b) => *b,
            Value::Str(s) => !s.is_empty(),
            Value::Nodes(v) => !v.is_empty(),
            Value::Frag(_) => true,
        }
    }
    /// Cho phép dùng thẳng biến dạng cây như tập nút (nới hơn chuẩn 1.0).
    pub fn nodes(&self) -> Vec<NodeRef> {
        match self {
            Value::Nodes(v) => v.clone(),
            Value::Frag(d) => vec![NodeRef { doc: d.clone(), id: 0 }],
            _ => vec![],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Axis {
    Child, Descendant, Parent, Ancestor, FollowingSibling, PrecedingSibling, Following, Preceding, Attribute, Slf, DescendantOrSelf, AncestorOrSelf,
}
#[derive(Debug, Clone)]
pub enum Test {
    Name(Rc<str>, Rc<str>),
    NsAny(Rc<str>),
    Any,
    Text,
    Comment,
    Pi(Option<String>),
    Node,
}
#[derive(Debug, Clone)]
pub struct Step {
    pub axis: Axis,
    pub test: Test,
    pub preds: Vec<Expr>,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Op {
    Or, And, Eq, Ne, Lt, Le, Gt, Ge, Add, Sub, Mul, Div, Mod,
}
#[derive(Debug, Clone)]
pub enum Expr {
    Num(f64),
    Str(String),
    Var(String),
    Bin(Op, Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
    Union(Box<Expr>, Box<Expr>),
    Func(String, Vec<Expr>),
    /// gốc tuyệt đối?, biểu thức đầu, các bước
    Path(bool, Option<Box<Expr>>, Vec<Step>),
    Filter(Box<Expr>, Vec<Expr>),
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64), Str(String), Name(String), Var(String), Sym(&'static str), End,
}

fn is_name_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}
fn is_name_ch(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '\u{b7}') || ('\u{300}'..='\u{36f}').contains(&c)
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut v = vec![];
    let mut i = 0;
    let qname = |i: &mut usize| {
        let mut n = String::new();
        while *i < c.len() && is_name_ch(c[*i]) {
            n.push(c[*i]);
            *i += 1;
        }
        if *i + 1 < c.len() && c[*i] == ':' && c[*i + 1] != ':' && (is_name_start(c[*i + 1]) || c[*i + 1] == '*') {
            n.push(':');
            *i += 1;
            if c[*i] == '*' {
                n.push('*');
                *i += 1;
            } else {
                while *i < c.len() && is_name_ch(c[*i]) {
                    n.push(c[*i]);
                    *i += 1;
                }
            }
        }
        n
    };
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|x| x.is_ascii_digit())) {
            let st = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            v.push(Tok::Num(c[st..i].iter().collect::<String>().parse().map_err(|_| "Số không hợp lệ")?));
        } else if ch == '"' || ch == '\'' {
            let st = i + 1;
            i += 1;
            while i < c.len() && c[i] != ch {
                i += 1;
            }
            if i >= c.len() {
                return Err(format!("Thiếu dấu nháy: {s}"));
            }
            v.push(Tok::Str(c[st..i].iter().collect()));
            i += 1;
        } else if ch == '$' {
            i += 1;
            v.push(Tok::Var(qname(&mut i)));
        } else if is_name_start(ch) {
            v.push(Tok::Name(qname(&mut i)));
        } else {
            let two: String = c[i..(i + 2).min(c.len())].iter().collect();
            let sy = ["//", "::", "..", "!=", "<=", ">="].into_iter().find(|x| *x == two);
            if let Some(x) = sy {
                v.push(Tok::Sym(x));
                i += 2;
                continue;
            }
            let one = ["/", "(", ")", "[", "]", ".", "@", ",", "|", "+", "-", "=", "<", ">", "*"].into_iter().find(|x| x.starts_with(ch));
            match one {
                Some(x) => v.push(Tok::Sym(x)),
                None => return Err(format!("Ký tự lạ '{ch}' trong XPath: {s}")),
            }
            i += 1;
        }
    }
    v.push(Tok::End);
    Ok(v)
}

struct Ps<'a> {
    t: Vec<Tok>,
    i: usize,
    ns: &'a dyn Fn(&str) -> Option<Rc<str>>,
}

pub fn parse(s: &str, ns: &dyn Fn(&str) -> Option<Rc<str>>) -> Result<Expr, String> {
    let mut p = Ps { t: lex(s)?, i: 0, ns };
    let e = p.expr(0)?;
    if p.t[p.i] != Tok::End {
        return Err(format!("XPath sai cú pháp: {s}"));
    }
    Ok(e)
}

impl Ps<'_> {
    fn sym(&self, s: &str) -> bool {
        matches!(&self.t[self.i], Tok::Sym(x) if *x == s)
    }
    fn eat(&mut self, s: &str) -> bool {
        let r = self.sym(s);
        if r {
            self.i += 1;
        }
        r
    }
    fn want(&mut self, s: &str) -> Result<(), String> {
        if self.eat(s) { Ok(()) } else { Err(format!("XPath thiếu '{s}'")) }
    }
    fn binop(&self) -> Option<(Op, u8)> {
        Some(match &self.t[self.i] {
            Tok::Name(n) => match n.as_str() {
                "or" => (Op::Or, 1),
                "and" => (Op::And, 2),
                "div" => (Op::Div, 6),
                "mod" => (Op::Mod, 6),
                _ => return None,
            },
            Tok::Sym(s) => match *s {
                "=" => (Op::Eq, 3),
                "!=" => (Op::Ne, 3),
                "<" => (Op::Lt, 4),
                "<=" => (Op::Le, 4),
                ">" => (Op::Gt, 4),
                ">=" => (Op::Ge, 4),
                "+" => (Op::Add, 5),
                "-" => (Op::Sub, 5),
                "*" => (Op::Mul, 6),
                _ => return None,
            },
            _ => return None,
        })
    }
    fn expr(&mut self, min: u8) -> Result<Expr, String> {
        let mut l = self.unary()?;
        while let Some((op, p)) = self.binop() {
            if p < min.max(1) {
                break;
            }
            self.i += 1;
            let r = self.expr(p + 1)?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }
    fn unary(&mut self) -> Result<Expr, String> {
        if self.eat("-") {
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        let mut l = self.path()?;
        while self.eat("|") {
            let r = self.path()?;
            l = Expr::Union(Box::new(l), Box::new(r));
        }
        Ok(l)
    }
    fn preds(&mut self) -> Result<Vec<Expr>, String> {
        let mut v = vec![];
        while self.eat("[") {
            v.push(self.expr(0)?);
            self.want("]")?;
        }
        Ok(v)
    }
    fn is_func(&self) -> bool {
        matches!(&self.t[self.i], Tok::Name(n) if !matches!(n.as_str(), "text" | "node" | "comment" | "processing-instruction")) && matches!(self.t[self.i + 1], Tok::Sym("("))
    }
    fn step_start(&self) -> bool {
        matches!(&self.t[self.i], Tok::Name(_) | Tok::Sym("." | ".." | "@" | "*"))
    }
    fn path(&mut self) -> Result<Expr, String> {
        let prim = match &self.t[self.i] {
            Tok::Num(n) => Some(Expr::Num(*n)),
            Tok::Str(s) => Some(Expr::Str(s.clone())),
            Tok::Var(s) => Some(Expr::Var(s.clone())),
            _ => None,
        };
        let head = if let Some(p) = prim {
            self.i += 1;
            Some(p)
        } else if self.eat("(") {
            let e = self.expr(0)?;
            self.want(")")?;
            Some(e)
        } else if self.is_func() {
            let Tok::Name(n) = self.t[self.i].clone() else { unreachable!() };
            self.i += 2;
            let mut a = vec![];
            if !self.eat(")") {
                loop {
                    a.push(self.expr(0)?);
                    if self.eat(")") {
                        break;
                    }
                    self.want(",")?;
                }
            }
            Some(Expr::Func(n, a))
        } else {
            None
        };
        let dos = || Step { axis: Axis::DescendantOrSelf, test: Test::Node, preds: vec![] };
        let mut steps = vec![];
        if let Some(h) = head {
            let pr = self.preds()?;
            let h = if pr.is_empty() { h } else { Expr::Filter(Box::new(h), pr) };
            if self.eat("//") {
                steps.push(dos());
            } else if !self.eat("/") {
                return Ok(h);
            }
            self.steps(&mut steps)?;
            return Ok(Expr::Path(false, Some(Box::new(h)), steps));
        }
        let abs = if self.eat("//") {
            steps.push(dos());
            true
        } else if self.eat("/") {
            if !self.step_start() {
                return Ok(Expr::Path(true, None, steps));
            }
            true
        } else {
            false
        };
        self.steps(&mut steps)?;
        Ok(Expr::Path(abs, None, steps))
    }
    fn steps(&mut self, v: &mut Vec<Step>) -> Result<(), String> {
        loop {
            v.push(self.step()?);
            if self.eat("//") {
                v.push(Step { axis: Axis::DescendantOrSelf, test: Test::Node, preds: vec![] });
            } else if !self.eat("/") {
                return Ok(());
            }
        }
    }
    fn step(&mut self) -> Result<Step, String> {
        if self.eat(".") {
            return Ok(Step { axis: Axis::Slf, test: Test::Node, preds: self.preds()? });
        }
        if self.eat("..") {
            return Ok(Step { axis: Axis::Parent, test: Test::Node, preds: self.preds()? });
        }
        let mut axis = Axis::Child;
        if self.eat("@") {
            axis = Axis::Attribute;
        } else if let (Tok::Name(n), Tok::Sym("::")) = (&self.t[self.i], &self.t[(self.i + 1).min(self.t.len() - 1)]) {
            axis = match n.as_str() {
                "child" => Axis::Child,
                "descendant" => Axis::Descendant,
                "parent" => Axis::Parent,
                "ancestor" => Axis::Ancestor,
                "following-sibling" => Axis::FollowingSibling,
                "preceding-sibling" => Axis::PrecedingSibling,
                "following" => Axis::Following,
                "preceding" => Axis::Preceding,
                "attribute" => Axis::Attribute,
                "self" => Axis::Slf,
                "descendant-or-self" => Axis::DescendantOrSelf,
                "ancestor-or-self" => Axis::AncestorOrSelf,
                x => return Err(format!("Trục XPath lạ: {x}")),
            };
            self.i += 2;
        }
        let test = if self.eat("*") {
            Test::Any
        } else if let Tok::Name(n) = self.t[self.i].clone() {
            self.i += 1;
            if self.sym("(") {
                self.i += 1;
                let mut arg = None;
                if let Tok::Str(s) = self.t[self.i].clone() {
                    arg = Some(s);
                    self.i += 1;
                }
                self.want(")")?;
                match n.as_str() {
                    "text" => Test::Text,
                    "node" => Test::Node,
                    "comment" => Test::Comment,
                    "processing-instruction" => Test::Pi(arg),
                    x => return Err(format!("Hàm {x} đặt sai chỗ")),
                }
            } else if let Some((p, l)) = n.split_once(':') {
                let u = (self.ns)(p).ok_or_else(|| format!("Tiền tố '{p}' chưa khai báo"))?;
                if l == "*" { Test::NsAny(u) } else { Test::Name(u, l.into()) }
            } else {
                Test::Name("".into(), n.as_str().into())
            }
        } else {
            return Err("XPath thiếu bước".into());
        };
        Ok(Step { axis, test, preds: self.preds()? })
    }
}

pub trait Env {
    fn var(&self, name: &str) -> Result<Value, String>;
    fn current(&self) -> NodeRef;
    fn call(&self, name: &str, args: Vec<Value>, cx: &Cx) -> Result<Value, String>;
}
pub struct Cx<'a> {
    pub node: &'a NodeRef,
    pub pos: usize,
    pub size: usize,
    pub env: &'a dyn Env,
}

pub fn test_node(d: &Doc, id: Id, t: &Test, principal: Kind) -> bool {
    let n = d.n(id);
    match t {
        Test::Name(u, l) => n.kind == principal && n.local == *l && n.ns == *u,
        Test::NsAny(u) => n.kind == principal && n.ns == *u,
        Test::Any => n.kind == principal,
        Test::Text => n.kind == Kind::Text,
        Test::Comment => n.kind == Kind::Comment,
        Test::Pi(a) => n.kind == Kind::Pi && a.as_ref().is_none_or(|a| **a == *n.local),
        Test::Node => true,
    }
}

fn descend(d: &Doc, id: Id, f: &mut impl FnMut(Id)) {
    for &c in &d.n(id).children {
        f(c);
        descend(d, c, f);
    }
}

fn axis_nodes(d: &Doc, id: Id, ax: Axis, t: &Test) -> Vec<Id> {
    let mut v = vec![];
    let pk = if ax == Axis::Attribute { Kind::Attr } else { Kind::Element };
    let mut put = |i: Id| {
        if test_node(d, i, t, pk) {
            v.push(i)
        }
    };
    let n = d.n(id);
    match ax {
        Axis::Child => n.children.iter().for_each(|&c| put(c)),
        Axis::Attribute => n.attrs.iter().for_each(|&c| put(c)),
        Axis::Slf => put(id),
        Axis::Parent => {
            if id != 0 {
                put(n.parent)
            }
        }
        Axis::Descendant => descend(d, id, &mut put),
        Axis::DescendantOrSelf => {
            put(id);
            descend(d, id, &mut put)
        }
        Axis::Ancestor | Axis::AncestorOrSelf => {
            if ax == Axis::AncestorOrSelf {
                put(id)
            }
            let mut i = id;
            while i != 0 {
                i = d.n(i).parent;
                put(i);
            }
        }
        Axis::FollowingSibling | Axis::PrecedingSibling => {
            if id != 0 && n.kind != Kind::Attr {
                let sib = &d.n(n.parent).children;
                let k = sib.iter().position(|&x| x == id).unwrap_or(0);
                if ax == Axis::FollowingSibling {
                    sib[k + 1..].iter().for_each(|&c| put(c))
                } else {
                    sib[..k].iter().rev().for_each(|&c| put(c))
                }
            }
        }
        Axis::Following | Axis::Preceding => {
            let mut anc = vec![id];
            let mut i = id;
            while i != 0 {
                i = d.n(i).parent;
                anc.push(i);
            }
            let mut own = vec![];
            descend(d, id, &mut |x| own.push(x));
            let last = own.last().copied().unwrap_or(id);
            let all = 1..d.nodes.len() as Id;
            if ax == Axis::Following {
                all.filter(|&x| x > last && d.n(x).kind != Kind::Attr).for_each(put)
            } else {
                all.rev().filter(|&x| x < id && d.n(x).kind != Kind::Attr && !anc.contains(&x)).for_each(put)
            }
        }
    }
    v
}

fn filter(mut v: Vec<NodeRef>, preds: &[Expr], env: &dyn Env) -> Result<Vec<NodeRef>, String> {
    for p in preds {
        if let Expr::Num(n) = p {
            let k = *n as usize;
            v = if k >= 1 && k <= v.len() && *n == k as f64 { vec![v[k - 1].clone()] } else { vec![] };
            continue;
        }
        let size = v.len();
        let mut o = Vec::new();
        for (i, n) in v.into_iter().enumerate() {
            let r = eval(p, &Cx { node: &n, pos: i + 1, size, env })?;
            let ok = match r {
                Value::Num(x) => x == (i + 1) as f64,
                r => r.bool(),
            };
            if ok {
                o.push(n);
            }
        }
        v = o;
    }
    Ok(v)
}

pub fn sort_doc(v: &mut Vec<NodeRef>) {
    if v.windows(2).all(|w| w[0].key() < w[1].key()) {
        return;
    }
    v.sort_by_key(|n| n.key());
    v.dedup();
}

fn cmp(op: Op, a: &Value, b: &Value) -> bool {
    let num = |x: f64, y: f64| match op {
        Op::Eq => x == y,
        Op::Ne => x != y,
        Op::Lt => x < y,
        Op::Le => x <= y,
        Op::Gt => x > y,
        _ => x >= y,
    };
    let st = |x: &str, y: &str| match op {
        Op::Eq => x == y,
        Op::Ne => x != y,
        _ => num(str_to_num(x), str_to_num(y)),
    };
    match (a, b) {
        (Value::Nodes(x), Value::Nodes(y)) => {
            let ys: Vec<String> = y.iter().map(|n| n.text()).collect();
            x.iter().any(|n| {
                let t = n.text();
                ys.iter().any(|u| st(&t, u))
            })
        }
        (Value::Nodes(_), Value::Bool(_)) | (Value::Bool(_), Value::Nodes(_)) => num(a.bool() as u8 as f64, b.bool() as u8 as f64),
        (Value::Nodes(x), Value::Num(n)) => x.iter().any(|m| num(str_to_num(&m.text()), *n)),
        (Value::Num(n), Value::Nodes(x)) => x.iter().any(|m| num(*n, str_to_num(&m.text()))),
        (Value::Nodes(x), _) => {
            let t = b.str();
            x.iter().any(|m| st(&m.text(), &t))
        }
        (_, Value::Nodes(x)) => {
            let t = a.str();
            x.iter().any(|m| st(&t, &m.text()))
        }
        _ if matches!(op, Op::Eq | Op::Ne) => {
            if matches!(a, Value::Bool(_)) || matches!(b, Value::Bool(_)) {
                (a.bool() == b.bool()) == (op == Op::Eq)
            } else if matches!(a, Value::Num(_)) || matches!(b, Value::Num(_)) {
                num(a.num(), b.num())
            } else {
                st(&a.str(), &b.str())
            }
        }
        _ => num(a.num(), b.num()),
    }
}

pub fn eval(e: &Expr, cx: &Cx) -> Result<Value, String> {
    Ok(match e {
        Expr::Num(n) => Value::Num(*n),
        Expr::Str(s) => Value::Str(s.clone()),
        Expr::Var(v) => cx.env.var(v)?,
        Expr::Neg(x) => Value::Num(-eval(x, cx)?.num()),
        Expr::Bin(op, a, b) => match op {
            Op::Or => Value::Bool(eval(a, cx)?.bool() || eval(b, cx)?.bool()),
            Op::And => Value::Bool(eval(a, cx)?.bool() && eval(b, cx)?.bool()),
            Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => Value::Bool(cmp(*op, &eval(a, cx)?, &eval(b, cx)?)),
            _ => {
                let (x, y) = (eval(a, cx)?.num(), eval(b, cx)?.num());
                Value::Num(match op {
                    Op::Add => x + y,
                    Op::Sub => x - y,
                    Op::Mul => x * y,
                    Op::Div => x / y,
                    _ => x % y,
                })
            }
        },
        Expr::Union(a, b) => {
            let mut v = eval(a, cx)?.nodes();
            v.extend(eval(b, cx)?.nodes());
            sort_doc(&mut v);
            Value::Nodes(v)
        }
        Expr::Filter(b, p) => Value::Nodes(filter(eval(b, cx)?.nodes(), p, cx.env)?),
        Expr::Path(abs, head, steps) => {
            let mut cur = match head {
                Some(h) => eval(h, cx)?.nodes(),
                None if *abs => vec![cx.node.at(0)],
                None => vec![cx.node.clone()],
            };
            for s in steps {
                let mut next: Vec<NodeRef> = Vec::new();
                for n in &cur {
                    let v: Vec<NodeRef> = axis_nodes(&n.doc, n.id, s.axis, &s.test).into_iter().map(|i| n.at(i)).collect();
                    next.extend(if s.preds.is_empty() { v } else { filter(v, &s.preds, cx.env)? });
                }
                sort_doc(&mut next);
                cur = next;
            }
            Value::Nodes(cur)
        }
        Expr::Func(name, args) => func(name, args, cx)?,
    })
}

fn func(name: &str, args: &[Expr], cx: &Cx) -> Result<Value, String> {
    let ev = |i: usize| -> Result<Value, String> { args.get(i).map(|a| eval(a, cx)).unwrap_or_else(|| Err(format!("Hàm {name} thiếu tham số"))) };
    let ctx_str = || -> Result<String, String> { if args.is_empty() { Ok(cx.node.text()) } else { Ok(ev(0)?.str()) } };
    let ctx_node = || -> Result<Option<NodeRef>, String> { if args.is_empty() { Ok(Some(cx.node.clone())) } else { Ok(ev(0)?.nodes().first().cloned()) } };
    let xround = |x: f64| (x + 0.5).floor();
    Ok(match name {
        "last" => Value::Num(cx.size as f64),
        "position" => Value::Num(cx.pos as f64),
        "count" => Value::Num(ev(0)?.nodes().len() as f64),
        "local-name" => Value::Str(ctx_node()?.map(|n| n.n().local.to_string()).unwrap_or_default()),
        "name" => Value::Str(ctx_node()?.map(|n| n.doc.qname(n.id)).unwrap_or_default()),
        "namespace-uri" => Value::Str(ctx_node()?.map(|n| n.n().ns.to_string()).unwrap_or_default()),
        "string" => Value::Str(ctx_str()?),
        "concat" => {
            let mut s = String::new();
            for i in 0..args.len() {
                s += &ev(i)?.str();
            }
            Value::Str(s)
        }
        "starts-with" => Value::Bool(ev(0)?.str().starts_with(&ev(1)?.str())),
        "contains" => Value::Bool(ev(0)?.str().contains(&ev(1)?.str())),
        "substring-before" => {
            let s = ev(0)?.str();
            Value::Str(s.split_once(&ev(1)?.str()).map(|x| x.0.to_string()).unwrap_or_default())
        }
        "substring-after" => {
            let s = ev(0)?.str();
            Value::Str(s.split_once(&ev(1)?.str()).map(|x| x.1.to_string()).unwrap_or_default())
        }
        "substring" => {
            let s = ev(0)?.str();
            let a = xround(ev(1)?.num());
            let b = if args.len() > 2 { a + xround(ev(2)?.num()) } else { f64::INFINITY };
            Value::Str(s.chars().enumerate().filter(|(i, _)| (*i as f64 + 1.0) >= a && (*i as f64 + 1.0) < b).map(|x| x.1).collect())
        }
        "string-length" => Value::Num(ctx_str()?.chars().count() as f64),
        "normalize-space" => Value::Str(ctx_str()?.split([' ', '\t', '\r', '\n']).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")),
        "translate" => {
            let (s, f, t) = (ev(0)?.str(), ev(1)?.str(), ev(2)?.str());
            let (f, t): (Vec<char>, Vec<char>) = (f.chars().collect(), t.chars().collect());
            Value::Str(s.chars().filter_map(|c| match f.iter().position(|&x| x == c) {
                Some(i) => t.get(i).copied(),
                None => Some(c),
            }).collect())
        }
        "boolean" => Value::Bool(ev(0)?.bool()),
        "not" => Value::Bool(!ev(0)?.bool()),
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        "number" => Value::Num(if args.is_empty() { str_to_num(&cx.node.text()) } else { ev(0)?.num() }),
        "sum" => Value::Num(ev(0)?.nodes().iter().map(|n| str_to_num(&n.text())).sum()),
        "floor" => Value::Num(ev(0)?.num().floor()),
        "ceiling" => Value::Num(ev(0)?.num().ceil()),
        "round" => Value::Num(xround(ev(0)?.num())),
        "lang" | "id" => Value::Nodes(vec![]),
        "current" => Value::Nodes(vec![cx.env.current()]),
        "generate-id" => Value::Str(ctx_node()?.map(|n| format!("id{}", n.id)).unwrap_or_default()),
        // Vài hàm XPath 2.0 mà một số mẫu lỡ dùng.
        "upper-case" => Value::Str(ctx_str()?.to_uppercase()),
        "lower-case" => Value::Str(ctx_str()?.to_lowercase()),
        _ => {
            let mut v = vec![];
            for i in 0..args.len() {
                v.push(ev(i)?);
            }
            cx.env.call(name, v, cx)?
        }
    })
}
