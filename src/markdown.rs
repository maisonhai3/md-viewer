//! Phân tích Markdown thành cây block. Module này không phụ thuộc GPUI.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use pulldown_cmark::{
    Alignment, BlockQuoteKind, CodeBlockKind, Event, Options, Parser, Tag, TagEnd,
};

use crate::highlight::{self, TokenKind};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpanStyle {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub range: Range<usize>,
    pub url: String,
}

/// Một đoạn văn bản có định dạng. `runs` phủ liên tục toàn bộ `text`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Inline {
    pub text: String,
    pub runs: Vec<(usize, SpanStyle)>,
    pub links: Vec<Link>,
}

impl Inline {
    fn push(&mut self, text: &str, style: SpanStyle) {
        if text.is_empty() {
            return;
        }
        self.text.push_str(text);
        match self.runs.last_mut() {
            Some((len, last)) if *last == style => *len += text.len(),
            _ => self.runs.push((text.len(), style)),
        }
    }

    fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub url: String,
    pub alt: String,
    /// Liên kết bao quanh ảnh, ví dụ huy hiệu `[![..](..)](..)`.
    pub link: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    /// `Some(true/false)` nếu là mục checklist.
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Paragraph(Inline),
    Heading {
        level: u8,
        content: Inline,
    },
    Code {
        language: String,
        code: String,
        highlights: Vec<(Range<usize>, TokenKind)>,
    },
    Quote {
        kind: Option<BlockQuoteKind>,
        blocks: Vec<Block>,
    },
    List {
        start: Option<u64>,
        items: Vec<ListItem>,
    },
    Table {
        alignments: Vec<Alignment>,
        /// Hàng đầu tiên là tiêu đề.
        rows: Vec<Vec<Inline>>,
    },
    Images(Vec<Image>),
    Footnote {
        label: String,
        blocks: Vec<Block>,
    },
    FrontMatter(String),
    Rule,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Heading {
    pub level: u8,
    pub title: String,
    /// Chỉ số block cấp cao nhất chứa tiêu đề này.
    pub block_ix: usize,
}

#[derive(Debug, Default)]
pub struct Document {
    pub blocks: Vec<Block>,
    pub headings: Vec<Heading>,
    /// Neo (`#ten-muc`) tới chỉ số block cấp cao nhất.
    pub anchors: HashMap<String, usize>,
}

enum Container {
    Root(Vec<Block>),
    Quote(Option<BlockQuoteKind>, Vec<Block>),
    List(Option<u64>, Vec<ListItem>),
    Item(ListItem),
    Footnote(String, Vec<Block>),
}

struct Table {
    alignments: Vec<Alignment>,
    rows: Vec<Vec<Inline>>,
    row: Vec<Inline>,
}

struct Builder {
    stack: Vec<Container>,
    inline: Inline,
    bold: u32,
    italic: u32,
    strike: u32,
    /// Liên kết đang mở: (vị trí bắt đầu trong `inline`, url).
    link: Option<(usize, String)>,
    /// Ảnh đang mở: (url, alt).
    image: Option<(String, String)>,
    code: Option<(String, String)>,
    metadata: Option<String>,
    html: Option<String>,
    table: Option<Table>,
    heading: Option<u8>,
    heading_id: Option<String>,
    /// Ảnh kế tiếp có được gộp vào nhóm ảnh liền trước hay không.
    merge_images: bool,
    headings: Vec<Heading>,
    anchors: HashMap<String, usize>,
    used_slugs: HashSet<String>,
}

pub fn parse(source: &str) -> Document {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_HEADING_ATTRIBUTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_GFM;

    let mut builder = Builder {
        stack: vec![Container::Root(Vec::new())],
        inline: Inline::default(),
        bold: 0,
        italic: 0,
        strike: 0,
        link: None,
        image: None,
        code: None,
        metadata: None,
        html: None,
        table: None,
        heading: None,
        heading_id: None,
        merge_images: false,
        headings: Vec::new(),
        anchors: HashMap::new(),
        used_slugs: HashSet::new(),
    };

    for event in Parser::new_ext(source, options) {
        builder.event(event);
    }
    builder.finish()
}

impl Builder {
    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => {
                if let Some((_, code)) = &mut self.code {
                    code.push_str(&text);
                } else if let Some(metadata) = &mut self.metadata {
                    metadata.push_str(&text);
                } else {
                    self.text(&text, false);
                }
            }
            Event::Code(text) => self.text(&text, true),
            Event::InlineMath(text) | Event::DisplayMath(text) => self.text(&text, true),
            Event::Html(html) => match &mut self.html {
                Some(buffer) => buffer.push_str(&html),
                None => self.html_fragment(&html),
            },
            Event::InlineHtml(html) => self.inline_html(&html),
            Event::SoftBreak => self.text(" ", false),
            Event::HardBreak => self.text("\n", false),
            Event::Rule => {
                self.flush();
                self.push_block(Block::Rule);
            }
            Event::TaskListMarker(checked) => {
                if let Some(item) = self.stack.iter_mut().rev().find_map(|c| match c {
                    Container::Item(item) => Some(item),
                    _ => None,
                }) {
                    item.task = Some(checked);
                }
            }
            Event::FootnoteReference(label) => {
                let url = format!("#fn:{label}");
                let start = self.inline.text.len();
                let mut style = self.style(false);
                style.link = true;
                self.inline.push(&format!("[{label}]"), style);
                // Trong một liên kết khác thì giữ liên kết ngoài.
                if self.link.is_none() {
                    let range = start..self.inline.text.len();
                    self.inline.links.push(Link { range, url });
                }
            }
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => {
                self.flush();
                self.merge_images = false;
            }
            Tag::Heading { level, id, .. } => {
                self.flush();
                self.heading = Some(level as u8);
                self.heading_id = id.map(|id| id.to_string());
            }
            Tag::BlockQuote(kind) => {
                self.flush();
                self.stack.push(Container::Quote(kind, Vec::new()));
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                let language = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split([' ', ',', '{'])
                        .next()
                        .unwrap_or_default()
                        .to_string(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((language, String::new()));
            }
            Tag::HtmlBlock => {
                self.flush();
                self.html = Some(String::new());
            }
            Tag::List(start) => {
                self.flush();
                self.stack.push(Container::List(start, Vec::new()));
            }
            Tag::Item => self.stack.push(Container::Item(ListItem {
                task: None,
                blocks: Vec::new(),
            })),
            Tag::FootnoteDefinition(label) => {
                self.flush();
                let block_ix = self.root_len();
                self.anchors
                    .entry(format!("fn:{label}"))
                    .or_insert(block_ix);
                self.stack
                    .push(Container::Footnote(label.to_string(), Vec::new()));
            }
            Tag::Table(alignments) => {
                self.flush();
                self.table = Some(Table {
                    alignments,
                    rows: Vec::new(),
                    row: Vec::new(),
                });
            }
            Tag::TableHead | Tag::TableRow | Tag::TableCell => {}
            Tag::Emphasis => self.italic += 1,
            Tag::Strong => self.bold += 1,
            Tag::Strikethrough => self.strike += 1,
            Tag::Link { dest_url, .. } => {
                self.link = Some((self.inline.text.len(), dest_url.to_string()));
            }
            Tag::Image { dest_url, .. } => {
                self.image = Some((dest_url.to_string(), String::new()));
            }
            Tag::MetadataBlock(_) => self.metadata = Some(String::new()),
            Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::Superscript
            | Tag::Subscript => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => {
                self.flush();
                self.merge_images = false;
            }
            TagEnd::Heading(_) => self.end_heading(),
            TagEnd::BlockQuote(_) => {
                self.flush();
                if let Some(Container::Quote(kind, blocks)) = self.stack.pop() {
                    self.push_block(Block::Quote { kind, blocks });
                }
            }
            TagEnd::CodeBlock => {
                if let Some((language, code)) = self.code.take() {
                    let code = code
                        .strip_suffix('\n')
                        .unwrap_or(&code)
                        .replace('\t', "    ");
                    let highlights = highlight::highlight(&language, &code);
                    self.push_block(Block::Code {
                        language,
                        code,
                        highlights,
                    });
                }
            }
            TagEnd::HtmlBlock => {
                if let Some(html) = self.html.take() {
                    self.html_fragment(&html);
                }
            }
            TagEnd::List(_) => {
                if let Some(Container::List(start, items)) = self.stack.pop() {
                    self.push_block(Block::List { start, items });
                }
            }
            TagEnd::Item => {
                self.flush();
                if let Some(Container::Item(item)) = self.stack.pop()
                    && let Some(Container::List(_, items)) = self.stack.last_mut()
                {
                    items.push(item);
                }
            }
            TagEnd::FootnoteDefinition => {
                self.flush();
                if let Some(Container::Footnote(label, blocks)) = self.stack.pop() {
                    self.push_block(Block::Footnote { label, blocks });
                }
            }
            TagEnd::TableCell => {
                self.close_link_range();
                let cell = std::mem::take(&mut self.inline);
                if let Some(table) = &mut self.table {
                    table.row.push(cell);
                }
            }
            TagEnd::TableHead | TagEnd::TableRow => {
                if let Some(table) = &mut self.table {
                    let row = std::mem::take(&mut table.row);
                    table.rows.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(table) = self.table.take() {
                    self.push_block(Block::Table {
                        alignments: table.alignments,
                        rows: table.rows,
                    });
                }
            }
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Strikethrough => self.strike = self.strike.saturating_sub(1),
            TagEnd::Link => {
                self.close_link_range();
                self.link = None;
            }
            TagEnd::Image => {
                if let Some((url, alt)) = self.image.take() {
                    self.image(url, alt);
                }
            }
            TagEnd::MetadataBlock(_) => {
                if let Some(metadata) = self.metadata.take() {
                    self.push_block(Block::FrontMatter(metadata.trim_end().to_string()));
                }
            }
            TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript => {}
        }
    }

