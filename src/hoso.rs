//! Nhận dạng loại hồ sơ, tra danh mục để chọn mẫu và dựng nội dung hiển thị.
use crate::pack::{ver, Pack};
use crate::xml::{self, Doc, Id, Kind};
use crate::xslt::{esc, to_html, Sheet};
use std::rc::Rc;

pub struct Phan {
    pub id: String,
    pub ten: String,
    pub html: String,
    pub ngang: bool,
}
pub struct HoSo {
    pub loai: &'static str,
    pub ten: String,
    pub ma: String,
    pub pban: String,
    pub mst: String,
    pub nnt: String,
    pub canh_bao: Vec<String>,
    pub phan: Vec<Phan>,
}

struct Spec {
    loai: &'static str,
    cat: &'static str,
    item: &'static str,
    a_ma: &'static str,
    a_pb: &'static str,
    t_ma: &'static [&'static str],
    t_pb: &'static str,
    pb_def: &'static str,
    ns: &'static [&'static str],
}

const NS_TK: &str = "xmlns=\"http://kekhaithue.gdt.gov.vn/TKhaiThue\"";
const NS_TB: &str = "xmlns=\"http://kekhaithue.gdt.gov.vn/TBaoThue\"";
const NS_TV: &str = "xmlns=\"http://kekhaithue.gdt.gov.vn/TBThue_T-VAN\"";
const NS_DK: &str = "xmlns=\"http://kekhaithue.gdt.gov.vn/HSoDKy\"";

const TKHAI: Spec = Spec { loai: "Tờ khai thuế", cat: "DMucTKhai.xml", item: "TKhai", a_ma: "maTKhai", a_pb: "pbanTKhai", t_ma: &["maTKhai"], t_pb: "pbanTKhaiXML", pb_def: "", ns: &[NS_TK] };
const TBAO: Spec = Spec { loai: "Thông báo thuế", cat: "DMucTbao.xml", item: "TBao", a_ma: "maTBao", a_pb: "pbanTBao", t_ma: &["maTBao"], t_pb: "pbanTBao", pb_def: "", ns: &[NS_TB, NS_TV] };
const HDDT: Spec = Spec { loai: "Hồ sơ hoá đơn điện tử", t_ma: &["MSo"], t_pb: "PBan", ..TKHAI };
const TBAO_HDDT: Spec = Spec { loai: "Thông báo hoá đơn điện tử", t_ma: &["maTBao", "MSo"], t_pb: "PBan", ..TBAO };
const BLAI: Spec = Spec { loai: "Biên lai", t_ma: &["KHMCTu"], ..HDDT };
const NTDT: Spec = Spec { loai: "Thông báo nộp thuế điện tử", cat: "DMucTBaoNtdt.xml", item: "TBao", a_ma: "maTBao", a_pb: "pbanTBao", t_ma: &["MA_THONGBAO", "MA_TBAO"], t_pb: "PBAN_TLIEU_XML", pb_def: "4.0.0", ns: &[NS_TK] };
const KDTT: Spec = Spec { loai: "Thông báo khấu trừ, hoàn thuế", cat: "DMucTBaoKDTT.xml", ..NTDT };
const BKE: Spec = Spec { loai: "Bảng kê", cat: "DMucBKeKDTT.xml", item: "BKe", a_ma: "maBKe", a_pb: "pbanBKe", t_ma: &["MA_THONGBAO", "MA_BK"], ..NTDT };
const CTU: Spec = Spec { loai: "Giấy nộp tiền", cat: "DMucCTu.xml", item: "CTu", a_ma: "maCTu", a_pb: "pbanCTu", t_ma: &["MA_CTU"], t_pb: "PBAN_TLIEU_XML", pb_def: "1.0", ns: &[] };
const DMUC: Spec = Spec { loai: "Danh mục", cat: "DMucDMuc.xml", item: "", a_ma: "maDanhMuc", a_pb: "pBanDanhMuc", t_ma: &["maDanhMuc"], t_pb: "pBanDanhMuc", pb_def: "", ns: &[NS_TK] };
const DKY: Spec = Spec { loai: "Hồ sơ đăng ký", cat: "DMucHSoDky.xml", item: "DKyThueDTu", a_ma: "maDKy", a_pb: "pBanDKy", t_ma: &["maDKy"], t_pb: "pBanDKy", pb_def: "", ns: &[NS_DK] };
const HQ: Spec = Spec { loai: "Tờ khai hải quan", cat: "DMucHquan.xml", item: "TBaoHquan", a_ma: "maTBaoHquan", a_pb: "pbanTBaoHquan", t_ma: &["MA_LH"], t_pb: "PBAN_XML", pb_def: "1.0.0", ns: &[NS_TK] };
const HQ1: Spec = Spec { cat: "DMucHquan1.xml", ..HQ };
const HQN: Spec = Spec { cat: "DMucHquanNew.xml", ..HQ };
const TSOAT: Spec = Spec { loai: "Thư tra soát", cat: "DmucTSoatNtdt.xml", item: "TSoat", a_ma: "", a_pb: "pbanTSoat", t_ma: &[], t_pb: "PBAN_TLIEU_XML", pb_def: "4.0.0", ns: &[] };
const BTRU: Spec = Spec { loai: "Xử lý khoản nộp thừa", cat: "DmucBtruNtdt.xml", item: "Btru", a_pb: "pbanBtru", pb_def: "4.0.1", ..TSOAT };
const XNHAN: Spec = Spec { loai: "Xác nhận nộp thuế", cat: "DMucXNhanCTuNtdt.xml", item: "XNhanCTu", a_pb: "pbanXML", pb_def: "4.0.1", ..TSOAT };

