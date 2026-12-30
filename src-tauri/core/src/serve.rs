//! Pictures and file content for the interface: `/file?p=`, `/thumb?p=&s=`, `/icon?n=&r=`.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub struct Reply {
    pub code: u16,
    pub mime: &'static str,
    pub body: Vec<u8>,
    pub extra: Vec<(&'static str, String)>,
}
impl Reply {
    fn code(code: u16) -> Self {
        Reply { code, mime: "text/plain", body: vec![], extra: vec![] }
    }
    #[cfg(windows)]
    fn png(b: Option<Vec<u8>>) -> Self {
        match b {
            Some(body) => Reply { code: 200, mime: "image/png", body, extra: vec![("Cache-Control", "max-age=86400".into())] },
            None => Reply::code(404),
        }
    }
}

pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut v = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(n) = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                v.push(n);
                i += 3;
                continue;
            }
        }
        v.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&v).into_owned()
}

pub fn mime(p: &Path) -> &'static str {
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "mp4" | "m4v" | "mov" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "ogv" => "video/ogg",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "opus" | "oga" => "audio/ogg",
        "m4a" | "aac" => "audio/mp4",
        "flac" => "audio/flac",
        _ => "application/octet-stream",
    }
}

/// `url` is what follows the host, for example `/file?p=C%3A%5Ca.png`.
pub fn serve(url: &str, range: Option<&str>) -> Reply {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let get = |k: &str| query.split('&').find_map(|kv| kv.split_once('=').filter(|x| x.0 == k)).map(|x| unescape(x.1));
    match path {
        "/file" => match get("p") {
            Some(p) => file(Path::new(&p), range),
            None => Reply::code(400),
        },
        #[cfg(windows)]
        "/thumb" => {
            let size = get("s").and_then(|s| s.parse().ok()).unwrap_or(96).clamp(16, 1024);
            Reply::png(get("p").and_then(|p| crate::win::thumb(Path::new(&p), size)))
        }
        #[cfg(windows)]
        "/icon" => Reply::png(get("n").and_then(|n| crate::win::icon(&n, get("r").is_some()))),
        _ => Reply::code(404),
    }
}

fn file(p: &Path, range: Option<&str>) -> Reply {
    const PART: u64 = 4 << 20;
    const WHOLE: u64 = 512 << 20;
    let Ok(mut f) = File::open(p) else { return Reply::code(404) };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut r = Reply { code: 200, mime: mime(p), body: vec![], extra: vec![("Accept-Ranges", "bytes".into())] };
    let (from, n) = match range.and_then(|r| parse_range(r, len)) {
        Some((a, b)) => {
            let n = (b - a + 1).min(PART);
            r.code = 206;
            r.extra.push(("Content-Range", format!("bytes {}-{}/{}", a, a + n - 1, len)));
            (a, n)
        }
        None if range.is_some() && len > 0 => {
            r.code = 416;
            r.extra.push(("Content-Range", format!("bytes */{len}")));
            return r;
        }
        None if len > WHOLE => return Reply::code(413),
        None => (0, len),
    };
    r.body.reserve(n as usize);
    if f.seek(SeekFrom::Start(from)).is_err() || f.take(n).read_to_end(&mut r.body).is_err() {
        return Reply::code(500);
    }
    r
}

fn parse_range(r: &str, len: u64) -> Option<(u64, u64)> {
    let (a, b) = r.strip_prefix("bytes=")?.split(',').next()?.trim().split_once('-')?;
    let (a, b) = if a.is_empty() {
        (len.saturating_sub(b.parse::<u64>().ok()?), len.checked_sub(1)?)
    } else {
        (a.parse().ok()?, if b.is_empty() { len.checked_sub(1)? } else { b.parse::<u64>().ok()?.min(len.checked_sub(1)?) })
    };
    (a <= b).then_some((a, b))
}
