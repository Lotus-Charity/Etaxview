//! Kiểm tra chữ ký số XML (XMLDSig): giá trị băm, chữ ký, chuỗi chứng thư và tình trạng thu hồi (OCSP).
use crate::pack::Pack;
use crate::xml::{Doc, Id, Kind};
use crate::xpath;
use base64::Engine;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use x509_parser::prelude::*;

const DS: &str = "http://www.w3.org/2000/09/xmldsig#";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tt {
    Tot,
    CanhBao,
    Loi,
}

#[derive(Clone, Default)]
pub struct Cert {
    pub der: Vec<u8>,
    pub cn: String,
    pub mst: String,
    pub cn_cap: String,
    pub serial: String,
    pub tu: i64,
    pub den: i64,
}

#[derive(Clone)]
pub struct ChuKy {
    pub ten: String,
    pub chuc_vu: String,
    pub ngay: String,
    pub tt: Tt,
    pub msg: String,
    pub pham_vi: String,
    pub cert: Option<Cert>,
    /// Chứng thư nhà cung cấp, dùng để hỏi OCSP.
    pub ca: Option<Vec<u8>>,
}

fn b64(s: &str) -> Option<Vec<u8>> {
    let t: String = s.chars().filter(|c| !c.is_whitespace() && *c != '=').collect();
    base64::engine::general_purpose::STANDARD_NO_PAD.decode(t).ok()
}

// ---------- DER tối giản ----------
#[derive(Clone, Copy)]
struct Tlv<'a> {
    tag: u8,
    v: &'a [u8],
    raw: &'a [u8],
}
fn tlv(b: &[u8]) -> Option<(Tlv<'_>, &[u8])> {
    let tag = *b.first()?;
    let l0 = *b.get(1)? as usize;
    let (h, l) = if l0 < 128 {
        (2, l0)
    } else {
        let k = l0 & 127;
        if k == 0 || k > 4 {
            return None;
        }
        (2 + k, b.get(2..2 + k)?.iter().fold(0usize, |a, &x| a << 8 | x as usize))
    };
    let e = h.checked_add(l)?;
    Some((Tlv { tag, v: b.get(h..e)?, raw: &b[..e] }, &b[e..]))
}
fn seq(mut b: &[u8]) -> Vec<Tlv<'_>> {
    let mut v = vec![];
    while let Some((t, r)) = tlv(b) {
        v.push(t);
        b = r;
    }
    v
}
fn der(tag: u8, c: &[u8]) -> Vec<u8> {
    let mut o = vec![tag];
    match c.len() {
        l if l < 128 => o.push(l as u8),
        l if l < 256 => o.extend([0x81, l as u8]),
        l => o.extend([0x82, (l >> 8) as u8, l as u8]),
    }
    o.extend(c);
    o
}

fn attr_str(a: &AttributeTypeAndValue) -> String {
    let d = a.attr_value().data;
    if a.attr_value().header.tag().0 == 30 {
        let u: Vec<u16> = d.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&u);
    }
    String::from_utf8_lossy(d).into_owned()
}
fn dn(n: &X509Name, oid: &str) -> Option<String> {
    n.iter_attributes().find(|a| a.attr_type().to_id_string() == oid).map(attr_str)
}
/// Tên chuẩn hoá để so khớp người cấp (bỏ khác biệt kiểu chuỗi và khoảng trắng).
fn dn_key(n: &X509Name) -> String {
    n.iter_attributes().map(|a| format!("{}={}", a.attr_type().to_id_string(), attr_str(a).split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase())).collect::<Vec<_>>().join(",")
}

pub fn doc_cert(b: &[u8]) -> Option<Cert> {
    let (_, c) = X509Certificate::from_der(b).ok()?;
    let s = c.subject();
    // MST nằm ở UID hoặc serialNumber dạng "MST:0101234567".
    let mst = ["0.9.2342.19200300.100.1.1", "2.5.4.5"].iter().filter_map(|o| dn(s, o)).find(|x| x.to_uppercase().contains("MST")).map(|x| x.rsplit(':').next().unwrap_or("").to_string()).unwrap_or_default();
    Some(Cert {
        cn: dn(s, "2.5.4.3").or_else(|| dn(s, "2.5.4.10")).unwrap_or_else(|| s.to_string()),
        mst,
        cn_cap: dn(c.issuer(), "2.5.4.3").or_else(|| dn(c.issuer(), "2.5.4.10")).unwrap_or_else(|| c.issuer().to_string()),
        serial: c.raw_serial().iter().map(|x| format!("{x:02X}")).collect(),
        tu: c.validity().not_before.timestamp(),
        den: c.validity().not_after.timestamp(),
        der: b.to_vec(),
    })
}

