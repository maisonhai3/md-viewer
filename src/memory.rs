//! Tinh chỉnh giảm bộ nhớ trên macOS. Hệ điều hành khác thì không làm gì.

/// Giảm bộ đệm hình của cửa sổ từ 3 xuống 2. Trên màn hình Retina mỗi bộ đệm
/// của cửa sổ mặc định nặng khoảng 13 MB. GPUI không có tuỳ chọn này nên phải
/// chỉnh trực tiếp `CAMetalLayer`.
pub fn limit_drawables(window: &gpui::Window) {
    #[cfg(target_os = "macos")]
    {
        use objc2::runtime::AnyObject;
        use objc2::{msg_send, sel};
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};

        // `Window` có sẵn một phương thức trùng tên nên phải gọi qua trait.
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        let view = handle.ns_view.as_ptr().cast::<AnyObject>();
        // SAFETY: `ns_view` là NSView còn sống chừng nào `window` còn được
        // mượn, và hàm này chạy trên luồng chính.
        unsafe {
            let layer: *mut AnyObject = msg_send![view, layer];
            let Some(layer) = layer.as_ref() else {
                return;
            };
            let supported: bool =
                msg_send![layer, respondsToSelector: sel!(setMaximumDrawableCount:)];
            if supported {
                let _: () = msg_send![layer, setMaximumDrawableCount: 2usize];
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = window;
}
