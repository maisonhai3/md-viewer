//! Test giao diện chạy headless trên nền tảng giả lập của GPUI.

use gpui::{Entity, Resource, TestAppContext, VisualTestContext};

use super::*;

/// Thư mục tạm chứa bản sao tài liệu mẫu, tự xoá khi test xong.
struct Sandbox(PathBuf);

impl Sandbox {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("md-viewer-ui-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples");
        for file in ["demo.md", "other.md", "logo.svg"] {
            std::fs::copy(samples.join(file), dir.join(file)).unwrap();
        }
        Self(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn open_viewer(
    path: Option<PathBuf>,
    cx: &mut TestAppContext,
) -> (Entity<Viewer>, Inbox, &mut VisualTestContext) {
    let inbox = Inbox::default();
    let shared = inbox.clone();
    cx.update(|cx| cx.bind_keys(crate::key_bindings()));
    let (viewer, cx) = cx.add_window_view(|window, cx| Viewer::new(path, shared, window, cx));
    cx.update(|window, cx| window.focus(&viewer.focus_handle(cx)));
    cx.run_until_parked();
    (viewer, inbox, cx)
}

fn top_item(viewer: &Entity<Viewer>, cx: &mut VisualTestContext) -> usize {
    viewer.read_with(cx, |v, _| v.list.logical_scroll_top().item_ix)
}

/// Chờ qua một chu kỳ theo dõi file.
fn tick(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(WATCH_INTERVAL * 2);
    cx.run_until_parked();
}

#[gpui::test]
fn shows_empty_state_then_opens_from_system(cx: &mut TestAppContext) {
    let sandbox = Sandbox::new("inbox");
    let (viewer, inbox, cx) = open_viewer(None, cx);
    viewer.read_with(cx, |v, _| assert!(v.path.is_none()));

    let url = format!("file://{}", sandbox.file("other.md").display());
    inbox.lock().unwrap().push(url);
    tick(cx);
    viewer.read_with(cx, |v, _| {
        assert_eq!(v.path.as_deref(), Some(sandbox.file("other.md").as_path()));
        assert_eq!(v.title.as_ref(), "other.md");
    });
}

#[gpui::test]
fn renders_every_block_of_the_sample(cx: &mut TestAppContext) {
    let sandbox = Sandbox::new("render");
    let (viewer, _, cx) = open_viewer(Some(sandbox.file("demo.md")), cx);
    let count = viewer.read_with(cx, |v, _| {
        assert!(v.message.is_none(), "{:?}", v.message);
        assert!(v.list.viewport_bounds().size.height > px(0.));
        v.list.item_count()
    });
    assert!(count > 20);

    // Đưa từng block lên đầu màn hình để chắc chắn block nào cũng được dựng.
    for theme in 0..2 {
        for ix in 0..count {
            viewer.update(cx, |v, cx| {
                v.scroll_to_block(ix);
                cx.notify();
            });
            cx.run_until_parked();
        }
        if theme == 0 {
            cx.dispatch_action(ToggleTheme);
        }
    }
}

#[gpui::test]
fn keyboard_scrolls_zooms_and_toggles(cx: &mut TestAppContext) {
    let sandbox = Sandbox::new("keys");
    let (viewer, _, cx) = open_viewer(Some(sandbox.file("demo.md")), cx);

    cx.simulate_keystrokes("pagedown");
    assert!(top_item(&viewer, cx) > 0);
    cx.simulate_keystrokes("home");
    assert_eq!(top_item(&viewer, cx), 0);
    cx.simulate_keystrokes("end");
    assert!(top_item(&viewer, cx) > 0);
    // Cuối tài liệu: block cuối cùng chạm đúng đáy vùng nội dung.
    viewer.read_with(cx, |v, _| {
        let last = v.list.bounds_for_item(v.list.item_count() - 1).unwrap();
        let gap = v.list.viewport_bounds().bottom() - last.bottom();
        assert!(f32::from(gap).abs() < 1.0, "{gap:?}");
    });
    cx.simulate_keystrokes("pageup pageup up down space shift-space");

    let before = top_item(&viewer, cx);
    cx.simulate_keystrokes("secondary-= secondary-=");
    viewer.read_with(cx, |v, _| assert!((v.zoom - 1.2).abs() < 0.001));
    assert_eq!(top_item(&viewer, cx), before);
    cx.simulate_keystrokes("secondary-0 secondary--");
    viewer.read_with(cx, |v, _| assert!((v.zoom - 0.9).abs() < 0.001));

    cx.simulate_keystrokes("secondary-b");
    viewer.read_with(cx, |v, _| assert!(!v.show_toc));
}

#[gpui::test]
fn follows_links_and_goes_back(cx: &mut TestAppContext) {
    let sandbox = Sandbox::new("links");
    let (viewer, _, cx) = open_viewer(Some(sandbox.file("demo.md")), cx);

    viewer.update(cx, |v, cx| v.open_link("#danh-sách", cx));
    cx.run_until_parked();
    let anchor = viewer.read_with(cx, |v, _| v.document.anchors["danh-sách"]);
    assert_eq!(top_item(&viewer, cx), anchor);

    viewer.update(cx, |v, cx| v.open_link("other.md", cx));
    cx.run_until_parked();
    viewer.read_with(cx, |v, _| {
        assert_eq!(v.title.as_ref(), "other.md");
        assert_eq!(v.history.len(), 1);
    });

    cx.simulate_keystrokes("secondary-[");
    cx.run_until_parked();
    viewer.read_with(cx, |v, _| {
        assert_eq!(v.title.as_ref(), "demo.md");
        assert!(v.history.is_empty());
    });
    assert_eq!(top_item(&viewer, cx), anchor);

    // Liên kết hỏng hoặc không an toàn chỉ hiện thông báo, không đổi tài liệu.
    for url in ["logo.svg", "javascript:alert(1)", "#khong-co", "thieu.md"] {
        viewer.update(cx, |v, cx| v.open_link(url, cx));
        cx.run_until_parked();
        viewer.read_with(cx, |v, _| {
            assert!(v.message.is_some(), "{url}");
            assert_eq!(v.title.as_ref(), "demo.md");
            assert!(v.history.is_empty());
        });
    }
    assert!(cx.opened_url().is_none());

    viewer.update(cx, |v, cx| v.open_link("https://www.gpui.rs", cx));
    assert_eq!(cx.opened_url().as_deref(), Some("https://www.gpui.rs"));
}

#[gpui::test]
fn frees_images_when_switching_documents(cx: &mut TestAppContext) {
    let sandbox = Sandbox::new("images");
    let (viewer, _, cx) = open_viewer(Some(sandbox.file("demo.md")), cx);
    cx.dispatch_action(ScrollBottom);
    cx.run_until_parked();

    // Ảnh đã được dựng nên lấy thẳng từ cache.
    let resource = Resource::Path(sandbox.file("logo.svg").into());
    let image = cx.update(|window, cx| {
        let images = viewer.read(cx).images.clone();
        assert!(!images.read(cx).is_empty());
        images.update(cx, |images, cx| images.load(&resource, window, cx))
    });
    let image = std::sync::Arc::downgrade(&image.unwrap().unwrap());
    assert!(image.upgrade().is_some());

    viewer.update(cx, |v, cx| v.open_link("other.md", cx));
    cx.run_until_parked();
    assert!(image.upgrade().is_none());
}

#[gpui::test]
fn reloads_when_the_file_changes(cx: &mut TestAppContext) {
    let sandbox = Sandbox::new("watch");
    let path = sandbox.file("demo.md");
    let (viewer, _, cx) = open_viewer(Some(path.clone()), cx);

    viewer.update(cx, |v, cx| v.open_link("#bảng", cx));
    cx.run_until_parked();
    let top = top_item(&viewer, cx);
    let count = viewer.read_with(cx, |v, _| v.list.item_count());

    let mut source = std::fs::read_to_string(&path).unwrap();
    source.push_str("\nĐoạn mới thêm.\n");
    std::fs::write(&path, &source).unwrap();
    tick(cx);
    viewer.read_with(cx, |v, _| assert_eq!(v.list.item_count(), count + 1));
    assert_eq!(top_item(&viewer, cx), top);

    // Thêm block phía trên: vị trí đọc đi theo nội dung.
    std::fs::write(&path, format!("Mở đầu mới.\n\n{source}")).unwrap();
    tick(cx);
    assert_eq!(top_item(&viewer, cx), top + 1);

    // File bị xoá thì giữ nội dung đang xem.
    std::fs::remove_file(&path).unwrap();
    tick(cx);
    viewer.read_with(cx, |v, _| assert_eq!(v.list.item_count(), count + 2));
}
