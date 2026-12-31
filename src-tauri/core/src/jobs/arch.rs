//! Unpacking and making archives, as jobs.

use super::*;
use crate::archive::{self, Entry, Item, Kind, Out, Pack};
use archive::Stop as End;
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs::File;

/// Writes what comes out of one archive into a folder of its own.
struct Sink<'a> {
    job: &'a Job,
    root: PathBuf,
    zone: Option<Vec<u8>>,
    open: Option<(File, PathBuf, i64)>,
    dirs: Vec<(PathBuf, i64)>,
    known: HashSet<PathBuf>,
    /// Progress before this archive, and the bytes written since.
    base: u64,
    bytes: u64,
    /// Files that were dealt with, one way or the other.
    seen: u64,
    proven: bool,
    fails: Vec<Fail>,
}
impl<'a> Sink<'a> {
    fn new(job: &'a Job, root: &Path, zone: Option<Vec<u8>>, base: u64) -> Self {
        Sink { job, root: root.into(), zone, open: None, dirs: vec![], known: HashSet::new(), base, bytes: 0, seen: 0, proven: false, fails: vec![] }
    }
    fn place(&self, name: &str) -> Option<PathBuf> {
        archive::safe(name).map(|v| v.iter().fold(self.root.clone(), |a, x| a.join(x)))
    }
    fn folder(&mut self, p: &Path) -> io::Result<()> {
        if !self.known.contains(p) {
            fs::create_dir_all(p)?;
            self.known.insert(p.into());
        }
        Ok(())
    }
    fn close(&mut self) {
        if let Some((f, p, t)) = self.open.take() {
            let when = stamp(t);
            match &self.zone {
                None => {
                    let _ = f.set_times(when);
                }
                Some(z) => {
                    // Writing the mark changes the date, so the date comes after it.
                    drop(f);
                    archive::set_zone(&p, z);
                    if let Ok(f) = fs::OpenOptions::new().write(true).open(&p) {
                        let _ = f.set_times(when);
                    }
                }
            }
        }
    }
    fn dates(&mut self) {
        while let Some((p, t)) = self.dirs.pop() {
            if t > 0 {
                dir_time(&p, stamp(t));
            }
        }
    }
}
fn stamp(t: i64) -> fs::FileTimes {
    let n = fs::FileTimes::new();
    if t > 0 { n.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(t as u64)) } else { n }
}
#[cfg(windows)]
fn dir_time(p: &Path, t: fs::FileTimes) {
    use std::os::windows::fs::OpenOptionsExt;
    if let Ok(h) = fs::OpenOptions::new().access_mode(0x100).custom_flags(0x0200_0000).open(p) {
        let _ = h.set_times(t);
    }
}
#[cfg(not(windows))]
fn dir_time(p: &Path, t: fs::FileTimes) {
    if let Ok(h) = File::open(p) {
        let _ = h.set_times(t);
    }
}

type Got<T> = Result<T, End>;
/// Problems with the disk itself end the job; others belong to one file.
fn grave(e: &io::Error, p: &Path) -> Option<End> {
    let f = Fail::io(e, p);
    ["nospace", "notready", "toobig"].contains(&f.code.as_str()).then_some(End::Fail(f))
}

