//! Archives: what is inside, taking everything out, and making new ones.
//!
//! Rules:
//! * everything is unpacked into a hidden folder first and moved to its place when it is complete,
//!   so a cancelled or broken job leaves nothing behind and nothing is ever overwritten;
//! * a name inside an archive can never lead out of that folder, and links are not created;
//! * a file that came from the internet stays marked so after unpacking.

use crate::err::{Fail, Res};
use crate::fsutil;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Comp {
    None,
    Gz,
    Bz2,
    Xz,
    Zst,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Zip,
    Seven,
    Rar,
    Tar(Comp),
    /// One compressed file, without names inside.
    One(Comp),
}

/// Why an archive could not be read to its end.
#[derive(Debug)]
pub enum Stop {
    /// The user stopped the job.
    User,
    /// A password is needed (false), or the one given is wrong (true).
    Password(bool),
    Fail(Fail),
}
type Go<T> = Result<T, Stop>;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    /// Seconds since 1970, 0 when unknown.
    pub time: i64,
    pub locked: bool,
}

/// Where unpacked things go.
pub trait Out {
    /// A folder, also an empty one.
    fn dir(&mut self, name: &str, time: i64) -> Go<()>;
    /// Starts a file; false: it is left out, and no data is wanted.
    fn begin(&mut self, name: &str, time: i64) -> Go<bool>;
    fn data(&mut self, b: &[u8]) -> Go<()>;
    /// The file is complete.
    fn end(&mut self) -> Go<()>;
    /// The file is broken, and what was written of it goes away.
    fn broken(&mut self, name: &str, f: Fail);
    /// A second name for a file that is already unpacked.
    fn same_as(&mut self, name: &str, old: &str) -> Go<()>;
    fn left_out(&mut self, name: &str, why: &str);
    /// Has any locked file come out right yet? Then the password is right.
    fn proven(&self) -> bool;
    fn prove(&mut self);
}

// --- opening ---------------------------------------------------------------------------------

/// `name.7z.001`, `name.7z.002`... read as one file.
struct Parts {
    files: Vec<(File, u64)>,
    len: u64,
    pos: u64,
}
impl Read for Parts {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let mut at = self.pos;
        for (f, n) in &mut self.files {
            if at < *n {
                f.seek(SeekFrom::Start(at))?;
                let want = b.len().min((*n - at) as usize);
                let k = f.read(&mut b[..want])?;
                self.pos += k as u64;
                return Ok(k);
            }
            at -= *n;
        }
        Ok(0)
    }
}
impl Seek for Parts {
    fn seek(&mut self, s: SeekFrom) -> io::Result<u64> {
        let p = match s {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::End(n) => self.len as i64 + n,
            SeekFrom::Current(n) => self.pos as i64 + n,
        };
        self.pos = u64::try_from(p).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        Ok(self.pos)
    }
}
trait Src: Read + Seek + Send {}
impl<T: Read + Seek + Send> Src for T {}
type Input = BufReader<Box<dyn Src>>;

fn open(p: &Path) -> io::Result<Input> {
    let name = p.to_string_lossy();
    let f: Box<dyn Src> = match name.strip_suffix(".001") {
        Some(stem) => {
            let mut files = vec![];
            let mut len = 0;
            for i in 1.. {
                let Ok(f) = File::open(format!("{stem}.{i:03}")) else { break };
                let n = f.metadata()?.len();
                files.push((f, n));
                len += n;
            }
            Box::new(Parts { files, len, pos: 0 })
        }
        None => Box::new(File::open(p)?),
    };
    Ok(BufReader::with_capacity(1 << 17, f))
}

fn unpacker<'a>(c: Comp, r: impl Read + 'a) -> io::Result<Box<dyn Read + 'a>> {
    Ok(match c {
        Comp::None => Box::new(r),
        Comp::Gz => Box::new(flate2::read::MultiGzDecoder::new(r)),
        Comp::Bz2 => Box::new(bzip2::read::MultiBzDecoder::new(r)),
        Comp::Xz => Box::new(lzma_rust2::XzReader::new(r, true)),
        Comp::Zst => Box::new(zstd::stream::read::Decoder::new(r)?),
    })
}