    fn style(&self, code: bool) -> SpanStyle {
        SpanStyle {
            bold: self.bold > 0,
            italic: self.italic > 0,
            strike: self.strike > 0,
            code,
            link: self.link.is_some(),
        }
    }

    fn text(&mut self, text: &str, code: bool) {
        if let Some((_, alt)) = &mut self.image {
            alt.push_str(text);
            return;
        }
        let style = self.style(code);
        self.inline.push(text, style);
    }

    fn image(&mut self, url: String, alt: String) {
        let link = self.link.as_ref().map(|(_, url)| url.clone());

        // Ô bảng và tiêu đề chỉ chứa chữ: thay ảnh bằng văn bản liên kết.
        if self.table.is_some() || self.heading.is_some() {
            let label = if alt.is_empty() { "ảnh" } else { &alt };
            let start = self.inline.text.len();
            let mut style = self.style(false);
            style.link = true;
            self.inline.push(label, style);
            if self.link.is_none() {
                let range = start..self.inline.text.len();
                self.inline.links.push(Link { range, url });
            }
            return;
        }

        self.flush();
        let image = Image { url, alt, link };
        if self.merge_images
            && let Some(Block::Images(images)) = self.blocks_mut().last_mut()
        {
            images.push(image);
            return;
        }
        self.push_block(Block::Images(vec![image]));
        self.merge_images = true;
    }

