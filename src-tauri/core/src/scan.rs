//! Listing a folder with the number that the file system gives each item, and changes on a drive.

use std::io;
use std::path::Path;

pub struct Ent {
    pub name: String,
    pub id: u64,
    pub size: u64,
    /// Seconds since 1970.
    pub time: u32,
    pub flags: u8,
}

pub fn list(p: &Path) -> io::Result<Vec<Ent>> {
    sys::list(p).map(|x| x.1)
}
/// The same, with the folder's own number (0 when the drive does not say).
pub fn list_with_id(p: &Path) -> io::Result<(u64, Vec<Ent>)> {
    sys::list(p)
}

/// The number of the folder itself, which is how the change journal names it (0: unknown).
pub fn id_of(p: &Path) -> u64 {
    sys::id_of(p)
}

/// Where the reading of a drive's change journal stands.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Mark {
    pub journal: u64,
    pub next: i64,
}

/// The present end of the journal; nothing where there is none.
pub fn mark(root: &Path) -> Option<Mark> {
    sys::mark(root)
}

pub enum Changes {
    /// Folders in which something was added, removed or renamed; folders with only new content; the new mark.
    Known(Vec<u64>, Vec<u64>, Mark),
    /// The journal does not reach back that far.
    Lost,
}
pub fn changes(root: &Path, from: Mark) -> Changes {
    sys::changes(root, from).unwrap_or(Changes::Lost)
}