/// By the first bytes, not by the name.
pub fn kind(p: &Path) -> Res<Kind> {
    let e = |e: io::Error| Fail::io(&e, p);
    let mut r = open(p).map_err(e)?;
    let mut h = [0u8; 512];
    let n = full(&mut r, &mut h).map_err(e)?;
    let h = &h[..n];
    let is_tar = |h: &[u8]| h.len() == 512 && &h[257..262] == b"ustar";
    if h.starts_with(b"PK\x03\x04") || h.starts_with(b"PK\x05\x06") || h.starts_with(b"PK\x07\x08") {
        return Ok(Kind::Zip);
    }
    if h.starts_with(b"7z\xBC\xAF\x27\x1C") {
        return Ok(Kind::Seven);
    }
    if h.starts_with(b"Rar!\x1A\x07") {
        return Ok(Kind::Rar);
    }
    if is_tar(h) {
        return Ok(Kind::Tar(Comp::None));
    }
    let c = if h.starts_with(b"\x1F\x8B") {
        Comp::Gz
    } else if h.starts_with(b"BZh") {
        Comp::Bz2
    } else if h.starts_with(b"\xFD7zXZ\0") {
        Comp::Xz
    } else if h.starts_with(b"\x28\xB5\x2F\xFD") {
        Comp::Zst
    } else {
        return Err(Fail::at("notarchive", p));
    };
    r.seek(SeekFrom::Start(0)).map_err(e)?;
    let mut inside = [0u8; 512];
    let n = unpacker(c, r).and_then(|mut u| full(&mut u, &mut inside)).unwrap_or(0);
    Ok(if is_tar(&inside[..n]) { Kind::Tar(c) } else { Kind::One(c) })
}
fn full(r: &mut impl Read, b: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < b.len() {
        match r.read(&mut b[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(n)
}

/// For a set of volumes, the one to begin with.
pub fn first_volume(p: &Path) -> PathBuf {
    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let low = name.to_ascii_lowercase();
    if let Some(i) = low.strip_suffix(".rar").and_then(|s| s.rfind(".part")).filter(|i| low[i + 5..low.len() - 4].bytes().all(|c| c.is_ascii_digit())) {
        let digits = low.len() - 4 - (i + 5);
        for d in [digits, 1, 2, 3] {
            let f = p.with_file_name(format!("{}{:0d$}{}", &name[..i + 5], 1, &name[name.len() - 4..]));
            if d > 0 && f.exists() {
                return f;
            }
        }
    }
    p.into()
}

/// The name for a folder that holds the content: `a.tar.gz` -> `a`, `b.part1.rar` -> `b`.
pub fn stem(p: &Path) -> String {
    let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut s = n.as_str();
    for _ in 0..2 {
        let Some(i) = s.rfind('.').filter(|i| *i > 0) else { break };
        let e = s[i + 1..].to_ascii_lowercase();
        let known = ["zip", "7z", "rar", "tar", "tgz", "gz", "bz2", "tbz", "tbz2", "xz", "txz", "zst", "tzst", "001"].contains(&e.as_str());
        let part = e.strip_prefix("part").is_some_and(|d| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit()));
        if !known && !part {
            break;
        }
        s = &s[..i];
    }
    let s = s.trim_end_matches(['.', ' ']);
    if s.is_empty() { "archive".into() } else { s.into() }
}

pub use crate::shared::safe;

fn damaged(p: &Path, e: &dyn std::fmt::Display) -> Stop {
    let mut f = Fail::at("damaged", p);
    f.detail = e.to_string();
    Stop::Fail(f)
}

// --- listing and unpacking, by kind -------------------------------------------------------------

/// With `out`: unpacks everything into it. Without: only lists.
pub fn read(p: &Path, pw: Option<&str>, mut out: Option<&mut dyn Out>) -> Go<Vec<Entry>> {
    let p = &first_volume(p);
    match kind(p).map_err(Stop::Fail)? {
        Kind::Zip => zip_read(p, pw, out),
        Kind::Seven => seven_read(p, pw, out),
        Kind::Rar => rar::read(p, pw, out),
        Kind::Tar(c) => tar_read(p, c, out),
        Kind::One(c) => {
            let name = {
                let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                n.rsplit_once('.').map(|x| x.0.to_string()).filter(|s| !s.is_empty()).unwrap_or(n)
            };
            let time = p.metadata().map(|m| (crate::list::millis(m.modified()) / 1000) as i64).unwrap_or(0);
            if let Some(o) = out.as_mut() {
                let r = open(p).map_err(|e| Stop::Fail(Fail::io(&e, p)))?;
                let mut u = unpacker(c, r).map_err(|e| damaged(p, &e))?;
                pour(&mut u, &name, time, *o, false)?;
            }
            Ok(vec![Entry { name, dir: false, size: 0, time, locked: false }])
        }
    }
}

/// One file from the archive to its place. A broken file is reported, and the job goes on.
/// True: it came out whole.
fn pour(r: &mut dyn Read, name: &str, time: i64, o: &mut dyn Out, locked: bool) -> Go<bool> {
    if !o.begin(name, time)? {
        return Ok(true);
    }
    let mut b = vec![0u8; 1 << 17];
    loop {
        match r.read(&mut b) {
            Ok(0) => break,
            Ok(n) => o.data(&b[..n])?,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => {
                if locked && !o.proven() {
                    return Err(Stop::Password(true));
                }
                let Stop::Fail(f) = damaged(Path::new(name), &e) else { unreachable!() };
                o.broken(name, f);
                return Ok(false);
            }
        }
    }
    o.end()?;
    if locked {
        o.prove();
    }
    Ok(true)
}

fn zip_name(f: &zip::read::ZipFile<'_, Input>) -> String {
    let raw = f.name_raw();
    match std::str::from_utf8(raw) {
        Ok(s) => s.into(),
        // Old archives keep names in the code page of the computer they were made on.
        Err(_) => oem(raw).unwrap_or_else(|| f.name().map(|c| c.into_owned()).unwrap_or_else(|_| String::from_utf8_lossy(raw).into())),
    }
}
#[cfg(windows)]
fn oem(raw: &[u8]) -> Option<String> {
    use windows::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};
    let mut b = vec![0u16; raw.len() + 1];
    let n = unsafe { MultiByteToWideChar(CP_OEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), raw, Some(&mut b)) };
    (n > 0).then(|| String::from_utf16_lossy(&b[..n as usize]))
}
#[cfg(not(windows))]
fn oem(_: &[u8]) -> Option<String> {
    None
}

