//! Bộ đọc XML và cây tài liệu tối giản, giữ đủ tiền tố/namespace để tính được C14N khi kiểm tra chữ ký.
use std::rc::Rc;

pub type Id = u32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Root,
    Element,
    Attr,
    Text,
    Comment,
    Pi,
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: Kind,
    pub parent: Id,
    pub prefix: Rc<str>,
    pub local: Rc<str>,
    pub ns: Rc<str>,
    pub value: String,
    pub attrs: Vec<Id>,
    pub children: Vec<Id>,
    /// Khai báo namespace ngay trên phần tử này (tiền tố, uri).
    pub nsdecl: Vec<(Rc<str>, Rc<str>)>,
}

#[derive(Clone, Debug)]
pub struct Doc {
    pub nodes: Vec<Node>,
}

impl Default for Doc {
    fn default() -> Self {
        Self::new()
    }
}

impl Doc {
    pub fn new() -> Doc {
        let e: Rc<str> = "".into();
        Doc { nodes: vec![Node { kind: Kind::Root, parent: 0, prefix: e.clone(), local: e.clone(), ns: e, value: String::new(), attrs: vec![], children: vec![], nsdecl: vec![] }] }
    }
    pub fn n(&self, id: Id) -> &Node {
        &self.nodes[id as usize]
    }
    fn push(&mut self, kind: Kind, parent: Id, prefix: Rc<str>, local: Rc<str>, ns: Rc<str>, value: String) -> Id {
        let id = self.nodes.len() as Id;
        self.nodes.push(Node { kind, parent, prefix, local, ns, value, attrs: vec![], children: vec![], nsdecl: vec![] });
        id
    }
    pub fn add_element(&mut self, parent: Id, prefix: &Rc<str>, local: &Rc<str>, ns: &Rc<str>) -> Id {
        let id = self.push(Kind::Element, parent, prefix.clone(), local.clone(), ns.clone(), String::new());
        self.nodes[parent as usize].children.push(id);
        id
    }
    pub fn set_attr(&mut self, el: Id, prefix: &Rc<str>, local: &Rc<str>, ns: &Rc<str>, value: String) {
        if let Some(&a) = self.n(el).attrs.iter().find(|&&a| self.n(a).local == *local && self.n(a).ns == *ns) {
            self.nodes[a as usize].value = value;
            return;
        }
        let id = self.push(Kind::Attr, el, prefix.clone(), local.clone(), ns.clone(), value);
        self.nodes[el as usize].attrs.push(id);
    }
    pub fn add_text(&mut self, parent: Id, s: &str) {
        if s.is_empty() {
            return;
        }
        if let Some(&l) = self.n(parent).children.last() {
            if self.n(l).kind == Kind::Text {
                self.nodes[l as usize].value.push_str(s);
                return;
            }
        }
        let e: Rc<str> = "".into();
        let id = self.push(Kind::Text, parent, e.clone(), e.clone(), e, s.to_string());
        self.nodes[parent as usize].children.push(id);
    }
    pub fn add_other(&mut self, parent: Id, kind: Kind, name: &str, s: String) {
        let e: Rc<str> = "".into();
        let id = self.push(kind, parent, e.clone(), name.into(), e, s);
        self.nodes[parent as usize].children.push(id);
    }
    pub fn root_element(&self) -> Option<Id> {
        self.n(0).children.iter().copied().find(|&c| self.n(c).kind == Kind::Element)
    }
    pub fn text(&self, id: Id) -> String {
        let n = self.n(id);
        match n.kind {
            Kind::Root | Kind::Element => {
                let mut s = String::new();
                self.collect_text(id, &mut s);
                s
            }
            _ => n.value.clone(),
        }
    }
    fn collect_text(&self, id: Id, out: &mut String) {
        for &c in &self.n(id).children {
            match self.n(c).kind {
                Kind::Text => out.push_str(&self.n(c).value),
                Kind::Element => self.collect_text(c, out),
                _ => {}
            }
        }
    }
    pub fn qname(&self, id: Id) -> String {
        let n = self.n(id);
        if n.prefix.is_empty() { n.local.to_string() } else { format!("{}:{}", n.prefix, n.local) }
    }
    pub fn attr(&self, id: Id, local: &str) -> Option<&str> {
        self.n(id).attrs.iter().find(|&&a| &*self.n(a).local == local && self.n(a).ns.is_empty()).map(|&a| self.n(a).value.as_str())
    }
    /// Phần tử đầu tiên (theo thứ tự tài liệu) có tên cục bộ `name`.
    pub fn first(&self, name: &str) -> Option<Id> {
        (0..self.nodes.len() as Id).find(|&i| self.n(i).kind == Kind::Element && &*self.n(i).local == name)
    }
    pub fn first_text(&self, name: &str) -> Option<String> {
        self.first(name).map(|i| self.text(i).trim().to_string())
    }
    pub fn elements(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        self.n(id).children.iter().copied().filter(|&c| self.n(c).kind == Kind::Element)
    }
    pub fn child(&self, id: Id, name: &str) -> Option<Id> {
        self.elements(id).find(|&c| &*self.n(c).local == name)
    }
    /// Phần tử con cháu trong `top` có tên cục bộ `name`.
    pub fn find_in(&self, top: Id, name: &str) -> Option<Id> {
        for c in self.elements(top) {
            if &*self.n(c).local == name {
                return Some(c);
            }
            if let Some(x) = self.find_in(c, name) {
                return Some(x);
            }
        }
        None
    }
    /// Tra tiền tố namespace đang có hiệu lực tại phần tử.
    pub fn lookup_ns(&self, mut id: Id, prefix: &str) -> Option<Rc<str>> {
        if prefix == "xml" {
            return Some(XML_NS.into());
        }
        loop {
            let n = self.n(id);
            if let Some((_, u)) = n.nsdecl.iter().find(|(p, _)| &**p == prefix) {
                return Some(u.clone());
            }
            if id == 0 {
                return None;
            }
            id = n.parent;
        }
    }
}

pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// Giải mã byte theo BOM hoặc khai báo encoding.
pub fn decode(b: &[u8]) -> Result<String, String> {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Ok(String::from_utf8_lossy(&b[3..]).into_owned());
    }
    let u16s = |le: bool, b: &[u8]| -> String {
        let v: Vec<u16> = b.chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16_lossy(&v)
    };
    if b.starts_with(&[0xFF, 0xFE]) {
        return Ok(u16s(true, &b[2..]));
    }
    if b.starts_with(&[0xFE, 0xFF]) {
        return Ok(u16s(false, &b[2..]));
    }
    if b.starts_with(&[b'<', 0]) {
        return Ok(u16s(true, b));
    }
    match std::str::from_utf8(b) {
        Ok(s) => Ok(s.to_string()),
        Err(_) => Ok(String::from_utf8_lossy(b).into_owned()),
    }
}

struct P<'a> {
    s: &'a str,
    i: usize,
    lenient: bool,
}

fn is_ws(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\r' | b'\n')
}

impl<'a> P<'a> {
    fn err<T>(&self, m: &str) -> Result<T, String> {
        let line = self.s.as_bytes()[..self.i.min(self.s.len())].iter().filter(|&&c| c == b'\n').count() + 1;
        Err(format!("{m} (dòng {line})"))
    }
    fn peek(&self) -> u8 {
        self.s.as_bytes().get(self.i).copied().unwrap_or(0)
    }
    fn ws(&mut self) {
        while is_ws(self.peek()) {
            self.i += 1;
        }
    }
    fn starts(&self, p: &str) -> bool {
        self.s.as_bytes()[self.i.min(self.s.len())..].starts_with(p.as_bytes())
    }
    fn until(&mut self, p: &str) -> Result<&'a str, String> {
        match self.s[self.i..].find(p) {
            Some(k) => {
                let r = &self.s[self.i..self.i + k];
                self.i += k + p.len();
                Ok(r)
            }
            None => self.err(&format!("Tệp XML bị cụt, thiếu '{p}'")),
        }
    }
    fn name(&mut self) -> Result<&'a str, String> {
        let st = self.i;
        while self.i < self.s.len() && !is_ws(self.peek()) && !matches!(self.peek(), b'>' | b'/' | b'=' | b'<' | b'"' | b'\'' | b'?') {
            self.i += 1;
        }
        if st == self.i {
            return self.err("Tên thẻ không hợp lệ");
        }
        Ok(&self.s[st..self.i])
    }
}

