//! Self-extracting files: our own small program (`../sfx`), its options, and the archive after it.

use crate::err::{Fail, Res};
use crate::shared;
use serde_json::Value;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

static PROGRAM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sfx.bin"));

/// Windows does not start programs of 4 GB or more.
pub const MAX: u64 = 0xFFFF_0000;

/// What `check` found out before the work begins.
pub struct Head {
    options: String,
    logo: Vec<u8>,
    icon: Option<Vec<u8>>,
    admin: bool,
    /// Files that are needed first.
    pub first: Vec<String>,
}

fn text<'a>(o: &'a Value, k: &str) -> &'a str {
    o.get(k).and_then(|v| v.as_str()).unwrap_or("").trim()
}
fn on(o: &Value, k: &str) -> bool {
    o.get(k).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// Reads the options, the logo and the icon. `total`: bytes of all files.
pub fn check(o: &Value, total: u64, locked: bool) -> Res<Head> {
    if PROGRAM.is_empty() {
        return Err(Fail::new("nosfx", ""));
    }
    let file = |k: &str, max: u64| -> Res<Vec<u8>> {
        let p = Path::new(text(o, k));
        if p.as_os_str().is_empty() {
            return Ok(vec![]);
        }
        let m = fs::metadata(p).map_err(|e| Fail::io(&e, p))?;
        if m.len() > max {
            return Err(Fail::at("badimage", p));
        }
        fs::read(p).map_err(|e| Fail::io(&e, p))
    };
    let logo = file("logo", 30 << 20)?;
    if !logo.is_empty() && !(logo.starts_with(b"\x89PNG") || logo.starts_with(b"\xff\xd8") || logo.starts_with(b"BM")) {
        return Err(Fail::at("badimage", Path::new(text(o, "logo"))));
    }
    let icon = file("icon", 10 << 20)?;
    if !icon.is_empty() && icons(&icon).is_none() {
        return Err(Fail::at("badicon", Path::new(text(o, "icon"))));
    }
    let bit = |k| if on(o, k) { "1".to_string() } else { String::new() };
    let with: Vec<&str> = o.get("with").and_then(|v| v.as_array()).map(|v| v.iter().filter_map(|x| x.as_str()).collect()).unwrap_or_default();
    let before = text(o, "before");
    let v = [
        ("title", text(o, "title").to_string()),
        ("text", text(o, "text").into()),
        ("path", text(o, "path").into()),
        ("before", before.into()),
        ("with", if before.is_empty() { String::new() } else { with.join("\n") }),
        ("beforego", bit("before_go")),
        ("after", text(o, "after").into()),
        ("args", text(o, "args").into()),
        ("temp", bit("temp")),
        ("mode", match text(o, "mode") { "start" => "1", "all" => "2", _ => "" }.into()),
        ("exist", text(o, "exist").into()),
        ("shortfile", text(o, "short_file").into()),
        ("shortname", text(o, "short_name").into()),
        ("total", total.to_string()),
        ("locked", if locked { "1".into() } else { String::new() }),
    ];
    let mut first: Vec<String> = with.iter().map(|s| s.to_string()).collect();
    first.push(before.into());
    first.retain(|_| !before.is_empty());
    Ok(Head { options: shared::write_options(&v), logo, icon: Some(icon).filter(|i| !i.is_empty()), admin: on(o, "admin"), first })
}

/// The pictures in an .ico file: its 14 bytes for the list, and the picture.
fn icons(b: &[u8]) -> Option<Vec<([u8; 12], &[u8])>> {
    if b.get(..4)? != [0, 0, 1, 0] {
        return None;
    }
    let n = u16::from_le_bytes([*b.get(4)?, *b.get(5)?]) as usize;
    let mut v = vec![];
    for i in 0..n.min(64) {
        let e = b.get(6 + i * 16..22 + i * 16)?;
        let (len, at) = (u32::from_le_bytes(e[8..12].try_into().ok()?) as usize, u32::from_le_bytes(e[12..16].try_into().ok()?) as usize);
        v.push((e[..12].try_into().ok()?, b.get(at..at.checked_add(len)?)?));
    }
    (!v.is_empty()).then_some(v)
}

/// Writes everything that comes before the archive.
pub fn begin(h: &Head, to: &Path) -> io::Result<()> {
    fs::write(to, PROGRAM)?;
    if h.icon.is_some() || h.admin {
        resources(h, to)?;
    }
    let mut f = fs::OpenOptions::new().read(true).write(true).open(to)?;
    let mut head = vec![];
    (&f).take(4096).read_to_end(&mut head)?;
    let end = shared::program_end(&head).ok_or_else(|| io::Error::other("the program is damaged"))?;
    f.set_len(end)?;
    f.seek(SeekFrom::Start(end))?;
    f.write_all(shared::MAGIC)?;
    for p in [h.options.as_bytes(), &h.logo] {
        f.write_all(&(p.len() as u32).to_le_bytes())?;
        f.write_all(p)?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn resources(_: &Head, _: &Path) -> io::Result<()> {
    Ok(())
}
#[cfg(windows)]
fn resources(h: &Head, to: &Path) -> io::Result<()> {
    use std::time::Duration;
    // A virus scanner likes to look at a new program just then.
    for i in 1.. {
        match change(h, to) {
            Err(_) if i < 20 => {
                std::thread::sleep(Duration::from_millis(150));
                fs::write(to, PROGRAM)?;
            }
            r => return r.map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff)),
        }
    }
    unreachable!()
}
#[cfg(windows)]
fn change(h: &Head, to: &Path) -> windows::core::Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::System::LibraryLoader::*;
    const LANG: u16 = 0x0409;
    let id = |n: usize| PCWSTR(n as *const u16);
    let w = crate::fsutil::wide(to);
    unsafe {
        let u = BeginUpdateResourceW(PCWSTR(w.as_ptr()), false)?;
        let put = |kind: usize, name: usize, b: &[u8]| UpdateResourceW(u, id(kind), id(name), LANG, Some(b.as_ptr() as *const _), b.len() as u32);
        let run = || -> windows::core::Result<()> {
            if h.admin {
                put(24, 1, include_str!("../../sfx/sfx.manifest").replace("asInvoker", "requireAdministrator").as_bytes())?;
            }
            if let Some(v) = h.icon.as_deref().and_then(icons) {
                let mut list = vec![0, 0, 1, 0];
                list.extend((v.len() as u16).to_le_bytes());
                for (i, (e, b)) in v.iter().enumerate() {
                    list.extend(e);
                    list.extend((i as u16 + 1).to_le_bytes());
                    put(3, i + 1, b)?;
                }
                put(14, 1, &list)?;
            }
            Ok(())
        };
        let r = run();
        EndUpdateResourceW(u, r.is_err())?;
        r
    }
}

