# Markdown Viewer

App desktop xem file Markdown, viết bằng Rust và [GPUI](https://www.gpui.rs) 0.2.2.

## Chạy

Cần Rust (stable) và Xcode Command Line Tools. Không cần cài Xcode đầy đủ vì
shader của GPUI được biên dịch lúc chạy (feature `runtime_shaders`).

```bash
cargo run --release -- samples/demo.md
```

Đóng gói thành app macOS (`target/Markdown Viewer.app`):

```bash
scripts/bundle.sh
```

Sau đó có thể kéo app vào thư mục Applications, hoặc dùng **Open With** trong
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
- Chỉ một cửa sổ. Mới build và test trên macOS (Apple Silicon).

## Bảo mật

Liên kết chỉ mở ra ngoài với `http`, `https` và `mailto`. Liên kết tới file trên
máy chỉ được mở nếu là file Markdown, và mở ngay trong app.

## Giấy phép

Copyright (C) 2026 maisonhai3

Phần mềm tự do theo [GNU GPL phiên bản 3](LICENSE) hoặc mới hơn. Bạn được dùng, sửa,
chia sẻ và làm sản phẩm riêng từ code này. Nếu phát hành bản của mình, bạn phải công khai
mã nguồn của bản đó và giữ nguyên giấy phép GPL. Phần mềm không kèm bảo hành nào.
