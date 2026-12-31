//! Copy, move, recycle, delete and undo, as jobs with progress, pause, questions and a queue.
//!
//! Rules the whole file keeps:
//! * nothing is ever overwritten without an answer from the user;
//! * a replaced file is swapped only after the new one is completely written;
//! * a moved file is removed from its old place only after its copy is complete;
//! * links and junctions are handled as links, never followed.

use crate::err::{Fail, Res};
use crate::fsutil::*;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};

mod arch;

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Queued,
    Running,
    Paused,
    Ask,
    Done,
    Cancelled,
}

#[derive(Clone, Debug)]
pub enum Act {
    /// Was at the first path, is now at the second one.
    Moved(PathBuf, PathBuf),
    Created(PathBuf),
    RemovedDir(PathBuf),
    /// An empty folder that came back; taking it back removes it only while it is empty.
    BackDir(PathBuf),
    Trashed(PathBuf),
}

#[derive(Clone, Debug)]
pub struct Undo {
    pub label: String,
    pub acts: Vec<Act>,
}
impl Undo {
    pub fn renamed(from: PathBuf, to: PathBuf) -> Self {
        Undo { label: "rename".into(), acts: vec![Act::Moved(from, to)] }
    }
    pub fn created(p: Vec<PathBuf>, label: &str) -> Self {
        Undo { label: label.into(), acts: p.into_iter().map(Act::Created).collect() }
    }
}

struct State {
    status: Status,
    total_b: u64,
    total_n: u64,
    done_b: u64,
    done_n: u64,
    cur: String,
    ask: Option<Value>,
    answer: Option<(String, bool)>,
    fails: Vec<Fail>,
    skipped: u64,
    /// Deleted for good, because there was no Recycle Bin for them.
    gone: u64,
    made: Vec<String>,
    /// From and to, so that colours and favourites can follow a folder.
    moved: Vec<(String, String)>,
}

pub struct Job {
    pub id: u64,
    op: String,
    src: Vec<PathBuf>,
    dst: Option<PathBuf>,
    undo: Option<Undo>,
    /// How to make an archive. Never shown, because a password may be in it.
    opts: Value,
    st: Mutex<State>,
    cv: Condvar,
    paused: AtomicBool,
    cancel: AtomicBool,
}

/// The user cancelled.
#[derive(Debug)]
struct Stop;
type Go<T> = Result<T, Stop>;

impl Job {
    /// Called often: waits while paused, ends when cancelled.
    fn check(&self) -> Go<()> {
        if self.cancel.load(SeqCst) {
            return Err(Stop);
        }
        if self.paused.load(SeqCst) {
            let mut st = self.st.lock().unwrap();
            keep_awake(false);
            while self.paused.load(SeqCst) && !self.cancel.load(SeqCst) {
                st.status = Status::Paused;
                st = self.cv.wait(st).unwrap();
            }
            keep_awake(true);
            st.status = Status::Running;
            if self.cancel.load(SeqCst) {
                return Err(Stop);
            }
        }
        Ok(())
    }

    fn ask(&self, q: Value) -> Go<(String, bool)> {
        keep_awake(false);
        let r = self.wait_answer(q);
        keep_awake(true);
        r
    }

    fn wait_answer(&self, q: Value) -> Go<(String, bool)> {
        let mut st = self.st.lock().unwrap();
        st.ask = Some(q);
        st.answer = None;
        st.status = Status::Ask;
        loop {
            if self.cancel.load(SeqCst) {
                st.ask = None;
                return Err(Stop);
            }
            if let Some(a) = st.answer.take() {
                st.ask = None;
                st.status = Status::Running;
                return Ok(a);
            }
            st = self.cv.wait(st).unwrap();
        }
    }

    fn cur(&self, p: &Path) {
        self.st.lock().unwrap().cur = p.to_string_lossy().into();
    }
    fn fail(&self, f: Fail) {
        self.st.lock().unwrap().fails.push(f);
    }
    fn live(&self) -> bool {
        !matches!(self.st.lock().unwrap().status, Status::Done | Status::Cancelled)
    }
}

#[derive(Default)]
struct Queue {
    list: Mutex<VecDeque<Arc<Job>>>,
    cv: Condvar,
}

pub struct Jobs {
    all: Mutex<Vec<Arc<Job>>>,
    undo: Mutex<Vec<Undo>>,
    redo: Mutex<Vec<Undo>>,
    sizes: Arc<crate::sizes::Sizes>,
    index: Arc<crate::index::Index>,
    next: AtomicU64,
    queue: Queue,
}

