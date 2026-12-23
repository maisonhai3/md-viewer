# Markdown Viewer

App desktop xem file Markdown, viết bằng Rust và [GPUI](https://www.gpui.rs) 0.2.2.

## Cài đặt

Tải từ trang [Releases](https://github.com/maisonhai3/md-viewer/releases):

| Hệ điều hành | File |
|--------------|------|
| macOS 12 trở lên (Apple Silicon và Intel) | `md-viewer-*-macos-universal.zip` |
| Windows 10/11 (x64) | `md-viewer-*-windows-x86_64.zip` |
| Ubuntu 22.04, Debian 12 trở lên (x64) | `md-viewer_*_amd64.deb` |
| Linux khác (x64, glibc 2.35 trở lên) | `md-viewer-*-linux-x86_64.tar.gz` |

Các gói chưa được ký bằng chứng chỉ trả phí nên lần đầu mở sẽ có cảnh báo:

- **macOS**: mở app một lần, rồi vào System Settings → Privacy & Security, bấm
  **Open Anyway**.
- **Windows**: bấm **More info** → **Run anyway**.

Linux cần driver Vulkan (thường là gói `mesa-vulkan-drivers`). Cài file `.deb` bằng
`sudo apt install ./md-viewer_*_amd64.deb` để tự kéo các thư viện cần thiết.

## Chạy từ mã nguồn

Cần Rust (stable) và:

- **macOS**: Xcode Command Line Tools. Không cần cài Xcode đầy đủ vì shader của GPUI
  được biên dịch lúc chạy (feature `runtime_shaders`).
- **Windows**: Visual Studio Build Tools (C++) và Windows SDK. Bản release cần `fxc.exe`
  của SDK; nếu không tự tìm thấy thì đặt biến `GPUI_FXC_PATH`.
- **Linux**: `libfontconfig-dev libwayland-dev libxcb1-dev libxkbcommon-dev
  libxkbcommon-x11-dev`.

```bash
cargo run --release -- samples/demo.md
```

Đóng gói:

```bash
scripts/bundle.sh           # macOS: target/Markdown Viewer.app
scripts/package-linux.sh    # Linux: .deb và .tar.gz trong dist/
```

Trên macOS có thể kéo app vào thư mục Applications, hoặc dùng **Open With** trong
Finder để mở file `.md`.

## Tính năng

- Tiêu đề, chữ đậm/nghiêng/gạch bỏ, mã nội dòng, liên kết
- Danh sách lồng nhau, checklist, bảng, trích dẫn, cảnh báo kiểu GitHub, chú thích
- Khối mã có tô màu cú pháp, cuộn ngang và nút sao chép
- Ảnh trên máy (PNG, JPEG, GIF, WebP, SVG…)
- Mục lục bên trái, tô đậm mục đang đọc
- Liên kết `#mục`, liên kết sang file Markdown khác và nút quay lại
- Tự tải lại khi file thay đổi, giữ vị trí đang đọc
- Giao diện sáng/tối theo hệ thống, thu phóng chữ
- Mở file bằng `⌘O`, kéo thả, tham số dòng lệnh hoặc từ Finder

## Phím tắt

Trên Windows và Linux, dùng `Ctrl` thay cho `⌘`.

| Phím | Chức năng |
|------|-----------|
| `⌘O` | Mở file |
| `⌘R` | Tải lại |
| `⌘[` | Quay lại |
| `⌘B` | Ẩn/hiện mục lục |
| `⌘⇧L` | Đổi giao diện sáng/tối |
| `⌘=` `⌘-` `⌘0` | Phóng to, thu nhỏ, cỡ mặc định |
| `↑` `↓` | Cuộn |
| `Space` `⇧Space` `PageDown` `PageUp` | Cuộn theo trang |
| `Home` `End` `⌘↑` `⌘↓` | Về đầu, xuống cuối |
| `⌘W` `⌘Q` | Thoát |

## Cấu trúc

| File | Vai trò |
|------|---------|
| `src/main.rs` | Khởi động app, menu, phím tắt |
| `src/viewer.rs` | Cửa sổ chính, mở file, theo dõi thay đổi, điều hướng |
| `src/render.rs` | Dựng từng block thành element GPUI |
| `src/markdown.rs` | Phân tích Markdown (dùng `pulldown-cmark`) |
| `src/highlight.rs` | Tô màu cú pháp (dùng `syntect`) |
| `src/links.rs` | Phân loại liên kết và đường dẫn ảnh |
| `src/theme.rs` | Màu sáng/tối |
| `src/memory.rs` | Giảm bộ đệm hình trên macOS |
| `src/ui_tests.rs` | Test giao diện chạy headless |

```bash
cargo test
```

## Bộ nhớ

Bản release mở `samples/demo.md` ở cửa sổ mặc định trên màn hình Retina dùng
khoảng 60 MB (đo bằng lệnh `footprint`; trước khi tối ưu là khoảng 88 MB):

- Syntect dùng regex Oniguruma thay cho `fancy-regex`.
- Cửa sổ dùng 2 bộ đệm hình thay vì 3 (`src/memory.rs`).
- Ảnh được giải phóng khi chuyển sang tài liệu khác.

Khoảng 26 MB là bộ đệm hình, tăng theo kích thước cửa sổ.

## Giới hạn hiện tại

- Chưa bôi đen để sao chép chữ (chỉ có nút sao chép cho khối mã).
- Chưa có tìm kiếm trong tài liệu.
- Ảnh trên web không được tải; bấm vào để mở bằng trình duyệt.
- HTML thô chỉ giữ lại chữ và ảnh. Công thức toán không được dựng.
- URL viết trần (không có `<…>` hay `[…](…)`) không thành liên kết.
- Chưa tô màu TOML, Swift, Kotlin, Dockerfile. TypeScript dùng bộ tô màu JavaScript.
- Ảnh đã tải được lưu đệm: sửa file ảnh thì bấm `⌘R` để đọc lại.
- Ảnh lớn được giữ nguyên độ phân giải trong RAM khi tài liệu đang mở.
- Chỉ một cửa sổ.
- Windows và Linux không có thanh menu; dùng thanh công cụ và phím tắt.
- Windows: không mở ảnh và liên kết trỏ tới ổ mạng (`\\máy\thư-mục`), xem mục Bảo mật.
- Linux: trên GNOME Wayland cửa sổ có thể không có thanh tiêu đề; đóng bằng `Ctrl+Q`.

## Bảo mật

Liên kết chỉ mở ra ngoài với `http`, `https` và `mailto`. Liên kết tới file trên
máy chỉ được mở nếu là file Markdown, và mở ngay trong app.

Trên Windows, đường dẫn mạng trong tài liệu bị chặn: chỉ cần hiện một ảnh ở đó là Windows
tự đăng nhập vào máy lạ và làm lộ mã băm mật khẩu.

## Phát hành

Mỗi lần push, GitHub Actions test và đóng gói cho cả ba hệ điều hành; tải thử ở mục
Artifacts của lần chạy. Để phát hành: nâng `version` trong `Cargo.toml`, chạy
`cargo check` để cập nhật `Cargo.lock`, commit, rồi gắn tag trùng phiên bản:

```bash
git tag v0.1.0
git push origin v0.1.0
```

## Giấy phép

Copyright (C) 2026 maisonhai3

Phần mềm tự do theo [GNU GPL phiên bản 3](LICENSE) hoặc mới hơn. Bạn được dùng, sửa,
chia sẻ và làm sản phẩm riêng từ code này. Nếu phát hành bản của mình, bạn phải công khai
mã nguồn của bản đó và giữ nguyên giấy phép GPL. Phần mềm không kèm bảo hành nào.