// ---------- Mật mã ----------
#[derive(Clone, Copy, PartialEq, Debug)]
enum H {
    S1,
    S256,
    S384,
    S512,
}
fn hash(h: H, d: &[u8]) -> Vec<u8> {
    match h {
        H::S1 => Sha1::digest(d).to_vec(),
        H::S256 => Sha256::digest(d).to_vec(),
        H::S384 => Sha384::digest(d).to_vec(),
        H::S512 => Sha512::digest(d).to_vec(),
    }
}
fn verify(spki: &[u8], h: H, data: &[u8], sig: &[u8], sig_der: bool) -> bool {
    use rsa::pkcs8::DecodePublicKey;
    let dg = hash(h, data);
    if let Ok(k) = rsa::PublicKey::from_public_key_der(spki) {
        use rsa::Pkcs1v15Sign as P;
        let s = match h {
            H::S1 => P::new::<Sha1>(),
            H::S256 => P::new::<Sha256>(),
            H::S384 => P::new::<Sha384>(),
            H::S512 => P::new::<Sha512>(),
        };
        return k.verify(s, &dg, sig).is_ok();
    }
    if let Ok(k) = p256::ecdsa::VerifyingKey::from_public_key_der(spki) {
        use p256::ecdsa::signature::hazmat::PrehashVerifier;
        let s = if sig_der { p256::ecdsa::Signature::from_der(sig) } else { p256::ecdsa::Signature::from_slice(sig) };
        return s.is_ok_and(|s| k.verify_prehash(&dg, &s).is_ok());
    }
    false
}
fn alg_oid(o: &str) -> Option<H> {
    Some(match o {
        "1.2.840.113549.1.1.5" | "1.2.840.10045.4.1" => H::S1,
        "1.2.840.113549.1.1.11" | "1.2.840.10045.4.3.2" => H::S256,
        "1.2.840.113549.1.1.12" | "1.2.840.10045.4.3.3" => H::S384,
        "1.2.840.113549.1.1.13" | "1.2.840.10045.4.3.4" => H::S512,
        _ => return None,
    })
}
/// `con` có được `cha` ký không.
fn do_cap(con: &X509Certificate, cha: &X509Certificate) -> bool {
    if dn_key(con.issuer()) != dn_key(cha.subject()) {
        return false;
    }
    alg_oid(&con.signature_algorithm.algorithm.to_id_string()).is_some_and(|h| verify(cha.public_key().raw, h, con.tbs_certificate.as_ref(), &con.signature_value.data, true))
}

pub struct KhoCa {
    ders: Vec<Vec<u8>>,
}
impl KhoCa {
    pub fn new(pk: &Pack) -> KhoCa {
        let mut seen = HashSet::new();
        let mut ders = vec![];
        for f in pk.list("certstore/") {
            let Some(b) = pk.get(f) else { continue };
            let d = if b.starts_with(b"-----") {
                let s = String::from_utf8_lossy(&b).into_owned();
                b64(&s.lines().filter(|l| !l.starts_with("-----")).collect::<String>()).unwrap_or_default()
            } else {
                b
            };
            if X509Certificate::from_der(&d).is_ok() && seen.insert(d.clone()) {
                ders.push(d);
            }
        }
        #[cfg(debug_assertions)]
        if let Some(f) = std::env::var_os("ITAX_CA_THU") {
            ders.push(std::fs::read(f).expect("CA thử"));
        }
        KhoCa { ders }
    }
    /// Tìm chứng thư CA trong kho đã ký `leaf`, đi qua các chứng thư trung gian kèm theo nếu cần.
    fn tim(&self, leaf: &[u8], kem: &[Vec<u8>], sau: u8) -> Option<Vec<u8>> {
        let (_, l) = X509Certificate::from_der(leaf).ok()?;
        for d in &self.ders {
            if let Ok((_, c)) = X509Certificate::from_der(d) {
                if do_cap(&l, &c) {
                    return Some(d.clone());
                }
            }
        }
        if sau == 0 {
            return None;
        }
        for d in kem.iter().filter(|d| *d != leaf) {
            if let Ok((_, c)) = X509Certificate::from_der(d) {
                if c.is_ca() && do_cap(&l, &c) && self.tim(d, kem, sau - 1).is_some() {
                    return Some(d.clone());
                }
            }
        }
        None
    }
}

