//! Phân loại đích của liên kết và đường dẫn ảnh.

use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum Target {
    /// Neo trong tài liệu hiện tại.
    Anchor(String),
    /// Địa chỉ an toàn để mở bằng ứng dụng ngoài.
    Web(String),
    /// File trên máy, kèm neo nếu có.
    File(PathBuf, Option<String>),
    /// Giao thức khác, app không mở.
    Unsupported,
}

pub fn resolve(url: &str, base_dir: &Path) -> Target {
    if let Some(anchor) = url.strip_prefix('#') {
        return Target::Anchor(percent_decode(anchor));
    }
    if let Some(scheme) = scheme(url) {
        return match scheme.as_str() {
            "http" | "https" | "mailto" => Target::Web(url.to_string()),
            "file" => local(url.get("file://".len()..).unwrap_or_default(), base_dir),
            _ => Target::Unsupported,
        };
    }
    // `//host/path` là địa chỉ web thiếu giao thức.
    if url.starts_with("//") {
        return Target::Web(format!("https:{url}"));
    }
    local(url, base_dir)
}

fn local(url: &str, base_dir: &Path) -> Target {
    let (path, anchor) = match url.split_once('#') {
        Some((path, anchor)) => (path, Some(percent_decode(anchor))),
        None => (url, None),
    };
    let path = path.split('?').next().unwrap_or_default();
    if path.is_empty() {
        return Target::Unsupported;
    }
    let path = percent_decode(path);
    let path = if cfg!(windows) {
        match windows_path(&path) {
            Some(path) => path,
            None => return Target::Unsupported,
        }
    } else {
        &path
    };
    // `join` giữ nguyên đường dẫn tuyệt đối.
    Target::File(base_dir.join(path), anchor)
}

/// Chuẩn hoá đường dẫn trong tài liệu cho Windows.
///
/// Trả về `None` với đường dẫn mạng (`\\máy\thư-mục`): chỉ cần hiện ảnh ở đó là
/// Windows tự đăng nhập vào máy lạ và làm lộ mã băm mật khẩu của người dùng.
fn windows_path(path: &str) -> Option<&str> {
    let is_separator = |b: Option<&u8>| matches!(b, Some(b'/' | b'\\'));
    // `file:///C:/a.md` để lại `/C:/a.md`, phải bỏ dấu gạch đầu.
    let path = match path.as_bytes() {
        [first, drive, b':', ..] if is_separator(Some(first)) && drive.is_ascii_alphabetic() => {
            &path[1..]
        }
        _ => path,
    };
    let bytes = path.as_bytes();
    (!(is_separator(bytes.first()) && is_separator(bytes.get(1)))).then_some(path)
}

fn scheme(url: &str) -> Option<String> {
    let (scheme, _) = url.split_once(':')?;
    let valid = scheme.len() > 1
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    valid.then(|| scheme.to_ascii_lowercase())
}

pub fn is_markdown(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        ["md", "markdown", "mdown", "mkd", "mdx"]
            .iter()
            .any(|m| e.eq_ignore_ascii_case(m))
    })
}

pub fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(high), Some(low)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push((high * 16 + low) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_each_kind() {
        let base = Path::new("/docs");
        assert_eq!(resolve("#m%E1%BB%A5c", base), Target::Anchor("mục".into()));
        assert_eq!(
            resolve("https://a.com/x#y", base),
            Target::Web("https://a.com/x#y".into())
        );
        assert_eq!(
            resolve("//a.com", base),
            Target::Web("https://a.com".into())
        );
        assert_eq!(
            resolve("my%20file.md#top", base),
            Target::File("/docs/my file.md".into(), Some("top".into()))
        );
        assert_eq!(
            resolve("/abs/a.png", base),
            Target::File("/abs/a.png".into(), None)
        );
        assert_eq!(
            resolve("file:///tmp/a.md", base),
            Target::File("/tmp/a.md".into(), None)
        );
        assert_eq!(resolve("javascript:alert(1)", base), Target::Unsupported);
        assert_eq!(
            resolve("data:image/png;base64,x", base),
            Target::Unsupported
        );
        assert_eq!(resolve("", base), Target::Unsupported);
    }

    #[test]
    fn windows_paths_drop_leading_slash_and_reject_network() {
        assert_eq!(windows_path("/C:/a b.md"), Some("C:/a b.md"));
        assert_eq!(windows_path(r"C:\a.md"), Some(r"C:\a.md"));
        assert_eq!(windows_path("/docs/a.md"), Some("/docs/a.md"));
        assert_eq!(windows_path("a.md"), Some("a.md"));
        for path in [
            r"\\host\a.png",
            "//host/a.png",
            r"/\host\a.png",
            r"\\?\C:\a",
        ] {
            assert_eq!(windows_path(path), None, "{path}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn network_paths_are_unsupported_on_windows() {
        let base = Path::new(r"C:\docs");
        for url in [r"\\host\a.png", "%5C%5Chost/a.png", "file:////host/a.png"] {
            assert_eq!(resolve(url, base), Target::Unsupported, "{url}");
        }
        assert_eq!(
            resolve("file:///C:/tmp/a.md", base),
            Target::File("C:/tmp/a.md".into(), None)
        );
    }

    #[test]
    fn percent_decode_leaves_bad_escapes() {
        assert_eq!(percent_decode("100% %zz %2"), "100% %zz %2");
    }

    #[test]
    fn markdown_extensions() {
        assert!(is_markdown(Path::new("A.MD")));
        assert!(!is_markdown(Path::new("a.sh")));
        assert!(!is_markdown(Path::new("md")));
    }
}