impl Jobs {
    pub fn new(sizes: Arc<crate::sizes::Sizes>, index: Arc<crate::index::Index>) -> Arc<Self> {
        let j = Arc::new(Jobs {
            all: Mutex::new(vec![]),
            undo: Mutex::new(vec![]),
            redo: Mutex::new(vec![]),
            sizes,
            index,
            next: AtomicU64::new(1),
            queue: Queue::default(),
        });
        let w = Arc::downgrade(&j);
        std::thread::spawn(move || loop {
            let Some(jobs) = w.upgrade() else { return };
            let job = {
                let mut q = jobs.queue.list.lock().unwrap();
                if q.is_empty() {
                    // Wakes now and then so that the thread can end with the program.
                    q = jobs.queue.cv.wait_timeout(q, std::time::Duration::from_secs(2)).unwrap().0;
                }
                q.pop_front()
            };
            if let Some(job) = job {
                jobs.run(&job);
            }
        });
        j
    }

    /// Copies and moves wait for each other, because two at once make a disk slower, not faster.
    pub fn start(self: &Arc<Self>, op: &str, src: Vec<PathBuf>, dst: Option<PathBuf>, opts: Value) -> Res<u64> {
        let transfer = op == "copy" || op == "move" || op == "extract";
        let pack = op == "compress";
        if !transfer && !pack && op != "trash" && op != "delete" {
            return Err(Fail::new("args", op));
        }
        if src.is_empty() || src.iter().any(|p| !p.is_absolute() || p.file_name().is_none()) {
            return Err(Fail::new("args", "src"));
        }
        if transfer {
            let d = dst.as_ref().ok_or_else(|| Fail::new("args", "dst"))?;
            if !d.is_dir() {
                return Err(Fail::at("notfound", d));
            }
        }
        if pack {
            let d = dst.as_ref().ok_or_else(|| Fail::new("args", "dst"))?;
            check_name(&d.file_name().unwrap_or_default().to_string_lossy())?;
            if !d.parent().is_some_and(|p| p.is_dir()) {
                return Err(Fail::at("notfound", d.parent().unwrap_or(d)));
            }
        }
        Ok(self.spawn(op, src, dst, None, opts, transfer || pack))
    }

    fn spawn(self: &Arc<Self>, op: &str, src: Vec<PathBuf>, dst: Option<PathBuf>, undo: Option<Undo>, opts: Value, queued: bool) -> u64 {
        let id = self.next.fetch_add(1, SeqCst);
        let job = Arc::new(Job {
            id,
            op: op.into(),
            src,
            dst,
            undo,
            opts,
            st: Mutex::new(State {
                status: Status::Queued,
                total_b: 0,
                total_n: 0,
                done_b: 0,
                done_n: 0,
                cur: String::new(),
                ask: None,
                answer: None,
                fails: vec![],
                skipped: 0,
                gone: 0,
                made: vec![],
                moved: vec![],
            }),
            cv: Condvar::new(),
            paused: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
        });
        self.all.lock().unwrap().push(job.clone());
        if queued {
            self.queue.list.lock().unwrap().push_back(job);
            self.queue.cv.notify_one();
        } else {
            let me = self.clone();
            std::thread::spawn(move || me.run(&job));
        }
        id
    }

    pub fn push_undo(&self, u: Undo) {
        self.sizes.stale();
        self.touched(&u.acts, &[]);
        if !u.acts.is_empty() {
            // Something new happened, so what was undone before can not be done again.
            self.redo.lock().unwrap().clear();
            Self::keep(&self.undo, u);
        }
    }
    /// Tells the search index where something changed.
    fn touched(&self, acts: &[Act], src: &[PathBuf]) {
        let mut v: Vec<&Path> = src.iter().map(|p| p.as_path()).collect();
        for a in acts {
            match a {
                Act::Moved(x, y) => v.extend([x.as_path(), y]),
                Act::Created(p) | Act::RemovedDir(p) | Act::BackDir(p) | Act::Trashed(p) => v.push(p),
            }
        }
        let dirs: Vec<PathBuf> = v.iter().filter_map(|p| p.parent()).map(Path::to_path_buf).collect();
        self.index.touched(&dirs);
    }
    fn keep(list: &Mutex<Vec<Undo>>, u: Undo) {
        if u.acts.is_empty() {
            return;
        }
        let mut v = list.lock().unwrap();
        v.push(u);
        if v.len() > 50 {
            v.remove(0);
        }
    }

    pub fn undo_info(&self) -> Value {
        let v = self.undo.lock().unwrap();
        json!({ "n": v.len(), "label": v.last().map(|u| u.label.clone()), "redo": self.redo.lock().unwrap().len() })
    }