impl Out for Sink<'_> {
    fn dir(&mut self, name: &str, time: i64) -> Got<()> {
        self.job.check().map_err(|_| End::User)?;
        let Some(p) = self.place(name) else {
            // "./" is the folder itself.
            if name.contains("..") {
                self.fails.push(Fail::at("escape", Path::new(name)));
            }
            return Ok(());
        };
        match self.folder(&p) {
            Ok(()) => self.dirs.push((p, time)),
            Err(e) => match grave(&e, &p) {
                Some(x) => return Err(x),
                None => self.fails.push(Fail::io(&e, Path::new(name))),
            },
        }
        Ok(())
    }
    fn begin(&mut self, name: &str, time: i64) -> Got<bool> {
        self.job.check().map_err(|_| End::User)?;
        self.job.cur(Path::new(name));
        self.seen += 1;
        let Some(p) = self.place(name) else {
            self.fails.push(Fail::at("escape", Path::new(name)));
            return Ok(false);
        };
        let up = p.parent().unwrap().to_path_buf();
        let made = self.folder(&up).and_then(|_| {
            let new = |p: &Path| fs::OpenOptions::new().write(true).create_new(true).open(p);
            match new(&p) {
                // The same name twice in one archive, or names that differ only in letter case.
                Err(_) if exists(&p) => {
                    let q = free_name(&up, &p.file_name().unwrap().to_string_lossy(), false);
                    new(&q).map(|f| (f, q))
                }
                r => r.map(|f| (f, p.clone())),
            }
        });
        match made {
            Ok((f, p)) => {
                self.open = Some((f, p, time));
                Ok(true)
            }
            Err(e) => {
                if let Some(x) = grave(&e, &p) {
                    return Err(x);
                }
                self.fails.push(Fail::io(&e, Path::new(name)));
                Ok(false)
            }
        }
    }
    fn data(&mut self, b: &[u8]) -> Got<()> {
        use std::io::Write;
        self.job.check().map_err(|_| End::User)?;
        if let Some((f, p, _)) = &mut self.open {
            f.write_all(b).map_err(|e| End::Fail(Fail::io(&e, p)))?;
        }
        self.bytes += b.len() as u64;
        self.job.st.lock().unwrap().done_b = self.base + self.bytes;
        Ok(())
    }
    fn end(&mut self) -> Got<()> {
        self.close();
        self.job.st.lock().unwrap().done_n += 1;
        Ok(())
    }
    fn broken(&mut self, name: &str, mut f: Fail) {
        if let Some((h, p, _)) = self.open.take() {
            drop(h);
            let _ = fs::remove_file(p);
        } else {
            self.seen += 1;
        }
        f.path = name.into();
        self.fails.push(f);
    }
    fn same_as(&mut self, name: &str, old: &str) -> Got<()> {
        self.seen += 1;
        match (self.place(name), self.place(old)) {
            (Some(p), Some(o)) if fs::symlink_metadata(&o).is_ok_and(|m| m.is_file()) && !exists(&p) => {
                let r = p.parent().map_or(Ok(()), |u| self.folder(u)).and_then(|_| fs::copy(&o, &p));
                if let Err(e) = r {
                    if let Some(x) = grave(&e, &p) {
                        return Err(x);
                    }
                    self.fails.push(Fail::io(&e, Path::new(name)));
                }
            }
            _ => self.fails.push(Fail::at("link", Path::new(name))),
        }
        Ok(())
    }
    fn left_out(&mut self, name: &str, why: &str) {
        self.seen += 1;
        let mut f = Fail::at(if why == "link" { "link" } else { "unsupported" }, Path::new(name));
        f.detail = if why == "link" { String::new() } else { why.into() };
        self.fails.push(f);
    }
    fn proven(&self) -> bool {
        self.proven
    }
    fn prove(&mut self) {
        self.proven = true;
    }
}

/// A folder of our own that disappears with everything in it, unless it was emptied before.
struct Temp(PathBuf);
impl Temp {
    fn new(dir: &Path, id: u64, n: u32) -> io::Result<Temp> {
        let p = free_name(dir, &format!("~td{}_{id}_{n}", std::process::id()), true);
        fs::create_dir(&p)?;
        #[cfg(windows)]
        unsafe {
            use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};
            let _ = SetFileAttributesW(windows::core::PCWSTR(wide(&p).as_ptr()), FILE_ATTRIBUTE_HIDDEN);
        }
        Ok(Temp(p))
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        // A virus scanner may still hold a file for a moment.
        for _ in 0..5 {
            if fs::remove_dir_all(&self.0).is_ok() || !exists(&self.0) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
}

impl Run<'_> {
    pub(super) fn extract(&mut self) -> Go<()> {
        let dst = self.job.dst.clone().unwrap();
        let src = self.job.src.clone();
        let folder = self.job.opts.get("folder").and_then(|v| v.as_bool()).unwrap_or(false);
        let mut pw: Option<String> = None;
        // Several volumes of one archive are one archive.
        let mut seen = HashSet::new();
        for a in src.iter().filter(|a| seen.insert(archive::first_volume(a))) {
            self.job.check()?;
            self.job.cur(a);
            let base = self.job.st.lock().unwrap().total_b;
            self.job.st.lock().unwrap().done_b = base;
            self.extract_one(a, &dst, folder, &mut pw)?;
        }
        Ok(())
    }

