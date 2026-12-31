//! Reading the options and the archive behind the program, and writing the files.

use crate::shared;
use crate::text::t;
use crate::ui;
use sevenz_rust2::{ArchiveReader, Error as E, Password};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, UNIX_EPOCH};
use windows::core::{w, Interface, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

#[derive(Default, Clone)]
pub struct Options {
    pub title: String,
    pub text: String,
    /// Empty: a folder with the name of this file, next to it.
    pub path: String,
    pub before: String,
    /// Unpacked together with `before`, one name in each line.
    pub with: HashSet<String>,
    pub before_go: bool,
    pub after: String,
    pub args: String,
    pub temp: bool,
    /// 0 shows all, 1 no first window, 2 nothing.
    pub mode: u8,
    /// ask, replace or skip
    pub exist: String,
    pub short_file: String,
    pub short_name: String,
    pub total: u64,
    pub locked: bool,
    pub logo: Vec<u8>,
    /// Where the archive begins in this file.
    pub base: u64,
}

pub static DONE: AtomicU64 = AtomicU64::new(0);
pub static CANCEL: AtomicBool = AtomicBool::new(false);
pub static NOW: Mutex<String> = Mutex::new(String::new());
fn now(s: String) {
    *NOW.lock().unwrap() = s;
}

pub enum Stop {
    User,
    Password,
    /// A message that was not shown yet: what, and why.
    Tell(&'static str, String),
}
type Go<T> = Result<T, Stop>;

pub fn me() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}
pub fn wide(p: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    p.as_ref().encode_wide().chain(Some(0)).collect()
}

pub fn options() -> Option<Options> {
    let mut f = File::open(me()).ok()?;
    let mut head = vec![0u8; 4096];
    let n = f.read(&mut head).ok()?;
    let end = shared::program_end(&head[..n])?;
    f.seek(SeekFrom::Start(end)).ok()?;
    let mut m = [0u8; 8];
    f.read_exact(&mut m).ok()?;
    if &m != shared::MAGIC {
        return None;
    }
    let mut part = |max: u32| -> Option<Vec<u8>> {
        let mut n = [0u8; 4];
        f.read_exact(&mut n).ok()?;
        let n = u32::from_le_bytes(n);
        if n > max {
            return None;
        }
        let mut b = vec![0; n as usize];
        f.read_exact(&mut b).ok()?;
        Some(b)
    };
    let text = String::from_utf8(part(4 << 20)?).ok()?;
    let logo = part(64 << 20)?;
    let mut o = Options { logo, base: f.stream_position().ok()?, ..Default::default() };
    for (k, v) in shared::read_options(&text) {
        match k.as_str() {
            "title" => o.title = v,
            "text" => o.text = v,
            "path" => o.path = v,
            "before" => o.before = v,
            "with" => o.with = v.lines().map(String::from).collect(),
            "beforego" => o.before_go = v == "1",
            "after" => o.after = v,
            "args" => o.args = v,
            "temp" => o.temp = v == "1",
            "mode" => o.mode = v.parse().unwrap_or(0),
            "exist" => o.exist = v,
            "shortfile" => o.short_file = v,
            "shortname" => o.short_name = v,
            "total" => o.total = v.parse().unwrap_or(0),
            "locked" => o.locked = v == "1",
            _ => {}
        }
    }
    Some(o)
}

fn known(id: *const windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = String::from_utf16_lossy(p.as_wide());
        CoTaskMemFree(Some(p.0 as *const _));
        Some(s.into())
    }
}

/// `%Desktop%\Name` and the like as a real path.
pub fn target(o: &Options) -> PathBuf {
    let me = me();
    let here = me.parent().unwrap_or(Path::new("C:\\")).to_path_buf();
    if o.path.trim().is_empty() {
        return here.join(me.file_stem().unwrap_or_default());
    }
    let mut out = String::new();
    let mut rest = o.path.trim();
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i + 1..].find('%') else { break };
        let name = &rest[i + 1..i + 1 + j];
        let v = match name.to_ascii_lowercase().as_str() {
            "here" => Some(here.clone()),
            "desktop" => known(&FOLDERID_Desktop),
            "documents" => known(&FOLDERID_Documents),
            "downloads" => known(&FOLDERID_Downloads),
            "programfiles" => known(&FOLDERID_ProgramFiles),
            _ => std::env::var_os(name).map(PathBuf::from),
        };
        match v {
            Some(v) => out.push_str(v.to_string_lossy().trim_end_matches('\\')),
            None => out.push_str(&rest[i..i + j + 2]),
        }
        rest = &rest[i + j + 2..];
    }
    out.push_str(rest);
    // A path without a drive belongs next to this file.
    here.join(out.replace('/', "\\"))
}