// ---------- C14N ----------
struct C14n<'a> {
    d: &'a Doc,
    bo: &'a HashSet<Id>,
    comments: bool,
    exc: Option<Vec<String>>,
}
fn esc_t(s: &str, o: &mut String) {
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '\r' => o.push_str("&#xD;"),
            c => o.push(c),
        }
    }
}
fn esc_a(s: &str, o: &mut String) {
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '"' => o.push_str("&quot;"),
            '\t' => o.push_str("&#x9;"),
            '\n' => o.push_str("&#xA;"),
            '\r' => o.push_str("&#xD;"),
            c => o.push(c),
        }
    }
}
type NsMap = BTreeMap<String, String>;
impl C14n<'_> {
    fn scope(&self, id: Id) -> NsMap {
        let mut m = if id == 0 { NsMap::new() } else { self.scope(self.d.n(id).parent) };
        for (p, u) in &self.d.n(id).nsdecl {
            m.insert(p.to_string(), u.to_string());
        }
        m
    }
    fn run(&self, id: Id) -> String {
        let mut o = String::new();
        if id == 0 {
            let mut seen_root = false;
            for &c in &self.d.n(0).children {
                let k = self.d.n(c).kind;
                if k == Kind::Text || (k == Kind::Comment && !self.comments) || self.bo.contains(&c) {
                    continue;
                }
                if k == Kind::Element {
                    self.el(c, &NsMap::new(), &NsMap::new(), true, &mut o);
                    seen_root = true;
                } else {
                    if seen_root {
                        o.push('\n');
                    }
                    self.other(c, &mut o);
                    if !seen_root {
                        o.push('\n');
                    }
                }
            }
        } else {
            self.el(id, &self.scope(self.d.n(id).parent), &NsMap::new(), true, &mut o);
        }
        o
    }
    fn other(&self, id: Id, o: &mut String) {
        let n = self.d.n(id);
        match n.kind {
            Kind::Text => esc_t(&n.value, o),
            Kind::Comment if self.comments => {
                o.push_str("<!--");
                o.push_str(&n.value);
                o.push_str("-->");
            }
            Kind::Pi => {
                o.push_str("<?");
                o.push_str(&n.local);
                if !n.value.is_empty() {
                    o.push(' ');
                    o.push_str(&n.value);
                }
                o.push_str("?>");
            }
            _ => {}
        }
    }
    /// `sc`: namespace hiệu lực ở cha; `out`: namespace đã xuất ra ở tổ tiên.
    fn el(&self, id: Id, sc: &NsMap, out: &NsMap, apex: bool, o: &mut String) {
        let d = self.d;
        let n = d.n(id);
        let mut scope = sc.clone();
        for (p, u) in &n.nsdecl {
            scope.insert(p.to_string(), u.to_string());
        }
        let mut now = out.clone();
        let mut decl: NsMap = NsMap::new();
        let mut want: Vec<String> = match &self.exc {
            None => scope.keys().cloned().collect(),
            Some(incl) => {
                let mut v = vec![n.prefix.to_string()];
                v.extend(n.attrs.iter().map(|&a| d.n(a).prefix.to_string()).filter(|p| !p.is_empty()));
                v.extend(incl.iter().filter(|p| scope.contains_key(*p)).cloned());
                v
            }
        };
        want.sort();
        want.dedup();
        for p in want {
            if p == "xml" {
                continue;
            }
            let u = scope.get(&p).cloned().unwrap_or_default();
            if now.get(&p).cloned().unwrap_or_default() != u {
                now.insert(p.clone(), u.clone());
                decl.insert(p, u);
            }
        }
        let q = d.qname(id);
        o.push('<');
        o.push_str(&q);
        for (p, u) in &decl {
            o.push_str(if p.is_empty() { " xmlns" } else { " xmlns:" });
            o.push_str(p);
            o.push_str("=\"");
            esc_a(u, o);
            o.push('"');
        }
        let mut at: Vec<(String, String, String, String)> = n.attrs.iter().map(|&a| { let x = d.n(a); (x.ns.to_string(), x.local.to_string(), d.qname(a), x.value.clone()) }).collect();
        if apex && self.exc.is_none() {
            // C14N 1.0: phần tử đỉnh thừa hưởng các thuộc tính xml:* của tổ tiên.
            let mut a = n.parent;
            while a != 0 {
                for &k in &d.n(a).attrs {
                    let x = d.n(k);
                    if &*x.prefix == "xml" && !at.iter().any(|y| y.2 == d.qname(k)) {
                        at.push((x.ns.to_string(), x.local.to_string(), d.qname(k), x.value.clone()));
                    }
                }
                a = d.n(a).parent;
            }
        }
        at.sort();
        for (_, _, q, v) in &at {
            o.push(' ');
            o.push_str(q);
            o.push_str("=\"");
            esc_a(v, o);
            o.push('"');
        }
        o.push('>');
        for &c in &n.children {
            if self.bo.contains(&c) {
                continue;
            }
            if d.n(c).kind == Kind::Element {
                self.el(c, &scope, &now, false, o);
            } else {
                self.other(c, o);
            }
        }
        o.push_str("</");
        o.push_str(&q);
        o.push('>');
    }
}

