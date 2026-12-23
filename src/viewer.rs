//! View chính: thanh công cụ, mục lục và nội dung tài liệu.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use gpui::{
    AnyElement, App, Context, CursorStyle, ElementId, Entity, ExternalPaths, FocusHandle,
    Focusable, FontWeight, ListAlignment, ListOffset, ListState, PathPromptOptions,
    RetainAllImageCache, SharedString, Subscription, Task, Window, WindowAppearance, div, list,
    prelude::*, px,
};

use crate::links::{self, Target};
use crate::markdown::{self, Block, Document};
use crate::render::{self, RenderContext, UI_FONT};
use crate::theme::Theme;
use crate::{
    GoBack, OpenFile, PageDown, PageUp, Reload, ScrollBottom, ScrollDown, ScrollTop, ScrollUp,
    ToggleTheme, ToggleToc, ZoomIn, ZoomOut, ZoomReset,
};

const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
const WATCH_INTERVAL: Duration = Duration::from_millis(600);
const SIDEBAR_WIDTH: f32 = 250.0;
const CONTENT_WIDTH: f32 = 860.0;
const CONTENT_PADDING: f32 = 28.0;
/// Phần được dựng thêm ngoài màn hình, để cuộn lên sau khi nhảy mục vẫn mượt.
const OVERDRAW: f32 = 1200.0;

/// Dấu hiệu nhận biết file đã thay đổi.
type Stamp = (SystemTime, u64);

/// URL hệ điều hành yêu cầu mở, chờ view lấy ra.
pub type Inbox = Arc<Mutex<Vec<String>>>;

/// Vị trí cần cuộn tới sau khi mở file.
enum Position {
    Top,
    Anchor(String),
    Offset(ListOffset),
}

pub struct Viewer {
    focus: FocusHandle,
    path: Option<PathBuf>,
    document: Rc<Document>,
    list: ListState,
    /// Ảnh đã giải mã. Thay cache mới thì ảnh cũ được giải phóng.
    images: Entity<RetainAllImageCache>,
    stamp: Option<Stamp>,
    /// Task đang đọc file; thay task mới sẽ huỷ task cũ.
    load: Option<Task<()>>,
    history: Vec<(PathBuf, ListOffset)>,
    message: Option<SharedString>,
    copied: Option<SharedString>,
    zoom: f32,
    show_toc: bool,
    /// `None` là theo giao diện của hệ thống.
    dark: Option<bool>,
    title: SharedString,
    mono_font: SharedString,
    inbox: Inbox,
    _watcher: Task<()>,
    _appearance: Subscription,
}

fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

fn read_document(path: &Path) -> Result<(Document, Stamp), String> {
    // Lấy dấu trước khi đọc: nếu file đổi giữa chừng, lần quét sau sẽ nạp lại.
    let metadata = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !metadata.is_file() {
        return Err("đây không phải là file".into());
    }
    if metadata.len() > MAX_FILE_BYTES {
        return Err("file lớn hơn 20 MB".into());
    }
    let modified = metadata.modified().map_err(|e| e.to_string())?;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if bytes.contains(&0) {
        return Err("đây không phải là file văn bản".into());
    }
    let source = String::from_utf8_lossy(&bytes);
    let source = source.strip_prefix('\u{feff}').unwrap_or(&source);
    Ok((markdown::parse(source), (modified, metadata.len())))
}

