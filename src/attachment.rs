use crate::vault::{Result, checked};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    fs,
    fs::OpenOptions,
    io::{Cursor, Read, Write},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
const MAX: usize = 16 << 20;
static NONCE: AtomicU64 = AtomicU64::new(0);
fn image_type(ext: &str, b: &[u8]) -> bool {
    match ext {
        "png" => b.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => b.starts_with(&[255, 216, 255]),
        "gif" => b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a"),
        "webp" => b.starts_with(b"RIFF") && b.get(8..12) == Some(b"WEBP"),
        _ => false,
    }
}
fn dimensions(b: &[u8]) -> Result<(u32, u32)> {
    let (w, h) = image::ImageReader::new(Cursor::new(b))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_dimensions()
        .map_err(|_| "Повреждённое изображение")?;
    if w == 0 || h == 0 || w > 8192 || h > 8192 || w as u64 * h as u64 > 20_000_000 {
        return Err("Изображение слишком велико (20 Мп, сторона до 8192 px)".into());
    }
    Ok((w, h))
}
fn ext(p: &str) -> String {
    Path::new(p)
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
pub fn input(root: &Path, target: &str) -> Result<PathBuf> {
    if !(target.starts_with("Assets/") || target.starts_with("Workbench/")) {
        return Err("Только вложения Atlas".into());
    }
    if !matches!(
        ext(target).as_str(),
        "png"
            | "jpg"
            | "jpeg"
            | "gif"
            | "webp"
            | "mp4"
            | "webm"
            | "md"
            | "txt"
            | "json"
            | "html"
            | "htm"
    ) {
        return Err("Неподдерживаемый тип".into());
    }
    checked(root, target)
}
fn bytes(p: &Path, n: usize) -> Result<Vec<u8>> {
    let mut b = Vec::new();
    fs::File::open(p)
        .map_err(|e| e.to_string())?
        .take(n as u64 + 1)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() > n {
        return Err("Файл превышает лимит просмотра".into());
    }
    Ok(b)
}
pub fn attach(root: &Path, rel: &str, id: &str, name: &str, encoded: &str) -> Result<String> {
    if id.is_empty()
        || id.len() > 100
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || !crate::git_history::card(rel)
        || Path::new(rel).file_stem().and_then(|s| s.to_str()) != Some(id)
    {
        return Err("Неверная карточка".into());
    }
    if encoded.len() > (MAX + 2) / 3 * 4 {
        return Err("До 16 МиБ на вложение".into());
    }
    let b = STANDARD
        .decode(encoded)
        .map_err(|_| "Неверные данные файла")?;
    let e = ext(name);
    if b.is_empty() || b.len() > MAX {
        return Err("Нужен непустой файл до 16 МиБ".into());
    }
    if e == "html" || e == "htm" {
        if b.len() > 2 << 20 || std::str::from_utf8(&b).is_err() {
            return Err("Для HTML: UTF-8, до 2 МиБ".into());
        }
    } else if image_type(&e, &b) {
        dimensions(&b)?;
    } else {
        return Err("Можно добавить PNG, JPG, WebP, GIF или HTML".into());
    }
    let note = checked(root, rel)?;
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(1 | 4)
        .open(&note)
        .map_err(|e| format!("Карточка занята, ничего не добавлено: {e}"))?;
    let mut original = Vec::new();
    (&mut f)
        .take((2 << 20) + 1)
        .read_to_end(&mut original)
        .map_err(|e| e.to_string())?;
    if original.len() > 2 << 20 {
        return Err("Карточка слишком велика".into());
    }
    std::str::from_utf8(&original).map_err(|_| "Карточка должна быть UTF-8")?;
    let assets = root
        .join("Assets")
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !assets.starts_with(root) {
        return Err("Каталог вложений вне Atlas".into());
    }
    let dir = assets.join("Attachments");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    if !dir.starts_with(&assets) {
        return Err("Вложения вне vault".into());
    }
    let stem = Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(38)
        .collect::<String>()
        .trim_matches('-')
        .to_string();
    let label = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '[' | ']' | '(' | ')' | '\\' | '/' | '!' | '#'))
        .take(95)
        .collect::<String>();
    let label = if label.is_empty() {
        "Вложение"
    } else {
        &label
    };
    let path = loop {
        let name = format!(
            "{id}-{}-{}-{}.{}",
            if stem.is_empty() { "file" } else { &stem },
            crate::files::clock(),
            NONCE.fetch_add(1, Ordering::Relaxed),
            e
        );
        let p = dir.join(&name);
        match OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(mut o) => {
                if let Err(err) = o.write_all(&b).and_then(|_| o.sync_all()) {
                    drop(o);
                    let _ = fs::remove_file(p);
                    return Err(err.to_string());
                }
                break format!("Assets/Attachments/{name}");
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    };
    let dots = "../".repeat(rel.matches('/').count());
    let link = format!(
        "\n\n{}[{}]({}{})\n",
        if matches!(e.as_str(), "htm" | "html") {
            ""
        } else {
            "!"
        },
        label,
        dots,
        path
    );
    // Keep user content above the generated backlink footer. A legacy index rebuild strips the footer.
    let marker = b"<!-- atlas:wikilinks -->";
    let at = original
        .windows(marker.len())
        .position(|w| w == marker)
        .unwrap_or(original.len());
    let mut next = Vec::with_capacity(original.len() + link.len() + 2);
    next.extend_from_slice(&original[..at]);
    next.extend_from_slice(link.as_bytes());
    if at < original.len() {
        next.push(b'\n');
    }
    next.extend_from_slice(&original[at..]);
    let tmp = note.with_file_name(format!(
        ".atlas-attach-{}-{}.tmp",
        std::process::id(),
        NONCE.fetch_add(1, Ordering::Relaxed)
    ));
    let apply = (|| -> Result<()> {
        let mut o = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| e.to_string())?;
        o.write_all(&next)
            .and_then(|_| o.sync_all())
            .map_err(|e| e.to_string())?;
        drop(o);
        if fs::read(&note).map_err(|e| e.to_string())? != original {
            return Err("Карточка изменилась одновременно; ссылка не перезаписана".into());
        }
        fs::rename(&tmp, &note).map_err(|e| e.to_string())?;
        Ok(())
    })();
    drop(f);
    if let Err(err) = apply {
        let _ = fs::remove_file(&tmp);
        return Err(format!(
            "Копия сохранена: {path}. Добавить ссылку не удалось: {err}"
        ));
    }
    Ok(path)
}
pub fn view(root: &Path, target: &str) -> Result<Value> {
    let p = input(root, target)?;
    let mut r = json!({"path":crate::vault::shell_path(&p)});
    let e = ext(target);
    if matches!(e.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") {
        let b = bytes(&p, MAX)?;
        dimensions(&b)?;
        let mime = if e == "jpg" { "jpeg" } else { e.as_str() };
        r["image"] = json!(format!("data:image/{mime};base64,{}", STANDARD.encode(b)))
    } else if matches!(e.as_str(), "htm" | "html") {
        let b = bytes(&p, 2 << 20)?;
        r["html"] = json!(safe_html(
            std::str::from_utf8(&b).map_err(|_| "Нужен UTF-8")?
        ))
    } else if matches!(e.as_str(), "md" | "json" | "txt") {
        let b = bytes(&p, 1 << 20)?;
        r["text"] = json!(String::from_utf8(b).map_err(|_| "Нужен UTF-8")?)
    }
    Ok(r)
}
pub fn thumb(root: &Path, target: &str) -> Result<String> {
    let p = input(root, target)?;
    let b = bytes(&p, MAX)?;
    if !image_type(&ext(target), &b) {
        return Err("Не изображение".into());
    }
    dimensions(&b)?;
    let mut reader = image::ImageReader::new(Cursor::new(b))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(96 << 20);
    reader.limits(lim);
    let im = reader
        .decode()
        .map_err(|e| e.to_string())?
        .thumbnail(280, 160);
    let mut c = Cursor::new(Vec::new());
    im.write_to(&mut c, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "data:image/png;base64,{}",
        STANDARD.encode(c.into_inner())
    ))
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn safe_html(html: &str) -> String {
    use scraper::{ElementRef, Html};
    fn render(n: ElementRef, out: &mut String, depth: u16, used: &mut usize) {
        if depth > 75 || *used > 18000 {
            return;
        }
        *used += 1;
        let e = n.value();
        let tag = e.name();
        if matches!(
            tag,
            "script"
                | "iframe"
                | "svg"
                | "object"
                | "embed"
                | "meta"
                | "link"
                | "base"
                | "noscript"
                | "template"
                | "math"
        ) {
            return;
        }
        if tag == "style" {
            out.push_str("<style>");
            for t in n.text() {
                out.push_str(&t.replace('<', "\\3c "))
            }
            out.push_str("</style>");
            return;
        }
        let kept = matches!(
            tag,
            "main"
                | "article"
                | "section"
                | "header"
                | "footer"
                | "nav"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "p"
                | "span"
                | "div"
                | "b"
                | "i"
                | "em"
                | "strong"
                | "small"
                | "code"
                | "pre"
                | "ul"
                | "ol"
                | "li"
                | "table"
                | "thead"
                | "tbody"
                | "tr"
                | "td"
                | "th"
                | "button"
                | "label"
                | "br"
                | "img"
                | "hr"
                | "aside"
                | "figure"
                | "figcaption"
                | "blockquote"
                | "dl"
                | "dt"
                | "dd"
        );
        if kept {
            out.push('<');
            out.push_str(tag);
            for (k, v) in e.attrs() {
                if matches!(
                    k,
                    "class" | "id" | "style" | "alt" | "title" | "colspan" | "rowspan"
                ) || (tag == "img"
                    && k == "src"
                    && [
                        "data:image/png;base64,",
                        "data:image/jpeg;base64,",
                        "data:image/webp;base64,",
                        "data:image/gif;base64,",
                    ]
                    .iter()
                    .any(|p| v.starts_with(p)))
                {
                    out.push(' ');
                    out.push_str(k);
                    out.push_str("=\"");
                    out.push_str(&esc(v));
                    out.push('"')
                }
            }
            out.push('>')
        }
        for child in n.children() {
            if let Some(el) = ElementRef::wrap(child) {
                render(el, out, depth + 1, used)
            } else if let Some(t) = child.value().as_text() {
                out.push_str(&esc(t))
            }
        }
        if kept && !matches!(tag, "br" | "hr" | "img") {
            out.push_str("</");
            out.push_str(tag);
            out.push('>')
        }
    }
    let mut out = String::from(
        "<!doctype html><meta charset=utf-8><meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src data:; font-src data:; connect-src 'none'; frame-src 'none'; form-action 'none'; base-uri 'none'\">",
    );
    render(
        Html::parse_document(html).root_element(),
        &mut out,
        0,
        &mut 0,
    );
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_retains_design_not_actions() {
        let r = safe_html(
            "<style>.box{color:red}</style><div class='box' onclick='BAD_HANDLER()'>Hi<script>BAD_JS()</script><a href='https://example.org'>OK</a><iframe src='https://example.org'></iframe></div>",
        );
        assert!(
            r.contains(".box{color:red}")
                && r.contains("class=\"box\"")
                && r.contains("Hi")
                && r.contains("OK")
        );
        for t in ["BAD_HANDLER", "BAD_JS", "example.org", "<iframe"] {
            assert!(!r.contains(t))
        }
    }
}
