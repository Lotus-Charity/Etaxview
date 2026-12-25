//! Kho mẫu biểu: toàn bộ danh mục, XSLT, CSS và chứng thư CA nén trong một khối duy nhất.
//! Các tệp cùng tên của nhiều phiên bản nằm cạnh nhau nên nén rất tốt; mỗi khối giải nén khi cần.
use crate::xslt::Loader;
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

const MAGIC: &[u8; 8] = b"ITAXPAK1";
const BLOCK: usize = 8 << 20;

pub struct Pack {
    data: Cow<'static, [u8]>,
    /// đường dẫn chữ thường -> (khối, vị trí, độ dài)
    files: HashMap<String, (u32, u32, u32)>,
    blocks: Vec<(usize, usize, usize)>,
    cache: RefCell<Vec<(u32, std::rc::Rc<Vec<u8>>)>>,
    pub version: String,
    pub count: usize,
}

fn wanted(rel: &str) -> bool {
    let l = rel.to_lowercase();
    if l.starts_with("certstore/root/") || l.starts_with("certstore/trust/") {
        return true;
    }
    let Some(d) = l.strip_prefix("data/") else { return false };
    (d.starts_with("xslt/") && (d.ends_with(".xsl") || d.ends_with(".xslt"))) || (!d.contains('/') && d.ends_with(".xml")) || matches!(d, "css/ihtkk.css" | "css/ihtkk_ntdt.css")
}

/// Đóng gói từ thư mục cài đặt iTaxViewer (thư mục chứa `data` và `certstore`).
pub fn build(dir: &Path, level: i32) -> Result<Vec<u8>, String> {
    let mut list: Vec<(String, std::path::PathBuf)> = vec![];
    fn walk(d: &Path, rel: &str, v: &mut Vec<(String, std::path::PathBuf)>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let r = format!("{rel}{}", e.file_name().to_string_lossy());
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() {
                walk(&e.path(), &format!("{r}/"), v);
            } else if t.is_file() && wanted(&r) {
                v.push((r, e.path()));
            }
        }
    }
    for sub in ["data", "certstore"] {
        walk(&dir.join(sub), &format!("{sub}/"), &mut list);
    }
    if !list.iter().any(|x| x.0.eq_ignore_ascii_case("data/DMucTKhai.xml")) {
        return Err("Thư mục này không phải thư mục cài đặt iTaxViewer (không thấy data\\DMucTKhai.xml)".into());
    }
    let version = version_of(&list);
    list.sort_by_key(|(r, _)| (r.rsplit('/').next().unwrap().to_lowercase(), r.to_lowercase()));
    let mut seen: HashMap<[u8; 32], (u32, u32, u32)> = HashMap::new();
    let mut files = serde_json::Map::new();
    let mut blocks: Vec<(usize, usize, usize)> = vec![];
    let mut body: Vec<u8> = vec![];
    let mut cur: Vec<u8> = vec![];
    let mut flush = |cur: &mut Vec<u8>| -> Result<(), String> {
        let mut c = zstd::bulk::Compressor::new(level).map_err(|e| e.to_string())?;
        c.set_parameter(zstd::zstd_safe::CParameter::WindowLog(23)).map_err(|e| e.to_string())?;
        let z = c.compress(cur).map_err(|e| e.to_string())?;
        blocks.push((body.len(), z.len(), cur.len()));
        body.extend(z);
        cur.clear();
        Ok(())
    };
    let mut nblock = 0u32;
    for (rel, p) in &list {
        let b = std::fs::read(p).map_err(|e| format!("{rel}: {e}"))?;
        let h: [u8; 32] = Sha256::digest(&b).into();
        let loc = match seen.get(&h) {
            Some(l) => *l,
            None => {
                if !cur.is_empty() && cur.len() + b.len() > BLOCK {
                    flush(&mut cur)?;
                    nblock += 1;
                }
                let l = (nblock, cur.len() as u32, b.len() as u32);
                cur.extend(&b);
                seen.insert(h, l);
                l
            }
        };
        files.insert(rel.to_lowercase(), serde_json::json!([loc.0, loc.1, loc.2]));
    }
    flush(&mut cur)?;
    let idx = serde_json::json!({"version": version, "files": files, "blocks": blocks}).to_string();
    let zi = zstd::bulk::compress(idx.as_bytes(), level).map_err(|e| e.to_string())?;
    let mut out = MAGIC.to_vec();
    out.extend((zi.len() as u32).to_le_bytes());
    out.extend((idx.len() as u32).to_le_bytes());
    out.extend(zi);
    out.extend(body);
    Ok(out)
}

