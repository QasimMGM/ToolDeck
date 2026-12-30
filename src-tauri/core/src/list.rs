use crate::err::{Fail, Res};
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

pub const DIR: u32 = 1;
pub const HIDDEN: u32 = 2;
pub const SYSTEM: u32 = 4;
pub const LINK: u32 = 8;
pub const READONLY: u32 = 16;

/// Columns instead of one object per file: far less text for very large folders.
#[derive(Serialize, Default)]
pub struct Listing {
    pub path: String,
    pub n: Vec<String>,
    pub s: Vec<u64>,
    pub m: Vec<i64>,
    pub f: Vec<u32>,
    pub stamp: i64,
}

pub fn millis(t: std::io::Result<std::time::SystemTime>) -> i64 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn flags(name: &str, m: &fs::Metadata) -> u32 {
    let mut f = 0;
    let link = m.file_type().is_symlink();
    if m.is_dir() || (link && crate::fsutil::is_dir_link(m)) {
        f |= DIR;
    }
    if link {
        f |= LINK;
    }
    if m.permissions().readonly() {
        f |= READONLY;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let a = m.file_attributes();
        if a & 2 != 0 {
            f |= HIDDEN;
        }
        if a & 4 != 0 {
            f |= SYSTEM;
        }
        let _ = name;
    }
    #[cfg(not(windows))]
    if name.starts_with('.') {
        f |= HIDDEN;
    }
    f
}

pub fn list(path: &Path) -> Res<Listing> {
    let mut l = Listing { path: path.to_string_lossy().into(), stamp: stamp(path), ..Default::default() };
    let rd = fs::read_dir(path).map_err(|e| Fail::io(&e, path))?;
    for e in rd.flatten() {
        // On Windows this data came with the listing itself, so there is no extra disk access.
        let Ok(m) = e.metadata() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        let f = flags(&name, &m);
        l.s.push(if f & DIR != 0 { 0 } else { m.len() });
        l.m.push(millis(m.modified()));
        l.f.push(f);
        l.n.push(name);
    }
    Ok(l)
}

pub fn list_json(path: &Path) -> Res<String> {
    serde_json::to_string(&list(path)?).map_err(|e| Fail::new("other", &e.to_string()))
}

/// Changes whenever something is added, removed or renamed in the folder.
pub fn stamp(path: &Path) -> i64 {
    fs::metadata(path).map(|m| millis(m.modified())).unwrap_or(-1)
}

pub fn stat(path: &Path) -> Res<Value> {
    let m = fs::symlink_metadata(path).map_err(|e| Fail::io(&e, path))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.to_string_lossy().into());
    let mut f = flags(&name, &m);
    if m.file_type().is_symlink() && path.is_dir() {
        f |= DIR;
    }
    Ok(json!({ "path": path.to_string_lossy(), "name": name, "size": m.len(), "mtime": millis(m.modified()),
        "ctime": millis(m.created()), "flags": f }))
}