/// Các mã tờ khai mà bản gốc tra danh mục không xét loại tờ khai (chính thức/bổ sung).
const KHONG_LOAI: &[&str] = &[
    "680", "800", "801", "802", "803", "804", "805", "806", "807", "808", "809", "810", "811", "814", "815", "816", "823", "826", "827", "900", "901", "902", "903", "904", "905", "906", "907", "909", "910", "911",
    "913", "845", "912", "962", "1120", "954", "955", "1130", "1131", "1132", "1133", "1134", "1135", "1136", "1137", "1158", "1175", "1176", "1165", "1229", "1124", "1301", "1303", "2110", "1304", "2108", "1310",
    "1311", "1305", "2116", "2117", "1312", "1313", "1314", "2092", "2150", "2107",
];
const TBAO_HDDT_MS: &[&str] = &["01/TB-SSĐT", "01/TB-ĐKĐT", "01/TB-TNĐT", "01/TB-BSTT-NNT", "01/TB-NSD", "01/TB-BSTT", "01/CCTT-TB"];

/// Một số phần mềm ghi chữ Ð (eth) thay cho Đ và gạch dài thay gạch nối.
fn chuan_ma(s: &str) -> String {
    s.trim().chars().map(|c| match c {
        '\u{d0}' | '\u{189}' => 'Đ',
        '\u{2013}' | '\u{2014}' => '-',
        c => c,
    }).collect()
}

fn dir_join(p: &str) -> String {
    p.trim().to_string()
}

struct Muc {
    doc: Rc<Doc>,
    id: Id,
}
impl Muc {
    fn t(&self, n: &str) -> String {
        self.doc.child(self.id, n).map(|c| dir_join(&self.doc.text(c))).unwrap_or_default()
    }
    fn ngang(&self) -> bool {
        self.doc.attr(self.id, "orientation") == Some("1")
    }
    fn pluc(&self, pid: &str) -> Option<Id> {
        let ds = self.doc.child(self.id, "DSachPLuc")?;
        self.doc.elements(ds).find(|&p| self.doc.attr(p, "plucID") == Some(pid))
    }
}

