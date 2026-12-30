//! Folder sizes, counted in the background.
//!
//! Each part of the screen that shows sizes has an `owner` number and a list of folders it wants.
//! A new list replaces the old one, so leaving a folder stops the counting that nobody needs now.
//! Links and junctions are not followed.

use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Sum {
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
    /// Folders that could not be opened, so the sum is a minimum.
    pub closed: u64,
}

#[derive(Default)]
struct Entry {
    now: [AtomicU64; 4],
    wanted: AtomicBool,
    st: Mutex<St>,
}
#[derive(Default)]
struct St {
    last: Option<Sum>,
    good_until: Option<Instant>,
    busy: bool,
    todo: bool,
}

#[derive(Default)]
struct Inner {
    map: HashMap<PathBuf, Arc<Entry>>,
    owners: HashMap<u64, Vec<PathBuf>>,
}

#[derive(Default)]
pub struct Sizes {
    inner: Mutex<Inner>,
    cv: Condvar,
}

impl Sizes {
    pub fn new() -> Arc<Self> {
        let s = Arc::new(Sizes::default());
        for _ in 0..3 {
            let w = Arc::downgrade(&s);
            std::thread::spawn(move || loop {
                let Some(s) = w.upgrade() else { return };
                if let Some((p, e)) = s.next() {
                    s.count(p, &e);
                }
            });
        }
        s
    }

    pub fn want(&self, owner: u64, paths: Vec<PathBuf>, fresh: bool) {
        let mut i = self.inner.lock().unwrap();
        for p in &paths {
            let e = i.map.entry(p.clone()).or_default();
            // Before the lock: a count that is just giving up looks at this flag under the same lock.
            e.wanted.store(true, Relaxed);
            let mut st = e.st.lock().unwrap();
            if fresh || (!st.busy && st.good_until.is_none_or(|t| t < Instant::now())) {
                st.todo = true;
            }
        }
        if paths.is_empty() {
            i.owners.remove(&owner);
        } else {
            i.owners.insert(owner, paths);
        }
        let all: HashSet<&PathBuf> = i.owners.values().flatten().collect();
        for (p, e) in &i.map {
            e.wanted.store(all.contains(p), Relaxed);
        }
        if i.map.len() > 20_000 {
            i.map.retain(|_, e| e.wanted.load(Relaxed));
        }
        self.cv.notify_all();
    }

    /// `{ "path": [bytes, files, folders, not opened, finished] }`, with the old numbers while new ones are counted.
    pub fn get(&self, owner: u64) -> Value {
        let i = self.inner.lock().unwrap();
        let mut out = serde_json::Map::new();
        let mut left = 0;
        for p in i.owners.get(&owner).into_iter().flatten() {
            let Some(e) = i.map.get(p) else { continue };
            let st = e.st.lock().unwrap();
            let done = !st.busy && !st.todo;
            if !done {
                left += 1;
            }
            let s = st.last.unwrap_or_else(|| e.read());
            out.insert(p.to_string_lossy().into(), json!([s.bytes, s.files, s.dirs, s.closed, done || st.last.is_some()]));
        }
        json!({ "left": left, "sizes": out })
    }

    /// Something was copied, moved or deleted: every number has to be counted again when next wanted.
    pub fn stale(&self) {
        for e in self.inner.lock().unwrap().map.values() {
            let mut st = e.st.lock().unwrap();
            st.good_until = None;
            st.todo = e.wanted.load(Relaxed);
        }
        self.cv.notify_all();
    }

    fn next(&self) -> Option<(PathBuf, Arc<Entry>)> {
        let mut i = self.inner.lock().unwrap();
        for wait in [true, false] {
            for p in i.owners.values().flatten() {
                let e = &i.map[p];
                let mut st = e.st.lock().unwrap();
                if st.todo && !st.busy {
                    st.todo = false;
                    st.busy = true;
                    return Some((p.clone(), e.clone()));
                }
            }
            if wait {
                i = self.cv.wait_timeout(i, Duration::from_secs(5)).unwrap().0;
            }
        }
        None
    }

    fn count(&self, root: PathBuf, e: &Entry) {
        let t = Instant::now();
        for n in &e.now {
            n.store(0, Relaxed);
        }
        let mut todo = vec![root];
        let mut complete = true;
        while let Some(d) = todo.pop() {
            if !e.wanted.load(Relaxed) {
                complete = false;
                break;
            }
            let Ok(rd) = fs::read_dir(&d) else {
                e.now[3].fetch_add(1, Relaxed);
                continue;
            };
            let (mut b, mut f, mut n) = (0, 0, 0);
            for x in rd.flatten() {
                let Ok(m) = x.metadata() else { continue };
                if m.is_dir() && !m.file_type().is_symlink() {
                    n += 1;
                    todo.push(x.path());
                } else {
                    f += 1;
                    b += m.len();
                }
            }
            e.now[0].fetch_add(b, Relaxed);
            e.now[1].fetch_add(f, Relaxed);
            e.now[2].fetch_add(n, Relaxed);
        }
        let mut st = e.st.lock().unwrap();
        st.busy = false;
        if !complete {
            st.todo |= e.wanted.load(Relaxed);
        } else {
            st.last = Some(e.read());
            // What took long to count is counted again less often.
            st.good_until = Some(Instant::now() + (t.elapsed() * 30).max(Duration::from_secs(60)));
        }
    }
}

impl Entry {
    fn read(&self) -> Sum {
        let g = |i: usize| self.now[i].load(Relaxed);
        Sum { bytes: g(0), files: g(1), dirs: g(2), closed: g(3) }
    }
}
