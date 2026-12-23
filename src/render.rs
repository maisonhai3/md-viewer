//! Dựng các block Markdown thành element của GPUI.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, ClipboardItem, CursorStyle, ElementId, Entity, Font, FontStyle, FontWeight,
    Hsla, InteractiveText, Pixels, Resource, RetainAllImageCache, SharedString, StrikethroughStyle,
    StyledText, TextRun, UnderlineStyle, WeakEntity, Window, div, font, img, prelude::*, px,
    relative,
};
use pulldown_cmark::{Alignment, BlockQuoteKind};

use crate::highlight::TokenKind;
use crate::links::{self, Target};
use crate::markdown::{Block, Image, Inline, ListItem};
use crate::theme::Theme;
use crate::viewer::Viewer;

/// Phông chữ giao diện và nội dung. Trên Linux, GPUI làm mất chữ đậm và nghiêng
/// khi phải tự thay phông, nên chọn sẵn phông có trên máy. Phông có file đậm riêng
/// được ưu tiên vì GPUI chưa lấy được nét đậm từ phông biến thiên.
const UI_FONTS: &[&str] = if cfg!(any(target_os = "macos", target_os = "windows")) {
    &[".SystemUIFont"]
} else {
    &[
        "Noto Sans",
        "DejaVu Sans",
        "Liberation Sans",
        "Ubuntu",
        "Adwaita Sans",
        "Cantarell",
    ]
};
/// Phông chữ mã theo thứ tự ưu tiên; dùng phông đầu tiên có trên máy.
/// GPUI thay phông thiếu bằng phông có độ rộng thay đổi nên phải tự chọn.
const MONO_FONTS: &[&str] = if cfg!(target_os = "macos") {
    &["Menlo"]
} else if cfg!(target_os = "windows") {
    &["Consolas"]
} else {
    &[
        "DejaVu Sans Mono",
        "Noto Sans Mono",
        "Liberation Mono",
        "Ubuntu Mono",
        "Adwaita Mono",
        "Source Code Pro",
        "FreeMono",
    ]
};
/// Cỡ chữ thân bài ở mức thu phóng 100%.
const BASE_SIZE: f32 = 15.0;

/// Phông đã chọn cho máy đang chạy.
#[derive(Clone)]
pub struct Fonts {
    pub ui: SharedString,
    pub mono: SharedString,
}

impl Fonts {
    pub fn detect(cx: &App) -> Self {
        // Không dùng `all_font_names`: danh sách đó có cả phông dự phòng của GPUI
        // dù máy chưa cài. Phông thiếu sẽ được thay bằng phông mang tên khác.
        let text_system = cx.text_system();
        let installed = |name: &str| {
            let id = text_system.resolve_font(&font(name.to_string()));
            text_system
                .get_font_for_id(id)
                .is_some_and(|found| found.family == name)
        };
        Self {
            ui: pick_font(UI_FONTS, installed).into(),
            mono: pick_font(MONO_FONTS, installed).into(),
        }
    }
}

