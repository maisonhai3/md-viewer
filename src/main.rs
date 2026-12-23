// Bản release trên Windows không mở kèm cửa sổ dòng lệnh.
#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod highlight;
mod links;
mod markdown;
mod memory;
mod render;
mod theme;
mod viewer;

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    App, Application, Bounds, Focusable, KeyBinding, Menu, MenuItem, TitlebarOptions, WindowBounds,
    WindowOptions, actions, prelude::*, px, size,
};

use viewer::{Inbox, Viewer};

actions!(
    md_viewer,
    [
        Quit,
        OpenFile,
        Reload,
        GoBack,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ToggleToc,
        ToggleTheme,
        ScrollUp,
        ScrollDown,
        PageUp,
        PageDown,
        ScrollTop,
        ScrollBottom,
    ]
);

fn main() {
    // Tham số đầu tiên không phải cờ được coi là file cần mở.
    let path = std::env::args_os()
        .skip(1)
        .find(|arg| !arg.to_string_lossy().starts_with('-'))
        .map(PathBuf::from);

    // macOS gửi file được mở từ Finder dưới dạng URL `file://`.
    let inbox = Inbox::default();
    let application = Application::new();
    application.on_open_urls({
        let inbox = Arc::clone(&inbox);
        move |urls| {
            inbox
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .extend(urls);
        }
    });

    application.run(move |cx: &mut App| {
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys(key_bindings());
        cx.set_menus(menus());
        // Đây là app một cửa sổ: đóng cửa sổ thì thoát.
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1100.), px(760.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(480.), px(320.))),
            titlebar: Some(TitlebarOptions {
                title: Some("Markdown Viewer".into()),
                ..Default::default()
            }),
            // Trùng tên file .desktop để Linux gắn đúng cửa sổ với app.
            app_id: Some("md-viewer".into()),
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            memory::limit_drawables(window);
            let viewer = cx.new(|cx| Viewer::new(path, inbox, window, cx));
            window.focus(&viewer.focus_handle(cx));
            viewer
        });
        if let Err(error) = opened {
            eprintln!("Không mở được cửa sổ: {error}");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}

fn key_bindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("secondary-q", Quit, None),
        KeyBinding::new("secondary-w", Quit, None),
        KeyBinding::new("secondary-o", OpenFile, None),
        KeyBinding::new("secondary-r", Reload, None),
        KeyBinding::new("secondary-[", GoBack, None),
        KeyBinding::new("secondary-=", ZoomIn, None),
        KeyBinding::new("secondary-+", ZoomIn, None),
        KeyBinding::new("secondary--", ZoomOut, None),
        KeyBinding::new("secondary-0", ZoomReset, None),
        KeyBinding::new("secondary-b", ToggleToc, None),
        KeyBinding::new("secondary-shift-l", ToggleTheme, None),
        KeyBinding::new("up", ScrollUp, Some("Viewer")),
        KeyBinding::new("down", ScrollDown, Some("Viewer")),
        KeyBinding::new("pageup", PageUp, Some("Viewer")),
        KeyBinding::new("pagedown", PageDown, Some("Viewer")),
        KeyBinding::new("shift-space", PageUp, Some("Viewer")),
        KeyBinding::new("space", PageDown, Some("Viewer")),
        KeyBinding::new("home", ScrollTop, Some("Viewer")),
        KeyBinding::new("end", ScrollBottom, Some("Viewer")),
        KeyBinding::new("secondary-up", ScrollTop, Some("Viewer")),
        KeyBinding::new("secondary-down", ScrollBottom, Some("Viewer")),
    ]
}

fn menus() -> Vec<Menu> {
    vec![
        Menu {
            name: "Markdown Viewer".into(),
            items: vec![MenuItem::action("Thoát", Quit)],
        },
        Menu {
            name: "Tệp".into(),
            items: vec![
                MenuItem::action("Mở…", OpenFile),
                MenuItem::action("Tải lại", Reload),
                MenuItem::separator(),
                MenuItem::action("Quay lại", GoBack),
            ],
        },
        Menu {
            name: "Hiển thị".into(),
            items: vec![
                MenuItem::action("Mục lục", ToggleToc),
                MenuItem::action("Đổi giao diện sáng/tối", ToggleTheme),
                MenuItem::separator(),
                MenuItem::action("Phóng to", ZoomIn),
                MenuItem::action("Thu nhỏ", ZoomOut),
                MenuItem::action("Cỡ mặc định", ZoomReset),
            ],
        },
    ]
}