fn unescape(s: &str, attr: bool, lenient: bool) -> Result<String, String> {
    let mut o = String::with_capacity(s.len());
    let b = s.as_bytes();
    let mut i = 0;
    let mut st = 0;
    while i < b.len() {
        match b[i] {
            b'\r' => {
                o.push_str(&s[st..i]);
                if b.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                o.push(if attr { ' ' } else { '\n' });
                i += 1;
                st = i;
            }
            b'\n' | b'\t' if attr => {
                o.push_str(&s[st..i]);
                o.push(' ');
                i += 1;
                st = i;
            }
            b'&' => {
                o.push_str(&s[st..i]);
                let end = s[i..].find(';').filter(|&k| k <= 12);
                let ent = end.map(|k| &s[i + 1..i + k]);
                let ch = match ent {
                    Some("lt") => Some('<'),
                    Some("gt") => Some('>'),
                    Some("amp") => Some('&'),
                    Some("quot") => Some('"'),
                    Some("apos") => Some('\''),
                    Some("nbsp") => Some('\u{a0}'),
                    Some(e) if e.starts_with("#x") || e.starts_with("#X") => u32::from_str_radix(&e[2..], 16).ok().and_then(char::from_u32),
                    Some(e) if e.starts_with('#') => e[1..].parse().ok().and_then(char::from_u32),
                    _ => None,
                };
                match ch {
                    Some(c) => {
                        o.push(c);
                        i += end.unwrap() + 1;
                    }
                    None if lenient => {
                        o.push('&');
                        i += 1;
                    }
                    None => return Err("Ký tự & không hợp lệ".into()),
                }
                st = i;
            }
            _ => i += 1,
        }
    }
    o.push_str(&s[st..]);
    Ok(o)
}