/// Reads one buffer of USN_RECORD_V2 (after its first 8 bytes) into parent folder -> "names changed".
#[cfg_attr(not(windows), allow(dead_code))]
fn records(b: &[u8], out: &mut std::collections::HashMap<u64, bool>) {
    const DATA_ONLY: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0004 | 0x0000_0010 | 0x0000_0020 | 0x0000_0040 | 0x0000_8000 | 0x8000_0000;
    const NAMES: u32 = 0x0000_0100 | 0x0000_0200 | 0x0000_1000 | 0x0000_2000;
    let mut at = 0;
    while at + 60 <= b.len() {
        let u32_at = |o: usize| u32::from_le_bytes(b[at + o..at + o + 4].try_into().unwrap());
        let len = u32_at(0) as usize;
        if len < 60 || at + len > b.len() {
            break;
        }
        if u32_at(4) & 0xffff == 2 {
            let up = u64::from_le_bytes(b[at + 16..at + 24].try_into().unwrap());
            let why = u32_at(40);
            if why & NAMES != 0 {
                out.insert(up, true);
            } else if why & DATA_ONLY != 0 {
                out.entry(up).or_insert(false);
            }
        }
        at += len;
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use std::collections::HashMap;
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{FileIdBothDirectoryInfo, GetFileInformationByHandleEx};
    use windows::Win32::System::Ioctl::{FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL};
    use windows::Win32::System::IO::DeviceIoControl;

    const EPOCH: i64 = 11_644_473_600;
    const FOLDERS_TOO: u32 = 0x0200_0000;

    fn open(p: &Path, access: u32) -> io::Result<std::fs::File> {
        std::fs::OpenOptions::new().access_mode(access).share_mode(7).custom_flags(FOLDERS_TOO).open(p)
    }

    pub fn list(p: &Path) -> io::Result<(u64, Vec<Ent>)> {
        // FILE_LIST_DIRECTORY and SYNCHRONIZE. The names, sizes, dates and numbers all come in one answer.
        let w = crate::fsutil::wide(p);
        let long = String::from_utf16_lossy(&w[..w.len() - 1]);
        let f = open(Path::new(&long), 0x0010_0001)?;
        let mut buf = vec![0u64; 8192];
        let mut out = vec![];
        let mut own = 0;
        loop {
            let r = unsafe { GetFileInformationByHandleEx(HANDLE(f.as_raw_handle()), FileIdBothDirectoryInfo, buf.as_mut_ptr().cast(), 65536) };
            if let Err(e) = r {
                let e = crate::fsutil::win_io(e);
                return match e.raw_os_error() {
                    Some(18) => Ok((own, out)),
                    // Some drives answer "not found" for a folder with nothing in it.
                    Some(2) if out.is_empty() => Ok((own, out)),
                    _ => Err(e),
                };
            }
            let b = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), 65536) };
            let mut at = 0usize;
            loop {
                let u32_at = |o: usize| u32::from_le_bytes(b[at + o..at + o + 4].try_into().unwrap());
                let i64_at = |o: usize| i64::from_le_bytes(b[at + o..at + o + 8].try_into().unwrap());
                let n = (u32_at(60) as usize).min(65536 - at - 104);
                let u: Vec<u16> = b[at + 104..at + 104 + n].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                let attr = u32_at(56);
                let name = String::from_utf16_lossy(&u);
                if name == "." {
                    own = i64_at(96) as u64;
                }
                if name != "." && name != ".." {
                    // A link has a tag with this bit; the folders of OneDrive have other tags and are real.
                    let link = attr & 0x400 != 0 && u32_at(64) & 0x2000_0000 != 0;
                    let flags = (attr >> 4 & 1) | (attr & 2) | (attr & 4) | (link as u32) << 3 | (attr & 1) << 4;
                    out.push(Ent {
                        name,
                        id: i64_at(96) as u64,
                        size: if attr & 16 != 0 { 0 } else { i64_at(40) as u64 },
                        time: (i64_at(24) / 10_000_000 - EPOCH).clamp(0, u32::MAX as i64) as u32,
                        flags: flags as u8,
                    });
                }
                match u32_at(0) as usize {
                    0 => break,
                    n if at + n + 104 > 65536 => break,
                    n => at += n,
                }
            }
        }
    }

    pub fn id_of(p: &Path) -> u64 {
        use windows::Win32::Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION};
        let mut i = BY_HANDLE_FILE_INFORMATION::default();
        let Ok(f) = open(p, 0x80) else { return 0 };
        match unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut i) } {
            Ok(()) => (i.nFileIndexHigh as u64) << 32 | i.nFileIndexLow as u64,
            Err(_) => 0,
        }
    }

    fn control(f: &std::fs::File, code: u32, input: &[u64], out: &mut [u64]) -> Option<usize> {
        let mut n = 0u32;
        let i = (!input.is_empty()).then_some(input.as_ptr().cast());
        unsafe {
            DeviceIoControl(HANDLE(f.as_raw_handle()), code, i, (input.len() * 8) as u32, Some(out.as_mut_ptr().cast()), (out.len() * 8) as u32, Some(&mut n), None)
        }
        .ok()?;
        Some(n as usize)
    }

    /// A handle is held only while asking, so that a drive can be removed at any time. Neither way
    /// of opening needs administrator rights.
    fn ask(root: &Path) -> Option<(std::fs::File, [u64; 7])> {
        let drive = root.to_string_lossy().trim_end_matches('\\').to_string();
        for (p, access) in [(root.to_path_buf(), 0x80), (format!("\\\\.\\{drive}").into(), 0x20)] {
            if let Ok(f) = open(&p, access) {
                let mut d = [0u64; 7];
                if control(&f, FSCTL_QUERY_USN_JOURNAL, &[], &mut d).is_some_and(|n| n >= 24) {
                    return Some((f, d));
                }
            }
        }
        None
    }

    pub fn mark(root: &Path) -> Option<Mark> {
        let (_, d) = ask(root)?;
        let m = Mark { journal: d[0], next: d[2] as i64 };
        // Reading has to work too, not only asking.
        matches!(changes(root, m), Some(Changes::Known(..))).then_some(m)
    }

    pub fn changes(root: &Path, from: Mark) -> Option<Changes> {
        let (f, d) = ask(root)?;
        let (first, end) = (d[1] as i64, d[2] as i64);
        if d[0] != from.journal || from.next < first || from.next > end {
            return Some(Changes::Lost);
        }
        let mut seen: HashMap<u64, bool> = HashMap::new();
        let mut buf = vec![0u64; 16384];
        let mut at = from.next;
        while at < end || at == from.next {
            // StartUsn, ReasonMask + ReturnOnlyOnClose, Timeout, BytesToWaitFor, UsnJournalID
            let n = control(&f, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, &[at as u64, 0xffff_ffff, 0, 0, d[0]], &mut buf)?;
            let b = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), n.min(buf.len() * 8)) };
            if n < 8 {
                break;
            }
            records(&b[8..], &mut seen);
            let next = buf[0] as i64;
            if next <= at {
                break;
            }
            at = next;
        }
        let (names, data): (Vec<_>, Vec<_>) = seen.into_iter().partition(|x| x.1);
        let ids = |v: Vec<(u64, bool)>| v.into_iter().map(|x| x.0).collect();
        Some(Changes::Known(ids(names), ids(data), Mark { journal: d[0], next: at }))
    }
}