fn zip_read(p: &Path, pw: Option<&str>, mut out: Option<&mut dyn Out>) -> Go<Vec<Entry>> {
    use zip::result::ZipError as Z;
    let r = open(p).map_err(|e| Stop::Fail(Fail::io(&e, p)))?;
    let mut z = zip::ZipArchive::new(r).map_err(|e| damaged(p, &e))?;
    let mut v = vec![];
    for i in 0..z.len() {
        let (e, link) = {
            let f = z.by_index_raw(i).map_err(|e| damaged(p, &e))?;
            let time = f.last_modified().map(|d| from_local([d.year() as i64, d.month() as i64, d.day() as i64, d.hour() as i64, d.minute() as i64, d.second() as i64])).unwrap_or(0);
            let name = zip_name(&f);
            // Some programs write folders with a backslash at the end.
            let dir = f.is_dir() || name.ends_with('\\');
            (Entry { dir, size: f.size(), time, locked: f.encrypted(), name }, f.is_symlink())
        };
        if let Some(o) = out.as_mut() {
            if link {
                o.left_out(&e.name, "link");
            } else if e.dir {
                o.dir(&e.name, e.time)?;
            } else if e.locked && pw.is_none() {
                return Err(Stop::Password(false));
            } else {
                let r = match (e.locked, pw) {
                    (true, Some(pw)) => z.by_index_decrypt(i, pw.as_bytes()),
                    _ => z.by_index(i),
                };
                match r {
                    Ok(mut f) => {
                        pour(&mut f, &e.name, e.time, *o, e.locked)?;
                    }
                    Err(Z::InvalidPassword) => return Err(Stop::Password(true)),
                    Err(Z::UnsupportedArchive(s)) => o.left_out(&e.name, &format!("unsupported: {s}")),
                    Err(Z::CompressionMethodNotSupported(n)) => o.left_out(&e.name, &format!("unsupported: method {n}")),
                    Err(x) => o.broken(&e.name, match damaged(Path::new(&e.name), &x) { Stop::Fail(f) => f, _ => unreachable!() }),
                }
            }
        }
        v.push(e);
    }
    Ok(v)
}

fn seven_read(p: &Path, pw: Option<&str>, out: Option<&mut dyn Out>) -> Go<Vec<Entry>> {
    use sevenz_rust2::Error as E;
    let has = pw.is_some();
    let turn = |e: E, proven: bool| match e {
        E::PasswordRequired => Stop::Password(has),
        E::MaybeBadPassword(e) if proven => damaged(p, &e),
        E::MaybeBadPassword(_) => Stop::Password(has),
        E::UnsupportedCompressionMethod(m) => Stop::Fail(Fail { path: p.to_string_lossy().into(), ..Fail::new("unsupported", &m) }),
        E::Unsupported(m) => Stop::Fail(Fail { path: p.to_string_lossy().into(), ..Fail::new("unsupported", &m) }),
        E::MaxMemLimited { .. } => Stop::Fail(Fail::at("nomemory", p)),
        e => damaged(p, &e),
    };
    let src = open(p).map_err(|e| Stop::Fail(Fail::io(&e, p)))?;
    let password: sevenz_rust2::Password = pw.map(Into::into).unwrap_or_else(sevenz_rust2::Password::empty);
    let mut z = match sevenz_rust2::ArchiveReader::new_with_memory_limit(src, password, 3 << 20) {
        Ok(z) => z,
        // A locked header that comes out as nonsense.
        Err(e @ (E::PasswordRequired | E::MaybeBadPassword(_))) => return Err(turn(e, false)),
        Err(e) if has => return Err(match e { E::UnsupportedCompressionMethod(_) | E::Unsupported(_) | E::MaxMemLimited { .. } => turn(e, false), _ => Stop::Password(true) }),
        Err(e) => return Err(turn(e, false)),
    };
    let time = |f: &sevenz_rust2::ArchiveEntry| if f.has_last_modified_date { ((u64::from(f.last_modified_date)) / 10_000_000) as i64 - 11_644_473_600 } else { 0 };
    let link = |f: &sevenz_rust2::ArchiveEntry| f.has_windows_attributes && (f.windows_attributes & 0x400 != 0 || (f.windows_attributes & 0x8000 != 0 && (f.windows_attributes >> 28) == 0xA));
    let mut locks = false;
    let v: Vec<Entry> = z.archive().files.iter().enumerate().filter(|(_, f)| !f.is_anti_item).map(|(i, f)| {
        let locked = z.archive().is_file_encrypted(i);
        locks |= locked;
        Entry { name: f.name.clone(), dir: f.is_directory, size: f.size, time: time(f), locked }
    }).collect();
    let Some(o) = out else { return Ok(v) };
    if locks && !has {
        return Err(Stop::Password(false));
    }
    let mut stop = None;
    let r = z.for_each_entries(|f, r| {
        let mut one = || -> Go<bool> {
            if f.is_anti_item {
                return Ok(true);
            }
            if link(f) {
                o.left_out(&f.name, "link");
                return Ok(true);
            }
            if f.is_directory {
                o.dir(&f.name, time(f))?;
                return Ok(true);
            }
            pour(r, &f.name, time(f), o, locks && f.has_stream)
        };
        match one() {
            // After a broken file the rest of its block can not be read.
            Ok(ok) => Ok(ok),
            Err(s) => {
                stop = Some(s);
                Err(E::Other("stop".into()))
            }
        }
    });
    if let Some(s) = stop {
        return Err(s);
    }
    match r {
        Ok(()) => Ok(v),
        // The checksum at the end of a block is also how a wrong password shows itself.
        Err(e) if locks && !o.proven() => Err(match e { E::UnsupportedCompressionMethod(_) | E::Unsupported(_) => turn(e, true), _ => Stop::Password(true) }),
        Err(e) => Err(turn(e, true)),
    }
}