/// (exclusive?, giữ chú thích?) theo URI thuật toán chuẩn hoá.
fn c14n_alg(u: &str) -> Option<(bool, bool)> {
    let (b, c) = match u.strip_suffix("#WithComments").or_else(|| u.strip_suffix("WithComments")) {
        Some(b) => (b.trim_end_matches('#'), true),
        None => (u.trim_end_matches('#'), false),
    };
    match b {
        "http://www.w3.org/TR/2001/REC-xml-c14n-20010315" | "http://www.w3.org/2006/12/xml-c14n11" => Some((false, c)),
        "http://www.w3.org/2001/10/xml-exc-c14n" => Some((true, c)),
        _ => None,
    }
}
fn prefixes(d: &Doc, m: Id) -> Vec<String> {
    d.child(m, "InclusiveNamespaces").and_then(|i| d.attr(i, "PrefixList")).map(|s| s.split_whitespace().map(|p| if p == "#default" { String::new() } else { p.into() }).collect()).unwrap_or_default()
}
fn alg(d: &Doc, id: Option<Id>) -> String {
    id.and_then(|i| d.attr(i, "Algorithm")).unwrap_or("").to_string()
}

struct KhongXpath;
impl xpath::Env for KhongXpath {
    fn var(&self, n: &str) -> Result<xpath::Value, String> {
        Err(n.into())
    }
    fn current(&self) -> xpath::NodeRef {
        unreachable!()
    }
    fn call(&self, n: &str, _: Vec<xpath::Value>, _: &xpath::Cx) -> Result<xpath::Value, String> {
        Err(n.into())
    }
}

