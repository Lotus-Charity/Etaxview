//! Cửa sổ ứng dụng: giao diện HTML trong WebView, phần đọc hồ sơ chạy ở luồng riêng.
use crate::chuky::{self, ChuKy, KhoCa, Tt};
use crate::pack::{ver, Pack};
use crate::{hop, hoso, MAU, TEN};
use serde_json::{json, Value as J};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Icon, WindowBuilder};
use wry::http::{header::CONTENT_TYPE, Response};
use wry::{DragDropEvent, WebContext, WebView, WebViewBuilder};

pub enum Ev {
    /// Gửi thông điệp sang giao diện.
    Js(J),
    Ipc(J),
}
enum Viec {
    Mo(Vec<PathBuf>),
    CapNhat(PathBuf),
    MauGoc,
}
#[derive(Default)]
struct Chung {
    tep: HashMap<u64, String>,
    cert: HashMap<u64, Vec<Option<Vec<u8>>>>,
    css: String,
}
type Kho = Arc<Mutex<Chung>>;

fn thu_muc() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("XemHoSoThue")
}
fn tep_mau() -> PathBuf {
    thu_muc().join("mau.pak")
}

/// Dùng bộ mẫu người dùng đã cập nhật nếu nó không cũ hơn bộ đi kèm.
fn mo_mau() -> (Pack, bool) {
    let goc = Pack::open(MAU.into()).expect("kho mẫu đi kèm");
    if let Some(p) = std::fs::read(tep_mau()).ok().and_then(|b| Pack::open(Cow::Owned(b)).ok()) {
        if ver(&p.version) >= ver(&goc.version) {
            return (p, true);
        }
    }
    (goc, false)
}

fn ky_json(k: &ChuKy) -> J {
    let c = k.cert.clone().unwrap_or_default();
    json!({"ten": k.ten, "chuc": k.chuc_vu, "ngay": k.ngay, "tt": k.tt as u8, "msg": k.msg, "pv": k.pham_vi, "mst": c.mst, "cap": c.cn_cap, "so": c.serial,
        "han": if c.den > 0 { format!("{} đến {}", chuky::ngay_vn(c.tu), chuky::ngay_vn(c.den)) } else { String::new() }})
}