/// The rest of a file as a file of its own.
pub struct After {
    f: fs::File,
    base: u64,
}
impl After {
    pub fn new(mut f: fs::File) -> io::Result<Self> {
        let base = f.seek(SeekFrom::End(0))?;
        Ok(After { f, base })
    }
}
impl Write for After {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.base > 0 && self.f.stream_position()? + b.len() as u64 > MAX {
            return Err(io::Error::other("sfxbig"));
        }
        self.f.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.f.flush()
    }
}
impl Seek for After {
    fn seek(&mut self, s: SeekFrom) -> io::Result<u64> {
        let s = match s {
            SeekFrom::Start(n) => SeekFrom::Start(n + self.base),
            s => s,
        };
        self.f.seek(s)?.checked_sub(self.base).ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }
}

/// Names inside the archive that `src` would make, for choosing what runs.
pub fn names(src: &[std::path::PathBuf], max: usize) -> Vec<String> {
    fn walk(p: &Path, name: String, v: &mut Vec<String>, max: usize) {
        if v.len() >= max {
            return;
        }
        match fs::symlink_metadata(p) {
            Ok(m) if m.is_file() => v.push(name),
            Ok(m) if m.is_dir() => {
                for e in fs::read_dir(p).into_iter().flatten().flatten() {
                    walk(&e.path(), format!("{name}/{}", e.file_name().to_string_lossy()), v, max);
                }
            }
            _ => {}
        }
    }
    let mut v = vec![];
    for (p, name) in crate::archive::top_names(src) {
        walk(&p, name, &mut v, max);
    }
    v
}