pub struct Part {
    f: File,
    base: u64,
}
impl Read for Part {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.f.read(b)
    }
}
impl Seek for Part {
    fn seek(&mut self, s: SeekFrom) -> io::Result<u64> {
        let s = match s {
            SeekFrom::Start(n) => SeekFrom::Start(n + self.base),
            s => s,
        };
        self.f.seek(s)?.checked_sub(self.base).ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }
}
type Reader = ArchiveReader<BufReader<Part>>;

pub fn open(o: &Options, pw: &str) -> Go<Reader> {
    let bad = |e: &dyn std::fmt::Display| Stop::Tell("damaged", e.to_string());
    let mut f = File::open(me()).map_err(|e| bad(&e))?;
    f.seek(SeekFrom::Start(o.base)).map_err(|e| bad(&e))?;
    let p = if pw.is_empty() { Password::empty() } else { Password::from(pw) };
    ArchiveReader::new(BufReader::with_capacity(1 << 17, Part { f, base: o.base }), p).map_err(|e| match e {
        E::PasswordRequired | E::MaybeBadPassword(_) => Stop::Password,
        // The header comes out as nonsense with a wrong password.
        _ if o.locked => Stop::Password,
        e => bad(&e),
    })
}

fn stamp(e: &sevenz_rust2::ArchiveEntry) -> fs::FileTimes {
    let n = fs::FileTimes::new();
    let s = (u64::from(e.last_modified_date) / 10_000_000).saturating_sub(11_644_473_600);
    if e.has_last_modified_date && s > 0 { n.set_modified(UNIX_EPOCH + Duration::from_secs(s)) } else { n }
}

/// The mark of files from the internet; it goes on to everything that comes out.
fn zone() -> Option<String> {
    let s = fs::read(format!("{}:Zone.Identifier", me().display())).ok()?;
    let s = String::from_utf8_lossy(&s).into_owned();
    let id: u32 = s.lines().find_map(|l| l.trim().strip_prefix("ZoneId="))?.trim().parse().ok()?;
    (id >= 3).then(|| format!("[ZoneTransfer]\r\nZoneId={id}\r\n"))
}