/// `strip`: bỏ các đoạn chỉ gồm khoảng trắng (cách MSXML nạp tài liệu). `lenient`: bỏ qua thẻ đóng lệch.
pub fn parse(src: &str, strip: bool, lenient: bool) -> Result<Doc, String> {
    let mut d = Doc::new();
    let mut p = P { s: src, i: 0, lenient };
    let mut names: std::collections::HashMap<&str, Rc<str>> = Default::default();
    let empty: Rc<str> = "".into();
    let mut cur: Id = 0;
    let mut depth = 0u32;
    let mut text = String::new();
    macro_rules! intern {
        ($s:expr) => {{
            let k = $s;
            names.entry(k).or_insert_with(|| k.into()).clone()
        }};
    }
    macro_rules! flush {
        () => {
            if !text.is_empty() {
                if cur != 0 && !(strip && text.bytes().all(is_ws)) {
                    let t = std::mem::take(&mut text);
                    d.add_text(cur, &t);
                }
                text.clear();
            }
        };
    }
    while p.i < src.len() {
        if p.peek() != b'<' {
            let st = p.i;
            p.i = src[st..].find('<').map(|k| st + k).unwrap_or(src.len());
            let raw = &src[st..p.i];
            if cur == 0 {
                if !raw.trim().trim_matches(['\u{feff}', '\0']).is_empty() {
                    return p.err("Nội dung không phải XML");
                }
            } else {
                match unescape(raw, false, p.lenient) {
                    Ok(t) => text.push_str(&t),
                    Err(e) => return p.err(&e),
                }
            }
        } else if p.starts("<!--") {
            flush!();
            p.i += 4;
            let c = p.until("-->")?;
            d.add_other(cur, Kind::Comment, "", c.replace("\r\n", "\n"));
        } else if p.starts("<![CDATA[") {
            p.i += 9;
            let c = p.until("]]>")?;
            text.push_str(&c.replace("\r\n", "\n"));
        } else if p.starts("<?") {
            flush!();
            p.i += 2;
            let c = p.until("?>")?;
            let (n, v) = c.split_once(|c: char| c.is_ascii_whitespace()).unwrap_or((c, ""));
            if !n.eq_ignore_ascii_case("xml") {
                d.add_other(cur, Kind::Pi, n, v.trim_start().replace("\r\n", "\n"));
            }
        } else if p.starts("<!DOCTYPE") {
            // Không nạp DTD ngoài; chỉ bỏ qua phần khai báo.
            let mut lv = 0i32;
            while p.i < src.len() {
                match p.peek() {
                    b'<' | b'[' => lv += 1,
                    b'>' | b']' => lv -= 1,
                    _ => {}
                }
                p.i += 1;
                if lv == 0 {
                    break;
                }
            }
        } else if p.starts("</") {
            flush!();
            p.i += 2;
            let n = p.name()?;
            p.ws();
            if p.peek() != b'>' {
                return p.err("Thẻ đóng không hợp lệ");
            }
            p.i += 1;
            if cur != 0 && d.qname(cur) == n {
                cur = d.n(cur).parent;
                depth -= 1;
            } else if p.lenient {
                let mut a = cur;
                let mut k = 0;
                while a != 0 && d.qname(a) != n {
                    a = d.n(a).parent;
                    k += 1;
                }
                if a != 0 {
                    cur = d.n(a).parent;
                    depth -= k + 1;
                }
            } else {
                return p.err(&format!("Thẻ đóng </{n}> không khớp"));
            }
        } else {
            flush!();
            p.i += 1;
            let qn = p.name()?;
            if cur == 0 && d.root_element().is_some() {
                return p.err("Tệp có nhiều hơn một phần tử gốc");
            }
            let mut attrs: Vec<(&str, String)> = vec![];
            let mut nsd: Vec<(Rc<str>, Rc<str>)> = vec![];
            let closed;
            loop {
                p.ws();
                match p.peek() {
                    b'>' => {
                        p.i += 1;
                        closed = false;
                        break;
                    }
                    b'/' if p.starts("/>") => {
                        p.i += 2;
                        closed = true;
                        break;
                    }
                    0 => return p.err("Tệp XML bị cụt"),
                    _ => {}
                }
                let an = p.name()?;
                p.ws();
                if p.peek() != b'=' {
                    return p.err("Thuộc tính thiếu dấu =");
                }
                p.i += 1;
                p.ws();
                let q = p.peek();
                if q != b'"' && q != b'\'' {
                    return p.err("Thuộc tính thiếu dấu nháy");
                }
                p.i += 1;
                let raw = p.until(if q == b'"' { "\"" } else { "'" })?;
                let v = match unescape(raw, true, p.lenient) {
                    Ok(v) => v,
                    Err(e) => return p.err(&e),
                };
                if an == "xmlns" {
                    nsd.push((empty.clone(), v.as_str().into()));
                } else if let Some(x) = an.strip_prefix("xmlns:") {
                    nsd.push((intern!(x), v.as_str().into()));
                } else {
                    attrs.push((an, v));
                }
            }
            let (pf, lo) = qn.split_once(':').unwrap_or(("", qn));
            let (pf, lo) = (intern!(pf), intern!(lo));
            let id = d.add_element(cur, &pf, &lo, &empty);
            d.nodes[id as usize].nsdecl = nsd;
            let ns = d.lookup_ns(id, &pf);
            match ns {
                Some(u) => d.nodes[id as usize].ns = u,
                None if pf.is_empty() || p.lenient => {}
                None => return p.err(&format!("Tiền tố '{pf}' chưa khai báo")),
            }
            for (an, v) in attrs {
                let (pf, lo) = an.split_once(':').unwrap_or(("", an));
                let ns = if pf.is_empty() { empty.clone() } else { d.lookup_ns(id, pf).unwrap_or(empty.clone()) };
                let (pf, lo) = (intern!(pf), intern!(lo));
                d.set_attr(id, &pf, &lo, &ns, v);
            }
            if !closed {
                cur = id;
                depth += 1;
                if depth > 400 {
                    return p.err("XML lồng quá sâu");
                }
            }
        }
    }
    if cur != 0 && !p.lenient {
        return p.err(&format!("Thẻ <{}> chưa đóng", d.qname(cur)));
    }
    if d.root_element().is_none() {
        return Err("Tệp không có nội dung XML".into());
    }
    Ok(d)
}