    fn end_heading(&mut self) {
        let Some(level) = self.heading.take() else {
            return;
        };
        self.close_link_range();
        let content = std::mem::take(&mut self.inline);
        let title = content.text.trim().to_string();
        let slug = match self.heading_id.take() {
            Some(id) => id,
            None => slugify(&title),
        };
        let mut unique = slug.clone();
        let mut n = 0;
        while !self.used_slugs.insert(unique.clone()) {
            n += 1;
            unique = format!("{slug}-{n}");
        }
        let block_ix = self.root_len();
        self.anchors.insert(unique, block_ix);
        if !title.is_empty() {
            self.headings.push(Heading {
                level,
                title,
                block_ix,
            });
        }
        self.push_block(Block::Heading { level, content });
    }

    /// Ghi lại phạm vi của liên kết đang mở cho phần chữ hiện có.
    fn close_link_range(&mut self) {
        if let Some((start, url)) = &mut self.link {
            let end = self.inline.text.len();
            if end > *start {
                self.inline.links.push(Link {
                    range: *start..end,
                    url: url.clone(),
                });
            }
            *start = end;
        }
    }

    /// Đẩy phần chữ đang gom thành một đoạn văn.
    fn flush(&mut self) {
        // Chữ trong ô bảng và tiêu đề được lấy ra khi thẻ đóng.
        if self.table.is_some() || self.heading.is_some() {
            return;
        }
        self.close_link_range();
        let inline = std::mem::take(&mut self.inline);
        if let Some((start, _)) = &mut self.link {
            *start = 0;
        }
        if !inline.is_blank() {
            self.push_block(Block::Paragraph(inline));
            self.merge_images = false;
        }
    }

    fn root_len(&self) -> usize {
        match &self.stack[0] {
            Container::Root(blocks) => blocks.len(),
            _ => 0,
        }
    }

