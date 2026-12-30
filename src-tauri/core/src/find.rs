//! A search as the interface sees it: it starts, results come in, it ends or is stopped.

use crate::content::{self, Kind};
use crate::index::{rank, Hit, Index};
use crate::list::{DIR, HIDDEN, LINK, SYSTEM};
use crate::query::{fold, Query};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// More than this is of no use on a screen; the count goes on.
const KEEP: usize = 5000;

#[derive(Default)]
struct St {
    items: Vec<Hit>,
    pdf: Vec<Hit>,
    total: usize,
    seen: usize,
    done: bool,
    slow: bool,
}
#[derive(Default)]
struct Find {
    no: u64,
    stop: AtomicBool,
    st: Mutex<St>,
    cv: Condvar,
}

pub struct Finds {
    index: Arc<Index>,
    all: Mutex<HashMap<u64, Arc<Find>>>,
    no: AtomicU64,
}

pub struct Ask {
    pub owner: u64,
    /// Nothing means all drives.
    pub root: String,
    pub q: String,
    pub inside: bool,
    pub hidden: bool,
}

impl Finds {
    pub fn new(index: Arc<Index>) -> Finds {
        Finds { index, all: Default::default(), no: AtomicU64::new(0) }
    }
    pub fn stop(&self, owner: u64) {
        if let Some(f) = self.all.lock().unwrap().remove(&owner) {
            f.stop.store(true, SeqCst);
        }
    }
    /// A new search of the same owner ends the one before. Answers at once with what is found in a moment.
    pub fn start(&self, a: Ask) -> Value {
        self.stop(a.owner);
        let f = Arc::new(Find { no: self.no.fetch_add(1, SeqCst) + 1, ..Default::default() });
        self.all.lock().unwrap().insert(a.owner, f.clone());
        let (g, ix, owner) = (f.clone(), self.index.clone(), a.owner);
        std::thread::spawn(move || {
            run(&g, &ix, &a);
            g.st.lock().unwrap().done = true;
            g.cv.notify_all();
        });
        let st = f.st.lock().unwrap();
        drop(f.cv.wait_timeout_while(st, Duration::from_millis(150), |s| !s.done).unwrap());
        self.poll(owner, 0, 0)
    }
    /// Results after the first `from`, and PDF files after the first `pdf`.
    pub fn poll(&self, owner: u64, from: usize, pdf: usize) -> Value {
        let Some(f) = self.all.lock().unwrap().get(&owner).cloned() else { return json!({ "no": 0, "done": true, "total": 0, "seen": 0, "items": cols(&[]), "pdf": cols(&[]) }) };
        let s = f.st.lock().unwrap();
        json!({ "no": f.no, "done": s.done, "total": s.total, "seen": s.seen, "slow": s.slow, "items": cols(s.items.get(from..).unwrap_or(&[])), "pdf": cols(s.pdf.get(pdf..).unwrap_or(&[])) })
    }
}

fn cols(v: &[Hit]) -> Value {
    json!({ "n": v.iter().map(|h| &h.path).collect::<Vec<_>>(), "s": v.iter().map(|h| h.size).collect::<Vec<_>>(),
        "m": v.iter().map(|h| h.time as u64 * 1000).collect::<Vec<_>>(), "f": v.iter().map(|h| h.flags).collect::<Vec<_>>() })
}