struct Tho {
    px: EventLoopProxy<Ev>,
    kho: Kho,
    pk: Pack,
    rieng: bool,
    ca: Option<KhoCa>,
    so: u64,
}
impl Tho {
    fn js(&self, v: J) {
        let _ = self.px.send_event(Ev::Js(v));
    }
    fn bao_mau(&self) {
        let css = ["data/css/ihtkk.css", "data/css/ihtkk_ntdt.css"].iter().filter_map(|f| self.pk.get(f)).map(|b| String::from_utf8_lossy(&b).into_owned()).collect::<Vec<_>>().join("\n");
        self.kho.lock().unwrap().css = css;
        self.js(json!({"c": "cssmoi"}));
        self.js(json!({"c": "mau", "ver": self.pk.version, "so": self.pk.count, "rieng": self.rieng}));
    }
    fn mo(&mut self, p: &Path) -> Result<(), String> {
        let ten = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let meta = std::fs::metadata(p).map_err(|_| format!("Không mở được tệp {ten}"))?;
        if !meta.is_file() || meta.len() > 200 << 20 {
            return Err(format!("{ten} không phải tệp hồ sơ XML"));
        }
        let b = std::fs::read(p).map_err(|_| format!("Không đọc được tệp {ten}"))?;
        let (t, d) = hoso::doc_noi_dung(&b).map_err(|e| format!("{ten}: {e}"))?;
        let h = hoso::dung(&self.pk, &t, &d).map_err(|e| format!("{ten}: {e}"))?;
        let ca = self.ca.get_or_insert_with(|| KhoCa::new(&self.pk));
        let ky = chuky::kiem_tra(&std::rc::Rc::new(d), ca);
        self.so += 1;
        let id = self.so;
        let doi = ky.iter().any(|k| k.tt == Tt::Tot);
        let j = json!({"id": id, "file": ten, "duong": p.to_string_lossy(), "loai": h.loai, "ten": h.ten, "ma": h.ma, "pban": h.pban, "mst": h.mst, "nnt": h.nnt, "cb": h.canh_bao, "doi": doi,
            "phan": h.phan.iter().map(|x| json!({"id": x.id, "ten": x.ten, "html": x.html, "ngang": x.ngang})).collect::<Vec<_>>(),
            "ky": ky.iter().map(ky_json).collect::<Vec<_>>()});
        {
            let mut k = self.kho.lock().unwrap();
            k.tep.insert(id, j.to_string());
            k.cert.insert(id, ky.iter().map(|k| k.cert.as_ref().map(|c| c.der.clone())).collect());
        }
        self.js(json!({"c": "tep", "id": id}));
        if doi {
            // Hỏi tình trạng thu hồi qua mạng, không bắt người dùng chờ để xem hồ sơ.
            let px = self.px.clone();
            std::thread::spawn(move || {
                let mut nho: HashMap<Vec<u8>, (Tt, String)> = HashMap::new();
                let v: Vec<J> = ky
                    .iter()
                    .map(|k| match (k.tt, &k.cert, &k.ca) {
                        (Tt::Tot, Some(c), Some(a)) => {
                            let (tt, msg) = nho.entry(c.der.clone()).or_insert_with(|| chuky::kiem_ocsp(&c.der, a)).clone();
                            json!({"tt": tt as u8, "msg": msg})
                        }
                        _ => json!({}),
                    })
                    .collect();
                let _ = px.send_event(Ev::Js(json!({"c": "ky", "id": id, "ky": v})));
            });
        }
        Ok(())
    }
    fn lam(&mut self, v: Viec) {
        self.js(json!({"c": "ban", "v": true}));
        match v {
            Viec::Mo(ds) => {
                let mut ok = vec![];
                for p in ds {
                    // Tệp hỏng không được làm dừng luồng xử lý.
                    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.mo(&p))).unwrap_or_else(|_| Err(format!("Không xử lý được {}", p.display())));
                    match r {
                        Ok(()) => ok.push(p.to_string_lossy().into_owned()),
                        Err(e) => self.js(json!({"c": "nhac", "t": e, "loi": true})),
                    }
                }
                self.js(json!({"c": "ganday", "ds": gan_day(&ok)}));
            }
            Viec::CapNhat(dir) => {
                let r = crate::pack::build(&dir, 12).and_then(|b| {
                    let p = Pack::open(Cow::Owned(b.clone()))?;
                    if ver(&p.version) < ver(&Pack::open(MAU.into())?.version) {
                        return Err(format!("Bộ mẫu trong thư mục này ({}) cũ hơn bộ đi kèm ứng dụng", p.version));
                    }
                    std::fs::create_dir_all(thu_muc()).and_then(|_| std::fs::write(tep_mau(), b)).map_err(|e| format!("Không ghi được bộ mẫu: {e}"))
                });
                match r {
                    Ok(()) => self.nap_lai("Đã cập nhật bộ mẫu"),
                    Err(e) => self.js(json!({"c": "nhac", "t": e, "loi": true})),
                }
            }
            Viec::MauGoc => {
                let _ = std::fs::remove_file(tep_mau());
                self.nap_lai("Đã dùng lại bộ mẫu đi kèm");
            }
        }
        self.js(json!({"c": "ban", "v": false}));
    }
    fn nap_lai(&mut self, t: &str) {
        (self.pk, self.rieng) = mo_mau();
        self.ca = None;
        self.bao_mau();
        self.js(json!({"c": "nhac", "t": format!("{t} {}. Mở lại hồ sơ để áp dụng.", self.pk.version)}));
    }
}

/// Thêm vào và trả về danh sách tệp mở gần đây.
fn gan_day(them: &[String]) -> Vec<String> {
    let f = thu_muc().join("gan-day.json");
    let mut v: Vec<String> = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    for t in them {
        v.retain(|x| x != t);
        v.insert(0, t.clone());
    }
    v.truncate(8);
    if !them.is_empty() {
        let _ = std::fs::create_dir_all(thu_muc());
        let _ = std::fs::write(&f, json!(v).to_string());
    }
    v.retain(|p| Path::new(p).is_file());
    v
}

