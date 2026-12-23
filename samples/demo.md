# Markdown Viewer

Tài liệu mẫu để thử mọi thành phần. Chữ **đậm**, *nghiêng*, ***cả hai***,
~~gạch bỏ~~, `mã nội dòng` và [liên kết web](https://www.gpui.rs).

Đi tới [bảng](#bảng), mở [trang thứ hai](other.md) hoặc xem chú thích[^1].

## Danh sách

- Mục thứ nhất
- Mục thứ hai với một dòng đủ dài để kiểm tra việc xuống dòng tự động khi cửa sổ hẹp lại, chữ phải thẳng hàng với phần đầu của mục.
  - Mục con
    - Mục cháu

1. Bước một
2. Bước hai

- [x] Đã xong
- [ ] Chưa làm

## Mã nguồn

```rust
// Chú thích tiếng Việt
fn main() {
    let tong: u32 = (1..=10).sum();
    println!("Tổng = {tong}");
    let dong_rat_dai = "một dòng rất dài để kiểm tra cuộn ngang trong khối mã, không được tự xuống dòng ở đây nhé";
}
```

```python
def chao(ten: str) -> str:
    return f"Xin chào {ten}"  # trả về lời chào
```

## Bảng

| Phím tắt | Chức năng | Ghi chú |
|:---------|:---------:|--------:|
| `⌘O` | Mở file | Hoặc kéo thả vào cửa sổ |
| `⌘R` | Tải lại | App cũng tự tải lại khi file thay đổi |
| `⌘B` | Ẩn/hiện mục lục | |

## Trích dẫn

> Một đoạn trích dẫn thường.
>
> > Trích dẫn lồng nhau.

> [!NOTE]
> Đây là ghi chú kiểu GitHub.

> [!WARNING]
> Đây là cảnh báo.

## Hình ảnh

![Logo mẫu](logo.svg)

![Ảnh không tồn tại](khong-co.png)

---

## Kết thúc

Hết tài liệu.

[^1]: Đây là nội dung chú thích.