#[cfg(not(windows))]
mod sys {
    use super::*;
    use std::os::unix::fs::MetadataExt;
    pub fn list(p: &Path) -> io::Result<(u64, Vec<Ent>)> {
        let own = std::fs::metadata(p)?.ino();
        let mut v = vec![];
        for e in std::fs::read_dir(p)?.flatten() {
            let Ok(m) = e.metadata() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            let f = crate::list::flags(&name, &m) as u8;
            v.push(Ent { name, id: m.ino(), size: if f & 1 != 0 { 0 } else { m.len() }, time: (crate::list::millis(m.modified()) / 1000) as u32, flags: f });
        }
        Ok((own, v))
    }
    pub fn id_of(p: &Path) -> u64 {
        std::fs::metadata(p).map(|m| m.ino()).unwrap_or(0)
    }
    #[cfg(not(feature = "faketrash"))]
    pub fn mark(_: &Path) -> Option<Mark> {
        None
    }
    #[cfg(not(feature = "faketrash"))]
    pub fn changes(_: &Path, _: Mark) -> Option<Changes> {
        None
    }

    // For tests: a stand-in for the change journal of Windows. Like the real one it names only the
    // numbers of the folders that changed, the given root included.
    #[cfg(feature = "faketrash")]
    type Shot = std::collections::HashMap<u64, (Vec<(String, u64)>, Vec<(u64, u32)>)>;
    #[cfg(feature = "faketrash")]
    static SHOTS: std::sync::Mutex<Vec<Shot>> = std::sync::Mutex::new(vec![]);
    #[cfg(feature = "faketrash")]
    fn shot(p: &Path, out: &mut Shot) {
        let Ok((id, mut v)) = list(p) else { return };
        v.sort_by(|a, b| a.name.cmp(&b.name));
        v.iter().filter(|e| e.flags & 9 == 1).for_each(|e| shot(&p.join(&e.name), out));
        out.insert(id, (v.iter().map(|e| (e.name.clone(), e.id)).collect(), v.iter().map(|e| (e.size, e.time)).collect()));
    }
    #[cfg(feature = "faketrash")]
    pub fn mark(root: &Path) -> Option<Mark> {
        let mut now = Shot::new();
        shot(root, &mut now);
        let mut s = SHOTS.lock().unwrap();
        s.push(now);
        Some(Mark { journal: 1, next: s.len() as i64 - 1 })
    }
    #[cfg(feature = "faketrash")]
    pub fn changes(root: &Path, from: Mark) -> Option<Changes> {
        let next = mark(root)?;
        let s = SHOTS.lock().unwrap();
        let (old, new) = (s.get(from.next as usize)?, &s[next.next as usize]);
        let (mut names, mut data) = (vec![], vec![]);
        for id in old.keys().chain(new.keys()) {
            match (old.get(id), new.get(id)) {
                (Some(a), Some(b)) if a == b => {}
                (Some(a), Some(b)) if a.0 == b.0 => data.push(*id),
                _ => names.push(*id),
            }
        }
        Some(Changes::Known(names, data, next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn journal_records() {
        let rec = |up: u64, why: u32, ver: u16| {
            let mut b = vec![0u8; 64];
            b[..4].copy_from_slice(&64u32.to_le_bytes());
            b[4..6].copy_from_slice(&ver.to_le_bytes());
            b[16..24].copy_from_slice(&up.to_le_bytes());
            b[40..44].copy_from_slice(&why.to_le_bytes());
            b
        };
        let mut b = [rec(5, 0x100, 2), rec(6, 2, 2), rec(5, 2, 2), rec(6, 0x8000_0002, 2), rec(7, 0x2000, 2), rec(8, 0x100, 3), rec(9, 0x800, 2)].concat();
        b.extend([200, 0, 0, 0, 2]); // a record cut in the middle
        let mut m = std::collections::HashMap::new();
        records(&b, &mut m);
        let mut v: Vec<_> = m.into_iter().collect();
        v.sort();
        assert_eq!(v, [(5, true), (6, false), (7, true)]);
    }
}
