//! The static files of the design folder: which file a URL path names, and its content type. A
//! path that leaves the folder by a dot segment, an encoded one, an encoded slash or a symlink
//! names no file, and nor does a path to a file whose name starts with a dot.

use crate::http::Response;
use std::fs;
use std::path::{Path, PathBuf};

pub fn respond(root: &Path, path: &str) -> Response {
    match lookup(root, path) {
        Lookup::File(file) => match fs::read(&file) {
            Ok(body) => Response::bytes(200, content_type(&file), body),
            Err(_) => not_found(),
        },
        Lookup::Redirect(location) => Response::redirect(location),
        Lookup::Missing => not_found(),
    }
}

fn not_found() -> Response {
    Response::error(404, "there is no such file")
}

#[derive(Debug, PartialEq, Eq)]
enum Lookup {
    File(PathBuf),
    Redirect(String),
    Missing,
}

/// `root` is the real path of the folder. `path` is a URL path as sent, without its query.
fn lookup(root: &Path, path: &str) -> Lookup {
    let Some(trimmed) = path.strip_prefix('/') else {
        return Lookup::Missing;
    };
    let folder = trimmed.is_empty() || trimmed.ends_with('/');
    let mut raw: Vec<&str> = trimmed.split('/').collect();
    if folder {
        raw.pop();
    }
    let mut file = root.to_path_buf();
    for segment in &raw {
        match decode(segment) {
            Some(name)
                if !name.is_empty()
                    && !name.starts_with('.')
                    && !name.contains(['/', '\\', '\0']) =>
            {
                file.push(name);
            }
            _ => return Lookup::Missing,
        }
    }
    let Ok(meta) = fs::metadata(&file) else {
        return Lookup::Missing;
    };
    if meta.is_dir() {
        if !folder {
            return Lookup::Redirect(format!("/{}/", raw.join("/")));
        }
        file.push("index.html");
    }
    match fs::canonicalize(&file) {
        Ok(real) if real.starts_with(root) && real.is_file() => Lookup::File(real),
        _ => Lookup::Missing,
    }
}

/// A URL path segment with its `%XX` escapes undone, if the result is UTF-8.
fn decode(segment: &str) -> Option<String> {
    let bytes = segment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = bytes.get(at + 1..at + 3)?;
            let digit = |b: u8| char::from(b).to_digit(16);
            out.push(u8::try_from(digit(hex[0])? * 16 + digit(hex[1])?).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn content_type(file: &Path) -> &'static str {
    let extension = file
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match extension.as_deref() {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json" | "map") => "application/json",
        Some("jsonl" | "ndjson") => "application/x-ndjson",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("avif") => "image/avif",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("txt") => "text/plain; charset=utf-8",
        Some("md") => "text/markdown; charset=utf-8",
        Some("xml") => "application/xml",
        Some("pdf") => "application/pdf",
        Some("wasm") => "application/wasm",
        Some("webmanifest") => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("p/sub")).unwrap();
        fs::write(dir.path().join("p/index.html"), "i").unwrap();
        fs::write(dir.path().join("p/a b.css"), "c").unwrap();
        fs::write(dir.path().join("p/.secret"), "s").unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        (dir, root)
    }

    #[test]
    fn a_path_names_a_file_and_a_folder_names_its_index() {
        let (_dir, root) = tree();
        assert_eq!(
            lookup(&root, "/p/index.html"),
            Lookup::File(root.join("p/index.html"))
        );
        assert_eq!(
            lookup(&root, "/p/"),
            Lookup::File(root.join("p/index.html"))
        );
        assert_eq!(
            lookup(&root, "/p/a%20b.css"),
            Lookup::File(root.join("p/a b.css"))
        );
        assert_eq!(lookup(&root, "/p"), Lookup::Redirect("/p/".into()));
        assert_eq!(
            lookup(&root, "/p/sub/"),
            Lookup::Missing,
            "no index, no listing"
        );
        assert_eq!(lookup(&root, "/"), Lookup::Missing);
    }

    #[test]
    fn a_path_that_could_leave_the_folder_or_names_a_dot_file_names_nothing() {
        let (dir, root) = tree();
        fs::write(dir.path().parent().unwrap().join("outside-secret.txt"), "x").ok();
        for path in [
            "/../outside-secret.txt",
            "/p/../../outside-secret.txt",
            "/%2e%2e/outside-secret.txt",
            "/p/%2E%2E/%2e%2e/outside-secret.txt",
            "/p/..%2f..%2foutside-secret.txt",
            "/p%2findex.html",
            "/p/..%5cindex.html",
            "/p/%00",
            "/p/.secret",
            "/p/./index.html",
            "//p/index.html",
            "/p//index.html",
            "/p/%zz",
            "/p/%e9",
            "/p/%",
        ] {
            assert_eq!(lookup(&root, path), Lookup::Missing, "{path}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_out_names_nothing_and_one_within_is_followed() {
        use std::os::unix::fs::symlink;
        let (dir, root) = tree();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret.txt"), "x").unwrap();
        symlink(outside.path(), dir.path().join("p/out")).unwrap();
        symlink(
            outside.path().join("secret.txt"),
            dir.path().join("p/secret.txt"),
        )
        .unwrap();
        symlink("index.html", dir.path().join("p/alias.html")).unwrap();
        assert_eq!(lookup(&root, "/p/out/secret.txt"), Lookup::Missing);
        assert_eq!(lookup(&root, "/p/secret.txt"), Lookup::Missing);
        assert_eq!(
            lookup(&root, "/p/alias.html"),
            Lookup::File(root.join("p/index.html"))
        );
    }

    #[test]
    fn every_type_the_design_uses_has_its_own() {
        for (name, wanted) in [
            ("a.html", "text/html; charset=utf-8"),
            ("a.css", "text/css; charset=utf-8"),
            ("a.js", "text/javascript; charset=utf-8"),
            ("a.json", "application/json"),
            ("a.jsonl", "application/x-ndjson"),
            ("a.svg", "image/svg+xml"),
            ("a.png", "image/png"),
            ("a.woff2", "font/woff2"),
            ("a.HTML", "text/html; charset=utf-8"),
            ("a.unknown", "application/octet-stream"),
            ("a", "application/octet-stream"),
        ] {
            assert_eq!(content_type(Path::new(name)), wanted, "{name}");
        }
    }
}
