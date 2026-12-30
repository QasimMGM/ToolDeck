//! A folder's colour in File Explorer: an icon named in the folder's hidden `desktop.ini`.
//! Everything else in that file is kept, and nothing is written unless the user asked for it.

use crate::err::{Fail, Res};
use crate::fsutil;
use std::fs;
use std::path::Path;

const ICONS: [(&str, &[u8]); 7] = [
    ("red", include_bytes!("../folders/red.ico")),
    ("orange", include_bytes!("../folders/orange.ico")),
    ("green", include_bytes!("../folders/green.ico")),
    ("blue", include_bytes!("../folders/blue.ico")),
    ("violet", include_bytes!("../folders/violet.ico")),
    ("pink", include_bytes!("../folders/pink.ico")),
    ("grey", include_bytes!("../folders/grey.ico")),
];
/// An icon that was there before is put behind this mark, and comes back when the colour goes.
const KEEP: &str = ";ToolDeck kept ";
/// How our own line is told from an icon that somebody else chose.
const OURS: &str = "ToolDeck\\folders\\";

/// No colour takes our icon away again. `store`: where the icon files are kept.
pub fn set(dir: &Path, color: Option<&str>, store: &Path) -> Res<()> {
    let bad = |e: std::io::Error| Fail::io(&e, dir);
    if !fsutil::is_real_dir(dir) {
        // A folder that is gone needs nothing taken away.
        return if color.is_none() { Ok(()) } else { Err(Fail::at("notfound", dir)) };
    }
    let ini = dir.join("desktop.ini");
    let old = read(&ini);
    let line = match color {
        None => None,
        Some(_) if fsutil::is_protected(dir) => return Err(Fail::at("protected", dir)),
        Some(c) => {
            let (_, b) = ICONS.iter().find(|x| x.0 == c).ok_or_else(|| Fail::new("args", c))?;
            let f = store.join(format!("{c}.ico"));
            if fs::read(&f).ok().as_deref() != Some(*b) {
                fs::create_dir_all(store).map_err(bad)?;
                fs::write(&f, b).map_err(bad)?;
            }
            Some(format!("IconResource={},0", f.to_string_lossy()))
        }
    };
    let new = edit(&old, line.as_deref());
    if new == old {
        return Ok(());
    }
    look(&ini, false);
    if new.trim().is_empty() {
        fs::remove_file(&ini).map_err(bad)?;
        fsutil::clear_readonly(dir);
    } else {
        let mut b = vec![0xff, 0xfe];
        new.encode_utf16().for_each(|u| b.extend(u.to_le_bytes()));
        fs::write(&ini, b).map_err(bad)?;
        look(&ini, true);
        // Explorer reads desktop.ini only in folders with this mark; for a folder it protects nothing.
        if let Ok(m) = fs::metadata(dir) {
            let mut p = m.permissions();
            p.set_readonly(cfg!(windows));
            let _ = fs::set_permissions(dir, p);
        }
    }
    tell(dir);
    Ok(())
}

fn read(ini: &Path) -> String {
    let b = fs::read(ini).unwrap_or_default();
    match encoding_rs::Encoding::for_bom(&b) {
        Some((e, _)) => e.decode(&b).0.into_owned(),
        None => match std::str::from_utf8(&b) {
            Ok(s) => s.into(),
            Err(_) => encoding_rs::WINDOWS_1256.decode(&b).0.into_owned(),
        },
    }
}

/// Puts `line` into the [.ShellClassInfo] section in place of the icon that is there, or takes only
/// our own icon out.
fn edit(old: &str, line: Option<&str>) -> String {
    let mut out: Vec<String> = vec![];
    let (mut inside, mut done) = (false, line.is_none());
    for l in old.lines() {
        let low = l.trim().to_lowercase();
        if low.starts_with('[') {
            inside = low == "[.shellclassinfo]";
            out.push(l.into());
            if inside && !done {
                out.extend(line.map(String::from));
                done = true;
            }
            continue;
        }
        let icon = ["iconresource", "iconfile", "iconindex"].iter().any(|k| low.split('=').next().is_some_and(|x| x.trim() == *k));
        if inside && icon && l.contains(OURS) {
            continue;
        }
        if inside && icon && line.is_some() {
            out.push(format!("{KEEP}{l}"));
            continue;
        }
        if let (None, Some(kept)) = (line, l.strip_prefix(KEEP).filter(|_| inside && old.contains(OURS))) {
            out.push(kept.into());
            continue;
        }
        out.push(l.into());
    }
    if !done {
        out.insert(0, "[.ShellClassInfo]".into());
        out.insert(1, line.unwrap_or_default().into());
    }
    if line.is_none() && out.iter().all(|l| l.trim().is_empty() || l.trim().eq_ignore_ascii_case("[.ShellClassInfo]")) {
        return if old.contains(OURS) { String::new() } else { old.into() };
    }
    if line.is_none() && !old.contains(OURS) {
        return old.into();
    }
    out.join("\r\n") + "\r\n"
}

#[cfg(windows)]
fn look(ini: &Path, on: bool) {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_SYSTEM};
    let w = fsutil::wide(ini);
    let _ = unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), if on { FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM } else { FILE_ATTRIBUTE_NORMAL }) };
}
#[cfg(windows)]
fn tell(dir: &Path) {
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_UPDATEITEM, SHCNF_PATHW};
    let w = fsutil::wide(dir);
    unsafe { SHChangeNotify(SHCNE_UPDATEITEM, SHCNF_PATHW, Some(w.as_ptr().cast()), None) };
}
#[cfg(not(windows))]
fn look(_: &Path, _: bool) {}
#[cfg(not(windows))]
fn tell(_: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    const I: &str = "IconResource=C:\\x\\ToolDeck\\folders\\blue.ico,0";
    #[test]
    fn ini() {
        let a = edit("", Some(I));
        assert_eq!(a, format!("[.ShellClassInfo]\r\n{I}\r\n"));
        assert_eq!((edit(&a, Some(I)), edit(&a, None)), (a.clone(), String::new()));
        let other = "[ViewState]\r\nMode=\r\n[.ShellClassInfo]\r\nLocalizedResourceName=المستندات\r\nIconFile=a.ico\r\nIconIndex=2\r\n";
        let b = edit(other, Some(I));
        assert_eq!(b, format!("[ViewState]\r\nMode=\r\n[.ShellClassInfo]\r\n{I}\r\nLocalizedResourceName=المستندات\r\n;ToolDeck kept IconFile=a.ico\r\n;ToolDeck kept IconIndex=2\r\n"));
        assert_eq!(edit(&edit(&b, Some(&I.replace("blue", "red"))), None), other);
        // An icon that is not ours stays.
        assert_eq!(edit(other, None), other);
    }
    #[test]
    fn on_disk() {
        let d = std::env::temp_dir().join(format!("tdicon_{}", std::process::id()));
        let f = d.join("مجلد");
        fs::create_dir_all(&f).unwrap();
        let store = d.join("ToolDeck\\folders\\");
        set(&f, Some("green"), &store).unwrap();
        assert!(read(&f.join("desktop.ini")).contains("green.ico,0"));
        set(&f, Some("red"), &store).unwrap();
        assert!(!read(&f.join("desktop.ini")).contains("green"));
        assert_eq!(set(&f, Some("beige"), &store).unwrap_err().code, "args");
        set(&f, None, &store).unwrap();
        assert!(!f.join("desktop.ini").exists());
        fs::remove_dir_all(&d).unwrap();
        assert!(set(&f, None, &store).is_ok() && set(&f, Some("red"), &store).is_err());
    }
}