/// Tra danh mục. Trả về mục và phiên bản thực dùng nếu khác yêu cầu.
fn tra(pk: &Pack, sp: &Spec, ma: &str, pb: &str, loai: Option<&str>) -> Result<Option<(Muc, Option<String>)>, String> {
    let Some(src) = pk.get(&format!("data/{}", sp.cat)) else { return Ok(None) };
    let d = Rc::new(xml::parse(&xml::decode(&src)?, true, true)?);
    let root = d.root_element().ok_or("Danh mục rỗng")?;
    let ok_ma = |i: Id| sp.a_ma.is_empty() || !ma.is_empty() && d.attr(i, sp.a_ma).map(chuan_ma).as_deref() == Some(ma);
    let items: Vec<Id> = d.elements(root).filter(|&i| (sp.item.is_empty() || &*d.n(i).local == sp.item) && ok_ma(i)).collect();
    let pban = |i: Id| d.attr(i, sp.a_pb).unwrap_or("").trim().to_string();
    let mk = |i: Id| Muc { doc: d.clone(), id: i };
    let same: Vec<Id> = items.iter().copied().filter(|&i| pban(i) == pb).collect();
    if let Some(l) = loai {
        if let Some(&i) = same.iter().find(|&&i| d.attr(i, "loaiTKhai") == Some(l)) {
            return Ok(Some((mk(i), None)));
        }
    }
    if let Some(&i) = same.first() {
        return Ok(Some((mk(i), None)));
    }
    // Không đúng phiên bản: chọn phiên bản cao nhất không vượt quá, nếu không có thì cao nhất.
    let want = ver(pb);
    let mut c: Vec<(Vec<u32>, Id)> = items.iter().filter_map(|&i| ver(&pban(i)).map(|v| (v, i))).collect();
    c.sort_by(|a, b| a.0.cmp(&b.0));
    let best = want.as_ref().and_then(|w| c.iter().rev().find(|x| x.0 <= *w)).or(c.last());
    Ok(best.map(|x| (mk(x.1), Some(pban(x.1)))))
}

fn chon(d: &Doc) -> Option<Vec<&'static Spec>> {
    let r = d.root_element()?;
    let n = &*d.n(r).local;
    Some(match n {
        "HSoThueDTu" => vec![&TKHAI],
        "TBaoThueDTu" => vec![&TBAO],
        "CHUNGTU" => vec![&CTU],
        "THONGBAO" | "TBAO_TKHOAN_NH" | "TBAO_TKHOAN_NT" | "TBAO_NGUNG" | "THONG_BAO" => vec![&NTDT, &KDTT],
        "DanhMucDTu" => vec![&DMUC],
        "DKyThueDTu" => vec![&DKY],
        "TOKHAI_OBJ" => vec![&HQ],
        "TOKHAISUA_OBJ" => vec![&HQ1],
        "Envelope" => vec![&HQN],
        "BKE_TBAO" => vec![&BKE],
        "TRASOAT_THUE" => vec![&TSOAT],
        "XULY_NTHUA" => vec![&BTRU],
        "XACNHAN_THUE" | "XACNHAN_NVTHUE" => vec![&XNHAN],
        "TKhai" | "DNghi" | "BCTHSDBLai" => vec![&HDDT],
        "BLai" => vec![&BLAI],
        "TBao" | "TBTNhan" => {
            if TBAO_HDDT_MS.contains(&chuan_ma(&d.first_text("MSo").unwrap_or_default()).as_str()) {
                vec![&TBAO_HDDT, &HDDT]
            } else {
                vec![&HDDT, &TBAO_HDDT]
            }
        }
        _ => return None,
    })
}

fn ma_hq_moi(d: &Doc) -> String {
    let code = |a: &str, b: &str| d.first(a).and_then(|x| d.child(x, b)).and_then(|x| d.child(x, "ExImCode")).map(|x| d.text(x).trim().to_string()).filter(|s| !s.is_empty());
    code("ListExImDeclarationResponse", "Declarations").unwrap_or_else(|| "BSSTQ".into())
}

pub fn doc_noi_dung(b: &[u8]) -> Result<(String, Doc), String> {
    let text = xml::decode(b)?;
    let d = xml::parse(&text, false, false).map_err(|e| format!("Tệp hồ sơ không đúng định dạng: {e}"))?;
    Ok((text, d))
}