/// Kiểm tra một Reference; trả về tên phần được ký.
fn kiem_ref(d: &Rc<Doc>, sig: Id, r: Id) -> Result<String, String> {
    let uri = d.attr(r, "URI").unwrap_or("");
    let target = if uri.is_empty() {
        0
    } else if let Some(id) = uri.strip_prefix('#') {
        let id = id.strip_prefix("xpointer(id('").and_then(|x| x.strip_suffix("'))")).unwrap_or(id);
        let v: Vec<Id> = (1..d.nodes.len() as Id).filter(|&i| d.n(i).kind == Kind::Element && ["Id", "id", "ID"].iter().any(|k| d.attr(i, k) == Some(id))).collect();
        match v.as_slice() {
            [x] => *x,
            [] => return Err(format!("Không tìm thấy phần dữ liệu được ký '{id}'")),
            // Hai phần tử trùng Id: không xác định được phần nào được ký.
            _ => return Err(format!("Có nhiều phần tử trùng mã '{id}' trong hồ sơ")),
        }
    } else {
        return Err(format!("Chữ ký tham chiếu dữ liệu ngoài hồ sơ ({uri})"));
    };
    let mut bo = HashSet::new();
    let mut can: Option<(bool, bool, Vec<String>)> = None;
    let mut b64_t = false;
    if let Some(t) = d.child(r, "Transforms") {
        for m in d.elements(t) {
            let a = alg(d, Some(m));
            if a == format!("{DS}enveloped-signature") {
                bo.insert(sig);
            } else if a == format!("{DS}base64") {
                b64_t = true;
            } else if let Some((e, c)) = c14n_alg(&a) {
                can = Some((e, c, prefixes(d, m)));
            } else if a == "http://www.w3.org/TR/1999/REC-xpath-19991116" {
                let x = d.child(m, "XPath").ok_or("Thiếu biểu thức XPath")?;
                let e = xpath::parse(d.text(x).trim(), &|p| d.lookup_ns(x, p))?;
                for i in 1..d.nodes.len() as Id {
                    if d.n(i).kind == Kind::Element {
                        let n = xpath::NodeRef { doc: d.clone(), id: i };
                        if !xpath::eval(&e, &xpath::Cx { node: &n, pos: 1, size: 1, env: &KhongXpath })?.bool() {
                            bo.insert(i);
                        }
                    }
                }
            } else {
                return Err(format!("Phép biến đổi chưa hỗ trợ: {a}"));
            }
        }
    }
    let data = if b64_t {
        b64(&d.text(target)).ok_or("Dữ liệu base64 hỏng")?
    } else {
        let (exc, _c, pf) = can.unwrap_or((false, false, vec![]));
        // Tham chiếu trong cùng tài liệu ("" hoặc "#id") luôn loại chú thích.
        C14n { d, bo: &bo, comments: false, exc: exc.then_some(pf) }.run(target).into_bytes()
    };
    let h = match alg(d, d.child(r, "DigestMethod")).as_str() {
        "http://www.w3.org/2000/09/xmldsig#sha1" => H::S1,
        "http://www.w3.org/2001/04/xmlenc#sha256" => H::S256,
        "http://www.w3.org/2001/04/xmldsig-more#sha384" => H::S384,
        "http://www.w3.org/2001/04/xmlenc#sha512" => H::S512,
        a => return Err(format!("Thuật toán băm chưa hỗ trợ: {a}")),
    };
    let want = d.child(r, "DigestValue").and_then(|x| b64(&d.text(x))).ok_or("Thiếu giá trị băm")?;
    if hash(h, &data) != want {
        return Err("Hồ sơ đã bị sửa sau khi ký điện tử".into());
    }
    Ok(if target == 0 { "Toàn bộ hồ sơ".into() } else { d.n(target).local.to_string() })
}

fn kiem_mot(d: &Rc<Doc>, s: Id, kho: &KhoCa, ck: &mut ChuKy) -> Result<(), String> {
    let certs: Vec<Vec<u8>> = d.child(s, "KeyInfo").map(|k| d.elements(k).filter(|&x| &*d.n(x).local == "X509Data").flat_map(|x| d.elements(x).collect::<Vec<_>>()).filter(|&c| &*d.n(c).local == "X509Certificate").filter_map(|c| b64(&d.text(c))).collect()).unwrap_or_default();
    ck.cert = certs.first().and_then(|c| doc_cert(c));
    if let Some(c) = &ck.cert {
        ck.ten = c.cn.clone();
    }
    let leaf = certs.first().ok_or("Chữ ký không kèm chứng thư số")?;
    let (_, x) = X509Certificate::from_der(leaf).map_err(|_| "Chứng thư số trên chữ ký bị hỏng")?;
    let si = d.child(s, "SignedInfo").ok_or("Chữ ký thiếu SignedInfo")?;
    let sv = d.child(s, "SignatureValue").and_then(|v| b64(&d.text(v))).ok_or("Chữ ký thiếu giá trị")?;
    let cm = d.child(si, "CanonicalizationMethod");
    let (exc, com) = c14n_alg(&alg(d, cm)).ok_or("Thuật toán chuẩn hoá chưa hỗ trợ")?;
    let bo = HashSet::new();
    let data = C14n { d, bo: &bo, comments: com, exc: exc.then(|| cm.map(|m| prefixes(d, m)).unwrap_or_default()) }.run(si);
    let sm = alg(d, d.child(si, "SignatureMethod"));
    let h = if sm.ends_with("-sha1") { H::S1 } else if sm.ends_with("-sha256") { H::S256 } else if sm.ends_with("-sha384") { H::S384 } else if sm.ends_with("-sha512") { H::S512 } else { return Err(format!("Thuật toán ký chưa hỗ trợ: {sm}")) };
    if !verify(x.public_key().raw, h, data.as_bytes(), &sv, false) {
        return Err("Chữ ký điện tử trên hồ sơ không hợp lệ".into());
    }
    let refs: Vec<Id> = d.elements(si).filter(|&r| &*d.n(r).local == "Reference").collect();
    if refs.is_empty() {
        return Err("Chữ ký không tham chiếu dữ liệu nào".into());
    }
    let mut pv: Vec<String> = vec![];
    for r in refs {
        let t = kiem_ref(d, s, r)?;
        if !matches!(t.as_str(), "Object" | "SignatureProperties" | "SignatureProperty" | "SignedProperties" | "KeyInfo") && !pv.contains(&t) {
            pv.push(t);
        }
    }
    ck.pham_vi = pv.join(", ");
    ck.ca = kho.tim(leaf, &certs, 3);
    if ck.ca.is_none() {
        return Err(format!("Không tìm thấy chứng thư số của nhà cung cấp dịch vụ chứng thực ({})", ck.cert.as_ref().map(|c| c.cn_cap.as_str()).unwrap_or("")));
    }
    Ok(())
}