    pub fn undo(self: &Arc<Self>) -> Res<u64> {
        self.back(&self.undo, "undo")
    }
    pub fn redo(self: &Arc<Self>) -> Res<u64> {
        self.back(&self.redo, "redo")
    }
    fn back(self: &Arc<Self>, list: &Mutex<Vec<Undo>>, op: &str) -> Res<u64> {
        if self.all.lock().unwrap().iter().any(|j| j.live()) {
            return Err(Fail::new("busy", ""));
        }
        let u = list.lock().unwrap().pop().ok_or_else(|| Fail::new(if op == "undo" { "noundo" } else { "noredo" }, ""))?;
        Ok(self.spawn(op, vec![], None, Some(u), Value::Null, false))
    }

    pub fn control(&self, id: u64, action: &str, a: &Value) -> Res<()> {
        let mut all = self.all.lock().unwrap();
        let i = all.iter().position(|j| j.id == id).ok_or_else(|| Fail::new("notfound", "job"))?;
        let j = all[i].clone();
        match action {
            "pause" => j.paused.store(true, SeqCst),
            "resume" => j.paused.store(false, SeqCst),
            "cancel" => j.cancel.store(true, SeqCst),
            "answer" => {
                let c = a.get("choice").and_then(|v| v.as_str()).ok_or_else(|| Fail::new("args", "choice"))?;
                if c == "cancel" {
                    j.cancel.store(true, SeqCst);
                } else {
                    let all = a.get("all").and_then(|v| v.as_bool()).unwrap_or(false);
                    let c = match (c, a.get("text").and_then(|v| v.as_str())) {
                        ("password", Some(t)) => format!("pw:{t}"),
                        _ => c.to_string(),
                    };
                    j.st.lock().unwrap().answer = Some((c, all));
                }
            }
            "dismiss" => {
                if !j.live() {
                    all.remove(i);
                }
            }
            _ => return Err(Fail::new("args", action)),
        }
        // Taking the lock first means a thread about to wait can not miss the signal.
        drop(j.st.lock().unwrap());
        j.cv.notify_all();
        Ok(())
    }

    pub fn status(&self) -> Value {
        let all = self.all.lock().unwrap();
        json!(all
            .iter()
            .map(|j| {
                let s = j.st.lock().unwrap();
                json!({ "id": j.id, "op": j.op, "label": j.undo.as_ref().map(|u| u.label.clone()), "status": s.status,
                    "count": j.src.len(), "first": j.src.first().map(|p| p.to_string_lossy().into_owned()),
                    "dst": j.dst.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    "total_b": s.total_b, "total_n": s.total_n, "done_b": s.done_b, "done_n": s.done_n, "cur": s.cur,
                    "ask": s.ask, "fails": s.fails.iter().take(100).collect::<Vec<_>>(), "fail_n": s.fails.len(),
                    "skipped": s.skipped, "gone": s.gone, "made": s.made, "moved": s.moved, "src": j.src.iter().take(1000).map(|p| p.to_string_lossy()).collect::<Vec<_>>() })
            })
            .collect::<Vec<_>>())
    }

    fn run(&self, job: &Arc<Job>) {
        if job.check().is_ok() {
            job.st.lock().unwrap().status = Status::Running;
        }
        let mut r = Run { job, acts: vec![], conflict: None, skip_errors: false, moving: job.op == "move", undoing: false, no_bin: None, replaced: vec![], tmp: 0 };
        keep_awake(true);
        let end = match job.op.as_str() {
            "copy" | "move" => r.transfer(),
            "extract" => r.extract(),
            "compress" => r.compress(),
            "trash" => r.trash(),
            "delete" => r.delete_all(),
            _ => r.undo(),
        };
        keep_awake(false);
        let acts = std::mem::take(&mut r.acts);
        let moved = |a: &Act| if let Act::Moved(x, y) = a { is_real_dir(y).then(|| (x.to_string_lossy().into(), y.to_string_lossy().into())) } else { None };
        job.st.lock().unwrap().moved = acts.iter().filter_map(moved).take(1000).collect();
        match job.undo.as_ref().map(|u| u.label.clone()) {
            None => {
                self.touched(&[], &job.src);
                self.push_undo(Undo { label: job.op.clone(), acts })
            }
            // What an undo did is itself a list that can be undone: that is the redo, and the reverse.
            Some(label) => {
                self.sizes.stale();
                self.touched(&acts, &[]);
                Self::keep(if job.op == "undo" { &self.redo } else { &self.undo }, Undo { label, acts });
            }
        }
        let mut st = job.st.lock().unwrap();
        st.ask = None;
        st.cur.clear();
        st.status = if end.is_err() { Status::Cancelled } else { Status::Done };
    }
}

/// The computer must not go to sleep in the middle of a long copy. Windows ties this to the thread
/// that asks, so it ends with the job; while a job waits for the user, sleeping is allowed.
fn keep_awake(on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Power::*;
        SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS });
    }
    #[cfg(not(windows))]
    let _ = on;
}