fn bieu_tuong() -> Option<Icon> {
    let b = include_bytes!("../assets/icon64.rgba");
    Icon::from_rgba(b.to_vec(), 64, 64).ok()
}

pub fn chay(ds: Vec<PathBuf>) {
    let ds: Vec<PathBuf> = ds.into_iter().map(|p| std::path::absolute(&p).unwrap_or(p)).collect();
    #[cfg(windows)]
    win::nap_loader();
    let el = EventLoopBuilder::<Ev>::with_user_event().build();
    let px = el.create_proxy();
    let kho: Kho = Default::default();

    let (tx, rx) = channel::<Viec>();
    {
        let (px, kho) = (px.clone(), kho.clone());
        // Mẫu gọi lồng nhau nhiều tầng nên cần ngăn xếp lớn.
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(move || {
                let (pk, rieng) = mo_mau();
                let mut t = Tho { px, kho, pk, rieng, ca: None, so: 0 };
                t.bao_mau();
                for v in rx {
                    t.lam(v);
                }
            })
            .expect("luồng xử lý");
    }

    let cua = WindowBuilder::new().with_title(TEN).with_inner_size(tao::dpi::LogicalSize::new(1220.0, 820.0)).with_min_inner_size(tao::dpi::LogicalSize::new(760.0, 480.0)).with_window_icon(bieu_tuong()).build(&el).expect("cửa sổ");
    let mut ctx = WebContext::new(Some(thu_muc().join("web")));
    let (p1, p2, k2) = (px.clone(), px.clone(), kho.clone());
    let b = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_custom_protocol("itax".into(), move |_, rq| phuc_vu(&k2, rq.uri().path()))
        .with_ipc_handler(move |rq| {
            if let Ok(j) = serde_json::from_str(rq.body()) {
                let _ = p1.send_event(Ev::Ipc(j));
            }
        })
        .with_drag_drop_handler(move |e| {
            let _ = match e {
                DragDropEvent::Enter { .. } => p2.send_event(Ev::Js(json!({"c": "keo", "v": true}))),
                DragDropEvent::Leave => p2.send_event(Ev::Js(json!({"c": "keo", "v": false}))),
                DragDropEvent::Drop { paths, .. } => {
                    let _ = p2.send_event(Ev::Js(json!({"c": "keo", "v": false})));
                    p2.send_event(Ev::Ipc(json!({"c": "moduong", "ds": paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>()})))
                }
                _ => Ok(()),
            };
            true
        })
        // Chỉ hiển thị giao diện của chính ứng dụng.
        .with_navigation_handler(|u| u.starts_with("itax:") || u.starts_with("http://itax.localhost"))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_devtools(cfg!(debug_assertions))
        .with_url("itax://localhost/");
    #[cfg(not(target_os = "linux"))]
    let wv = b.build(&cua);
    #[cfg(target_os = "linux")]
    let wv = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        b.build_gtk(cua.default_vbox().expect("vbox"))
    };
    let wv = match wv {
        Ok(w) => w,
        Err(e) => {
            hop::loi(&if cfg!(windows) { format!("Máy chưa có Microsoft Edge WebView2 Runtime. Tải bản Evergreen tại https://developer.microsoft.com/microsoft-edge/webview2 rồi mở lại ứng dụng.\n\n({e})") } else { format!("Không tạo được cửa sổ hiển thị: {e}") });
            return;
        }
    };
    let mut cho = Some(ds);
    el.run(move |ev, _, flow| {
        *flow = ControlFlow::Wait;
        match ev {
            Event::NewEvents(StartCause::Init) => {}
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            Event::UserEvent(Ev::Js(j)) => gui_js(&wv, &j),
            Event::UserEvent(Ev::Ipc(j)) => ipc(&wv, &cua, &j, &tx, &px, &kho, &mut cho),
            _ => {}
        }
    });
}