/// "yyyy-MM-ddTHH:mm:ss", "dd/MM/yyyy HH:mm:ss" hoặc "ddMMyyyyHHmmss" -> (y,m,d,h,mi,s)
fn ngay_ky(s: &str) -> Option<[i64; 6]> {
    let t = s.trim();
    let n: Vec<i64> = t.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).map(|x| x.parse().unwrap_or(-1)).collect();
    let v = if n.len() == 1 && t.len() == 14 {
        let g = |a: usize, b: usize| t[a..b].parse().unwrap_or(-1);
        [g(4, 8), g(2, 4), g(0, 2), g(8, 10), g(10, 12), g(12, 14)]
    } else if n.len() >= 6 && n[0] > 31 {
        [n[0], n[1], n[2], n[3], n[4], n[5]]
    } else if n.len() >= 6 {
        [n[2], n[1], n[0], n[3], n[4], n[5]]
    } else {
        return None;
    };
    ((1..=12).contains(&v[1]) && (1..=31).contains(&v[2]) && v[3] < 25 && v[0] > 1900).then_some(v)
}
fn unix(v: [i64; 6], tz: i64) -> i64 {
    let (y, m) = if v[1] <= 2 { (v[0] - 1, v[1] + 9) } else { (v[0], v[1] - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * m + 2) / 5 + v[2] - 1;
    (era * 146097 + doe - 719468) * 86400 + v[3] * 3600 + v[4] * 60 + v[5] - tz * 3600
}
/// Ngày dd/mm/yyyy theo giờ Việt Nam.
pub fn ngay_vn(t: i64) -> String {
    let z = (t + 7 * 3600).div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:02}/{:02}/{}", doy - (153 * mp + 2) / 5 + 1, m, yoe + era * 400 + (m <= 2) as i64)
}

pub fn kiem_tra(d: &Rc<Doc>, kho: &KhoCa) -> Vec<ChuKy> {
    let mut v = vec![];
    for s in (1..d.nodes.len() as Id).filter(|&i| d.n(i).kind == Kind::Element && &*d.n(i).local == "Signature" && &*d.n(i).ns == DS) {
        let mut ck = ChuKy { ten: "[Không biết chủ thể của chứng thư số]".into(), chuc_vu: String::new(), ngay: String::new(), tt: Tt::Tot, msg: "Chữ ký điện tử hợp lệ".into(), pham_vi: String::new(), cert: None, ca: None };
        let mut tk = None;
        if let Some(t) = d.find_in(s, "DateTimeStamp").or_else(|| d.find_in(s, "SigningTime")) {
            let raw = d.attr(t, "DateTime").map(str::to_string).filter(|_| d.text(t).trim().is_empty()).unwrap_or_else(|| d.text(t));
            match ngay_ky(&raw) {
                Some(n) => {
                    ck.ngay = format!("{:02}/{:02}/{} {:02}:{:02}:{:02}", n[2], n[1], n[0], n[3], n[4], n[5]);
                    tk = Some(unix(n, if raw.trim().ends_with('Z') { 0 } else { 7 }));
                }
                None => ck.ngay = raw.trim().into(),
            }
        }
        if let Some(t) = d.find_in(s, "SignerInformation").and_then(|i| d.find_in(i, "Title")) {
            ck.chuc_vu = d.text(t).trim().into();
        }
        match kiem_mot(d, s, kho, &mut ck) {
            Err(e) => {
                ck.tt = Tt::Loi;
                ck.msg = e;
            }
            Ok(()) => {
                if let (Some(t), Some(c)) = (tk, &ck.cert) {
                    if t > c.den || t < c.tu {
                        ck.tt = Tt::CanhBao;
                        ck.msg = "Chữ ký đúng, nhưng thời điểm ký nằm ngoài thời hạn của chứng thư số".into();
                    }
                }
            }
        }
        v.push(ck);
    }
    v
}