fn tar_read(p: &Path, c: Comp, mut out: Option<&mut dyn Out>) -> Go<Vec<Entry>> {
    let r = open(p).map_err(|e| Stop::Fail(Fail::io(&e, p)))?;
    let mut t = tar::Archive::new(unpacker(c, r).map_err(|e| damaged(p, &e))?);
    let mut v = vec![];
    for f in t.entries().map_err(|e| damaged(p, &e))? {
        let mut f = f.map_err(|e| damaged(p, &e))?;
        let name = String::from_utf8_lossy(&f.path_bytes()).into_owned();
        let k = f.header().entry_type();
        let time = f.header().mtime().unwrap_or(0) as i64;
        let e = Entry { dir: k.is_dir(), size: f.size(), time, locked: false, name };
        if let Some(o) = out.as_mut() {
            if k.is_dir() {
                o.dir(&e.name, time)?;
            } else if k.is_hard_link() {
                let old = f.link_name_bytes().map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                o.same_as(&e.name, &old)?;
            } else if k.is_file() || k.is_contiguous() || k.is_gnu_sparse() {
                pour(&mut f, &e.name, time, *o, false)?;
            } else {
                o.left_out(&e.name, "link");
            }
        }
        v.push(e);
    }
    Ok(v)
}

// System libraries that the RAR code uses.
#[cfg(windows)]
#[link(name = "advapi32")]
#[link(name = "shell32")]
#[link(name = "shlwapi")]
#[link(name = "ole32")]
#[link(name = "oleaut32")]
#[link(name = "powrprof")]
#[link(name = "user32")]
unsafe extern "C" {}

/// UnRAR source code may be used in any software to handle RAR archives without limitations free of
/// charge, but cannot be used to develop RAR (WinRAR) compatible archiver and to re-create RAR
/// compression algorithm, which is proprietary. Distribution of modified UnRAR source code in separate
/// form or as a part of other software is permitted, provided that full text of this paragraph, starting
/// from "UnRAR source code" words, is included in license, or in documentation if license is not
/// available, and in source code comments of resulting package.
mod rar {
    use super::*;
    use std::os::raw::{c_int, c_uint};
    use unrar_sys as u;

    /// The library packs this structure without gaps; the one in `unrar_sys` has them, and gives wrong
    /// dates and a wrong address for the target of links.
    #[repr(C, packed)]
    struct Header {
        archive: [u8; 1024],
        archive_w: [u::WCHAR; 1024],
        file: [u8; 1024],
        file_w: [u::WCHAR; 1024],
        flags: c_uint,
        pack_size: [c_uint; 2],
        unp_size: [c_uint; 2],
        /// System, CRC, time, version, method, attributes.
        about: [c_uint; 6],
        comment: *mut u8,
        /// Comment sizes and state, dictionary, kind of hash.
        more: [c_uint; 5],
        hash: [u8; 32],
        redir: c_uint,
        redir_name: *mut u::WCHAR,
        redir_size: c_uint,
        dir_target: c_uint,
        mtime: [c_uint; 2],
        other_times: [c_uint; 4],
        archive_ex: *mut u::WCHAR,
        archive_ex_size: c_uint,
        file_ex: *mut u::WCHAR,
        file_ex_size: c_uint,
        reserved: [c_uint; 982],
    }