pub struct Work {
    pub o: Options,
    pub dir: PathBuf,
    pub pw: String,
}
struct Made {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

/// Unpacks what `want` accepts. `count`: how many files that is, to stop early.
fn unpack(w: &Work, dir: &Path, made: &mut Made, want: &dyn Fn(&str) -> bool, count: Option<usize>, exist: &str) -> Go<u32> {
    let mut z = open(&w.o, &w.pw)?;
    let zone = zone();
    let mut rule = exist.to_string();
    let mut quiet = false;
    let mut missed = 0;
    let mut left = count;
    let mut end: Option<Stop> = None;
    let mut dates = vec![];
    let mut buf = vec![0u8; 1 << 17];
    let mut proven = false;
    let r = z.for_each_entries(|e, r| {
        let mut one = || -> Go<bool> {
            if CANCEL.load(SeqCst) {
                return Err(Stop::User);
            }
            if left == Some(0) {
                return Err(Stop::Tell("", String::new()));
            }
            let name = e.name.replace('\\', "/");
            let link = e.has_windows_attributes && e.windows_attributes & 0x400 != 0;
            let to = shared::safe(&name).filter(|_| !link && !e.is_anti_item && want(&name)).map(|v| v.iter().fold(dir.to_path_buf(), |a, x| a.join(x)));
            let Some(to) = to else {
                io::copy(r, &mut io::sink()).map_err(|x| Stop::Tell("damaged", x.to_string()))?;
                return Ok(true);
            };
            if e.is_directory {
                folder(&to, made).map_err(|x| Stop::Tell("dirq", x.to_string()))?;
                dates.push((to, stamp(e)));
                return Ok(true);
            }
            if let Some(n) = &mut left {
                *n -= 1;
            }
            now(name);
            // Where to write. Nothing: this file is skipped.
            let place = loop {
                let old = fs::symlink_metadata(&to);
                if let Ok(m) = &old {
                    if m.is_file() && rule == "ask" {
                        let (a, all) = ui::exists(&to, m, e.size, UNIX_EPOCH + Duration::from_secs((u64::from(e.last_modified_date) / 10_000_000).saturating_sub(11_644_473_600)));
                        if a == "cancel" {
                            return Err(Stop::User);
                        }
                        if all {
                            rule = a.into();
                        }
                        if a == "skip" {
                            break None;
                        }
                    } else if m.is_file() && rule == "skip" {
                        break None;
                    }
                }
                let write = if old.is_ok() { to.with_file_name(format!("~td{}.tmp", std::process::id())) } else { to.clone() };
                let up = to.parent().unwrap().to_path_buf();
                let f = folder(&up, made).and_then(|_| if old.as_ref().is_ok_and(|m| m.is_dir()) { Err(io::ErrorKind::IsADirectory.into()) } else { fs::OpenOptions::new().write(true).create_new(true).open(&write) });
                match f {
                    Ok(f) => break Some((f, write)),
                    Err(x) => match trouble(&to, &x, &mut quiet) {
                        "retry" => continue,
                        "skip" => {
                            missed += 1;
                            break None;
                        }
                        _ => return Err(Stop::User),
                    },
                }
            };
            let mut place = place;
            loop {
                let n = match r.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(x) => {
                        if let Some((f, p)) = place.take() {
                            drop(f);
                            let _ = fs::remove_file(p);
                        }
                        return Err(if w.o.locked && !proven { Stop::Password } else { Stop::Tell("damaged", x.to_string()) });
                    }
                };
                let mut fail = None;
                if CANCEL.load(SeqCst) {
                    fail = Some(Stop::User);
                } else if let Some((f, _)) = &mut place {
                    if let Err(x) = f.write_all(&buf[..n]) {
                        fail = Some(Stop::Tell("failq", x.to_string()));
                    }
                }
                if let Some(s) = fail {
                    if let Some((f, p)) = place.take() {
                        drop(f);
                        let _ = fs::remove_file(p);
                    }
                    return Err(s);
                }
                DONE.fetch_add(n as u64, SeqCst);
            }
            proven = true;
            let Some((f, p)) = place else { return Ok(true) };
            if zone.is_none() {
                let _ = f.set_times(stamp(e));
            }
            drop(f);
            if let Some(z) = &zone {
                let _ = fs::write(format!("{}:Zone.Identifier", p.display()), z);
                if let Ok(f) = fs::OpenOptions::new().write(true).open(&p) {
                    let _ = f.set_times(stamp(e));
                }
            }
            if p == to {
                made.files.push(to);
                return Ok(true);
            }
            // The old file goes only now, when the new one is complete.
            loop {
                if let Ok(m) = fs::metadata(&to) {
                    let mut m = m.permissions();
                    if m.readonly() {
                        #[allow(clippy::permissions_set_readonly_false)]
                        m.set_readonly(false);
                        let _ = fs::set_permissions(&to, m);
                    }
                }
                let Err(x) = fs::rename(&p, &to) else { break };
                match trouble(&to, &x, &mut quiet) {
                    "retry" => {}
                    a => {
                        let _ = fs::remove_file(&p);
                        if a != "skip" {
                            return Err(Stop::User);
                        }
                        missed += 1;
                        break;
                    }
                }
            }
            Ok(true)
        };
        one().map_err(|s| {
            end = Some(s);
            E::Other("stop".into())
        })
    });
    match (end, r) {
        (Some(Stop::Tell("", _)), _) => {}
        (Some(s), _) => return Err(s),
        (None, Err(E::MaybeBadPassword(_) | E::PasswordRequired)) if !proven => return Err(Stop::Password),
        (None, Err(e)) => return Err(if w.o.locked && !proven { Stop::Password } else { Stop::Tell("damaged", e.to_string()) }),
        _ => {}
    }
    for (p, t) in dates.into_iter().rev() {
        use std::os::windows::fs::OpenOptionsExt;
        if let Ok(h) = fs::OpenOptions::new().access_mode(0x100).custom_flags(0x0200_0000).open(p) {
            let _ = h.set_times(t);
        }
    }
    Ok(missed)
}