// ---------- OCSP ----------
pub fn ocsp_url(cert: &[u8]) -> Option<String> {
    let (_, c) = X509Certificate::from_der(cert).ok()?;
    for e in c.extensions() {
        if let ParsedExtension::AuthorityInfoAccess(a) = e.parsed_extension() {
            for d in &a.accessdescs {
                if d.access_method.to_id_string() == "1.3.6.1.5.5.7.48.1" {
                    if let GeneralName::URI(u) = &d.access_location {
                        if u.starts_with("http") {
                            // Địa chỉ cũ của CA Ban Cơ yếu đã chuyển sang tên miền mới.
                            return Some(if u.eq_ignore_ascii_case("http://ocsp.ca.ptc") { "http://ocsp.ca.gov.vn".into() } else { u.to_string() });
                        }
                    }
                }
            }
        }
    }
    None
}

fn cert_id(cert: &X509Certificate, ca: &X509Certificate) -> Vec<u8> {
    let key = &ca.public_key().subject_public_key.data;
    let mut b = der(0x30, &[&[0x06, 0x05, 0x2B, 0x0E, 0x03, 0x02, 0x1A][..], &[0x05, 0x00]].concat());
    b.extend(der(0x04, &Sha1::digest(cert.issuer().as_raw())));
    b.extend(der(0x04, &Sha1::digest(key)));
    b.extend(der(0x02, cert.raw_serial()));
    der(0x30, &b)
}

fn gtime(b: &[u8]) -> Option<i64> {
    let s = std::str::from_utf8(b).ok()?;
    let g = |a: usize, c: usize| s.get(a..c)?.parse::<i64>().ok();
    Some(unix([g(0, 4)?, g(4, 6)?, g(6, 8)?, g(8, 10)?, g(10, 12)?, g(12, 14)?], 0))
}

/// Phân tích và xác thực phản hồi OCSP. Ok(true)=còn hiệu lực, Ok(false)=đã thu hồi.
fn doc_ocsp(resp: &[u8], id: &[u8], ca: &X509Certificate, now: i64) -> Result<bool, String> {
    let bad = || "phản hồi không đọc được".to_string();
    let top = seq(tlv(resp).ok_or_else(bad)?.0.v);
    if top.first().map(|t| t.v) != Some(&[0][..]) {
        return Err("máy chủ từ chối trả lời".into());
    }
    let rb = seq(tlv(top.get(1).ok_or_else(bad)?.v).ok_or_else(bad)?.0.v);
    let basic = seq(tlv(rb.get(1).ok_or_else(bad)?.v).ok_or_else(bad)?.0.v);
    let [tbs, al, sg, ..] = basic.as_slice() else { return Err(bad()) };
    let ao = seq(al.v);
    let oid = ao.first().map(|o| x509_parser::asn1_rs::Oid::new(o.v.into()).to_id_string()).unwrap_or_default();
    let h = alg_oid(&oid).ok_or("thuật toán ký phản hồi chưa hỗ trợ")?;
    let sig = sg.v.get(1..).ok_or_else(bad)?;
    // Phản hồi phải do chính CA ký, hoặc do chứng thư được CA cấp riêng cho việc trả lời OCSP.
    let mut ok = verify(ca.public_key().raw, h, tbs.raw, sig, true);
    if !ok {
        if let Some(cs) = basic.get(3).and_then(|c| tlv(c.v)) {
            for c in seq(cs.0.v) {
                if let Ok((_, r)) = X509Certificate::from_der(c.raw) {
                    let eku = r.extended_key_usage().ok().flatten().is_some_and(|e| e.value.ocsp_signing);
                    if eku && do_cap(&r, ca) && verify(r.public_key().raw, h, tbs.raw, sig, true) {
                        ok = true;
                        break;
                    }
                }
            }
        }
    }
    if !ok {
        return Err("không xác thực được phản hồi của máy chủ".into());
    }
    let list = seq(tbs.v).into_iter().rfind(|t| t.tag == 0x30).ok_or_else(bad)?;
    for s in seq(list.v) {
        let f = seq(s.v);
        let [cid, st, this, ..] = f.as_slice() else { continue };
        let (a, b) = (seq(cid.v), seq(tlv(id).ok_or_else(bad)?.0.v));
        if a.len() != 4 || a[1].v != b[1].v || a[2].v != b[2].v || a[3].v != b[3].v {
            continue;
        }
        let next = f.get(3).filter(|t| t.tag == 0xA0).and_then(|t| tlv(t.v)).and_then(|t| gtime(t.0.v));
        if gtime(this.v).is_none_or(|t| t > now + 3600) || next.is_some_and(|t| t < now - 3600) {
            return Err("phản hồi đã cũ (kiểm tra lại giờ máy tính)".into());
        }
        return match st.tag {
            0x80 => Ok(true),
            0xA1 => Ok(false),
            _ => Err("nhà cung cấp không có thông tin về chứng thư này".into()),
        };
    }
    Err(bad())
}