struct Run<'a> {
    job: &'a Arc<Job>,
    acts: Vec<Act>,
    conflict: Option<String>,
    skip_errors: bool,
    moving: bool,
    undoing: bool,
    /// What to do with things that no Recycle Bin takes, once the user answered for all.
    no_bin: Option<String>,
    /// Files that took the place of others while moving.
    replaced: Vec<PathBuf>,
    tmp: u32,
}

/// Where a file goes after a name conflict was settled.
enum Place {
    New(PathBuf),
    Replace(PathBuf),
    Skip,
}

impl Run<'_> {
    /// Runs something until it works, or the user skips it. `None` means skipped.
    fn attempt<T>(&mut self, p: &Path, mut f: impl FnMut(&Job) -> io::Result<T>) -> Go<Option<T>> {
        loop {
            self.job.check()?;
            match f(self.job) {
                Ok(v) => return Ok(Some(v)),
                Err(e) => {
                    self.job.check()?;
                    let mut fail = Fail::io(&e, p);
                    if self.undoing && fail.code == "other" {
                        fail.code = "nobin".into();
                    }
                    if !self.skip_errors {
                        let (c, all) = self.job.ask(json!({ "kind": "error", "fail": fail }))?;
                        if c == "retry" {
                            continue;
                        }
                        self.skip_errors = all;
                    }
                    self.job.fail(fail);
                    return Ok(None);
                }
            }
        }
    }

    fn scan(&self, p: &Path, b: &mut u64, n: &mut u64) -> Go<()> {
        self.job.check()?;
        let Ok(m) = fs::symlink_metadata(p) else { return Ok(()) };
        *n += 1;
        if m.is_dir() && !m.file_type().is_symlink() {
            if let Ok(rd) = fs::read_dir(p) {
                for e in rd.flatten() {
                    match e.metadata() {
                        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => self.scan(&e.path(), b, n)?,
                        Ok(m) => {
                            *n += 1;
                            *b += m.len();
                        }
                        _ => {}
                    }
                }
            }
        } else {
            *b += m.len();
        }
        let mut st = self.job.st.lock().unwrap();
        st.total_b = *b;
        st.total_n = *n;
        Ok(())
    }

    fn transfer(&mut self) -> Go<()> {
        let dst = self.job.dst.clone().unwrap();
        let src = if self.moving { self.allowed() } else { self.job.src.clone() };
        let renames = self.moving && src.iter().all(|s| same_volume(s, &dst));
        if renames {
            self.job.st.lock().unwrap().total_n = src.len() as u64;
        } else {
            let (mut b, mut n) = (0, 0);
            for s in &src {
                self.scan(s, &mut b, &mut n)?;
            }
            while let Some(free) = free_space(&dst).filter(|f| *f < b) {
                let (c, _) = self.job.ask(json!({ "kind": "space", "need": b, "free": free, "dst": dst.to_string_lossy() }))?;
                if c != "retry" {
                    break;
                }
            }
        }
        for s in &src {
            self.job.check()?;
            let name = s.file_name().unwrap().to_string_lossy().into_owned();
            let real_dir = is_real_dir(s);
            if real_dir && is_inside(&dst, s) {
                self.job.fail(Fail::at("inside", s));
                continue;
            }
            let here = s.parent().map(|p| same_path(p, &dst)).unwrap_or(false);
            if here && self.moving {
                continue; // It is already there.
            }
            let target = if here { free_name(&dst, &name, real_dir) } else { dst.join(&name) };
            let made = if self.moving { self.move_item(s, &target, true)? } else { self.copy_item(s, &target, true)? };
            if let Some(p) = made {
                self.job.st.lock().unwrap().made.push(p.to_string_lossy().into());
            }
            if renames {
                self.job.st.lock().unwrap().done_n += 1;
            }
        }
        Ok(())
    }

    fn settle(&mut self, src: &Path, target: &Path) -> Go<Place> {
        let Ok(tm) = fs::symlink_metadata(target) else { return Ok(Place::New(target.into())) };
        let Ok(sm) = fs::symlink_metadata(src) else { return Ok(Place::New(target.into())) };
        let plain = |m: &fs::Metadata| m.is_file();
        let can_replace = plain(&tm) && plain(&sm);
        let known = self.conflict.clone().filter(|c| can_replace || c != "replace");
        let choice = match known {
            Some(c) => c,
            None => {
                let info = |p: &Path, m: &fs::Metadata| json!({ "path": p.to_string_lossy(), "size": m.len(), "mtime": crate::list::millis(m.modified()), "dir": m.is_dir() });
                let (c, all) = self.job.ask(json!({ "kind": "conflict", "src": info(src, &sm), "dst": info(target, &tm), "can_replace": can_replace }))?;
                if all {
                    self.conflict = Some(c.clone());
                }
                c
            }
        };
        Ok(match choice.as_str() {
            "replace" if can_replace => Place::Replace(target.into()),
            "both" => {
                let name = target.file_name().unwrap().to_string_lossy().into_owned();
                Place::New(free_name(target.parent().unwrap(), &name, sm.is_dir()))
            }
            _ => {
                let mut st = self.job.st.lock().unwrap();
                st.skipped += 1;
                st.done_b += if sm.is_file() { sm.len() } else { 0 };
                st.done_n += 1;
                Place::Skip
            }
        })
    }

    /// `rec`: write this item in the undo list. Things inside a new folder go with that folder.
    fn copy_item(&mut self, src: &Path, target: &Path, rec: bool) -> Go<Option<PathBuf>> {
        self.job.check()?;
        let Some(m) = self.attempt(src, |_| fs::symlink_metadata(src))? else { return Ok(None) };
        if !m.is_dir() || m.file_type().is_symlink() {
            return self.copy_leaf(src, target, &m, rec);
        }
        let mut target = target.to_path_buf();
        let mut fresh = false;
        if !is_real_dir(&target) {
            match self.settle(src, &target)? {
                Place::New(p) => target = p,
                _ => return Ok(None),
            }
            if self.attempt(&target, |_| fs::create_dir(&target))?.is_none() {
                return Ok(None);
            }
            fresh = true;
            if rec && !self.undoing {
                self.acts.push(if self.moving { Act::Moved(src.into(), target.clone()) } else { Act::Created(target.clone()) });
            }
        }
        self.each_child(src, |me, child, name| me.copy_item(child, &target.join(name), rec && !fresh).map(|_| ()))?;
        if fresh {
            copy_dir_look(src, &target);
        }
        self.job.st.lock().unwrap().done_n += 1;
        if self.moving {
            self.drop_dir(src, rec && !fresh);
        }
        Ok(Some(target))
    }

    fn each_child(&mut self, dir: &Path, mut f: impl FnMut(&mut Self, &Path, &std::ffi::OsStr) -> Go<()>) -> Go<()> {
        let Some(v) = self.attempt(dir, |_| fs::read_dir(dir)?.map(|e| e.map(|e| e.file_name())).collect::<io::Result<Vec<_>>>())? else {
            return Ok(());
        };
        for name in v {
            f(self, &dir.join(&name), &name)?;
        }
        Ok(())
    }

    /// After a move: the old folder goes only when nothing was left in it.
    fn drop_dir(&mut self, src: &Path, rec: bool) {
        let empty = fs::read_dir(src).map(|mut r| r.next().is_none()).unwrap_or(false);
        if empty && remove_empty_dir(src).is_ok() && rec && !self.undoing {
            self.acts.push(Act::RemovedDir(src.into()));
        }
    }

    fn copy_leaf(&mut self, src: &Path, target: &Path, m: &fs::Metadata, rec: bool) -> Go<Option<PathBuf>> {
        let (target, replace) = match self.settle(src, target)? {
            Place::New(p) => (p, false),
            Place::Replace(p) => (p, true),
            Place::Skip => return Ok(None),
        };
        self.job.cur(src);
        self.tmp += 1;
        let write_to = if replace { target.with_file_name(format!("~td{}_{}.tmp", self.job.id, self.tmp)) } else { target.clone() };
        let base = self.job.st.lock().unwrap().done_b;
        let link = m.file_type().is_symlink();
        let done = self.attempt(src, |job| {
            let r = if link { copy_link(src, &write_to) } else { copy_file(job, src, &write_to, base) };
            let r = r.and_then(|_| {
                if !link && fs::metadata(&write_to)?.len() != fs::metadata(src)?.len() {
                    return Err(io::Error::other("size differs"));
                }
                if replace {
                    clear_readonly(&target);
                    fs::rename(&write_to, &target)?;
                }
                Ok(())
            });
            if let Err(e) = &r {
                job.st.lock().unwrap().done_b = base;
                // Remove our own unfinished file, but not one that somebody else just made.
                if replace || e.to_string() == "size differs" {
                    let _ = remove_leaf(&write_to);
                }
            }
            r
        });
        let done = done?;
        {
            let mut st = self.job.st.lock().unwrap();
            st.done_b = base + m.len();
            st.done_n += 1;
        }
        if done.is_none() {
            return Ok(None);
        }
        if replace {
            self.replaced.push(target.clone());
        }
        if self.moving && self.attempt(src, |_| remove_leaf(src))?.is_none() {
            // The old one could not be removed, so this became a copy.
            if rec && !replace && !self.undoing {
                self.acts.push(Act::Created(target.clone()));
            }
            return Ok(Some(target));
        }
        if rec && !self.undoing {
            if self.moving {
                self.acts.push(Act::Moved(src.into(), target.clone()));
            } else if !replace {
                self.acts.push(Act::Created(target.clone()));
            }
        }
        Ok(Some(target))
    }

    fn move_item(&mut self, src: &Path, target: &Path, rec: bool) -> Go<Option<PathBuf>> {
        self.job.check()?;
        self.job.cur(src);
        if !same_volume(src, target.parent().unwrap_or(target)) {
            return self.copy_item(src, target, rec);
        }
        if is_real_dir(src) && is_real_dir(target) && !same_path(src, target) {
            self.each_child(src, |me, child, name| me.move_item(child, &target.join(name), rec).map(|_| ()))?;
            self.drop_dir(src, rec);
            return Ok(Some(target.into()));
        }
        let place = if same_path(src, target) { Place::New(target.into()) } else { self.settle(src, target)? };
        let (to, replace) = match place {
            Place::New(p) => (p, false),
            Place::Replace(p) => (p, true),
            Place::Skip => return Ok(None),
        };
        let done = self.attempt(src, |_| {
            if replace {
                clear_readonly(&to);
                fs::rename(src, &to)
            } else {
                rename_noreplace(src, &to)
            }
        })?;
        if done.is_none() {
            return Ok(None);
        }
        if replace {
            self.replaced.push(to.clone());
        }
        if rec && !self.undoing {
            self.acts.push(Act::Moved(src.into(), to.clone()));
        }
        Ok(Some(to))
    }

    /// What may leave its place. System folders are refused, whatever the user answered before.
    fn allowed(&self) -> Vec<PathBuf> {
        let (no, yes): (Vec<_>, Vec<_>) = self.job.src.iter().cloned().partition(|p| is_protected(p));
        for p in no {
            self.job.fail(Fail::at("protected", &p));
        }
        yes
    }

    fn trash(&mut self) -> Go<()> {
        let src = self.allowed();
        self.job.st.lock().unwrap().total_n = src.len() as u64;
        let mut gone: Vec<PathBuf> = vec![];
        for part in src.chunks(16) {
            self.job.check()?;
            self.job.cur(&part[0]);
            if trash_many(part).is_err() {
                // One of them has a problem: go one by one to find it.
                for p in part.iter().filter(|p| exists(p)) {
                    self.trash_one(p, &mut gone)?;
                }
            }
            for p in part.iter().filter(|p| !exists(p) && !gone.contains(p)) {
                self.acts.push(Act::Trashed(p.clone()));
            }
            self.job.st.lock().unwrap().done_n = src.len().min(self.acts.len() + gone.len()) as u64;
        }
        Ok(())
    }

    /// Too large for the bin, or a drive without one: the user may delete it for good, or leave it.
    fn trash_one(&mut self, p: &PathBuf, gone: &mut Vec<PathBuf>) -> Go<()> {
        self.job.check()?;
        match trash_many(std::slice::from_ref(p)) {
            Ok(()) => return Ok(()),
            Err(e) if Fail::io(&e, p).code != "other" => {
                return self.attempt(p, |_| trash_many(std::slice::from_ref(p))).map(|_| ());
            }
            Err(_) => {}
        }
        let choice = match self.no_bin.clone() {
            Some(c) => c,
            None => {
                let (c, all) = self.job.ask(json!({ "kind": "nobin", "path": p.to_string_lossy(), "dir": is_real_dir(p) }))?;
                if all {
                    self.no_bin = Some(c.clone());
                }
                c
            }
        };
        if choice == "delete" {
            self.delete(p)?;
            if !exists(p) {
                gone.push(p.clone());
                self.job.st.lock().unwrap().gone += 1;
            }
        } else {
            self.job.st.lock().unwrap().skipped += 1;
        }
        Ok(())
    }

    fn delete_all(&mut self) -> Go<()> {
        let src = self.allowed();
        let (mut b, mut n) = (0, 0);
        for s in &src {
            self.scan(s, &mut b, &mut n)?;
        }
        for s in &src {
            self.delete(s)?;
        }
        Ok(())
    }
    fn delete(&mut self, p: &Path) -> Go<()> {
        self.job.check()?;
        self.job.cur(p);
        if is_real_dir(p) {
            self.each_child(p, |me, child, _| me.delete(child))?;
            // If something inside was skipped, the folder has to stay too.
            if fs::read_dir(p).map(|mut r| r.next().is_none()).unwrap_or(true) {
                self.attempt(p, |_| remove_empty_dir(p))?;
            }
        } else {
            let len = fs::symlink_metadata(p).map(|m| m.len()).unwrap_or(0);
            self.attempt(p, |_| remove_leaf(p))?;
            self.job.st.lock().unwrap().done_b += len;
        }
        self.job.st.lock().unwrap().done_n += 1;
        Ok(())
    }

    fn undo(&mut self) -> Go<()> {
        self.undoing = true;
        self.moving = true;
        let acts = self.job.undo.clone().map(|u| u.acts).unwrap_or_default();
        self.job.st.lock().unwrap().total_n = acts.len() as u64;
        let mut bin = vec![];
        for a in acts.iter().rev() {
            self.job.check()?;
            match a {
                Act::Moved(from, to) => {
                    if !exists(to) {
                        self.job.fail(Fail::at("notfound", to));
                    } else {
                        if let Some(d) = from.parent() {
                            let _ = fs::create_dir_all(d);
                        }
                        if let Some(p) = self.move_item(to, from, false)? {
                            self.acts.push(Act::Moved(to.clone(), p.clone()));
                            self.job.st.lock().unwrap().made.push(p.to_string_lossy().into());
                        }
                    }
                }
                Act::Created(p) if exists(p) => {
                    if self.attempt(p, |_| trash_many(std::slice::from_ref(p)))?.is_some() {
                        self.acts.push(Act::Trashed(p.clone()));
                    }
                }
                Act::RemovedDir(p) => {
                    if !exists(p) && fs::create_dir_all(p).is_ok() {
                        self.acts.push(Act::BackDir(p.clone()));
                    }
                }
                Act::BackDir(p) => {
                    if fs::remove_dir(p).is_ok() {
                        self.acts.push(Act::RemovedDir(p.clone()));
                    }
                }
                Act::Trashed(p) => bin.push(p.clone()),
                Act::Created(_) => {}
            }
            self.job.st.lock().unwrap().done_n += 1;
        }
        if !bin.is_empty() {
            for f in restore_many(&bin) {
                // Not restored: whatever has this name now is not ours to touch in a redo.
                bin.retain(|p| p.to_string_lossy() != f.path.as_str());
                self.job.fail(f);
            }
            self.acts.extend(bin.iter().filter(|p| exists(p)).map(|p| Act::Created(p.clone())));
            let mut st = self.job.st.lock().unwrap();
            st.made.extend(bin.iter().filter(|p| exists(p)).map(|p| p.to_string_lossy().into_owned()));
        }
        Ok(())
    }
}