/// Asks what to do about a file that can not be written, once or for all.
fn trouble(p: &Path, e: &io::Error, quiet: &mut bool) -> &'static str {
    if *quiet {
        return "skip";
    }
    let (a, all) = ui::trouble(p, &e.to_string());
    *quiet = all && a == "skip";
    a
}

fn folder(p: &Path, made: &mut Made) -> io::Result<()> {
    if p.is_dir() {
        return Ok(());
    }
    if let Some(u) = p.parent() {
        folder(u, made)?;
    }
    fs::create_dir(p)?;
    made.dirs.push(p.into());
    Ok(())
}

fn wipe(made: &Made) {
    for f in &made.files {
        let _ = fs::remove_file(f);
    }
    for d in made.dirs.iter().rev() {
        let _ = fs::remove_dir(d);
    }
}

/// A folder of our own that goes away with everything in it.
pub struct Temp(pub PathBuf);
impl Temp {
    fn new() -> io::Result<Temp> {
        let admin = unsafe { IsUserAnAdmin().as_bool() };
        let mut last = io::Error::from(io::ErrorKind::AlreadyExists);
        for i in 0..100u32 {
            let t = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos());
            let name = format!("sfx{:x}{:x}{i:x}", std::process::id(), t);
            let r = if admin {
                // Programs that run from here have all rights, so nobody else may write in it.
                let mut b = [0u16; 260];
                let n = unsafe { GetWindowsDirectoryW(Some(&mut b)) } as usize;
                let p = PathBuf::from(String::from_utf16_lossy(&b[..n])).join("Temp").join(&name);
                private(&p).map(|_| p)
            } else {
                let p = std::env::temp_dir().join(&name);
                fs::create_dir(&p).map(|_| p)
            };
            match r {
                Ok(p) => return Ok(Temp(p)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }
}
fn private(p: &Path) -> io::Result<()> {
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)(A;OICI;GRGX;;;BU)"), SDDL_REVISION_1, &mut sd, None)?;
        let a = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd.0, bInheritHandle: false.into() };
        let r = CreateDirectoryW(PCWSTR(wide(p).as_ptr()), Some(&a));
        LocalFree(Some(HLOCAL(sd.0)));
        r.map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        // A program may need a moment to let go of its files.
        for _ in 0..25 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        // In use still: Windows removes it when it starts next, where that is allowed.
        fn later(p: &Path) {
            for e in fs::read_dir(p).into_iter().flatten().flatten() {
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    later(&e.path());
                } else {
                    let _ = unsafe { MoveFileExW(PCWSTR(wide(e.path()).as_ptr()), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
                }
            }
            let _ = unsafe { MoveFileExW(PCWSTR(wide(p).as_ptr()), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
        }
        later(&self.0);
    }
}

/// Starts a file of the archive the way a double click does, so Windows asks what it always asks.
/// With `wait`: its exit code, or nothing when Windows opened it in a program of its own.
fn run(p: &Path, args: &str, dir: &Path, hide: bool, wait: bool) -> Result<Option<u32>, String> {
    let (f, a, d) = (wide(p), wide(args), wide(dir));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: ui::owner(),
        lpFile: PCWSTR(f.as_ptr()),
        lpParameters: PCWSTR(a.as_ptr()),
        lpDirectory: PCWSTR(d.as_ptr()),
        nShow: if hide { SW_HIDE.0 } else { SW_SHOWNORMAL.0 },
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut i).map_err(|e| e.message())?;
        if i.hProcess.is_invalid() {
            return Ok(None);
        }
        let mut code = None;
        if wait {
            while WaitForSingleObject(i.hProcess, 100) == WAIT_TIMEOUT {
                if CANCEL.load(SeqCst) {
                    break;
                }
            }
            let mut c = 0;
            if GetExitCodeProcess(i.hProcess, &mut c).is_ok() {
                code = Some(c);
            }
        }
        let _ = CloseHandle(i.hProcess);
        Ok(code)
    }
}
fn is_script(p: &str) -> bool {
    let p = p.to_ascii_lowercase();
    p.ends_with(".bat") || p.ends_with(".cmd")
}