impl Viewer {
    pub fn new(
        path: Option<PathBuf>,
        inbox: Inbox,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let watcher = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WATCH_INTERVAL).await;
                if this
                    .update(cx, |this, cx| {
                        this.open_requested(cx);
                        this.check_for_changes(cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let appearance = cx.observe_window_appearance(window, |_, _, cx| cx.notify());

        let mut viewer = Self {
            focus: cx.focus_handle(),
            path: None,
            document: Rc::default(),
            images: RetainAllImageCache::new(cx),
            list: ListState::new(0, ListAlignment::Top, px(OVERDRAW)),
            stamp: None,
            load: None,
            history: Vec::new(),
            message: None,
            copied: None,
            zoom: 1.0,
            show_toc: true,
            dark: None,
            title: "Markdown Viewer".into(),
            mono_font: render::mono_font(cx),
            inbox,
            _watcher: watcher,
            _appearance: appearance,
        };
        if let Some(path) = path {
            viewer.open(path, Position::Top, None, cx);
        }
        viewer
    }

    /// Mở một file. `previous` được thêm vào lịch sử nếu mở thành công.
    fn open(
        &mut self,
        path: PathBuf,
        position: Position,
        previous: Option<(PathBuf, ListOffset)>,
        cx: &mut Context<Self>,
    ) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let read_path = path.clone();
        let read = cx
            .background_executor()
            .spawn(async move { read_document(&read_path) });
        self.load = Some(cx.spawn(async move |this, cx| {
            let result = read.await;
            this.update(cx, |this, cx| {
                this.load = None;
                match result {
                    Ok((document, stamp)) => {
                        this.history.extend(previous);
                        this.show(path, document, stamp, position, cx);
                    }
                    Err(error) => {
                        this.message =
                            Some(format!("Không mở được {}: {error}", path.display()).into());
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn show(
        &mut self,
        path: PathBuf,
        document: Document,
        stamp: Stamp,
        position: Position,
        cx: &mut Context<Self>,
    ) {
        self.list.reset(document.blocks.len());
        self.document = Rc::new(document);
        self.images = RetainAllImageCache::new(cx);
        cx.add_recent_document(&path);
        self.title = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
            .into();
        self.path = Some(path);
        self.stamp = Some(stamp);
        self.message = None;
        self.copied = None;
        match position {
            Position::Top => {}
            Position::Anchor(anchor) => self.scroll_to_anchor(&anchor),
            Position::Offset(offset) => self.list.scroll_to(offset),
        }
    }

    /// Mở file Markdown đầu tiên mà hệ điều hành vừa yêu cầu.
    fn open_requested(&mut self, cx: &mut Context<Self>) {
        let urls = std::mem::take(
            &mut *self
                .inbox
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        let path = urls
            .iter()
            .find_map(|url| match links::resolve(url, Path::new("/")) {
                Target::File(path, _) => Some(path),
                _ => None,
            });
        if let Some(path) = path {
            self.open_from_user(path, cx);
        }
    }

    fn check_for_changes(&mut self, cx: &mut Context<Self>) {
        if self.load.is_some() {
            return;
        }
        let Some(path) = &self.path else {
            return;
        };
        // File tạm biến mất (trình soạn thảo đang ghi) thì giữ nội dung cũ.
        let Some(current) = stamp(path) else {
            return;
        };
        if Some(current) != self.stamp {
            // Ghi nhận ngay để một file lỗi không bị đọc lại liên tục.
            self.stamp = Some(current);
            self.reload(cx);
        }
    }

    /// Đọc lại file hiện tại và giữ nguyên vị trí cuộn.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let read = cx
            .background_executor()
            .spawn(async move { read_document(&path) });
        self.load = Some(cx.spawn(async move |this, cx| {
            let result = read.await;
            this.update(cx, |this, cx| {
                this.load = None;
                match result {
                    Ok((document, stamp)) => {
                        this.replace_document(document);
                        this.stamp = Some(stamp);
                        this.message = None;
                    }
                    Err(error) => {
                        this.message = Some(format!("Không tải lại được: {error}").into());
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Chỉ làm mới các block đã đổi để người đọc không bị nhảy vị trí.
    fn replace_document(&mut self, document: Document) {
        let (start, old_end, new_end) = changed_range(&self.document.blocks, &document.blocks);
        let top = self.list.logical_scroll_top();
        self.list.splice(start..old_end, new_end - start);
        if (start..old_end).contains(&top.item_ix) && top.item_ix < new_end {
            self.list.scroll_to(top);
        }
        self.document = Rc::new(document);
    }

    pub fn open_link(&mut self, url: &str, cx: &mut Context<Self>) {
        let base_dir = self.base_dir();
        self.message = None;
        match links::resolve(url, &base_dir) {
            Target::Anchor(anchor) => self.scroll_to_anchor(&anchor),
            Target::Web(url) => cx.open_url(&url),
            Target::File(path, anchor) => {
                // Không mở file lạ bằng ứng dụng ngoài vì tài liệu có thể trỏ tới file thực thi.
                if !links::is_markdown(&path) {
                    self.message =
                        Some(format!("Chỉ mở được liên kết tới file Markdown: {url}").into());
                } else if self.path.as_deref() == Some(path.as_path()) {
                    if let Some(anchor) = anchor {
                        self.scroll_to_anchor(&anchor);
                    }
                } else {
                    let previous = self
                        .path
                        .clone()
                        .map(|current| (current, self.list.logical_scroll_top()));
                    let position = anchor.map_or(Position::Top, Position::Anchor);
                    self.open(path, position, previous, cx);
                }
            }
            Target::Unsupported => {
                self.message = Some(format!("Không hỗ trợ liên kết: {url}").into());
            }
        }
        cx.notify();
    }

    pub fn mark_copied(&mut self, id: SharedString, cx: &mut Context<Self>) {
        self.copied = Some(id.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1500))
                .await;
            this.update(cx, |this, cx| {
                if this.copied.as_ref() == Some(&id) {
                    this.copied = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn scroll_to_anchor(&mut self, anchor: &str) {
        let anchors = &self.document.anchors;
        if let Some(&item_ix) = anchors
            .get(anchor)
            .or_else(|| anchors.get(&anchor.to_lowercase()))
        {
            self.scroll_to_block(item_ix);
        } else if !anchor.is_empty() {
            self.message = Some(format!("Không tìm thấy mục #{anchor}").into());
        } else {
            self.scroll_to_block(0);
        }
    }

    fn scroll_to_block(&self, item_ix: usize) {
        self.list.scroll_to(ListOffset {
            item_ix,
            offset_in_item: px(0.),
        });
    }

    fn base_dir(&self) -> PathBuf {
        self.path
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .unwrap_or_default()
    }

    fn open_dialog(&mut self, _: &OpenFile, _: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Mở".into()),
        });
        cx.spawn(async move |this, cx| {
            // Người dùng bấm Huỷ thì không có gì để làm.
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                this.update(cx, |this, cx| this.open_from_user(path, cx))
                    .ok();
            }
        })
        .detach();
    }

    /// Mở file do người dùng chọn trực tiếp.
    fn open_from_user(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let previous = self
            .path
            .clone()
            .map(|current| (current, self.list.logical_scroll_top()));
        self.open(path, Position::Top, previous, cx);
    }

    fn go_back(&mut self, _: &GoBack, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((path, offset)) = self.history.pop() {
            self.open(path, Position::Offset(offset), None, cx);
            cx.notify();
        }
    }

    fn set_zoom(&mut self, zoom: f32, cx: &mut Context<Self>) {
        self.zoom = zoom.clamp(0.6, 2.4);
        // Chiều cao các block đã đổi nên phải đo lại.
        let top = self.list.logical_scroll_top();
        let count = self.list.item_count();
        self.list.splice(0..count, count);
        self.list.scroll_to(top);
        cx.notify();
    }

    fn scroll_by(&mut self, distance: f32, cx: &mut Context<Self>) {
        self.list.scroll_by(px(distance));
        cx.notify();
    }

    fn page_height(&self) -> f32 {
        f32::from(self.list.viewport_bounds().size.height) * 0.9
    }

    fn is_dark(&self, window: &Window) -> bool {
        self.dark.unwrap_or_else(|| {
            matches!(
                window.appearance(),
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            )
        })
    }

    fn button(
        &self,
        id: &'static str,
        label: &'static str,
        enabled: bool,
        theme: Theme,
        cx: &mut Context<Self>,
        on_click: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        div()
            .id(id)
            .flex_none()
            .px_2()
            .py_0p5()
            .rounded_md()
            .child(label)
            .map(|this| {
                if enabled {
                    this.cursor(CursorStyle::PointingHand)
                        .hover(|style| style.bg(theme.hover))
                        .on_click(
                            cx.listener(move |this, _, window, cx| on_click(this, window, cx)),
                        )
                } else {
                    this.text_color(theme.border)
                }
            })
            .into_any_element()
    }

    fn toolbar(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let location: SharedString = self
            .path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_default()
            .into();
        let zoom_label = format!("{}%", (self.zoom * 100.0).round());
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .child(
                self.button("toc", "☰ Mục lục", true, theme, cx, |this, w, cx| {
                    this.toggle_toc(&ToggleToc, w, cx)
                }),
            )
            .child(self.button(
                "back",
                "← Quay lại",
                !self.history.is_empty(),
                theme,
                cx,
                |this, w, cx| this.go_back(&GoBack, w, cx),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .truncate()
                    .text_color(theme.muted)
                    .child(location),
            )
            .child(self.button("open", "Mở…", true, theme, cx, |this, w, cx| {
                this.open_dialog(&OpenFile, w, cx)
            }))
            .child(
                self.button("zoom-out", "A−", true, theme, cx, |this, _, cx| {
                    this.set_zoom(this.zoom - 0.1, cx)
                }),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(44.0))
                    .flex()
                    .justify_center()
                    .text_color(theme.muted)
                    .child(zoom_label),
            )
            .child(
                self.button("zoom-in", "A+", true, theme, cx, |this, _, cx| {
                    this.set_zoom(this.zoom + 0.1, cx)
                }),
            )
            .child(self.button(
                "theme",
                if theme.dark { "☀ Sáng" } else { "☾ Tối" },
                true,
                theme,
                cx,
                |this, w, cx| this.toggle_theme(&ToggleTheme, w, cx),
            ))
    }

    fn sidebar(&self, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement {
        let headings = &self.document.headings;
        // Mục đang đọc là tiêu đề cuối cùng nằm ở hoặc trên đầu màn hình.
        let top = self.list.logical_scroll_top().item_ix;
        let active = headings.iter().rposition(|heading| heading.block_ix <= top);
        let top_level = headings.iter().map(|h| h.level).min().unwrap_or(1);

        let entries: Vec<_> = headings
            .iter()
            .enumerate()
            .map(|(ix, heading)| {
                let block_ix = heading.block_ix;
                let indent = f32::from(heading.level - top_level) * 12.0;
                div()
                    .id(ElementId::Integer(ix as u64))
                    .w_full()
                    .flex_none()
                    .pl(px(10.0 + indent))
                    .pr_2()
                    .py_1()
                    .rounded_md()
                    .cursor(CursorStyle::PointingHand)
                    .hover(|style| style.bg(theme.hover))
                    .when(Some(ix) == active, |this| {
                        this.bg(theme.selected).font_weight(FontWeight::BOLD)
                    })
                    .child(SharedString::from(heading.title.replace('\n', " ")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.scroll_to_block(block_ix);
                        cx.notify();
                    }))
            })
            .collect();

        div()
            .id("sidebar")
            .flex_none()
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p_2()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .when(entries.is_empty(), |this| {
                this.child(div().text_color(theme.muted).child("Không có tiêu đề"))
            })
            .children(entries)
    }

    fn content(
        &self,
        theme: Theme,
        sidebar: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        if self.path.is_none() {
            return self.empty_state(theme, cx);
        }
        if self.document.blocks.is_empty() {
            return centered(theme).child("File trống").into_any_element();
        }

        let sidebar_width = if sidebar { SIDEBAR_WIDTH } else { 0.0 };
        let available = f32::from(window.viewport_size().width) - sidebar_width;
        let content_width = (available - 2.0 * CONTENT_PADDING)
            .min(CONTENT_WIDTH * self.zoom)
            .max(100.0);
        let context = RenderContext {
            mono_font: self.mono_font.clone(),
            theme,
            zoom: self.zoom,
            content_width: px(content_width),
            base_dir: self.base_dir(),
            viewer: cx.weak_entity(),
            images: self.images.clone(),
            copied: self.copied.clone(),
        };
        let document = self.document.clone();
        list(self.list.clone(), move |ix, window, cx| {
            let Some(block) = document.blocks.get(ix) else {
                return div().into_any_element();
            };
            // Tiêu đề cần cách đoạn phía trên nhiều hơn.
            let is_heading = matches!(block, Block::Heading { .. });
            let column = render::body_text(div(), context.zoom)
                .w_full()
                .min_w_0()
                .max_w(context.content_width)
                .child(render::render_block(block, ix, &context, window, cx));
            div()
                .w_full()
                .flex()
                .justify_center()
                .px(px(CONTENT_PADDING))
                .pb(px(12.0 * context.zoom))
                .when(ix == 0, |this| this.pt(px(20.0)))
                .when(ix > 0 && is_heading, |this| this.pt(px(8.0 * context.zoom)))
                .when(ix + 1 == document.blocks.len(), |this| this.pb(px(60.0)))
                .child(column)
                .into_any_element()
        })
        .size_full()
        .into_any_element()
    }

    fn empty_state(&self, theme: Theme, cx: &Context<Self>) -> AnyElement {
        centered(theme)
            .child(
                div()
                    .text_size(px(20.0))
                    .text_color(theme.text)
                    .child("Kéo thả file Markdown vào đây"),
            )
            .child(
                div()
                    .id("empty-open")
                    .px_4()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(theme.border)
                    .text_color(theme.text)
                    .cursor(CursorStyle::PointingHand)
                    .hover(|style| style.bg(theme.hover))
                    .child(if cfg!(target_os = "macos") {
                        "Mở file…  ⌘O"
                    } else {
                        "Mở file…  Ctrl+O"
                    })
                    .on_click(
                        cx.listener(|this, _, window, cx| this.open_dialog(&OpenFile, window, cx)),
                    ),
            )
            .into_any_element()
    }

    fn toggle_toc(&mut self, _: &ToggleToc, _: &mut Window, cx: &mut Context<Self>) {
        self.show_toc = !self.show_toc;
        cx.notify();
    }

    fn toggle_theme(&mut self, _: &ToggleTheme, window: &mut Window, cx: &mut Context<Self>) {
        self.dark = Some(!self.is_dark(window));
        cx.notify();
    }
}

fn centered(theme: Theme) -> gpui::Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_3()
        .text_color(theme.muted)
}

/// Trả về `(đầu, cuối cũ, cuối mới)` của đoạn khác nhau giữa hai danh sách.
fn changed_range<T: PartialEq>(old: &[T], new: &[T]) -> (usize, usize, usize) {
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (prefix, old.len() - suffix, new.len() - suffix)
}

impl Focusable for Viewer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::new(self.is_dark(window));
        window.set_window_title(&self.title);
        // Ẩn mục lục khi chưa mở file hoặc cửa sổ quá hẹp.
        let sidebar =
            self.show_toc && self.path.is_some() && window.viewport_size().width > px(640.0);

        div()
            .key_context("Viewer")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::open_dialog))
            .on_action(cx.listener(Self::go_back))
            .on_action(cx.listener(Self::toggle_toc))
            .on_action(cx.listener(Self::toggle_theme))
            .on_action(cx.listener(|this, _: &Reload, _, cx| {
                // Tải lại thủ công thì đọc lại cả ảnh.
                this.images = RetainAllImageCache::new(cx);
                this.reload(cx);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.set_zoom(this.zoom + 0.1, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.set_zoom(this.zoom - 0.1, cx)))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| this.set_zoom(1.0, cx)))
            .on_action(cx.listener(|this, _: &ScrollUp, _, cx| this.scroll_by(-60.0, cx)))
            .on_action(cx.listener(|this, _: &ScrollDown, _, cx| this.scroll_by(60.0, cx)))
            .on_action(
                cx.listener(|this, _: &PageUp, _, cx| this.scroll_by(-this.page_height(), cx)),
            )
            .on_action(
                cx.listener(|this, _: &PageDown, _, cx| this.scroll_by(this.page_height(), cx)),
            )
            .on_action(cx.listener(|this, _: &ScrollTop, _, cx| {
                this.scroll_to_block(0);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ScrollBottom, _, cx| {
                this.scroll_to_block(this.list.item_count());
                cx.notify();
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first() {
                    this.open_from_user(path.clone(), cx);
                }
            }))
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(theme.selected))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.text)
            .font_family(UI_FONT)
            .text_size(px(13.0))
            .child(self.toolbar(theme, cx))
            .when_some(self.message.clone(), |this, message| {
                this.child(
                    div()
                        .id("message")
                        .flex_none()
                        .px_3()
                        .py_1()
                        .border_b_1()
                        .border_color(theme.border)
                        .text_color(theme.error)
                        .cursor(CursorStyle::PointingHand)
                        .child(format!("{message}  ✕"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.message = None;
                            cx.notify();
                        })),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .when(sidebar, |this| this.child(self.sidebar(theme, cx)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(self.content(theme, sidebar, window, cx)),
                    ),
            )
    }
}

#[cfg(test)]
#[path = "ui_tests.rs"]
mod ui_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changed_range_covers_only_differences() {
        assert_eq!(changed_range(&[1, 2, 3], &[1, 2, 3]), (3, 3, 3));
        assert_eq!(changed_range(&[1, 2, 3], &[1, 9, 3]), (1, 2, 2));
        assert_eq!(changed_range(&[1, 3], &[1, 2, 3]), (1, 1, 2));
        assert_eq!(changed_range(&[1, 1, 1], &[1, 1]), (2, 3, 2));
        assert_eq!(changed_range::<u8>(&[], &[1]), (0, 0, 1));
    }

    #[test]
    fn rejects_binary_and_directories() {
        assert!(read_document(Path::new(env!("CARGO_MANIFEST_DIR"))).is_err());
        let path = std::env::temp_dir().join(format!("md-viewer-test-{}", std::process::id()));
        std::fs::write(&path, [b'a', 0, b'b']).unwrap();
        assert!(read_document(&path).is_err());
        std::fs::write(&path, "\u{feff}# Tiêu đề").unwrap();
        let (document, _) = read_document(&path).unwrap();
        assert_eq!(document.headings[0].title, "Tiêu đề");
        std::fs::remove_file(&path).unwrap();
    }
}