fn step(job: &Job, base: u64, now: u64) -> bool {
    job.st.lock().unwrap().done_b = base + now;
    job.check().is_ok()
}

#[cfg(windows)]
fn copy_file(job: &Job, src: &Path, dst: &Path, base: u64) -> io::Result<()> {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::*;
    struct Ctx<'a> {
        job: &'a Job,
        base: u64,
    }
    unsafe extern "system" fn progress(
        _t: i64, now: i64, _s: i64, _sn: i64, _n: u32, _r: LPPROGRESS_ROUTINE_CALLBACK_REASON, _a: HANDLE, _b: HANDLE, c: *const c_void,
    ) -> COPYPROGRESSROUTINE_PROGRESS {
        let c = unsafe { &*(c as *const Ctx) };
        if step(c.job, c.base, now as u64) { PROGRESS_CONTINUE } else { PROGRESS_CANCEL }
    }
    let c = Ctx { job, base };
    let (a, b) = (wide(src), wide(dst));
    // Windows itself copies the content, dates, attributes and extra streams, and removes the
    // unfinished file when the copy is cancelled.
    unsafe {
        CopyFileExW(
            PCWSTR(a.as_ptr()),
            PCWSTR(b.as_ptr()),
            Some(progress),
            Some(&c as *const Ctx as *const c_void),
            None,
            COPY_FILE_FAIL_IF_EXISTS | COPY_FILE_ALLOW_DECRYPTED_DESTINATION,
        )
    }
    .map_err(win_io)
}