pub fn dung(pk: &Pack, text: &str, d: &Doc) -> Result<HoSo, String> {
    let mut hs = HoSo { loai: "Tệp XML", ten: String::new(), ma: String::new(), pban: String::new(), mst: String::new(), nnt: String::new(), canh_bao: vec![], phan: vec![] };
    for t in ["tenNNT", "TEN_NNT", "TNNT", "TenDVXKNK", "TEN_NNTHUE"] {
        if let Some(x) = d.first_text(t).filter(|x| !x.is_empty()) {
            hs.nnt = x;
            break;
        }
    }
    for t in ["mst", "MST", "MST_NNT", "MST_NNTHUE"] {
        if let Some(x) = d.first_text(t).filter(|x| !x.is_empty()) {
            hs.mst = x;
            break;
        }
    }
    if d.first("DLHDon").is_some() {
        return hoa_don(d, text, hs);
    }
    let Some(specs) = chon(d) else {
        hs.canh_bao.push("Không nhận ra loại hồ sơ này nên chỉ hiển thị dữ liệu gốc.".into());
        hs.phan.push(cay(d));
        return Ok(hs);
    };
    let mut found = None;
    for sp in &specs {
        let ma = if sp.cat == "DMucHquanNew.xml" { Some(ma_hq_moi(d)) } else { sp.t_ma.iter().find_map(|t| d.first_text(t)) };
        let ma = chuan_ma(&ma.unwrap_or_default());
        let mut pb = d.first_text(sp.t_pb).filter(|s| !s.is_empty()).unwrap_or_else(|| sp.pb_def.into());
        if sp.cat == TKHAI.cat && matches!(ma.as_str(), "42" | "43" | "44" | "103") && pb != "2.0.5" && pb != "2.0.8" {
            pb = "2.0.0".into();
        }
        let loai = if sp.t_ma == HDDT.t_ma || sp.t_ma == BLAI.t_ma {
            Some("C".to_string())
        } else if sp.t_ma == TKHAI.t_ma && !KHONG_LOAI.contains(&ma.as_str()) {
            d.first_text("loaiTKhai").filter(|s| !s.is_empty())
        } else {
            None
        };
        if hs.ma.is_empty() {
            (hs.ma, hs.pban, hs.loai) = (ma.clone(), pb.clone(), sp.loai);
        }
        // Thông báo in chuyển đổi có bộ mẫu riêng.
        let inc = Spec { cat: "DMucTbao_InCDoi.xml", ..TBAO };
        if sp.cat == TBAO.cat && d.first("TTinVBanCDoi").is_some() {
            if let Some((m, None)) = tra(pk, &inc, &ma, &pb, None)? {
                found = Some((m, None, *sp));
                break;
            }
        }
        if let Some((m, v)) = tra(pk, sp, &ma, &pb, loai.as_deref())? {
            let exact = v.is_none();
            if exact || found.is_none() {
                found = Some((m, v, *sp));
            }
            if exact {
                break;
            }
        }
    }
    hs.ten = d.first_text(if hs.ma.contains('/') { "Ten" } else { "tenTKhai" }).or_else(|| d.first_text("tenTBao")).or_else(|| d.first_text("TEN_THONGBAO")).unwrap_or_default();
    let Some((muc, khac, sp)) = found else {
        hs.canh_bao.push(format!("Bộ mẫu chưa có mẫu cho mã hồ sơ {} (phiên bản {}). Đang hiển thị dữ liệu gốc; hãy cập nhật mẫu biểu.", hs.ma, hs.pban));
        hs.phan.push(cay(d));
        return Ok(hs);
    };
    hs.loai = sp.loai;
    if let Some(v) = khac {
        hs.canh_bao.push(format!("Chưa có mẫu cho phiên bản {}; đang dùng mẫu phiên bản {v}, một số chỉ tiêu có thể thiếu hoặc lệch.", hs.pban));
    }
    let mut t = std::borrow::Cow::Borrowed(text);
    for ns in sp.ns {
        if t.contains(ns) {
            t = t.replace(ns, "").into();
        }
    }
    let src = Rc::new(xml::parse(&t, true, false)?);
    if hs.ten.is_empty() {
        hs.ten = hs.loai.into();
    }
    let chinh = if sp.cat == TKHAI.cat && sp.t_ma == TKHAI.t_ma { "Tờ khai" } else { "Nội dung" };
    let (ten, ngang) = (hs.ten.clone(), muc.ngang());
    them(pk, &mut hs, &src, chinh, &ten, &muc.t("XSLT"), ngang);
    if let Some(p) = src.first("PLuc") {
        for c in src.elements(p) {
            let id = src.n(c).local.to_string();
            match muc.pluc(&id) {
                Some(pl) => {
                    let m = Muc { doc: muc.doc.clone(), id: pl };
                    let ngang = muc.doc.attr(pl, "plucOrientation") == Some("1");
                    let (ten, x) = (m.t("TenPLuc"), m.t("PLucXSLT"));
                    let (ma, ten) = match id.as_str() {
                        "PL_NQ101_GTGT" => ("PL_Giamthue_GTGT_23_24".to_string(), "Giảm thuế giá trị gia tăng theo Nghị quyết số 110/2023/QH15".to_string()),
                        "PL_NQ142_GTGT" => ("PL 142/2024/QH15 – 174/2024/QH15 – 204/2025/QH15".to_string(), ten),
                        _ => (id.clone(), ten),
                    };
                    them(pk, &mut hs, &src, &ma, &ten, &x, ngang);
                }
                None => {
                    hs.canh_bao.push(format!("Bộ mẫu chưa có mẫu cho phụ lục {id}; phụ lục này hiển thị dạng dữ liệu gốc."));
                    hs.phan.push(Phan { id: id.clone(), ten: String::new(), html: cay_html(&src, c), ngang: false });
                }
            }
        }
    }
    Ok(hs)
}