    fn blocks_mut(&mut self) -> &mut Vec<Block> {
        // `List` chỉ chứa mục, nên bỏ qua để tìm container chứa block gần nhất.
        self.stack
            .iter_mut()
            .rev()
            .find_map(|container| match container {
                Container::Root(blocks)
                | Container::Quote(_, blocks)
                | Container::Footnote(_, blocks) => Some(blocks),
                Container::Item(item) => Some(&mut item.blocks),
                Container::List(..) => None,
            })
            .expect("luôn có container gốc")
    }

    fn push_block(&mut self, block: Block) {
        if !matches!(block, Block::Images(_)) {
            self.merge_images = false;
        }
        self.blocks_mut().push(block);
    }

    fn inline_html(&mut self, html: &str) {
        match tag_name(html).as_str() {
            "br" => self.text("\n", false),
            "img" => {
                if let Some(url) = attribute(html, "src") {
                    self.image(url, attribute(html, "alt").unwrap_or_default());
                }
            }
            _ => {}
        }
    }

    /// HTML thô không được dựng; chỉ giữ lại chữ và ảnh.
    fn html_fragment(&mut self, html: &str) {
        let mut text = String::new();
        let mut rest = html;
        while let Some(open) = rest.find('<') {
            text.push_str(&rest[..open]);
            rest = &rest[open..];
            if rest.starts_with("<!--") {
                rest = rest.find("-->").map_or("", |end| &rest[end + 3..]);
                continue;
            }
            let Some(close) = rest.find('>') else {
                break;
            };
            let tag = &rest[..=close];
            rest = &rest[close + 1..];
            match tag_name(tag).as_str() {
                name @ ("script" | "style") if !tag.starts_with("</") => {
                    let end_tag = format!("</{name}");
                    rest = rest
                        .to_ascii_lowercase()
                        .find(&end_tag)
                        .map_or("", |end| &rest[end..]);
                }
                "img" => {
                    if let Some(url) = attribute(tag, "src") {
                        self.html_text(&text);
                        text.clear();
                        self.image(url, attribute(tag, "alt").unwrap_or_default());
                    }
                }
                "br" | "p" | "div" | "li" | "tr" | "summary" | "h1" | "h2" | "h3" | "h4" | "h5"
                | "h6" => text.push('\n'),
                _ => {}
            }
        }
        text.push_str(rest);
        self.html_text(&text);
    }

    fn html_text(&mut self, text: &str) {
        let lines: Vec<&str> = text
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect();
        if lines.is_empty() {
            return;
        }
        let text = decode_entities(&lines.join("\n"));
        let style = self.style(false);
        self.inline.push(&text, style);
        self.flush();
    }

