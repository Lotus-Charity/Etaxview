#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod chuky;
mod gui;
mod hop;
mod hoso;
mod js;
mod pack;
mod xml;
mod xpath;
mod xslt;

pub const TEN: &str = "Xem Hồ Sơ Thuế";
static MAU: &[u8] = include_bytes!("../assets/mau.pak");

fn main() {
    let a: Vec<String> = std::env::args_os().skip(1).map(|s| s.to_string_lossy().into_owned()).collect();
    if a.first().is_some_and(|s| s.starts_with("--")) {
        let t = std::thread::Builder::new().stack_size(256 << 20).spawn(move || lenh(&a)).unwrap();
        std::process::exit(match t.join() {
            Ok(Ok(())) => 0,
            Ok(Err(e)) => {
                eprintln!("{e}");
                1
            }
            Err(_) => 2,
        });
    }
    gui::chay(a.into_iter().map(Into::into).collect());
}

/// Lệnh dòng: đóng gói mẫu và xuất HTML, phục vụ dựng bản cài và kiểm thử.
fn lenh(a: &[String]) -> Result<(), String> {
    let g = |i: usize| a.get(i).cloned().ok_or("Thiếu tham số".to_string());
    match a[0].as_str() {
        "--dong-goi" => {
            let b = pack::build(g(1)?.as_ref(), 19)?;
            std::fs::write(g(2)?, b).map_err(|e| e.to_string())
        }
        "--html" => {
            let pk = pack::Pack::open(MAU.into())?;
            let kho = chuky::KhoCa::new(&pk);
            for f in &a[1..] {
                let (t, d) = hoso::doc_noi_dung(&std::fs::read(f).map_err(|e| e.to_string())?)?;
                let h = hoso::dung(&pk, &t, &d)?;
                eprintln!("{f}: {} | {} | mã {} v{} | {} {} | {:?}", h.loai, h.ten, h.ma, h.pban, h.mst, h.nnt, h.canh_bao);
                for p in &h.phan {
                    println!("<!-- {} | {} | ngang={} -->\n{}", p.id, p.ten, p.ngang, p.html);
                }
                for c in chuky::kiem_tra(&std::rc::Rc::new(d), &kho) {
                    eprintln!("  chữ ký: {} | {} | {:?} | {} | [{}]", c.ten, c.ngay, c.tt, c.msg, c.pham_vi);
                    if let (Some(x), Some(ca)) = (&c.cert, &c.ca) {
                        eprintln!("    thu hồi: {:?}", chuky::kiem_ocsp(&x.der, ca));
                    }
                }
            }
            Ok(())
        }
        #[cfg(debug_assertions)]
        "--difftest" => {
            let pk = pack::Pack::open(MAU.into())?;
            for l in std::fs::read_to_string(g(1)?).unwrap().lines() {
                let v: Vec<&str> = l.split('\t').collect();
                let d = std::rc::Rc::new(xml::parse(&std::fs::read_to_string(v[1]).unwrap(), true, false)?);
                match xslt::Sheet::compile(v[0], &pk).and_then(|s| s.transform(d)) {
                    Ok(o) => std::fs::write(v[2], xslt::to_xml(&o)).unwrap(),
                    Err(e) => println!("ERR {} {e}", v[0]),
                }
            }
            Ok(())
        }
        x => Err(format!("Lệnh lạ: {x}")),
    }
}
