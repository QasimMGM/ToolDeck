use crate::err::{Fail, Res};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// True when something has this name, even a broken link.
pub fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}

/// A folder we may walk into. Links and junctions are never followed.
pub fn is_real_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).map(|m| m.is_dir() && !m.file_type().is_symlink()).unwrap_or(false)
}

/// Windows file names ignore letter case.
pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        norm(a) == norm(b)
    } else {
        a == b
    }
}
/// The path as Windows itself writes it: short names (`RUNNER~1`) and junctions are resolved, for the
/// part of the path that still exists. The last name stays as it is.
pub fn full_path(p: &Path) -> std::path::PathBuf {
    let mut rest = vec![];
    let mut at = p;
    while let (Some(up), Some(name)) = (at.parent(), at.file_name()) {
        rest.push(name);
        if let Ok(c) = std::fs::canonicalize(up) {
            let s = c.to_string_lossy();
            let base = match (s.strip_prefix("\\\\?\\UNC\\"), s.strip_prefix("\\\\?\\")) {
                (Some(x), _) => std::path::PathBuf::from(format!("\\\\{x}")),
                (_, Some(x)) => std::path::PathBuf::from(x),
                _ => c,
            };
            return rest.iter().rev().fold(base, |a, n| a.join(n));
        }
        at = up;
    }
    p.into()
}
fn norm(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    let s = s.strip_prefix("\\\\?\\").unwrap_or(&s).to_string();
    if s.len() > 3 { s.trim_end_matches('\\').to_string() } else { s }
}

/// Is `child` the same as `parent` or somewhere under it?
pub fn is_inside(child: &Path, parent: &Path) -> bool {
    if cfg!(windows) {
        let (c, p) = (norm(child), norm(parent));
        c == p || c.starts_with(&(p.trim_end_matches('\\').to_string() + "\\"))
    } else {
        child.starts_with(parent)
    }
}

/// Folders that Windows or the user's account can not live without.
pub fn is_protected(p: &Path) -> bool {
    if p.parent().is_none() {
        return true;
    }
    let var = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let mut keep: Vec<PathBuf> =
        ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData", "USERPROFILE"].iter().filter_map(|k| var(k)).collect();
    if let Some(w) = var("SystemRoot") {
        keep.extend(["System32", "SysWOW64", "WinSxS"].map(|d| w.join(d)));
    }
    if let Some(users) = var("USERPROFILE").and_then(|u| u.parent().map(Path::to_path_buf)) {
        keep.push(users);
    }
    // The same folder can be written another way, such as C:\PROGRA~1. Removing a link to it is harmless.
    let real = if is_real_dir(p) { fs::canonicalize(p).ok() } else { None };
    keep.iter().any(|k| same_path(k, p) || real.as_ref().is_some_and(|r| same_path(k, r)))
}

pub fn check_name(name: &str) -> Res<()> {
    let bad = name.is_empty()
        || name == "."
        || name == ".."
        || name.chars().any(|c| (c as u32) < 32 || "<>:\"/\\|?*".contains(c))
        || name.ends_with('.')
        || name.ends_with(' ');
    if bad {
        return Err(Fail::new("badname", name));
    }
    if name.encode_utf16().count() > 255 {
        return Err(Fail::new("toolong", name));
    }
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = stem.len() == 4
        && (stem.starts_with("COM") || stem.starts_with("LPT"))
        && matches!(stem.as_bytes()[3], b'1'..=b'9');
    if numbered || ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) {
        return Err(Fail::new("reserved", name));
    }
    Ok(())
}