fn gui_js(wv: &WebView, j: &J) {
    let _ = wv.evaluate_script(&format!("window.itax&&window.itax({j})"));
}

fn phuc_vu(kho: &Kho, p: &str) -> Response<Cow<'static, [u8]>> {
    let (ty, b): (&str, Cow<'static, [u8]>) = match p {
        "/" | "/index.html" => ("text/html; charset=utf-8", include_bytes!("../ui/index.html")[..].into()),
        "/app.css" => ("text/css; charset=utf-8", include_bytes!("../ui/app.css")[..].into()),
        "/app.js" => ("text/javascript; charset=utf-8", include_bytes!("../ui/app.js")[..].into()),
        "/mau.css" => ("text/css; charset=utf-8", kho.lock().unwrap().css.clone().into_bytes().into()),
        p => match p.strip_prefix("/tep/").and_then(|x| x.parse().ok()).and_then(|i: u64| kho.lock().unwrap().tep.remove(&i)) {
            Some(j) => ("application/json; charset=utf-8", j.into_bytes().into()),
            None => return Response::builder().status(404).body(Cow::Borrowed(&b""[..])).unwrap(),
        },
    };
    Response::builder()
        .header(CONTENT_TYPE, ty)
        .header("Cache-Control", "no-store")
        // Nội dung hồ sơ không thể chạy mã hay gọi ra ngoài.
        .header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self' ipc: http://ipc.localhost")
        .body(b)
        .unwrap()
}

fn ten_sach(s: &str) -> String {
    s.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { '_' } else { c }).collect()
}

fn mo_ngoai(p: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer.exe").arg(p).spawn();
    #[cfg(not(windows))]
    let _ = std::process::Command::new("xdg-open").arg(p).spawn();
}

fn ipc(wv: &WebView, cua: &tao::window::Window, j: &J, tx: &Sender<Viec>, px: &EventLoopProxy<Ev>, kho: &Kho, cho: &mut Option<Vec<PathBuf>>) {
    let s = |k: &str| j[k].as_str().unwrap_or("").to_string();
    match j["c"].as_str().unwrap_or("") {
        "sansang" => {
            gui_js(wv, &json!({"c": "ganday", "ds": gan_day(&[])}));
            let (pk, rieng) = mo_mau();
            gui_js(wv, &json!({"c": "mau", "ver": pk.version, "so": pk.count, "rieng": rieng}));
            if let Some(d) = cho.take().filter(|d| !d.is_empty()) {
                let _ = tx.send(Viec::Mo(d));
            }
        }
        "mo" => {
            let v = hop::mo(cua, "Mở tệp hồ sơ", &[("Hồ sơ thuế (*.xml)", &["xml", "XML"]), ("Mọi tệp", &["*"])]);
            if !v.is_empty() {
                let _ = tx.send(Viec::Mo(v));
            }
        }
        "moduong" => {
            let v: Vec<PathBuf> = j["ds"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).map(PathBuf::from).collect()).unwrap_or_default();
            let _ = tx.send(Viec::Mo(v));
        }
        "ten" => cua.set_title(&s("t")),
        "dong" => {
            if let Some(i) = j["id"].as_u64() {
                let mut k = kho.lock().unwrap();
                k.tep.remove(&i);
                k.cert.remove(&i);
            }
        }
        "cer" => {
            let c = j["id"].as_u64().and_then(|i| kho.lock().unwrap().cert.get(&i).and_then(|v| v.get(j["i"].as_u64()? as usize)?.clone()));
            if let Some(c) = c {
                if let Some(p) = hop::luu(cua, "Lưu chứng thư số", "chung-thu.cer", &[("Chứng thư số", &["cer"])]) {
                    let r = std::fs::write(&p, c);
                    gui_js(wv, &json!({"c": "nhac", "t": if r.is_ok() { "Đã lưu chứng thư" } else { "Không ghi được tệp" }, "loi": r.is_err()}));
                }
            }
        }
        "capnhat" => {
            let dau = ["C:\\Program Files (x86)\\iTax Viewer", "C:\\Program Files\\iTax Viewer", "C:\\Program Files (x86)\\iTaxViewer", "C:\\iTaxViewer"].into_iter().map(Path::new).find(|d| d.is_dir());
            if let Some(p) = hop::thu_muc(cua, "Chọn thư mục cài đặt iTaxViewer", dau) {
                let _ = tx.send(Viec::CapNhat(p));
            }
        }
        "maugoc" => {
            let _ = tx.send(Viec::MauGoc);
        }
        "motep" => mo_ngoai(&s("p")),
        "pdf" => {
            if let Some(mut p) = hop::luu(cua, "Lưu thành PDF", &format!("{}.pdf", ten_sach(&s("ten"))), &[("PDF", &["pdf"])]) {
                if p.extension().is_none() {
                    p.set_extension("pdf");
                }
                nen::pdf(wv, &j["nhom"], p, px.clone(), false);
            }
        }
        "in" => nen::in_an(wv, j, px),
        _ => {}
    }
}

