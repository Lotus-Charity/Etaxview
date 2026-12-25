//! Phần riêng cho Windows: nạp WebView2Loader nhúng sẵn, in và lưu PDF qua WebView2.
use super::*;
use base64::Engine;
use std::ffi::c_void;
use std::sync::OnceLock;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_7;
use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, PrintToPdfCompletedHandler};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_core::{w, Interface, HRESULT, HSTRING, PCSTR, PCWSTR, PWSTR};
use wry::WebViewExtWindows;

static DLL: &[u8] = include_bytes!("../../assets/WebView2Loader.dll");
static MO: OnceLock<usize> = OnceLock::new();
const THIEU: HRESULT = HRESULT(0x8007007Eu32 as i32);

/// Đặt WebView2Loader.dll cạnh dữ liệu ứng dụng để bản phát hành chỉ cần một tệp exe.
pub fn nap_loader() {
    let p = thu_muc().join("WebView2Loader.dll");
    if std::fs::read(&p).ok().as_deref() != Some(DLL) {
        let _ = std::fs::create_dir_all(thu_muc());
        let _ = std::fs::write(&p, DLL);
    }
    if std::fs::read(&p).ok().as_deref() == Some(DLL) {
        if let Ok(h) = unsafe { LoadLibraryW(&HSTRING::from(p.as_os_str())) } {
            let _ = MO.set(h.0 as usize);
        }
    }
}
fn ham(ten: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    unsafe { GetProcAddress(HMODULE(*MO.get()? as *mut c_void), ten) }
}

// Các hàm mà thư viện webview2-com chờ liên kết; chuyển tiếp sang DLL đã nạp ở trên.
#[unsafe(no_mangle)]
extern "system" fn CreateCoreWebView2EnvironmentWithOptions(a: PCWSTR, b: PCWSTR, c: *mut c_void, d: *mut c_void) -> HRESULT {
    type F = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;
    ham(windows_core::s!("CreateCoreWebView2EnvironmentWithOptions")).map_or(THIEU, |f| unsafe { std::mem::transmute::<_, F>(f)(a, b, c, d) })
}
#[unsafe(no_mangle)]
extern "system" fn CreateCoreWebView2Environment(d: *mut c_void) -> HRESULT {
    type F = unsafe extern "system" fn(*mut c_void) -> HRESULT;
    ham(windows_core::s!("CreateCoreWebView2Environment")).map_or(THIEU, |f| unsafe { std::mem::transmute::<_, F>(f)(d) })
}
#[unsafe(no_mangle)]
extern "system" fn GetAvailableCoreWebView2BrowserVersionString(a: PCWSTR, b: *mut PWSTR) -> HRESULT {
    type F = unsafe extern "system" fn(PCWSTR, *mut PWSTR) -> HRESULT;
    ham(windows_core::s!("GetAvailableCoreWebView2BrowserVersionString")).map_or(THIEU, |f| unsafe { std::mem::transmute::<_, F>(f)(a, b) })
}
#[unsafe(no_mangle)]
extern "system" fn CompareBrowserVersions(a: PCWSTR, b: PCWSTR, c: *mut i32) -> HRESULT {
    type F = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut i32) -> HRESULT;
    ham(windows_core::s!("CompareBrowserVersions")).map_or(THIEU, |f| unsafe { std::mem::transmute::<_, F>(f)(a, b, c) })
}

/// Hộp in của Edge tự nhận khổ dọc/ngang từng phần theo @page.
pub fn in_an(wv: &WebView, _: &J, _: &EventLoopProxy<Ev>) {
    let _ = wv.evaluate_script("window.print()");
}

pub fn pdf(wv: &WebView, _nhom: &J, dich: PathBuf, px: EventLoopProxy<Ev>, mo: bool) {
    let core = wv.webview();
    let (d2, px2, c2) = (dich.clone(), px.clone(), core.clone());
    let xong = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |r, js: String| {
        let kq = r.map_err(|e| e.to_string()).and_then(|_| {
            let j: J = serde_json::from_str(&js).map_err(|e| e.to_string())?;
            let b = base64::engine::general_purpose::STANDARD.decode(j["data"].as_str().unwrap_or("")).map_err(|e| e.to_string())?;
            if b.starts_with(b"%PDF") { Ok(b) } else { Err("WebView2 không trả về PDF".into()) }
        });
        match kq {
            Ok(b) => bao_pdf(&px2, &d2, std::fs::write(&d2, b).map_err(|e| format!("không ghi được tệp ({e})")), mo),
            Err(_) => pdf_cu(&c2, d2, px2, mo),
        }
        Ok(())
    }));
    let ts = w!(r#"{"printBackground":true,"preferCSSPageSize":true}"#);
    if unsafe { core.CallDevToolsProtocolMethod(w!("Page.printToPDF"), ts, &xong) }.is_err() {
        pdf_cu(&core, dich, px, mo);
    }
}

/// Dự phòng cho WebView2 đời cũ: hàm PrintToPdf thường, giấy theo mặc định của máy.
fn pdf_cu(core: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2, dich: PathBuf, px: EventLoopProxy<Ev>, mo: bool) {
    let r = (|| -> windows_core::Result<()> {
        let c: ICoreWebView2_7 = core.cast()?;
        let (d, p) = (dich.clone(), px.clone());
        let h = PrintToPdfCompletedHandler::create(Box::new(move |r, ok| {
            bao_pdf(&p, &d, r.map_err(|e| e.to_string()).and_then(|_| if ok { Ok(()) } else { Err("WebView2 không ghi được tệp".into()) }), mo);
            Ok(())
        }));
        unsafe { c.PrintToPdf(&HSTRING::from(dich.as_os_str()), None, &h) }
    })();
    if let Err(e) = r {
        bao_pdf(&px, &dich, Err(e.to_string()), mo);
    }
}