/// The whole job, away from the window. Gives how many files are missing.
pub fn all(w: &Work) -> Go<u32> {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let o = &w.o;
    let hide = o.mode == 2;
    let io_fail = |k: &'static str| move |e: io::Error| Stop::Tell(k, if e.kind() == io::ErrorKind::PermissionDenied { t("denied").into() } else { e.to_string() });
    let mut made = Made { files: vec![], dirs: vec![] };
    let temp = if o.temp { Some(Temp::new().map_err(io_fail("dirq"))?) } else { None };
    let dir = temp.as_ref().map_or(w.dir.clone(), |t| t.0.clone());
    // For the programs that run: where everything goes, and where this file is.
    std::env::set_var("SFX_TARGET", &dir);
    std::env::set_var("SFX_FILE", me());

    let up = dir.ancestors().find(|p| p.is_dir()).unwrap_or(&dir).to_path_buf();
    let mut free = 0;
    if unsafe { GetDiskFreeSpaceExW(PCWSTR(wide(&up).as_ptr()), Some(&mut free), None, None) }.is_ok() && free < o.total {
        return Err(Stop::Tell("spaceq", format!("{} MB / {} MB", free >> 20, (o.total >> 20) + 1)));
    }

    if !o.before.is_empty() {
        let own = Temp::new().map_err(io_fail("dirq"))?;
        unpack(w, &own.0, &mut Made { files: vec![], dirs: vec![] }, &|n| n == o.before || o.with.contains(n), Some(1 + o.with.iter().filter(|x| **x != o.before).count()), "replace")?;
        DONE.store(0, SeqCst);
        let p = shared::safe(&o.before).unwrap_or_default().iter().fold(own.0.clone(), |a, x| a.join(x));
        now(format!("{} {}", t("before"), p.file_name().unwrap_or_default().to_string_lossy()));
        let r = run(&p, "", p.parent().unwrap(), hide && is_script(&o.before), true);
        if CANCEL.load(SeqCst) {
            return Err(Stop::User);
        }
        let why = match r {
            Ok(None | Some(0)) => None,
            Ok(Some(c)) => Some(format!("{} ({c})", p.file_name().unwrap_or_default().to_string_lossy())),
            Err(e) => Some(e),
        };
        if let Some(why) = why.filter(|_| !o.before_go) {
            return Err(Stop::Tell("beforeq", why));
        }
    }

    let r = folder(&dir, &mut made).map_err(io_fail("dirq")).and_then(|_| unpack(w, &dir, &mut made, &|_| true, None, if o.exist.is_empty() { "ask" } else { &o.exist }));
    let missed = match r {
        Ok(n) => n,
        Err(s) => {
            wipe(&made);
            return Err(s);
        }
    };
    let inside = |n: &str| shared::safe(n).unwrap_or_default().iter().fold(dir.clone(), |a, x| a.join(x));
    if !o.short_file.is_empty() && !o.temp {
        let _ = shortcut(&inside(&o.short_file), &o.short_name);
    }
    if !o.after.is_empty() {
        let p = inside(&o.after);
        now(format!("{} {}", t("after"), p.file_name().unwrap_or_default().to_string_lossy()));
        if o.temp {
            ui::hide();
        }
        if let Err(e) = run(&p, &o.args, p.parent().unwrap(), hide && is_script(&o.after), o.temp) {
            return Err(Stop::Tell("afterq", e));
        }
    }
    Ok(missed)
}

fn shortcut(to: &Path, name: &str) -> windows::core::Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(PCWSTR(wide(to).as_ptr()))?;
        l.SetWorkingDirectory(PCWSTR(wide(to.parent().unwrap_or(to)).as_ptr()))?;
        let name = shared::safe(name).map_or_else(|| to.file_stem().unwrap_or_default().to_string_lossy().into_owned(), |v| v.join("_"));
        let d = known(&FOLDERID_Desktop).unwrap_or_default().join(format!("{name}.lnk"));
        l.cast::<IPersistFile>()?.Save(PCWSTR(wide(&d).as_ptr()), true)
    }
}