    struct Ctx<'a> {
        pw: Vec<u::WCHAR>,
        asked: bool,
        no_volume: bool,
        want: bool,
        out: Option<&'a mut dyn Out>,
        stop: Option<Stop>,
    }

    /// The library gives the content in pieces, and asks for passwords and further volumes.
    extern "C" fn callback(msg: u::UINT, user: u::LPARAM, p1: u::LPARAM, p2: u::LPARAM) -> c_int {
        let c = unsafe { &mut *(user as *mut Ctx) };
        match msg {
            u::UCM_PROCESSDATA => {
                if !c.want {
                    return 1;
                }
                let b = unsafe { std::slice::from_raw_parts(p1 as *const u8, p2 as usize) };
                // A panic must not run through the library.
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| c.out.as_mut().map_or(Ok(()), |o| o.data(b))));
                match r {
                    Ok(Ok(())) => 1,
                    Ok(Err(s)) => {
                        c.stop = Some(s);
                        -1
                    }
                    Err(_) => -1,
                }
            }
            u::UCM_NEEDPASSWORDW => {
                c.asked = true;
                if c.pw.is_empty() {
                    return -1;
                }
                let n = c.pw.len().min((p2 as usize).saturating_sub(1));
                unsafe {
                    std::ptr::copy_nonoverlapping(c.pw.as_ptr(), p1 as *mut u::WCHAR, n);
                    *(p1 as *mut u::WCHAR).add(n) = 0;
                }
                1
            }
            u::UCM_CHANGEVOLUME | u::UCM_CHANGEVOLUMEW => {
                if p2 == u::RAR_VOL_ASK {
                    c.no_volume = true;
                    return -1;
                }
                1
            }
            _ => -1,
        }
    }

    fn chars(b: &[u::WCHAR]) -> String {
        let n = b.iter().position(|c| *c == 0).unwrap_or(b.len());
        #[cfg(windows)]
        return String::from_utf16_lossy(&b[..n]);
        #[cfg(not(windows))]
        return b[..n].iter().map(|c| char::from_u32(*c as u32).unwrap_or('\u{FFFD}')).collect();
    }

    const _: () = assert!(size_of::<Header>() == 2048 + 2048 * size_of::<u::WCHAR>() + 11 * 4 + 5 * 4 + 32 + 4 * 11 + 4 * size_of::<usize>() + 982 * 4);

    struct Open(*const u::Handle);
    impl Drop for Open {
        fn drop(&mut self) {
            unsafe { u::RARCloseArchive(self.0) };
        }
    }

    pub fn read(p: &Path, pw: Option<&str>, out: Option<&mut dyn Out>) -> Go<Vec<Entry>> {
        let list = out.is_none();
        #[cfg(windows)]
        let (pw16, name) = (pw.unwrap_or("").encode_utf16().collect::<Vec<u16>>(), fsutil::wide(p));
        #[cfg(not(windows))]
        let (pw16, name) = (
            pw.unwrap_or("").chars().map(|c| c as u::WCHAR).collect::<Vec<_>>(),
            std::ffi::CString::new(p.to_string_lossy().as_bytes()).map_err(|_| Stop::Fail(Fail::at("badname", p)))?,
        );
        let mut c = Ctx { pw: pw16, asked: false, no_volume: false, want: false, out, stop: None };
        let mut d = u::OpenArchiveDataEx::new(name.as_ptr() as *const _, if list { u::RAR_OM_LIST } else { u::RAR_OM_EXTRACT });
        d.callback = Some(callback);
        d.user_data = &mut c as *mut Ctx as u::LPARAM;
        let h = unsafe { u::RAROpenArchiveEx(&mut d) };
        let has = pw.is_some();
        let turn = |code: c_int, c: &mut Ctx, proven: bool| -> Stop {
            if let Some(s) = c.stop.take() {
                return s;
            }
            if c.no_volume {
                return Stop::Fail(Fail::at("novolume", p));
            }
            match code {
                u::ERAR_MISSING_PASSWORD => Stop::Password(false),
                u::ERAR_BAD_PASSWORD => Stop::Password(has),
                u::ERAR_BAD_DATA | u::ERAR_UNKNOWN if c.asked && !proven => Stop::Password(has),
                // 25: a dictionary larger than 4 GB.
                u::ERAR_NO_MEMORY | 25 => Stop::Fail(Fail::at("nomemory", p)),
                u::ERAR_UNKNOWN_FORMAT => Stop::Fail(Fail::at("unsupported", p)),
                u::ERAR_EOPEN => Stop::Fail(Fail::at("notfound", p)),
                n => damaged(p, &format!("RAR error {n}")),
            }
        };
        if h.is_null() {
            return Err(turn(d.open_result as c_int, &mut c, false));
        }
        let h = Open(h);
        let mut v = vec![];
        let (mut to, mut name) = (vec![0 as u::WCHAR; 4096], vec![0 as u::WCHAR; 4096]);
        loop {
            // Only numbers and addresses, so zero is a good beginning.
            let mut e: Box<Header> = unsafe { Box::new(std::mem::zeroed()) };
            to.fill(0);
            name.fill(0);
            (e.redir_name, e.redir_size) = (to.as_mut_ptr(), to.len() as c_uint);
            (e.file_ex, e.file_ex_size) = (name.as_mut_ptr(), name.len() as c_uint);
            match unsafe { u::RARReadHeaderEx(h.0, &*e as *const Header as *const u::HeaderDataEx) } {
                u::ERAR_SUCCESS => {}
                u::ERAR_END_ARCHIVE => break,
                n => return Err(turn(n, &mut c, false)),
            }
            let (ft, size, redir) = (e.mtime, e.unp_size, e.redir);
            let ft = (ft[1] as u64) << 32 | ft[0] as u64;
            let x = Entry {
                name: chars(&name),
                dir: e.flags & u::RHDF_DIRECTORY != 0,
                size: (size[1] as u64) << 32 | size[0] as u64,
                time: if ft > 0 { (ft / 10_000_000) as i64 - 11_644_473_600 } else { 0 },
                locked: e.flags & u::RHDF_ENCRYPTED != 0,
            };
            if e.flags & u::RHDF_SPLITBEFORE != 0 {
                // It begins in an earlier volume that is not here.
                if v.is_empty() && !list {
                    return Err(Stop::Fail(Fail::at("novolume", p)));
                }
                unsafe { u::RARProcessFileW(h.0, u::RAR_SKIP, std::ptr::null(), std::ptr::null()) };
                continue;
            }
            let mut op = u::RAR_SKIP;
            if !list {
                let o = c.out.as_mut().unwrap();
                match redir {
                    0 if x.dir => o.dir(&x.name, x.time)?,
                    0 => {
                        c.want = o.begin(&x.name, x.time)?;
                        // "Test" unpacks into the callback, so the library itself writes no files.
                        op = u::RAR_TEST;
                    }
                    4 | 5 => o.same_as(&x.name, &chars(&to))?,
                    _ => o.left_out(&x.name, "link"),
                }
            }
            c.asked = c.asked && op == u::RAR_SKIP;
            let r = unsafe { u::RARProcessFileW(h.0, op, std::ptr::null(), std::ptr::null()) };
            let taken = std::mem::take(&mut c.want);
            if r == u::ERAR_SUCCESS {
                if taken {
                    let o = c.out.as_mut().unwrap();
                    o.end()?;
                    if x.locked {
                        o.prove();
                    }
                }
            } else if !list {
                let proven = c.out.as_ref().unwrap().proven();
                c.asked |= x.locked;
                match turn(r, &mut c, proven) {
                    Stop::Fail(f) if f.code == "damaged" => c.out.as_mut().unwrap().broken(&x.name, f),
                    s => return Err(s),
                }
            } else {
                return Err(turn(r, &mut c, false));
            }
            v.push(x);
        }
        Ok(v)
    }
}