/// Phông đầu tiên có trên máy. Chỉ có một lựa chọn thì khỏi phải kiểm tra.
fn pick_font(wanted: &[&'static str], installed: impl Fn(&str) -> bool) -> &'static str {
    match wanted {
        [only] => only,
        _ => wanted
            .iter()
            .find(|name| installed(name))
            .unwrap_or(&wanted[0]),
    }
}

pub struct RenderContext {
    pub fonts: Fonts,
    pub theme: Theme,
    pub zoom: f32,
    /// Bề rộng tối đa của cột nội dung.
    pub content_width: Pixels,
    pub base_dir: PathBuf,
    pub viewer: WeakEntity<Viewer>,
    /// Ảnh của tài liệu đang mở.
    pub images: Entity<RetainAllImageCache>,
    /// Khối mã vừa được sao chép, để đổi nhãn nút.
    pub copied: Option<SharedString>,
}

impl RenderContext {
    fn size(&self, value: f32) -> Pixels {
        px(value * self.zoom)
    }
}

/// Sinh id ổn định cho các element trong một block cấp cao nhất.
struct Ids {
    block: usize,
    next: usize,
}

impl Ids {
    fn next(&mut self) -> SharedString {
        self.next += 1;
        format!("md-{}-{}", self.block, self.next).into()
    }
}

#[derive(Clone, Copy)]
struct TextBase {
    color: Hsla,
    weight: FontWeight,
}

pub fn render_block(
    block: &Block,
    block_ix: usize,
    context: &RenderContext,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let mut renderer = Renderer {
        context,
        ids: Ids {
            block: block_ix,
            next: 0,
        },
        window,
        cx,
    };
    let base = TextBase {
        color: context.theme.text,
        weight: FontWeight::NORMAL,
    };
    renderer.block(block, base, 0)
}

struct Renderer<'a> {
    context: &'a RenderContext,
    ids: Ids,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl Renderer<'_> {
    fn blocks(&mut self, blocks: &[Block], base: TextBase, depth: usize) -> Vec<AnyElement> {
        blocks.iter().map(|b| self.block(b, base, depth)).collect()
    }

    fn block(&mut self, block: &Block, base: TextBase, depth: usize) -> AnyElement {
        let context = self.context;
        let theme = context.theme;
        match block {
            Block::Paragraph(inline) => div()
                .w_full()
                .child(self.text(inline, base))
                .into_any_element(),
            Block::Heading { level, content } => {
                let scale = match level {
                    1 => 2.0,
                    2 => 1.5,
                    3 => 1.25,
                    4 => 1.1,
                    5 => 1.0,
                    _ => 0.9,
                };
                let color = if *level == 6 { theme.muted } else { base.color };
                div()
                    .w_full()
                    .pt(context.size(8.0))
                    .text_size(context.size(BASE_SIZE * scale))
                    .line_height(relative(1.3))
                    .when(*level <= 2, |this| {
                        this.pb(context.size(6.0))
                            .border_b_1()
                            .border_color(theme.border)
                    })
                    .child(self.text(
                        content,
                        TextBase {
                            color,
                            weight: FontWeight::BOLD,
                        },
                    ))
                    .into_any_element()
            }
            Block::Code {
                language,
                code,
                highlights,
            } => self.code(language, code, highlights),
            Block::Quote { kind, blocks } => {
                let (accent, label) = match kind {
                    Some(BlockQuoteKind::Note) => (theme.link, Some("Ghi chú")),
                    Some(BlockQuoteKind::Tip) => (theme.token(TokenKind::Tag), Some("Mẹo")),
                    Some(BlockQuoteKind::Important) => {
                        (theme.token(TokenKind::Function), Some("Quan trọng"))
                    }
                    Some(BlockQuoteKind::Warning) => {
                        (theme.token(TokenKind::Type), Some("Cảnh báo"))
                    }
                    Some(BlockQuoteKind::Caution) => (theme.error, Some("Thận trọng")),
                    None => (theme.border, None),
                };
                let inner = TextBase {
                    color: if label.is_some() {
                        base.color
                    } else {
                        theme.muted
                    },
                    ..base
                };
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(context.size(10.0))
                    .pl(context.size(14.0))
                    .py(context.size(2.0))
                    .border_l_4()
                    .border_color(accent)
                    .when_some(label, |this, label| {
                        this.child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .text_color(accent)
                                .child(label),
                        )
                    })
                    .children(self.blocks(blocks, inner, depth))
                    .into_any_element()
            }
            Block::List { start, items } => self.list(*start, items, base, depth),
            Block::Table { alignments, rows } => self.table(alignments, rows, base),
            Block::Images(images) => {
                let elements: Vec<_> = images.iter().map(|i| self.image(i)).collect();
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(context.size(8.0))
                    .children(elements)
                    .into_any_element()
            }
            Block::Footnote { label, blocks } => div()
                .w_full()
                .flex()
                .gap(context.size(8.0))
                .text_size(context.size(BASE_SIZE * 0.87))
                .child(
                    div()
                        .flex_none()
                        .text_color(theme.muted)
                        .child(format!("[{label}]")),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(context.size(6.0))
                        .children(self.blocks(blocks, base, depth)),
                )
                .into_any_element(),
            Block::FrontMatter(text) => div()
                .w_full()
                .p(context.size(12.0))
                .rounded_md()
                .border_1()
                .border_color(theme.border)
                .font_family(self.context.fonts.mono.clone())
                .text_size(context.size(BASE_SIZE * 0.82))
                .text_color(theme.muted)
                .child(SharedString::from(text.clone()))
                .into_any_element(),
            Block::Rule => div()
                .w_full()
                .my(context.size(8.0))
                .h(px(2.0))
                .bg(theme.border)
                .into_any_element(),
        }
    }

    fn text(&mut self, inline: &Inline, base: TextBase) -> AnyElement {
        let theme = self.context.theme;
        let runs = inline
            .runs
            .iter()
            .map(|&(len, style)| {
                let mut run_font: Font = if style.code {
                    font(self.context.fonts.mono.clone())
                } else {
                    font(self.context.fonts.ui.clone())
                };
                run_font.weight = if style.bold {
                    FontWeight::BOLD
                } else {
                    base.weight
                };
                if style.italic {
                    run_font.style = FontStyle::Italic;
                }
                let color = if style.link { theme.link } else { base.color };
                TextRun {
                    len,
                    font: run_font,
                    color,
                    background_color: style.code.then_some(theme.inline_code),
                    underline: style.link.then_some(UnderlineStyle {
                        thickness: px(1.0),
                        color: Some(color),
                        wavy: false,
                    }),
                    strikethrough: style.strike.then_some(StrikethroughStyle {
                        thickness: px(1.0),
                        color: Some(color),
                    }),
                }
            })
            .collect();
        let styled = StyledText::new(inline.text.clone()).with_runs(runs);
        if inline.links.is_empty() {
            return styled.into_any_element();
        }

        let ranges = inline.links.iter().map(|l| l.range.clone()).collect();
        let urls: Vec<String> = inline.links.iter().map(|l| l.url.clone()).collect();
        let viewer = self.context.viewer.clone();
        InteractiveText::new(ElementId::Name(self.ids.next()), styled)
            .on_click(ranges, move |ix, _, cx| {
                if let Some(url) = urls.get(ix) {
                    viewer
                        .update(cx, |viewer, cx| viewer.open_link(url, cx))
                        .ok();
                }
            })
            .into_any_element()
    }

    fn code(
        &mut self,
        language: &str,
        code: &str,
        highlights: &[(std::ops::Range<usize>, TokenKind)],
    ) -> AnyElement {
        let context = self.context;
        let theme = context.theme;
        let run = |len, color| TextRun {
            len,
            font: font(context.fonts.mono.clone()),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let mut runs = Vec::with_capacity(highlights.len() * 2 + 1);
        let mut end = 0;
        for (range, kind) in highlights {
            if range.start > end {
                runs.push(run(range.start - end, theme.text));
            }
            runs.push(run(range.len(), theme.token(*kind)));
            end = range.end;
        }
        if code.len() > end {
            runs.push(run(code.len() - end, theme.text));
        }

        let id = self.ids.next();
        let copied = context.copied.as_ref() == Some(&id);
        let viewer = context.viewer.clone();
        let copy_text = code.to_string();
        let copy_id = id.clone();
        let copy_button = div()
            .id(ElementId::Name(format!("{id}-copy").into()))
            .px_2()
            .rounded_sm()
            .cursor(CursorStyle::PointingHand)
            .hover(|style| style.bg(theme.hover))
            .child(if copied {
                "Đã chép ✓"
            } else {
                "Sao chép"
            })
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                viewer
                    .update(cx, |viewer, cx| viewer.mark_copied(copy_id.clone(), cx))
                    .ok();
            });

        let mut body = div()
            .id(ElementId::Name(id))
            .w_full()
            .flex()
            .overflow_x_scroll()
            .p(context.size(12.0))
            .whitespace_nowrap()
            .child(
                div()
                    .flex_none()
                    .child(StyledText::new(code.to_string()).with_runs(runs)),
            );
        // Cuộn dọc vẫn dành cho tài liệu khi con trỏ nằm trên khối mã.
        body.style().restrict_scroll_to_axis = Some(true);

        div()
            .w_full()
            .rounded_md()
            .bg(theme.surface)
            .border_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .px(context.size(12.0))
                    .py(context.size(3.0))
                    .border_b_1()
                    .border_color(theme.border)
                    .text_size(context.size(BASE_SIZE * 0.75))
                    .text_color(theme.muted)
                    .child(SharedString::from(language.to_string()))
                    .child(copy_button),
            )
            .child(
                body.text_size(context.size(BASE_SIZE * 0.87))
                    .line_height(relative(1.5)),
            )
            .into_any_element()
    }

    fn list(
        &mut self,
        start: Option<u64>,
        items: &[ListItem],
        base: TextBase,
        depth: usize,
    ) -> AnyElement {
        let context = self.context;
        let theme = context.theme;
        // Cột dấu đầu dòng rộng thêm khi số thứ tự có nhiều chữ số.
        let digits = start.map_or(0, |s| (s + items.len() as u64).to_string().len());
        let marker_width = context.size(18.0 + 9.0 * digits.saturating_sub(1) as f32);

        let rows: Vec<_> = items
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let marker = match (item.task, start) {
                    (Some(checked), _) => div()
                        .mt(context.size(5.0))
                        .size(context.size(14.0))
                        .rounded_sm()
                        .border_1()
                        .border_color(if checked { theme.link } else { theme.muted })
                        .when(checked, |this| this.bg(theme.link))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(context.size(10.0))
                        .line_height(relative(1.0))
                        .text_color(theme.background)
                        .when(checked, |this| this.child("✓"))
                        .into_any_element(),
                    (None, Some(start)) => div()
                        .text_color(theme.muted)
                        .child(format!("{}.", start + ix as u64))
                        .into_any_element(),
                    (None, None) => div()
                        .text_color(theme.muted)
                        .child(["•", "◦", "▪"][depth % 3])
                        .into_any_element(),
                };
                div()
                    .w_full()
                    .flex()
                    .items_start()
                    .gap(context.size(8.0))
                    .child(
                        div()
                            .flex_none()
                            .w(marker_width)
                            .flex()
                            .justify_end()
                            .child(marker),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(context.size(6.0))
                            .children(self.blocks(&item.blocks, base, depth + 1)),
                    )
            })
            .collect();

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(context.size(4.0))
            .children(rows)
            .into_any_element()
    }

    fn table(
        &mut self,
        alignments: &[Alignment],
        rows: &[Vec<Inline>],
        base: TextBase,
    ) -> AnyElement {
        let context = self.context;
        let theme = context.theme;
        // Chia bề rộng cột theo độ dài nội dung, có chặn trên và dưới.
        let weights: Vec<f32> = (0..alignments.len())
            .map(|column| {
                rows.iter()
                    .filter_map(|row| row.get(column))
                    .map(|cell| cell.text.chars().count())
                    .max()
                    .unwrap_or(0)
                    .clamp(6, 50) as f32
            })
            .collect();
        let total: f32 = weights.iter().sum();

        let rows: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(row_ix, row)| {
                let cells: Vec<_> = row
                    .iter()
                    .zip(&weights)
                    .zip(alignments)
                    .enumerate()
                    .map(|(column, ((cell, weight), alignment))| {
                        let weight_base = TextBase {
                            weight: if row_ix == 0 {
                                FontWeight::BOLD
                            } else {
                                base.weight
                            },
                            ..base
                        };
                        div()
                            .w(relative(weight / total))
                            .min_w_0()
                            .px(context.size(10.0))
                            .py(context.size(5.0))
                            .border_color(theme.border)
                            .when(column > 0, |this| this.border_l_1())
                            .map(|this| match alignment {
                                Alignment::Center => this.text_center(),
                                Alignment::Right => this.text_right(),
                                Alignment::Left | Alignment::None => this,
                            })
                            .child(self.text(cell, weight_base))
                    })
                    .collect();
                div()
                    .w_full()
                    .flex()
                    .border_color(theme.border)
                    .when(row_ix > 0, |this| this.border_t_1())
                    .when(row_ix % 2 == 0, |this| this.bg(theme.surface))
                    .children(cells)
            })
            .collect();

        // Bảng nhiều cột giữ bề rộng tối thiểu và cuộn ngang.
        let min_width = context.size(80.0 * alignments.len() as f32);
        let mut scroller = div()
            .id(ElementId::Name(self.ids.next()))
            .w_full()
            .overflow_x_scroll()
            .child(
                div()
                    .w_full()
                    .min_w(min_width)
                    .border_1()
                    .border_color(theme.border)
                    .children(rows),
            );
        scroller.style().restrict_scroll_to_axis = Some(true);
        scroller.into_any_element()
    }

    fn image(&mut self, image: &Image) -> AnyElement {
        let context = self.context;
        let alt = if image.alt.is_empty() {
            image.url.as_str()
        } else {
            image.alt.as_str()
        };

        let element = match links::resolve(&image.url, &context.base_dir) {
            Target::File(path, _) => {
                let svg = path.extension().is_some_and(|e| e == "svg");
                let resource = Resource::Path(path.into());
                let loaded = context.images.update(self.cx, |images, cx| {
                    images.load(&resource, self.window, cx)
                });
                match loaded {
                    Some(Ok(data)) => {
                        let size = data.size(0);
                        // SVG được raster ở gấp đôi kích thước để nét hơn.
                        let scale = if svg { 2.0 } else { 1.0 };
                        let width = i32::from(size.width) as f32 / scale;
                        let height = i32::from(size.height) as f32 / scale;
                        let shown = width.min(f32::from(context.content_width));
                        img(data)
                            .w(px(shown))
                            .h(px(height * shown / width.max(1.0)))
                            .max_w_full()
                            .into_any_element()
                    }
                    Some(Err(_)) => self.placeholder(format!("Không tải được ảnh: {alt}")),
                    None => self.placeholder(format!("Đang tải ảnh: {alt}")),
                }
            }
            Target::Web(_) => self.placeholder(format!("Ảnh trên web: {alt} ↗")),
            Target::Anchor(_) | Target::Unsupported => {
                self.placeholder(format!("Ảnh không được hỗ trợ: {}", image.alt))
            }
        };

        // Ảnh web không có liên kết thì bấm vào sẽ mở chính ảnh đó.
        let link = image.link.clone().or_else(|| {
            matches!(
                links::resolve(&image.url, &context.base_dir),
                Target::Web(_)
            )
            .then(|| image.url.clone())
        });
        let Some(link) = link else {
            return element;
        };
        let viewer = context.viewer.clone();
        div()
            .id(ElementId::Name(self.ids.next()))
            .max_w_full()
            .cursor(CursorStyle::PointingHand)
            .child(element)
            .on_click(move |_, _, cx| {
                viewer
                    .update(cx, |viewer, cx| viewer.open_link(&link, cx))
                    .ok();
            })
            .into_any_element()
    }

    fn placeholder(&self, label: String) -> AnyElement {
        let theme = self.context.theme;
        div()
            .max_w_full()
            .px(self.context.size(10.0))
            .py(self.context.size(4.0))
            .rounded_md()
            .border_1()
            .border_dashed()
            .border_color(theme.border)
            .text_color(theme.muted)
            .text_size(self.context.size(BASE_SIZE * 0.85))
            .child(label)
            .into_any_element()
    }
}

/// Style chữ chung cho một block cấp cao nhất.
pub fn body_text<E: Styled>(element: E, zoom: f32) -> E {
    element
        .text_size(px(BASE_SIZE * zoom))
        .line_height(relative(1.6))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_first_installed_font() {
        assert_eq!(pick_font(&["A", "B", "C"], |name| name != "A"), "B");
        assert_eq!(pick_font(&["A", "B"], |_| false), "A");
    }
}
