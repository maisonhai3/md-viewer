use gpui::{Hsla, rgb, rgba};

use crate::highlight::TokenKind;

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub background: Hsla,
    pub surface: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub link: Hsla,
    pub hover: Hsla,
    pub selected: Hsla,
    pub inline_code: Hsla,
    pub error: Hsla,
}

impl Theme {
    pub fn new(dark: bool) -> Self {
        let c = |hex| Hsla::from(rgb(hex));
        let a = |hex| Hsla::from(rgba(hex));
        if dark {
            Self {
                dark,
                background: c(0x0d1117),
                surface: c(0x161b22),
                border: c(0x30363d),
                text: c(0xe6edf3),
                muted: c(0x8b949e),
                link: c(0x4493f8),
                hover: a(0x8b949e26),
                selected: a(0x4493f833),
                inline_code: a(0x6e768166),
                error: c(0xf85149),
            }
        } else {
            Self {
                dark,
                background: c(0xffffff),
                surface: c(0xf6f8fa),
                border: c(0xd1d9e0),
                text: c(0x1f2328),
                muted: c(0x59636e),
                link: c(0x0969da),
                hover: a(0x59636e1f),
                selected: a(0x0969da26),
                inline_code: a(0x818b981f),
                error: c(0xd1242f),
            }
        }
    }

    pub fn token(&self, kind: TokenKind) -> Hsla {
        let (light, dark) = match kind {
            TokenKind::Comment => (0x6a737d, 0x8b949e),
            TokenKind::String => (0x0a3069, 0xa5d6ff),
            TokenKind::Number | TokenKind::Constant => (0x0550ae, 0x79c0ff),
            TokenKind::Keyword => (0xcf222e, 0xff7b72),
            TokenKind::Function => (0x8250df, 0xd2a8ff),
            TokenKind::Type => (0x953800, 0xffa657),
            TokenKind::Tag => (0x116329, 0x7ee787),
            TokenKind::Attribute => (0x0550ae, 0x79c0ff),
            TokenKind::Inserted => (0x116329, 0x7ee787),
            TokenKind::Deleted => (0x82071e, 0xffa198),
        };
        Hsla::from(rgb(if self.dark { dark } else { light }))
    }
}