#[cfg(not(windows))]
fn copy_file(job: &Job, src: &Path, dst: &Path, base: u64) -> io::Result<()> {
    use std::io::{Read, Write};
    let mut r = fs::File::open(src)?;
    let mut w = fs::OpenOptions::new().write(true).create_new(true).open(dst)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0u64;
    loop {
        let k = r.read(&mut buf)?;
        if k == 0 {
            break;
        }
        w.write_all(&buf[..k])?;
        n += k as u64;
        if !step(job, base, n) {
            let _ = fs::remove_file(dst);
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
    }
    let m = r.metadata()?;
    w.set_times(fs::FileTimes::new().set_modified(m.modified()?))?;
    fs::set_permissions(dst, m.permissions())
}

#[cfg(windows)]
fn copy_link(src: &Path, dst: &Path) -> io::Result<()> {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    let to = fs::read_link(src)?;
    if is_dir_link(&fs::symlink_metadata(src)?) { symlink_dir(to, dst) } else { symlink_file(to, dst) }
}
#[cfg(not(windows))]
fn copy_link(src: &Path, dst: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(src)?, dst)
}

/// Dates and attributes of a copied folder (hidden, custom icon...). Not worth stopping for.
#[cfg(windows)]
fn copy_dir_look(src: &Path, dst: &Path) {
    use std::os::windows::fs::{FileTimesExt, MetadataExt, OpenOptionsExt};
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_FLAGS_AND_ATTRIBUTES};
    let Ok(m) = fs::metadata(src) else { return };
    // FILE_WRITE_ATTRIBUTES, and the flag that allows opening a folder.
    if let Ok(h) = fs::OpenOptions::new().access_mode(0x100).custom_flags(0x0200_0000).open(dst) {
        let mut t = fs::FileTimes::new();
        if let Ok(x) = m.modified() {
            t = t.set_modified(x);
        }
        if let Ok(x) = m.created() {
            t = t.set_created(x);
        }
        let _ = h.set_times(t);
    }
    let a = m.file_attributes() & 0x7; // read-only, hidden, system
    if a != 0 {
        let w = wide(dst);
        let _ = unsafe { SetFileAttributesW(PCWSTR(w.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(a | 0x10)) };
    }
}
#[cfg(not(windows))]
fn copy_dir_look(src: &Path, dst: &Path) {
    if let (Ok(m), Ok(h)) = (fs::metadata(src), fs::File::open(dst)) {
        if let Ok(t) = m.modified() {
            let _ = h.set_times(fs::FileTimes::new().set_modified(t));
        }
    }
}