/// `name.ext` -> `name (2).ext`, `name (3).ext`... the first one that is free.
pub fn free_name(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let p = dir.join(name);
    if !exists(&p) {
        return p;
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 && !is_dir => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let (base, start) = split_number(stem);
    let mut n = start;
    loop {
        let p = dir.join(format!("{base} ({n}){ext}"));
        if !exists(&p) {
            return p;
        }
        n += 1;
    }
}
fn split_number(stem: &str) -> (&str, u32) {
    if let Some(i) = stem.rfind(" (") {
        if let Some(n) = stem[i + 2..].strip_suffix(')').and_then(|d| d.parse::<u32>().ok()) {
            if i > 0 && n < 100_000 {
                return (&stem[..i], n + 1);
            }
        }
    }
    (stem, 2)
}

#[cfg(windows)]
pub fn wide(p: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    let s = p.to_string_lossy();
    let need = p.as_os_str().len() >= 240 && !s.starts_with("\\\\?\\");
    let mut v: Vec<u16> = Vec::new();
    if need {
        if s.starts_with("\\\\") {
            v.extend("\\\\?\\UNC\\".encode_utf16());
            v.extend(p.as_os_str().encode_wide().skip(2));
        } else {
            v.extend("\\\\?\\".encode_utf16());
            v.extend(p.as_os_str().encode_wide());
        }
    } else {
        v.extend(p.as_os_str().encode_wide());
    }
    for c in v.iter_mut() {
        if *c == b'/' as u16 {
            *c = b'\\' as u16;
        }
    }
    v.push(0);
    v
}

/// Rename that fails when the target exists. (The standard library one overwrites silently.)
#[cfg(windows)]
pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS};
    let (a, b) = (wide(from), wide(to));
    unsafe { MoveFileExW(PCWSTR(a.as_ptr()), PCWSTR(b.as_ptr()), MOVE_FILE_FLAGS(0)) }.map_err(win_io)
}
#[cfg(not(windows))]
pub fn rename_noreplace(from: &Path, to: &Path) -> io::Result<()> {
    if exists(to) {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists));
    }
    fs::rename(from, to)
}

#[cfg(windows)]
pub fn win_io(e: windows::core::Error) -> io::Error {
    let c = e.code().0 as u32;
    if (c >> 16) == 0x8007 { io::Error::from_raw_os_error((c & 0xffff) as i32) } else { io::Error::other(e.message()) }
}

pub fn rename_item(path: &Path, name: &str) -> Res<PathBuf> {
    check_name(name)?;
    let to = path.parent().ok_or_else(|| Fail::at("denied", path))?.join(name);
    if to == path {
        return Ok(to);
    }
    if exists(&to) && !same_path(path, &to) {
        return Err(Fail::at("exists", &to));
    }
    rename_noreplace(path, &to).map_err(|e| Fail::io(&e, path))?;
    Ok(to)
}

pub fn new_folder(dir: &Path, name: &str) -> Res<PathBuf> {
    check_name(name)?;
    let p = free_name(dir, name, true);
    fs::create_dir(&p).map_err(|e| Fail::io(&e, &p))?;
    Ok(p)
}

pub fn clear_readonly(p: &Path) {
    if let Ok(m) = fs::symlink_metadata(p) {
        let mut perm = m.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(p, perm);
        }
    }
}

/// Deletes one file or one link, never what a link points to.
pub fn remove_leaf(p: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(p)?;
    let del = || if is_dir_link(&m) { fs::remove_dir(p) } else { fs::remove_file(p) };
    match del() {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied && m.permissions().readonly() => {
            clear_readonly(p);
            del()
        }
        r => r,
    }
}
#[cfg(windows)]
pub fn is_dir_link(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x10 != 0
}
#[cfg(not(windows))]
pub fn is_dir_link(_m: &fs::Metadata) -> bool {
    false
}

pub fn remove_empty_dir(p: &Path) -> io::Result<()> {
    match fs::remove_dir(p) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            clear_readonly(p);
            fs::remove_dir(p)
        }
        r => r,
    }
}

/// Same drive, so a move is only a rename?
pub fn same_volume(a: &Path, b: &Path) -> bool {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::GetVolumePathNameW;
        let vol = |p: &Path| {
            let w = wide(p);
            let mut buf = vec![0u16; 1024];
            unsafe { GetVolumePathNameW(PCWSTR(w.as_ptr()), &mut buf) }.ok()?;
            let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
            Some(String::from_utf16_lossy(&buf[..n]).to_lowercase().replace("\\\\?\\", ""))
        };
        match (vol(a), vol(b)) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        }
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::MetadataExt;
        match (fs::symlink_metadata(a), fs::metadata(b)) {
            (Ok(x), Ok(y)) => x.dev() == y.dev(),
            _ => false,
        }
    }
}

pub fn free_space(dir: &Path) -> Option<u64> {
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let w = wide(dir);
        let mut n = 0u64;
        unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut n), None, None) }.ok()?;
        Some(n)
    }
    #[cfg(not(windows))]
    {
        let _ = dir;
        None
    }
}