fn run(f: &Find, ix: &Index, a: &Ask) {
    let q = Query::new(&a.q);
    if q.is_empty() {
        return;
    }
    let roots = if a.root.is_empty() { crate::index::drives(&["fixed", "removable"]) } else { vec![PathBuf::from(&a.root)] };
    let add = |mut v: Vec<Hit>, seen: usize| {
        let mut s = f.st.lock().unwrap();
        s.seen += seen;
        s.total += v.len();
        let room = KEEP - s.items.len();
        if v.len() > room {
            if room > 0 {
                v.select_nth_unstable_by_key(room - 1, |h| rank(&q, h));
            }
            v.truncate(room);
        }
        s.items.extend(v);
    };
    // Content: names are tested first, and the files themselves go to the readers.
    let readers = if a.inside { std::thread::available_parallelism().map_or(3, |n| n.get()).clamp(2, 6) } else { 0 };
    let (tx, rx): (SyncSender<(PathBuf, Hit, Kind)>, Receiver<_>) = sync_channel(256);
    let rx = Mutex::new(rx);
    std::thread::scope(|s| {
        for _ in 0..readers {
            s.spawn(|| loop {
                let Ok((p, h, k)) = rx.lock().unwrap().recv() else { return };
                if !f.stop.load(SeqCst) && std::panic::catch_unwind(|| content::read(&p, k)).ok().flatten().is_some_and(|t| q.text(&t)) {
                    add(vec![h], 0);
                }
            });
        }
        let tx = tx;
        for r in roots {
            // Without a root folder every result is written with its drive.
            let full = |h: &mut Hit| {
                if a.root.is_empty() {
                    h.path = r.join(&h.path).to_string_lossy().into();
                }
            };
            let sort = |hits: Vec<Hit>, seen: usize| {
                let mut found = vec![];
                let mut read = vec![];
                for mut h in hits {
                    let name = fold(h.path.rsplit(std::path::MAIN_SEPARATOR).next().unwrap_or(""));
                    if !a.inside || q.name(&name) {
                        full(&mut h);
                        found.push(h);
                    } else if let Some(k) = content::kind(&name) {
                        let p = r.join(&h.path);
                        full(&mut h);
                        read.push((p, h, k));
                    }
                }
                add(found, seen);
                for x in read {
                    if x.2 == Kind::Pdf {
                        f.st.lock().unwrap().pdf.push(x.1);
                    } else if f.stop.load(SeqCst) || tx.send(x).is_err() {
                        return;
                    }
                }
            };
            let want = |name: &str, flags: u8| q.name(name) || (a.inside && flags as u32 & DIR == 0 && content::kind(name).is_some());
            if !ix.search(&r, a.hidden, &f.stop, &want, &mut |h, n| sort(h, n)) {
                f.st.lock().unwrap().slow = true;
                walk(&r, a.hidden, &f.stop, &want, &sort);
            }
        }
        drop(tx);
    });
}

/// The same question put to the disk itself, for places that have no index.
fn walk(root: &Path, hidden: bool, stop: &AtomicBool, want: &(dyn Fn(&str, u8) -> bool + Sync), out: &(dyn Fn(Vec<Hit>, usize) + Sync)) {
    let work = (Mutex::new((vec![String::new()], 0usize)), Condvar::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let rel = {
                    let mut w = work.0.lock().unwrap();
                    loop {
                        if stop.load(SeqCst) {
                            work.1.notify_all();
                            return;
                        }
                        if let Some(x) = w.0.pop() {
                            w.1 += 1;
                            break x;
                        }
                        if w.1 == 0 {
                            work.1.notify_all();
                            return;
                        }
                        w = work.1.wait_timeout(w, Duration::from_millis(200)).unwrap().0;
                    }
                };
                let v = crate::scan::list(&if rel.is_empty() { root.to_path_buf() } else { root.join(&rel) }).unwrap_or_default();
                let n = v.len();
                let (mut more, mut hits) = (vec![], vec![]);
                for e in v {
                    if !hidden && e.flags as u32 & (HIDDEN | SYSTEM) != 0 {
                        continue;
                    }
                    let path = if rel.is_empty() { e.name.clone() } else { format!("{rel}{}{}", std::path::MAIN_SEPARATOR, e.name) };
                    if e.flags as u32 & (DIR | LINK) == DIR {
                        more.push(path.clone());
                    }
                    if want(&fold(&e.name), e.flags) {
                        hits.push(Hit { path, size: e.size, time: e.time, flags: e.flags });
                    }
                }
                out(hits, n);
                let mut w = work.0.lock().unwrap();
                w.1 -= 1;
                w.0.extend(more);
                work.1.notify_all();
            });
        }
    });
}