fn bao_pdf(px: &EventLoopProxy<Ev>, p: &Path, r: Result<(), String>, mo: bool) {
    let _ = px.send_event(Ev::Js(match r {
        Ok(()) if mo => {
            mo_ngoai(&p.to_string_lossy());
            json!({"c": "nhac", "t": "Đã mở bản in trong trình xem PDF; chọn In ở đó."})
        }
        Ok(()) => json!({"c": "nhac", "t": format!("Đã lưu {}", p.file_name().unwrap_or_default().to_string_lossy()), "mo": p.to_string_lossy()}),
        Err(e) => json!({"c": "nhac", "t": format!("Không tạo được PDF: {e}"), "loi": true}),
    }));
}

#[cfg(windows)]
use win as nen;
#[cfg(target_os = "linux")]
use linux as nen;

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use gtk::prelude::*;
    use webkit2gtk::{PrintOperation, PrintOperationExt};
    use wry::WebViewExtUnix;

    /// WebKitGTK in mỗi lượt một hướng giấy, nên in từng nhóm rồi ghép lại.
    pub fn pdf(wv: &WebView, nhom: &J, dich: PathBuf, px: EventLoopProxy<Ev>, mo: bool) {
        let g: Vec<(bool, String)> = nhom.as_array().map(|a| a.iter().map(|x| (x["ngang"] == true, x["ds"].to_string())).collect()).unwrap_or_default();
        let tam = std::env::temp_dir().join(format!("xemhosothue-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
        if let Err(e) = std::fs::create_dir(&tam) {
            return bao_pdf(&px, &dich, Err(e.to_string()), mo);
        }
        buoc(wv.webview(), g, 0, tam, dich, px, mo);
    }

    fn buoc(w: webkit2gtk::WebView, g: Vec<(bool, String)>, i: usize, tam: PathBuf, dich: PathBuf, px: EventLoopProxy<Ev>, mo: bool) {
        use webkit2gtk::WebViewExt;
        if i == g.len() {
            let r = ghep(&(0..i).map(|k| tam.join(format!("{k}.pdf"))).collect::<Vec<_>>(), &dich);
            let _ = std::fs::remove_dir_all(&tam);
            return bao_pdf(&px, &dich, r, mo);
        }
        let js = format!("window.itaxIn({})", g[i].1);
        let w2 = w.clone();
        w.evaluate_javascript(&js, None, None, gtk::gio::Cancellable::NONE, move |_| {
            let ps = gtk::PageSetup::new();
            ps.set_paper_size(&gtk::PaperSize::new(Some("iso_a4")));
            ps.set_orientation(if g[i].0 { gtk::PageOrientation::Landscape } else { gtk::PageOrientation::Portrait });
            for f in [gtk::PageSetup::set_top_margin, gtk::PageSetup::set_bottom_margin, gtk::PageSetup::set_left_margin, gtk::PageSetup::set_right_margin] {
                f(&ps, 8.0, gtk::Unit::Mm);
            }
            let st = gtk::PrintSettings::new();
            st.set_printer("Print to File");
            let f = tam.join(format!("{i}.pdf"));
            st.set(gtk::PRINT_SETTINGS_OUTPUT_URI, Some(&gtk::gio::File::for_path(&f).uri()));
            st.set(gtk::PRINT_SETTINGS_OUTPUT_FILE_FORMAT, Some("pdf"));
            let op = PrintOperation::builder().web_view(&w2).page_setup(&ps).print_settings(&st).build();
            let loi = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
            let l2 = loi.clone();
            op.connect_failed(move |_, e| *l2.borrow_mut() = Some(e.to_string()));
            let op2 = std::rc::Rc::new(std::cell::RefCell::new(Some(op.clone())));
            op.connect_finished(move |_| {
                op2.borrow_mut().take();
                if let Some(e) = loi.borrow_mut().take() {
                    let _ = std::fs::remove_dir_all(&tam);
                    return bao_pdf(&px, &dich, Err(e), mo);
                }
                let (w, g, tam, dich, px) = (w2.clone(), g.clone(), tam.clone(), dich.clone(), px.clone());
                gtk::glib::idle_add_local_once(move || buoc(w, g, i + 1, tam, dich, px, mo));
            });
            op.print();
        });
    }

    fn ghep(v: &[PathBuf], dich: &Path) -> Result<(), String> {
        use lopdf::{dictionary, Document, Object};
        if v.len() == 1 {
            return std::fs::copy(&v[0], dich).map(|_| ()).map_err(|e| e.to_string());
        }
        let mut out = Document::with_version("1.7");
        let mut kids = vec![];
        for f in v {
            let mut d = Document::load(f).map_err(|e| e.to_string())?;
            d.renumber_objects_with(out.max_id + 1);
            out.max_id = d.max_id;
            let pages: Vec<_> = d.get_pages().into_values().collect();
            for p in &pages {
                // Các thuộc tính thừa hưởng từ cây trang cũ phải chép xuống từng trang.
                for k in [&b"MediaBox"[..], b"Resources", b"Rotate", b"CropBox"] {
                    let has = d.get_dictionary(*p).is_ok_and(|x| x.has(k));
                    if !has {
                        let mut cur = d.get_dictionary(*p).ok().and_then(|x| x.get(b"Parent").ok()).and_then(|o| o.as_reference().ok());
                        let mut val = None;
                        while let Some(c) = cur {
                            let Ok(x) = d.get_dictionary(c) else { break };
                            if let Ok(o) = x.get(k) {
                                val = Some(o.clone());
                                break;
                            }
                            cur = x.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
                        }
                        if let (Some(o), Ok(x)) = (val, d.get_object_mut(*p).and_then(|o| o.as_dict_mut())) {
                            x.set(k, o);
                        }
                    }
                }
            }
            kids.extend(pages);
            out.objects.extend(d.objects);
        }
        let pid = out.new_object_id();
        for k in &kids {
            if let Ok(d) = out.get_object_mut(*k).and_then(|o| o.as_dict_mut()) {
                d.set("Parent", pid);
            }
        }
        let n = kids.len() as i64;
        out.objects.insert(pid, Object::Dictionary(dictionary! {"Type" => "Pages", "Count" => n, "Kids" => kids.into_iter().map(Object::Reference).collect::<Vec<_>>()}));
        let cat = out.add_object(dictionary! {"Type" => "Catalog", "Pages" => pid});
        out.trailer.set("Root", cat);
        out.prune_objects();
        out.compress();
        out.save(dich).map(|_| ()).map_err(|e| e.to_string())
    }

    /// In qua trình xem PDF của máy để giữ đúng khổ dọc/ngang từng phụ lục.
    pub fn in_an(wv: &WebView, j: &J, px: &EventLoopProxy<Ev>) {
        let d = std::env::temp_dir().join(format!("{}.pdf", ten_sach(j["ten"].as_str().unwrap_or("ho-so"))));
        pdf(wv, &j["nhom"], d, px.clone(), true);
    }
}

#[cfg(windows)]
mod win;
