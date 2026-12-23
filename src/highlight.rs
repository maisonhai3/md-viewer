//! Tô màu cú pháp. Kết quả là loại token, màu cụ thể do theme quyết định.

use std::ops::Range;
use std::sync::LazyLock;

use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxSet};
use syntect::util::LinesWithEndings;

/// Khối mã lớn hơn mức này được hiển thị không tô màu để app không bị chậm.
const MAX_HIGHLIGHT_BYTES: usize = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Comment,
    String,
    Number,
    Constant,
    Keyword,
    Function,
    Type,
    Tag,
    Attribute,
    Inserted,
    Deleted,
}

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);

/// Quy tắc khớp theo tiền tố scope, xét theo thứ tự. `None` nghĩa là không tô.
static RULES: LazyLock<Vec<(Scope, Option<TokenKind>)>> = LazyLock::new(|| {
    use TokenKind::*;
    [
        ("comment", Some(Comment)),
        ("string", Some(String)),
        ("constant.numeric", Some(Number)),
        ("constant", Some(Constant)),
        ("keyword.operator.word", Some(Keyword)),
        ("keyword.operator", None),
        ("keyword", Some(Keyword)),
        ("storage", Some(Keyword)),
        ("variable.language", Some(Keyword)),
        ("variable.function", Some(Function)),
        ("entity.name.function", Some(Function)),
        ("support.function", Some(Function)),
        ("support.macro", Some(Function)),
        ("entity.name.tag", Some(Tag)),
        ("entity.other.attribute-name", Some(Attribute)),
        ("entity.name", Some(Type)),
        ("support.type", Some(Type)),
        ("support.class", Some(Type)),
        ("markup.inserted", Some(Inserted)),
        ("markup.deleted", Some(Deleted)),
    ]
    .into_iter()
    .filter_map(|(name, kind)| Some((Scope::new(name).ok()?, kind)))
    .collect()
});

fn classify(stack: &ScopeStack) -> Option<TokenKind> {
    // Scope cụ thể nhất (trên đỉnh) được ưu tiên.
    for scope in stack.as_slice().iter().rev() {
        if let Some((_, kind)) = RULES.iter().find(|(rule, _)| rule.is_prefix_of(*scope)) {
            return *kind;
        }
    }
    None
}

/// Bộ cú pháp mặc định không có vài ngôn ngữ phổ biến, nên dùng ngôn ngữ gần nhất.
fn alias(language: &str) -> &str {
    match language {
        "typescript" | "ts" | "tsx" | "jsx" | "mjs" | "cjs" => "js",
        "shell" | "zsh" | "console" => "sh",
        "jsonc" | "json5" => "json",
        "golang" => "go",
        "yml" => "yaml",
        other => other,
    }
}

pub fn highlight(language: &str, code: &str) -> Vec<(Range<usize>, TokenKind)> {
    let mut highlights: Vec<(Range<usize>, TokenKind)> = Vec::new();
    if language.is_empty() || code.len() > MAX_HIGHLIGHT_BYTES {
        return highlights;
    }
    let language = language.to_ascii_lowercase();
    let Some(syntax) = SYNTAXES.find_syntax_by_token(alias(&language)) else {
        return highlights;
    };

    let mut state = ParseState::new(syntax);
    let mut stack = ScopeStack::new();
    let mut line_start = 0;
    for line in LinesWithEndings::from(code) {
        let Ok(operations) = state.parse_line(line, &SYNTAXES) else {
            break;
        };
        let mut last = 0;
        // Phần tử cuối (None) dùng để xử lý đoạn còn lại của dòng.
        let steps = operations
            .iter()
            .map(|(offset, op)| (*offset, Some(op)))
            .chain([(line.len(), None)]);
        for (offset, operation) in steps {
            if offset > last {
                if let Some(kind) = classify(&stack) {
                    let range = line_start + last..line_start + offset;
                    match highlights.last_mut() {
                        Some((previous, k)) if *k == kind && previous.end == range.start => {
                            previous.end = range.end;
                        }
                        _ => highlights.push((range, kind)),
                    }
                }
                last = offset;
            }
            if let Some(operation) = operation
                && stack.apply(operation).is_err()
            {
                return highlights;
            }
        }
        line_start += line.len();
    }
    highlights
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_ordered_and_on_char_boundaries() {
        let code = "// chú thích tiếng Việt\nfn chào() -> &'static str {\n    \"xin chào\"\n}";
        let highlights = highlight("rust", code);
        let mut end = 0;
        for (range, _) in &highlights {
            assert!(range.start >= end && range.end <= code.len());
            assert!(code.is_char_boundary(range.start) && code.is_char_boundary(range.end));
            end = range.end;
        }
        let find = |kind| {
            highlights
                .iter()
                .filter(|(_, k)| *k == kind)
                .map(|(r, _)| &code[r.clone()])
                .collect::<String>()
        };
        assert!(find(TokenKind::Comment).contains("chú thích"));
        assert!(find(TokenKind::String).contains("xin chào"));
        assert!(find(TokenKind::Keyword).contains("fn"));
    }

    #[test]
    fn unknown_language_is_plain() {
        assert!(highlight("khong-co", "abc").is_empty());
        assert!(highlight("", "abc").is_empty());
    }
}