    fn ask_password(&self, a: &Path, wrong: bool) -> Go<Option<String>> {
        let (c, _) = self.job.ask(json!({ "kind": "password", "path": a.to_string_lossy(), "wrong": wrong }))?;
        Ok(c.strip_prefix("pw:").map(String::from))
    }

    fn extract_one(&mut self, a: &Path, dst: &Path, folder: bool, pw: &mut Option<String>) -> Go<()> {
        let base = self.job.st.lock().unwrap().total_b;
        // A list first, for the progress and the free space. Some kinds would have to be unpacked for it.
        let quick = archive::kind(&archive::first_volume(a)).is_ok_and(|k| matches!(k, Kind::Zip | Kind::Seven | Kind::Rar | Kind::Tar(archive::Comp::None)));
        let mut list: Option<Vec<Entry>> = None;
        // Was the password asked for this archive? Then a refusal means that it is wrong.
        let mut told = false;
        while quick && list.is_none() {
            match archive::read(a, pw.as_deref(), None) {
                Ok(v) => list = Some(v),
                Err(End::User) => return Err(Stop),
                Err(End::Password(_)) => match self.ask_password(a, told)? {
                    Some(p) => (*pw, told) = (Some(p), true),
                    None => return Ok(self.passed()),
                },
                Err(End::Fail(f)) => {
                    self.job.fail(Fail { path: a.to_string_lossy().into(), ..f });
                    return Ok(());
                }
            }
        }
        let files = list.as_ref().map_or(0, |v| v.iter().filter(|e| !e.dir).count() as u64);
        let need: u64 = list.iter().flatten().fold(0u64, |a, e| a.saturating_add(e.size));
        {
            let mut st = self.job.st.lock().unwrap();
            st.total_b = base.saturating_add(need);
            st.total_n += files;
        }
        while let Some(free) = free_space(dst).filter(|f| *f < need) {
            let (c, _) = self.job.ask(json!({ "kind": "space", "need": need, "free": free, "dst": dst.to_string_lossy() }))?;
            if c != "retry" {
                break;
            }
        }
        let zone = archive::zone(a);
        loop {
            self.tmp += 1;
            let (id, n) = (self.job.id, self.tmp);
            let Some(tmp) = self.attempt(dst, |_| Temp::new(dst, id, n))? else { return Ok(()) };
            let root = tmp.0.join("x");
            if self.attempt(&root, |_| fs::create_dir(&root))?.is_none() {
                return Ok(());
            }
            let n0 = self.job.st.lock().unwrap().done_n;
            let mut out = Sink::new(self.job, &root, zone.clone(), base);
            let end = archive::read(a, pw.as_deref(), Some(&mut out));
            if end.is_err() {
                // The last one is not complete.
                if let Some((h, p, _)) = out.open.take() {
                    drop(h);
                    let _ = fs::remove_file(p);
                }
            }
            out.dates();
            let (seen, mut fails) = (out.seen, std::mem::take(&mut out.fails));
            drop(out);
            match end {
                Err(End::User) => return Err(Stop),
                Err(End::Password(_)) => {
                    let mut st = self.job.st.lock().unwrap();
                    (st.done_b, st.done_n) = (base, n0);
                    drop(st);
                    drop(tmp);
                    match self.ask_password(a, told)? {
                        Some(p) => (*pw, told) = (Some(p), true),
                        None => return Ok(self.passed()),
                    }
                    continue;
                }
                Err(End::Fail(f)) => {
                    let keep = f.code == "damaged" || f.code == "novolume";
                    fails.push(Fail { path: a.to_string_lossy().into(), ..f });
                    if !keep {
                        fails.drain(..).for_each(|f| self.job.fail(f));
                        return Ok(());
                    }
                }
                Ok(_) => {
                    if seen < files {
                        let mut f = Fail::at("damaged", a);
                        f.detail = format!("{} of {files} files are missing", files - seen);
                        fails.push(f);
                    }
                }
            }
            fails.into_iter().for_each(|f| self.job.fail(f));
            let top: Vec<PathBuf> = fs::read_dir(&root).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            if top.is_empty() {
                return Ok(());
            }
            return if folder { self.as_folder(a, &root, dst) } else { self.as_is(top, &tmp.0, dst) };
        }
    }