fn them(pk: &Pack, hs: &mut HoSo, src: &Rc<Doc>, id: &str, ten: &str, xslt: &str, ngang: bool) {
    let r = pk.resolve(xslt).ok_or_else(|| "thiếu tệp mẫu".to_string()).and_then(|(p, khac)| {
        let out = Sheet::compile(&p, pk)?.transform(src.clone())?;
        if out.text(0).trim().is_empty() {
            return Err("mẫu không cho ra nội dung".to_string());
        }
        Ok((to_html(&out), khac))
    });
    let html = match r {
        Ok((h, khac)) => {
            if khac {
                hs.canh_bao.push(format!("{id}: bộ cài thiếu đúng tệp mẫu nên dùng mẫu cùng tên ở phiên bản khác."));
            }
            h
        }
        Err(e) => {
            hs.canh_bao.push(format!("{id}: không dựng được theo mẫu ({e}); đang hiển thị dữ liệu gốc."));
            cay_html(src, src.root_element().unwrap_or(0))
        }
    };
    hs.phan.push(Phan { id: id.into(), ten: ten.trim().into(), html, ngang });
}

struct Don(&'static str);
impl crate::xslt::Loader for Don {
    fn load(&self, _: &str) -> Option<String> {
        Some(self.0.into())
    }
}

/// Hoá đơn điện tử (XML theo Quyết định 1450/QĐ-TCT): bản gốc không đọc được, dùng mẫu tự soạn.
fn hoa_don(d: &Doc, text: &str, mut hs: HoSo) -> Result<HoSo, String> {
    hs.loai = "Hoá đơn điện tử";
    let g = |t: &str| d.first_text(t).unwrap_or_default();
    hs.ten = g("THDon");
    hs.ma = format!("{}{}", g("KHMSHDon"), g("KHHDon"));
    hs.pban = g("PBan");
    if let Some(b) = d.first("NBan") {
        let f = |n: &str| d.child(b, n).map(|x| d.text(x)).unwrap_or_default();
        (hs.nnt, hs.mst) = (f("Ten"), f("MST"));
    }
    let src = Rc::new(xml::parse(text, true, false)?);
    let out = Sheet::compile("hoadon.xslt", &Don(include_str!("../assets/hoadon.xslt")))?.transform(src)?;
    hs.phan.push(Phan { id: "Hoá đơn".into(), ten: format!("Số {}", g("SHDon")), html: to_html(&out), ngang: false });
    hs.canh_bao.push("Đây là bản xem nội dung hoá đơn, không phải mẫu thể hiện của nhà cung cấp.".into());
    Ok(hs)
}

fn cay(d: &Doc) -> Phan {
    Phan { id: "Dữ liệu".into(), ten: "Dữ liệu gốc trong tệp".into(), html: cay_html(d, d.root_element().unwrap_or(0)), ngang: false }
}
pub fn cay_html(d: &Doc, id: Id) -> String {
    let mut o = String::from("<div class=\"itax-cay\">");
    fn go(d: &Doc, id: Id, o: &mut String) {
        let n = d.n(id);
        if &*n.local == "Signature" {
            return;
        }
        let kids: Vec<Id> = d.elements(id).collect();
        let at: String = n.attrs.iter().map(|&a| format!(" <i>{}={}</i>", esc(&d.qname(a), false), esc(&d.n(a).value, false))).collect();
        if kids.is_empty() {
            *o += &format!("<div class=\"la\"><b>{}</b>{at}<span>{}</span></div>", esc(&n.local, false), esc(d.text(id).trim(), false));
        } else {
            *o += &format!("<div class=\"nhom\"><b>{}</b>{at}<div>", esc(&n.local, false));
            kids.iter().for_each(|&k| go(d, k, o));
            *o += "</div></div>";
        }
    }
    if d.n(id).kind == Kind::Element {
        go(d, id, &mut o);
    }
    o + "</div>"
}