// --- the zone mark --------------------------------------------------------------------------------

/// The mark that Windows puts on files from the internet.
pub fn zone(p: &Path) -> Option<Vec<u8>> {
    if cfg!(not(windows)) {
        return None;
    }
    let b = fs::read(format!("{}:Zone.Identifier", p.display())).ok()?;
    let s = String::from_utf8_lossy(&b).to_string();
    let id = s.lines().find_map(|l| l.trim().strip_prefix("ZoneId="))?.trim().parse::<u32>().ok()?;
    (id >= 3).then(|| format!("[ZoneTransfer]\r\nZoneId={id}\r\n").into_bytes())
}
pub fn set_zone(p: &Path, z: &[u8]) {
    let _ = fs::write(format!("{}:Zone.Identifier", p.display()), z);
}

// --- time of day in ZIP files ----------------------------------------------------------------------

fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let e = y.div_euclid(400);
    let yoe = y - e * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    e * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}
fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let e = z.div_euclid(146_097);
    let doe = z - e * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + e * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}
/// ZIP keeps the time on the clock of the computer, without its time zone.
fn from_local(t: [i64; 6]) -> i64 {
    let s = days(t[0], t[1], t[2]) * 86_400 + t[3] * 3600 + t[4] * 60 + t[5];
    s - offset(s)
}
fn to_local(s: i64) -> [i64; 6] {
    let s = s + offset(s);
    let (y, m, d) = civil(s.div_euclid(86_400));
    let r = s.rem_euclid(86_400);
    [y, m, d, r / 3600, r / 60 % 60, r % 60]
}
#[cfg(windows)]
fn offset(s: i64) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
    let t = ((s + 11_644_473_600) * 10_000_000) as u64;
    let f = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
    let (mut u, mut l, mut g) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        if FileTimeToSystemTime(&f, &mut u).is_err() || SystemTimeToTzSpecificLocalTime(None, &u, &mut l).is_err() || SystemTimeToFileTime(&l, &mut g).is_err() {
            return 0;
        }
    }
    ((g.dwHighDateTime as i64) << 32 | g.dwLowDateTime as i64) / 10_000_000 - 11_644_473_600 - s
}
#[cfg(not(windows))]
fn offset(_: i64) -> i64 {
    0
}

// --- what the preview shows --------------------------------------------------------------------------

/// Up to `max` entries, with the totals of all.
pub fn list(p: &Path, pw: Option<&str>, max: usize) -> Res<Value> {
    if let Ok(Kind::Tar(c)) = kind(p) {
        // Such an archive has no list; all of it has to be unpacked to see the names.
        if c != Comp::None && p.metadata().map(|m| m.len()).unwrap_or(0) > 300 << 20 {
            return Err(Fail::at("previewbig", p));
        }
    }
    let v = read(p, pw, None).map_err(|s| match s {
        Stop::Fail(f) => f,
        Stop::Password(bad) => Fail::at(if bad { "badpw" } else { "needpw" }, p),
        Stop::User => Fail::new("cancelled", ""),
    })?;
    let files = v.iter().filter(|e| !e.dir);
    let (n, size) = files.fold((0u64, 0u64), |a, e| (a.0 + 1, a.1 + e.size));
    let cut = &v[..v.len().min(max)];
    Ok(json!({ "files": n, "size": size, "locked": v.iter().any(|e| e.locked), "cut": v.len() > max,
        "n": cut.iter().map(|e| e.name.replace('\\', "/")).collect::<Vec<_>>(), "s": cut.iter().map(|e| e.size).collect::<Vec<_>>(), "d": cut.iter().map(|e| e.dir as u8).collect::<Vec<_>>() }))
}