    fn finish(mut self) -> Document {
        self.flush();
        let blocks = match self.stack.swap_remove(0) {
            Container::Root(blocks) => blocks,
            _ => Vec::new(),
        };
        Document {
            blocks,
            headings: self.headings,
            anchors: self.anchors,
        }
    }
}

/// Tạo neo theo kiểu GitHub.
pub fn slugify(title: &str) -> String {
    title
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

fn tag_name(tag: &str) -> String {
    tag.trim_start_matches(['<', '/'])
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// Đọc giá trị thuộc tính có dấu nháy trong một thẻ HTML.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let mut from = 0;
    while let Some(found) = lower[from..].find(&needle) {
        let start = from + found;
        from = start + needle.len();
        // Tránh khớp nhầm `data-src=`.
        if !lower[..start].ends_with(char::is_whitespace) {
            continue;
        }
        let value = &tag[from..];
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        let end = value[1..].find(quote)?;
        return Some(decode_entities(&value[1..=end]));
    }
    None
}

fn decode_entities(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paragraph(block: &Block) -> &Inline {
        match block {
            Block::Paragraph(inline) => inline,
            other => panic!("không phải đoạn văn: {other:?}"),
        }
    }

    fn assert_runs_cover_text(inline: &Inline) {
        let total: usize = inline.runs.iter().map(|(len, _)| len).sum();
        assert_eq!(total, inline.text.len());
    }

    #[test]
    fn inline_styles_and_links() {
        let doc = parse("Chữ **đậm**, *nghiêng*, `mã` và [liên *kết*](https://example.com).");
        let inline = paragraph(&doc.blocks[0]);
        assert_eq!(inline.text, "Chữ đậm, nghiêng, mã và liên kết.");
        assert_runs_cover_text(inline);
        assert!(inline.runs.iter().any(|(_, s)| s.bold));
        assert!(inline.runs.iter().any(|(_, s)| s.italic && s.link));
        assert!(inline.runs.iter().any(|(_, s)| s.code));
        assert_eq!(inline.links.len(), 1);
        assert_eq!(&inline.text[inline.links[0].range.clone()], "liên kết");
        assert_eq!(inline.links[0].url, "https://example.com");
    }

    #[test]
    fn headings_get_unique_anchors() {
        let doc = parse("# Giới thiệu\n\ntext\n\n## Cài đặt!\n\n## Cài đặt\n");
        assert_eq!(doc.anchors["giới-thiệu"], 0);
        assert_eq!(doc.anchors["cài-đặt"], 2);
        assert_eq!(doc.anchors["cài-đặt-1"], 3);
        assert_eq!(doc.headings.len(), 3);
    }

    #[test]
    fn nested_and_task_lists() {
        let doc = parse("- [x] xong\n- [ ] chưa\n  1. con\n");
        let Block::List { start: None, items } = &doc.blocks[0] else {
            panic!("{:?}", doc.blocks);
        };
        assert_eq!(items[0].task, Some(true));
        assert_eq!(items[1].task, Some(false));
        assert_eq!(paragraph(&items[1].blocks[0]).text, "chưa");
        assert!(matches!(
            items[1].blocks[1],
            Block::List { start: Some(1), .. }
        ));
    }

    #[test]
    fn table_with_header() {
        let doc = parse("| a | b |\n|:--|--:|\n| 1 | [2](x.md) |\n");
        let Block::Table { alignments, rows } = &doc.blocks[0] else {
            panic!("{:?}", doc.blocks);
        };
        assert_eq!(alignments, &[Alignment::Left, Alignment::Right]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][1].links[0].url, "x.md");
        assert_eq!(rows[1][1].links[0].range, 0..1);
    }

    #[test]
    fn code_block_is_trimmed_and_highlighted() {
        let doc = parse("```rust\nfn main() {}\n```\n");
        let Block::Code {
            language,
            code,
            highlights,
        } = &doc.blocks[0]
        else {
            panic!("{:?}", doc.blocks);
        };
        assert_eq!(language, "rust");
        assert_eq!(code, "fn main() {}");
        assert!(!highlights.is_empty());
    }

    #[test]
    fn images_split_paragraphs_and_group_badges() {
        let doc = parse("trước ![a](a.png) sau\n\n[![b](b.png)](https://b) ![c](c.png)\n");
        assert_eq!(paragraph(&doc.blocks[0]).text.trim(), "trước");
        assert!(matches!(&doc.blocks[1], Block::Images(i) if i.len() == 1));
        assert_eq!(paragraph(&doc.blocks[2]).text.trim(), "sau");
        let Block::Images(images) = &doc.blocks[3] else {
            panic!("{:?}", doc.blocks);
        };
        assert_eq!(images.len(), 2);
        assert_eq!(images[0].link.as_deref(), Some("https://b"));
        assert_eq!(images[1].link, None);
    }

    #[test]
    fn link_around_text_and_image_keeps_valid_ranges() {
        let doc = parse("[trước ![a](a.png) sau](https://x)\n");
        for block in &doc.blocks {
            if let Block::Paragraph(inline) = block {
                assert_runs_cover_text(inline);
                assert_eq!(inline.links[0].range, 0..inline.text.len());
            }
        }
        assert_eq!(doc.blocks.len(), 3);
    }

    #[test]
    fn html_keeps_text_and_images_only() {
        let doc = parse(
            "<p align=\"center\">\n  <img data-src=\"no\" src='logo.png' alt=\"Logo\">\n  A &amp; B\n</p>\n\n<!-- ẩn -->\n<script>alert(1)</script>\n",
        );
        assert!(matches!(&doc.blocks[0], Block::Images(i) if i[0].url == "logo.png"));
        assert_eq!(paragraph(&doc.blocks[1]).text, "A & B");
        assert_eq!(doc.blocks.len(), 2);
    }

    #[test]
    fn quotes_footnotes_and_front_matter() {
        let doc = parse("---\ntitle: x\n---\n\n> [!NOTE]\n> hi[^1]\n\n[^1]: chú thích\n");
        assert_eq!(doc.blocks[0], Block::FrontMatter("title: x".into()));
        assert!(matches!(
            doc.blocks[1],
            Block::Quote {
                kind: Some(BlockQuoteKind::Note),
                ..
            }
        ));
        assert_eq!(doc.anchors["fn:1"], 2);
    }

    #[test]
    fn empty_input() {
        assert!(parse("").blocks.is_empty());
    }
}
