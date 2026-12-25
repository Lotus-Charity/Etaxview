# Xem Hồ Sơ Thuế

Đọc, kiểm tra chữ ký số, in và xuất PDF các tệp XML của cơ quan thuế. Viết lại iTaxViewer bằng Rust, không cần Java hay Internet Explorer.

## Dựng

    cargo build --release                                  # Linux: cần libwebkit2gtk-4.1-dev, libgtk-3-dev
    cargo build --release --target x86_64-pc-windows-gnu   # Windows, dựng chéo bằng mingw-w64

## Cập nhật bộ mẫu đi kèm

    xemhosothue --dong-goi "C:\Program Files (x86)\iTax Viewer" assets/mau.pak

rồi dựng lại. Người dùng cũng cập nhật được ngay trong ứng dụng ở nút "Mẫu biểu".

## Mã nguồn

- `xml.rs`, `xpath.rs`, `xslt.rs`, `js.rs`: đọc XML, XPath 1.0, XSLT 1.0 và hàm JavaScript trong mẫu (QuickJS)
- `pack.rs`: kho mẫu nén; `hoso.rs`: nhận dạng hồ sơ và chọn mẫu theo danh mục
- `chuky.rs`: XMLDSig, chuỗi chứng thư, OCSP
- `gui.rs`, `gui/win.rs`, `hop.rs`, `ui/`: giao diện
- `thu-nghiem/`: tệp ký thử (`cargo test`), `gen.py` và `cmp.py` đối chiếu kết quả XSLT với libxslt

Mẫu biểu và chứng thư CA trong `assets/mau.pak` lấy từ bộ cài iTaxViewer của cơ quan thuế.