pub fn kiem_ocsp(cert: &[u8], ca: &[u8]) -> (Tt, String) {
    let r = (|| -> Result<bool, String> {
        let url = ocsp_url(cert).ok_or("chứng thư không ghi địa chỉ kiểm tra")?;
        let (_, c) = X509Certificate::from_der(cert).map_err(|e| e.to_string())?;
        let (_, a) = X509Certificate::from_der(ca).map_err(|e| e.to_string())?;
        let id = cert_id(&c, &a);
        let req = der(0x30, &der(0x30, &der(0x30, &der(0x30, &id))));
        let ag: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(15))).build().into();
        let mut resp = ag.post(&url).header("Content-Type", "application/ocsp-request").header("Accept", "application/ocsp-response").send(&req[..]).map_err(|_| "không kết nối được máy chủ của nhà cung cấp".to_string())?;
        let b = resp.body_mut().with_config().limit(1 << 20).read_to_vec().map_err(|e| e.to_string())?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        doc_ocsp(&b, &id, &a, now)
    })();
    match r {
        Ok(true) => (Tt::Tot, "Chữ ký điện tử hợp lệ, chứng thư số chưa bị thu hồi".into()),
        Ok(false) => (Tt::CanhBao, "Chứng thư số đã bị thu hồi".into()),
        Err(e) => (Tt::CanhBao, format!("Chữ ký đúng, nhưng chưa kiểm tra được tình trạng thu hồi: {e}")),
    }
}

#[cfg(test)]
mod t {
    use super::*;
    fn thu(b: &[u8], ca: bool) -> ChuKy {
        let d = Rc::new(crate::xml::parse(&crate::xml::decode(b).unwrap(), false, false).unwrap());
        let kho = KhoCa { ders: if ca { vec![include_bytes!("../thu-nghiem/ca.der").to_vec()] } else { vec![] } };
        kiem_tra(&d, &kho).remove(0)
    }
    #[test]
    fn chu_ky() {
        // Tệp ký bằng xmlsec1: RSA-SHA1 + C14N và RSA-SHA256 + C14N loại trừ.
        assert!(thu(include_bytes!("../thu-nghiem/ky-sha1.xml"), true).tt == Tt::Tot);
        assert!(thu(include_bytes!("../thu-nghiem/ky-sha256.xml"), true).tt == Tt::Tot);
        assert!(thu(include_bytes!("../thu-nghiem/ky-sha256.xml"), false).tt == Tt::Loi);
        assert!(thu(include_bytes!("../thu-nghiem/ky-bisua.xml"), true).msg.contains("đã bị sửa"));
    }
    #[test]
    fn ngay() {
        assert_eq!(ngay_vn(unix(ngay_ky("25/12/2026 23:15:30").unwrap(), 7)), "25/12/2026");
        assert_eq!(ngay_ky("20261225"), None);
        assert_eq!(ngay_ky("25122026231530"), ngay_ky("2026-12-25T23:15:30"));
    }
}