// --- Recycle Bin -----------------------------------------------------------------------------

#[cfg(all(windows, not(feature = "faketrash")))]
pub fn trash_many(p: &[PathBuf]) -> io::Result<()> {
    trash::delete_all(p).map_err(|e| match e {
        trash::Error::Os { code, description } => {
            let c = code as u32;
            if (c >> 16) == 0x8007 { io::Error::from_raw_os_error((c & 0xffff) as i32) } else { io::Error::other(description) }
        }
        e => io::Error::other(e.to_string()),
    })?;
    if p.iter().any(|p| exists(p)) { Err(io::Error::other("still there")) } else { Ok(()) }
}

/// Brings items back from the Recycle Bin, the newest one for each path.
#[cfg(all(windows, not(feature = "faketrash")))]
pub fn restore_many(want: &[PathBuf]) -> Vec<Fail> {
    let list = match trash::os_limited::list() {
        Ok(l) => l,
        Err(e) => return vec![Fail::new("other", &e.to_string())],
    };
    let mut fails = vec![];
    for w in want {
        // The bin remembers the full path, which can differ from the one that was used here.
        let full = crate::fsutil::full_path(w);
        let best = list.iter().filter(|i| same_path(&i.original_path(), w) || same_path(&i.original_path(), &full)).max_by_key(|i| i.time_deleted);
        match best {
            None => {
                let mut f = Fail::at("notinbin", w);
                let last = list.iter().max_by_key(|i| i.time_deleted).map(|i| i.original_path().to_string_lossy().into_owned());
                f.detail = format!("looked for {}; {} in the bin, newest {}", full.display(), list.len(), last.unwrap_or_default());
                fails.push(f)
            }
            Some(_) if exists(w) => fails.push(Fail::at("exists", w)),
            Some(i) => {
                if let Some(d) = w.parent() {
                    let _ = fs::create_dir_all(d);
                }
                if let Err(e) = trash::os_limited::restore_all([i.clone()]) {
                    fails.push(Fail { code: "other".into(), detail: e.to_string(), path: w.to_string_lossy().into() });
                }
            }
        }
    }
    fails
}