    /// Everything into one new folder with the name of the archive, whatever is inside.
    fn as_folder(&mut self, a: &Path, root: &Path, dst: &Path) -> Go<()> {
        let name = archive::safe(&archive::stem(a)).map_or("archive".into(), |v| v.join("_"));
        let mut to = PathBuf::new();
        let done = self.attempt(&dst.join(&name), |_| {
            to = free_name(dst, &name, true);
            patient(|| rename_noreplace(root, &to))
        })?;
        if done.is_some() {
            self.acts.push(Act::Created(to.clone()));
            self.job.st.lock().unwrap().made.push(to.to_string_lossy().into());
        }
        Ok(())
    }

    /// Everything as it is in the archive. Folders join those of the same name; for files the user is asked.
    fn as_is(&mut self, top: Vec<PathBuf>, tmp: &Path, dst: &Path) -> Go<()> {
        let from = self.acts.len();
        let (b, n) = { let st = self.job.st.lock().unwrap(); (st.done_b, st.done_n) };
        self.moving = true;
        let mut end = Ok(());
        for p in top {
            match self.move_item(&p, &dst.join(p.file_name().unwrap()), true) {
                Ok(Some(to)) => {
                    let mut st = self.job.st.lock().unwrap();
                    if st.made.len() < 1000 {
                        st.made.push(to.to_string_lossy().into());
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    end = Err(e);
                    break;
                }
            }
        }
        self.moving = false;
        // They came out of our own folder, so for the undo they are new.
        // What replaced an old file stays, or the undo would leave neither.
        let kept: HashSet<PathBuf> = std::mem::take(&mut self.replaced).into_iter().collect();
        let acts = self.acts.split_off(from);
        self.acts.extend(acts.into_iter().filter_map(|a| match a {
            Act::Moved(_, y) if kept.contains(&y) => None,
            Act::Moved(x, y) if x.starts_with(tmp) => Some(Act::Created(y)),
            Act::RemovedDir(_) => None,
            a => Some(a),
        }));
        let mut st = self.job.st.lock().unwrap();
        (st.done_b, st.done_n) = (b, n);
        end
    }

    fn passed(&self) {
        self.job.st.lock().unwrap().skipped += 1;
    }

    pub(super) fn compress(&mut self) -> Go<()> {
        let to = self.job.dst.clone().unwrap();
        let o = &self.job.opts;
        let text = |k: &str| o.get(k).and_then(|v| v.as_str()).unwrap_or("");
        let mut pack = Pack {
            seven: text("format") == "7z",
            level: match text("level") { "fast" => 0, "small" => 2, _ => 1 },
            password: Some(text("password").to_string()).filter(|p| !p.is_empty()),
            sfx: None,
        };
        let mut items = vec![];
        for (s, name) in archive::top_names(&self.job.src) {
            self.gather(&s, name, &mut items)?;
        }
        if items.is_empty() {
            return Ok(());
        }
        if let Some(o) = self.job.opts.get("sfx").filter(|v| v.is_object()) {
            let total = items.iter().map(|i| i.size).sum();
            match crate::sfx::check(o, total, pack.password.is_some()) {
                Ok(h) => (pack.seven, pack.sfx) = (true, Some(h)),
                Err(f) => {
                    self.job.fail(f);
                    return Ok(());
                }
            }
        }
        let dir = to.parent().unwrap().to_path_buf();
        self.tmp += 1;
        let (id, n) = (self.job.id, self.tmp);
        // Goes away by itself, with an unfinished archive in it.
        let Some(tmp) = self.attempt(&dir, |_| Temp::new(&dir, id, n))? else { return Ok(()) };
        let part = tmp.0.join("x");
        self.job.st.lock().unwrap().done_n = 0;
        let bad = RefCell::new(None::<PathBuf>);
        let last = RefCell::new(PathBuf::new());
        loop {
            self.job.st.lock().unwrap().done_b = 0;
            self.job.st.lock().unwrap().done_n = 0;
            let job = self.job;
            let step = |p: &Path, n: u64| {
                let new = *last.borrow() != p;
                if new {
                    *last.borrow_mut() = p.into();
                }
                let mut st = job.st.lock().unwrap();
                if new {
                    st.cur = p.to_string_lossy().into();
                    st.done_n += 1;
                }
                st.done_b += n;
                drop(st);
                job.check().is_ok()
            };
            let Err(e) = archive::pack(&pack, &items, &part, &step, &bad) else { break };
            let _ = fs::remove_file(&part);
            if e.to_string() == "sfxbig" {
                self.job.fail(Fail::at("sfxbig", &to));
                return Ok(());
            }
            // Again, and without the file if the user skips it.
            let lost = bad.take();
            let mut e = Some(e);
            let again = self.attempt(lost.as_deref().unwrap_or(&to), |_| e.take().map_or(Ok(()), Err))?.is_some();
            match lost {
                _ if again => {}
                Some(p) => items.retain(|i| i.path != p),
                None => return Ok(()),
            }
        }
        let name = to.file_name().unwrap().to_string_lossy().into_owned();
        let mut end = to.clone();
        let done = self.attempt(&to, |_| {
            end = free_name(&dir, &name, false);
            patient(|| rename_noreplace(&part, &end))
        })?;
        if done.is_some() {
            self.acts.push(Act::Created(end.clone()));
            self.job.st.lock().unwrap().made.push(end.to_string_lossy().into());
        }
        Ok(())
    }

    /// Everything below `p`. Files that can not be read are asked about now, not in the middle.
    fn gather(&mut self, p: &Path, name: String, items: &mut Vec<Item>) -> Go<()> {
        self.job.check()?;
        let Some(m) = self.attempt(p, |_| fs::symlink_metadata(p))? else { return Ok(()) };
        if m.file_type().is_symlink() {
            self.job.fail(Fail::at("link", p));
        } else if m.is_dir() {
            items.push(Item { path: p.into(), name: name.clone(), dir: true, size: 0 });
            self.each_child(p, |me, c, n| me.gather(c, format!("{name}/{}", n.to_string_lossy()), items))?;
        } else if self.attempt(p, |_| File::open(p).map(drop))?.is_some() {
            let mut st = self.job.st.lock().unwrap();
            st.total_b += m.len();
            st.total_n += 1;
            drop(st);
            items.push(Item { path: p.into(), name, dir: false, size: m.len() });
        }
        Ok(())
    }
}

/// Fresh files are often held for a moment by a virus scanner.
fn patient(f: impl Fn() -> io::Result<()>) -> io::Result<()> {
    for i in 1.. {
        match f() {
            Err(e) if i < 15 && cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33)) => std::thread::sleep(std::time::Duration::from_millis(100)),
            r => return r,
        }
    }
    unreachable!()
}