/// Phiên bản mẫu mới nhất, suy từ tên thư mục "XSLT x.y.z".
fn version_of(list: &[(String, std::path::PathBuf)]) -> String {
    list.iter()
        .filter_map(|(r, _)| r.split('/').find_map(|s| s.strip_prefix("XSLT ")))
        .filter_map(|v| ver(v).map(|k| (k, v)))
        .max()
        .map(|x| x.1.to_string())
        .unwrap_or_default()
}
pub fn ver(s: &str) -> Option<Vec<u32>> {
    s.split('.').map(|x| x.trim().parse().ok()).collect()
}

impl Pack {
    pub fn open(data: Cow<'static, [u8]>) -> Result<Pack, String> {
        let bad = || "Kho mẫu biểu hỏng".to_string();
        if data.len() < 16 || &data[..8] != MAGIC {
            return Err(bad());
        }
        let g = |i: usize| u32::from_le_bytes(data[i..i + 4].try_into().unwrap()) as usize;
        let (zl, rl) = (g(8), g(12));
        let zi = data.get(16..16 + zl).ok_or_else(bad)?;
        let idx = zstd::bulk::decompress(zi, rl).map_err(|_| bad())?;
        let j: serde_json::Value = serde_json::from_slice(&idx).map_err(|_| bad())?;
        let base = 16 + zl;
        let n = |v: &serde_json::Value, i: usize| v[i].as_u64().unwrap_or(0) as usize;
        let blocks: Vec<_> = j["blocks"].as_array().ok_or_else(bad)?.iter().map(|b| (base + n(b, 0), n(b, 1), n(b, 2))).collect();
        if blocks.iter().any(|b| b.0 + b.1 > data.len() || b.2 > 512 << 20) {
            return Err(bad());
        }
        let files: HashMap<_, _> = j["files"].as_object().ok_or_else(bad)?.iter().map(|(k, v)| (k.clone(), (n(v, 0) as u32, n(v, 1) as u32, n(v, 2) as u32))).collect();
        let count = files.keys().filter(|k| k.starts_with("data/xslt/")).count();
        Ok(Pack { version: j["version"].as_str().unwrap_or("").into(), files, blocks, cache: Default::default(), count, data })
    }
    fn block(&self, k: u32) -> Option<std::rc::Rc<Vec<u8>>> {
        if let Some(b) = self.cache.borrow().iter().find(|b| b.0 == k) {
            return Some(b.1.clone());
        }
        let (o, l, r) = *self.blocks.get(k as usize)?;
        let v = std::rc::Rc::new(zstd::bulk::decompress(&self.data[o..o + l], r).ok()?);
        let mut c = self.cache.borrow_mut();
        if c.len() >= 6 {
            c.remove(0);
        }
        c.push((k, v.clone()));
        Some(v)
    }
    pub fn get(&self, path: &str) -> Option<Vec<u8>> {
        let (b, o, l) = *self.files.get(&path.to_lowercase())?;
        Some(self.block(b)?.get(o as usize..(o + l) as usize)?.to_vec())
    }
    pub fn has(&self, path: &str) -> bool {
        self.files.contains_key(&path.to_lowercase())
    }
    pub fn list<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a String> + 'a {
        self.files.keys().filter(move |k| k.starts_with(prefix))
    }
    /// Danh mục có thể trỏ tới tệp không có trong bộ cài; khi đó lấy tệp cùng tên ở phiên bản khác.
    pub fn resolve(&self, path: &str) -> Option<(String, bool)> {
        let p = crate::xslt::norm_path("", path.trim());
        if self.has(&p) {
            return Some((p, false));
        }
        let name = p.rsplit('/').next()?.to_string();
        let mut v: Vec<&String> = self.files.keys().filter(|k| k.starts_with("data/xslt/") && k.rsplit('/').next() == Some(&name)).collect();
        v.sort_by_key(|k| k.split('/').find_map(|s| s.strip_prefix("xslt ")).and_then(ver));
        v.last().map(|x| (x.to_string(), true))
    }
}

impl Loader for Pack {
    fn load(&self, path: &str) -> Option<String> {
        crate::xml::decode(&self.get(path)?).ok()
    }
}