/// For tests on systems without a Recycle Bin: a plain folder plays its part.
#[cfg(any(not(windows), feature = "faketrash"))]
static BIN: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(vec![]);
#[cfg(any(not(windows), feature = "faketrash"))]
pub fn trash_many(p: &[PathBuf]) -> io::Result<()> {
    let bin = std::env::temp_dir().join("tdbin");
    fs::create_dir_all(&bin)?;
    for p in p {
        if p.components().any(|c| c.as_os_str() == "nobin") {
            return Err(io::Error::other("no bin here"));
        }
        let mut list = BIN.lock().unwrap();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let to = bin.join(format!("{now}_{}", list.len()));
        fs::rename(p, &to)?;
        list.push((p.clone(), to));
    }
    Ok(())
}
#[cfg(any(not(windows), feature = "faketrash"))]
pub fn restore_many(want: &[PathBuf]) -> Vec<Fail> {
    let list = BIN.lock().unwrap();
    want.iter()
        .filter_map(|w| match list.iter().rev().find(|(o, t)| o == w && exists(t)) {
            None => Some(Fail::at("notinbin", w)),
            Some(_) if exists(w) => Some(Fail::at("exists", w)),
            Some((o, t)) => fs::rename(t, o).err().map(|e| Fail::io(&e, w)),
        })
        .collect()
}
