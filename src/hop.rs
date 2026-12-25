//! Hộp thoại chọn tệp của hệ điều hành.
use std::path::{Path, PathBuf};
use tao::window::Window;

pub type Loc<'a> = &'a [(&'a str, &'a [&'a str])];

#[cfg(not(target_os = "linux"))]
mod may {
    use super::*;
    fn h(w: &Window, td: &str, loc: Loc) -> rfd::FileDialog {
        loc.iter().fold(rfd::FileDialog::new().set_parent(w).set_title(td), |h, (t, e)| h.add_filter(*t, e))
    }
    pub fn mo(w: &Window, td: &str, loc: Loc) -> Vec<PathBuf> {
        h(w, td, loc).pick_files().unwrap_or_default()
    }
    pub fn luu(w: &Window, td: &str, ten: &str, loc: Loc) -> Option<PathBuf> {
        h(w, td, loc).set_file_name(ten).save_file()
    }
    pub fn thu_muc(w: &Window, td: &str, dau: Option<&Path>) -> Option<PathBuf> {
        let mut d = h(w, td, &[]);
        if let Some(p) = dau {
            d = d.set_directory(p);
        }
        d.pick_folder()
    }
    pub fn loi(t: &str) {
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title(crate::TEN).set_description(t).show();
    }
}

#[cfg(target_os = "linux")]
mod may {
    use super::*;
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;
    fn chay(w: &Window, td: &str, kieu: gtk::FileChooserAction, nut: &str, loc: Loc, f: impl Fn(&gtk::FileChooserNative)) -> Vec<PathBuf> {
        let d = gtk::FileChooserNative::new(Some(td), Some(w.gtk_window()), kieu, Some(nut), Some("Thôi"));
        for (t, e) in loc {
            let g = gtk::FileFilter::new();
            g.set_name(Some(t));
            e.iter().for_each(|x| g.add_pattern(&if *x == "*" { "*".to_string() } else { format!("*.{x}") }));
            d.add_filter(g);
        }
        f(&d);
        let r = if d.run() == gtk::ResponseType::Accept { d.filenames() } else { vec![] };
        d.destroy();
        r
    }
    pub fn mo(w: &Window, td: &str, loc: Loc) -> Vec<PathBuf> {
        chay(w, td, gtk::FileChooserAction::Open, "Mở", loc, |d| d.set_select_multiple(true))
    }
    pub fn luu(w: &Window, td: &str, ten: &str, loc: Loc) -> Option<PathBuf> {
        chay(w, td, gtk::FileChooserAction::Save, "Lưu", loc, |d| {
            d.set_do_overwrite_confirmation(true);
            d.set_current_name(ten);
        })
        .pop()
    }
    pub fn thu_muc(w: &Window, td: &str, _: Option<&Path>) -> Option<PathBuf> {
        chay(w, td, gtk::FileChooserAction::SelectFolder, "Chọn", &[], |_| {}).pop()
    }
    pub fn loi(t: &str) {
        let d = gtk::MessageDialog::new(None::<&gtk::Window>, gtk::DialogFlags::MODAL, gtk::MessageType::Error, gtk::ButtonsType::Close, t);
        d.set_title(crate::TEN);
        d.run();
    }
}
pub use may::*;