// --- making archives ----------------------------------------------------------------------------------

pub struct Pack {
    pub seven: bool,
    /// 0 fast, 1 normal, 2 smallest.
    pub level: u8,
    pub password: Option<String>,
    /// What makes it a self-extracting file.
    pub sfx: Option<crate::sfx::Head>,
}
pub struct Item {
    pub path: PathBuf,
    /// Name in the archive, with `/`.
    pub name: String,
    pub dir: bool,
    pub size: u64,
}

/// A file that tells how much was read, opened only when its turn comes.
struct Feed<'a> {
    path: &'a Path,
    f: Option<File>,
    done: bool,
    step: &'a dyn Fn(&Path, u64) -> bool,
    /// Tells which file could not be read.
    bad: &'a RefCell<Option<PathBuf>>,
}
impl Read for Feed<'_> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.done {
            return Ok(0);
        }
        let note = |e: io::Error| {
            *self.bad.borrow_mut() = Some(self.path.into());
            e
        };
        let f = match &mut self.f {
            Some(f) => f,
            None => self.f.insert(File::open(self.path).map_err(note)?),
        };
        let n = f.read(b).map_err(note)?;
        if n == 0 {
            // Thousands of files must not stay open together.
            self.f = None;
            self.done = true;
        }
        if (self.step)(self.path, n as u64) { Ok(n) } else { Err(io::Error::other("stopped by the user")) }
    }
}

/// Things that are compressed already; trying again only costs time.
fn dense(name: &str) -> bool {
    let e = name.rsplit_once('.').map(|x| x.1.to_ascii_lowercase()).unwrap_or_default();
    " jpg jpeg png gif webp heic avif mp4 mkv mov avi webm m4v mp3 m4a aac ogg opus flac zip 7z rar gz bz2 xz zst cab docx xlsx pptx apk jar epub woff2 ".contains(&format!(" {e} "))
}

/// The names on top of a new archive. Things from different folders can have the same name.
pub fn top_names(src: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut used = std::collections::HashSet::new();
    src.iter().map(|s| {
        let f = s.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut name = f.clone();
        let mut n = 2;
        while !used.insert(name.to_lowercase()) {
            name = match f.rsplit_once('.').filter(|x| !x.0.is_empty() && !fsutil::is_real_dir(s)) {
                Some((a, b)) => format!("{a} ({n}).{b}"),
                None => format!("{f} ({n})"),
            };
            n += 1;
        }
        (s.clone(), name)
    }).collect()
}

/// `step` is told what was read, and answers false to stop.
pub fn pack(o: &Pack, items: &[Item], to: &Path, step: &dyn Fn(&Path, u64) -> bool, lost: &RefCell<Option<PathBuf>>) -> io::Result<()> {
    *lost.borrow_mut() = None;
    if let Some(h) = &o.sfx {
        crate::sfx::begin(h, to)?;
    }
    let f = fs::OpenOptions::new().read(true).write(true).create_new(o.sfx.is_none()).open(to)?;
    if o.seven { pack_seven(o, items, crate::sfx::After::new(f)?, step, lost) } else { pack_zip(o, items, f, step, lost) }
}

fn time_of(p: &Path) -> i64 {
    p.metadata().map(|m| (crate::list::millis(m.modified()) / 1000) as i64).unwrap_or(0)
}

fn pack_zip(o: &Pack, items: &[Item], f: File, step: &dyn Fn(&Path, u64) -> bool, lost: &RefCell<Option<PathBuf>>) -> io::Result<()> {
    use zip::write::SimpleFileOptions;
    use zip::{AesMode, CompressionMethod, DateTime};
    let bad = |e: zip::result::ZipError| match e {
        zip::result::ZipError::Io(e) => e,
        e => io::Error::other(e.to_string()),
    };
    let mut z = zip::ZipWriter::new(io::BufWriter::with_capacity(1 << 18, f));
    let mut b = vec![0u8; 1 << 17];
    for i in items {
        let t = to_local(time_of(&i.path));
        let mut opt = SimpleFileOptions::default().large_file(i.size > 0xF000_0000);
        if let Ok(d) = DateTime::from_date_and_time(t[0].clamp(1980, 2107) as u16, t[1] as u8, t[2] as u8, t[3] as u8, t[4] as u8, t[5] as u8) {
            opt = opt.last_modified_time(d);
        }
        if i.dir {
            z.add_directory(i.name.as_str(), opt).map_err(bad)?;
            continue;
        }
        opt = if dense(&i.name) { opt.compression_method(CompressionMethod::Stored) } else { opt.compression_method(CompressionMethod::Deflated).compression_level(Some([1, 6, 9][o.level.min(2) as usize])) };
        if let Some(pw) = &o.password {
            opt = opt.with_aes_encryption(AesMode::Aes256, pw);
        }
        z.start_file(i.name.as_str(), opt).map_err(bad)?;
        let mut r = Feed { path: &i.path, f: None, done: false, step, bad: lost };
        loop {
            match r.read(&mut b)? {
                0 => break,
                n => z.write_all(&b[..n])?,
            }
        }
    }
    z.finish().map_err(bad)?.flush()
}

fn pack_seven(o: &Pack, items: &[Item], f: crate::sfx::After, step: &dyn Fn(&Path, u64) -> bool, lost: &RefCell<Option<PathBuf>>) -> io::Result<()> {
    use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderConfiguration, SourceReader};
    let bad = |e: sevenz_rust2::Error| match e {
        sevenz_rust2::Error::Io(e, _) => e,
        e => io::Error::other(e.to_string()),
    };
    let mut w = ArchiveWriter::new(io::BufWriter::with_capacity(1 << 18, f)).map_err(bad)?;
    // Each thread needs about 130 MB.
    let free = free_memory();
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get() as u64).min(8).min(free / 2 / (130 << 20)).max(1) as u32;
    let mut m: Vec<EncoderConfiguration> = vec![];
    if let Some(pw) = &o.password {
        // The names are hidden too.
        m.push(AesEncoderOptions::new(pw.as_str().into()).into());
    }
    m.push(match o.level {
        0 => Lzma2Options::from_level_mt(1, cores, 8 << 20).into(),
        1 => Lzma2Options::from_level_mt(5, cores, 24 << 20).into(),
        // One thread, because each would need hundreds of megabytes at this level.
        _ => Lzma2Options::from_level(if free > 1500 << 20 { 9 } else { 6 }).into(),
    });
    w.set_content_methods(m);
    let entry = |i: &Item| {
        let mut e = ArchiveEntry::from_path(&i.path, i.name.clone());
        e.has_access_date = false;
        e
    };
    for i in items.iter().filter(|i| i.dir || i.size == 0) {
        w.push_archive_entry(entry(i), None::<File>).map_err(bad)?;
    }
    // Files of the same type together compress better. Blocks keep a later unpacking quick.
    let mut files: Vec<&Item> = items.iter().filter(|i| !i.dir && i.size > 0).collect();
    // What runs before everything else stands alone in front, so that it comes out at once.
    let early = |i: &Item| o.sfx.as_ref().is_some_and(|s| s.first.contains(&i.name));
    files.sort_by_cached_key(|i| (!early(i), i.name.rsplit_once('.').map(|x| x.1.to_lowercase()).unwrap_or_default(), i.name.to_lowercase()));
    let limit = if o.level == 2 { 512 << 20 } else { 128 << 20 };
    let mut at = 0;
    while at < files.len() {
        let mut n = at;
        let mut sum = 0;
        while n < files.len() && (n == at || (sum + files[n].size <= limit && early(files[n]) == early(files[at]))) {
            sum += files[n].size;
            n += 1;
        }
        let part = &files[at..n];
        let readers = part.iter().map(|i| SourceReader::new(Feed { path: &i.path, f: None, done: false, step, bad: lost })).collect();
        w.push_archive_entries(part.iter().map(|i| entry(i)).collect(), readers).map_err(bad)?;
        at = n;
    }
    w.finish()?.flush()
}

#[cfg(windows)]
fn free_memory() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() { m.ullAvailPhys } else { 1 << 30 }
}
#[cfg(not(windows))]
fn free_memory() -> u64 {
    2 << 30
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        let s = |n: &str| safe(n).map(|v| v.join("|"));
        assert_eq!(s("a/b\\c.txt").as_deref(), Some("a|b|c.txt"));
        assert_eq!(s("/etc/./passwd").as_deref(), Some("etc|passwd"));
        assert_eq!(s("C:\\Windows\\x").as_deref(), Some("C_|Windows|x"));
        assert_eq!(s("a.txt:stream").as_deref(), Some("a.txt_stream"));
        assert_eq!((s("CON"), s("nul.txt"), s("x. ")), (Some("_CON".into()), Some("_nul.txt".into()), Some("x".into())));
        for bad in ["../x", "a/../../x", "..\\x", "a/.. /x", "", "/", ".."] {
            assert_eq!(s(bad), None, "{bad}");
        }
        assert_eq!(s("...").as_deref(), Some("_"));
        for (a, b) in [("a.tar.gz", "a"), ("b.part01.rar", "b"), ("c.7z.001", "c"), ("d.v1.zip", "d.v1"), (".zip", ".zip"), ("مشروع.zip", "مشروع")] {
            assert_eq!(stem(Path::new(a)), b);
        }
    }
    #[test]
    fn dates() {
        for s in [0i64, 951_782_400, 1_709_208_000, 1_798_700_000] {
            let t = to_local(s);
            assert_eq!(from_local(t), s, "{t:?}");
        }
        assert_eq!(civil(days(2024, 2, 29)), (2024, 2, 29));
    }
}
