//! The names of everything on the fixed drives, kept in memory and on disk, so that a search does
//! not have to visit the folders.
//!
//! The first time, each drive is read once in the background. From then on Windows itself tells
//! which folders changed (the NTFS change journal, read without administrator rights), and only
//! those are listed again. Where there is no journal, the drive is read again in the background.

use crate::fsutil;
use crate::list::{DIR, HIDDEN, LINK, SYSTEM};
use crate::query::{fold, Query};
use crate::scan::{self, Changes, Ent, Mark};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

const DEAD: u8 = 0x80;
/// A drive without a journal that is read faster than this is read again for each search.
const QUICK: Duration = Duration::from_millis(500);
const SAVE_EVERY: Duration = Duration::from_secs(600);

/// One line per item in several columns. Item 0 is the drive itself.
#[derive(Default)]
pub struct Tree {
    up: Vec<u32>,
    at: Vec<u32>,
    len: Vec<u16>,
    /// Where the folded name is; the same place when folding changes nothing.
    fat: Vec<u32>,
    flen: Vec<u16>,
    size: Vec<u64>,
    time: Vec<u32>,
    flags: Vec<u8>,
    names: Vec<u8>,
    ids: HashMap<u64, u32>,
    dead: usize,
}

impl Tree {
    /// A drive with nothing in it yet. Its own number is needed too: the journal reports changes in
    /// the top folder by that number.
    fn of(root: &Path) -> Tree {
        let mut t = Tree::new();
        t.know_root(root);
        t
    }
    fn know_root(&mut self, root: &Path) {
        let id = scan::id_of(root);
        if id != 0 {
            self.ids.insert(id, 0);
        }
    }
    fn new() -> Tree {
        let mut t = Tree::default();
        t.push(0, &Ent { name: String::new(), id: 0, size: 0, time: 0, flags: DIR as u8 });
        t
    }
    pub fn len(&self) -> usize {
        self.up.len() - self.dead
    }
    pub fn is_empty(&self) -> bool {
        self.len() <= 1
    }
    fn put_name(&mut self, s: &str) -> (u32, u16, u32, u16) {
        let at = self.names.len() as u32;
        self.names.extend(s.as_bytes());
        let f = fold(s);
        if f == s {
            return (at, s.len() as u16, at, s.len() as u16);
        }
        let fat = self.names.len() as u32;
        self.names.extend(f.as_bytes());
        (at, s.len() as u16, fat, f.len() as u16)
    }
    fn push(&mut self, up: u32, e: &Ent) -> u32 {
        let i = self.up.len() as u32;
        let (at, len, fat, flen) = self.put_name(&e.name);
        self.up.push(up);
        self.at.push(at);
        self.len.push(len);
        self.fat.push(fat);
        self.flen.push(flen);
        self.size.push(e.size);
        self.time.push(e.time);
        self.flags.push(e.flags);
        if e.flags as u32 & (DIR | LINK) == DIR && e.id != 0 {
            self.ids.insert(e.id, i);
        }
        i
    }
    fn str_at(&self, at: u32, len: u16) -> &str {
        // Only whole strings are ever put in, and a loaded file has been checked.
        std::str::from_utf8(&self.names[at as usize..at as usize + len as usize]).unwrap_or("")
    }
    fn name(&self, i: u32) -> &str {
        self.str_at(self.at[i as usize], self.len[i as usize])
    }
    fn folded(&self, i: u32) -> &str {
        self.str_at(self.fat[i as usize], self.flen[i as usize])
    }
    fn alive(&self, i: u32) -> bool {
        self.flags[i as usize] & DEAD == 0
    }
    fn kill(&mut self, i: u32) {
        if self.alive(i) {
            self.flags[i as usize] |= DEAD;
            self.dead += 1;
        }
    }
    /// The path below item `top`, with nothing when `i` is not under it.
    fn below(&self, mut i: u32, top: u32) -> Option<String> {
        let mut v = vec![];
        while i != top {
            if i == 0 || v.len() > 2000 {
                return None;
            }
            v.push(self.name(i));
            i = self.up[i as usize];
        }
        v.reverse();
        Some(v.join(std::path::MAIN_SEPARATOR_STR))
    }
    fn path(&self, root: &Path, i: u32) -> PathBuf {
        self.below(i, 0).map(|b| if b.is_empty() { root.to_path_buf() } else { root.join(b) }).unwrap_or_default()
    }
    /// The folder at `rel`; nothing when a part of the way is a link.
    fn find(&self, rel: &Path) -> Option<u32> {
        let mut cur = 0;
        for c in rel.components() {
            let want = c.as_os_str().to_string_lossy();
            let low = want.to_lowercase();
            let hit = |i: &u32| {
                let k = *i as usize;
                *i != 0 && self.up[k] == cur && self.flags[k] as u32 & (DIR | LINK) == DIR && self.alive(*i) && (self.name(*i) == want || (cfg!(windows) && self.name(*i).to_lowercase() == low))
            };
            cur = (0..self.up.len() as u32).find(hit)?;
        }
        Some(cur)
    }

    /// Goes through items `from..`, giving those under `top` for which `want` says yes.
    /// `hidden`: also what is hidden, or lies in a hidden folder.
    fn each(&self, from: usize, top: u32, hidden: bool, stop: &AtomicBool, mut want: impl FnMut(&Tree, u32) -> bool, mut out: impl FnMut(&Tree, u32)) {
        // 1: under `top` and alive, 2: not.
        let mut known = vec![0u8; self.up.len()];
        known[0] = 2;
        known[top as usize] = 1;
        let mut way = vec![];
        let skip = DEAD | if hidden { 0 } else { (HIDDEN | SYSTEM) as u8 };
        for i in from.max(1)..self.up.len() {
            if i % 65536 == 0 && stop.load(SeqCst) {
                return;
            }
            if self.flags[i] & skip != 0 || i == top as usize || !want(self, i as u32) {
                continue;
            }
            let mut j = self.up[i] as usize;
            way.clear();
            while known[j] == 0 {
                if self.flags[j] & skip != 0 {
                    known[j] = 2;
                    break;
                }
                way.push(j);
                j = self.up[j] as usize;
            }
            let k = known[j];
            for w in &way {
                known[*w] = k;
            }
            if k == 1 {
                out(self, i as u32);
            }
        }
    }

    /// The same tree without what is gone.
    fn compact(&self) -> Tree {
        let mut t = Tree::new();
        let n = self.up.len();
        let mut to = vec![u32::MAX; n];
        to[0] = 0;
        let mut id_of: HashMap<u32, u64> = self.ids.iter().map(|(id, i)| (*i, *id)).collect();
        if let Some(id) = id_of.remove(&0) {
            t.ids.insert(id, 0);
        }
        // After changes a folder can stand behind its content, so parents are placed first.
        let mut way = vec![];
        for i in 1..n {
            let mut j = i;
            way.clear();
            while to[j] == u32::MAX {
                if self.flags[j] & DEAD != 0 || way.len() > 2000 {
                    way.clear();
                    break;
                }
                way.push(j);
                j = self.up[j] as usize;
            }
            for k in way.iter().rev() {
                let e = Ent { name: self.name(*k as u32).into(), id: id_of.remove(&(*k as u32)).unwrap_or(0), size: self.size[*k], time: self.time[*k], flags: self.flags[*k] };
                to[*k] = t.push(to[self.up[*k] as usize], &e);
            }
        }
        t
    }
}

pub struct Hit {
    pub path: String,
    pub size: u64,
    pub time: u32,
    pub flags: u8,
}

/// Reads all folders in `todo` (item, path) and everything under them into the tree.
fn walk(tree: &RwLock<Tree>, todo: Vec<(u32, PathBuf)>, stop: &AtomicBool) {
    struct Work {
        todo: Vec<(u32, PathBuf)>,
        busy: usize,
    }
    let work = (Mutex::new(Work { todo, busy: 0 }), Condvar::new());
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    std::thread::scope(|s| {
        for _ in 0..n {
            s.spawn(|| {
                low_priority();
                loop {
                    let (i, p) = {
                        let mut w = work.0.lock().unwrap();
                        loop {
                            if stop.load(SeqCst) {
                                work.1.notify_all();
                                return;
                            }
                            if let Some(x) = w.todo.pop() {
                                w.busy += 1;
                                break x;
                            }
                            if w.busy == 0 {
                                work.1.notify_all();
                                return;
                            }
                            w = work.1.wait_timeout(w, Duration::from_millis(200)).unwrap().0;
                        }
                    };
                    let mut more = vec![];
                    if let Ok(v) = scan::list(&p) {
                        let mut t = tree.write().unwrap();
                        for e in &v {
                            let k = t.push(i, e);
                            if e.flags as u32 & (DIR | LINK) == DIR {
                                more.push((k, p.join(&e.name)));
                            }
                        }
                    }
                    let mut w = work.0.lock().unwrap();
                    w.busy -= 1;
                    w.todo.extend(more);
                    work.1.notify_all();
                }
            });
        }
    });
}

#[cfg(windows)]
fn low_priority() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
}
#[cfg(not(windows))]
fn low_priority() {}

/// Lists these folders again and brings the tree in line with what is there now.
fn renew(tree: &RwLock<Tree>, root: &Path, dirs: &[u32], stop: &AtomicBool) {
    let mut kids: HashMap<u32, Vec<u32>> = {
        let t = tree.read().unwrap();
        let mut kids: HashMap<u32, Vec<u32>> = dirs.iter().filter(|i| t.alive(**i)).map(|i| (*i, vec![])).collect();
        for i in 1..t.up.len() as u32 {
            if let Some(v) = kids.get_mut(&t.up[i as usize]) {
                if t.alive(i) {
                    v.push(i);
                }
            }
        }
        kids
    };
    let mut new: Vec<(u32, PathBuf)> = vec![];
    let mut gone: Vec<u32> = vec![];
    let mut moved: HashSet<u32> = HashSet::new();
    let mut todo: std::collections::VecDeque<u32> = kids.keys().copied().collect();
    let mut failed = 0;
    // A folder that was moved can be reached only after its new parent was looked at, so what
    // fails goes to the end of the line, until nothing new can be reached.
    while let Some(d) = todo.pop_front() {
        if failed > todo.len() || stop.load(SeqCst) {
            break;
        }
        let p = tree.read().unwrap().path(root, d);
        // One that can not be read keeps what is known; one that is gone is noticed in its parent.
        let now = scan::list_with_id(&p).ok().filter(|(id, _)| d == 0 || *id == 0 || tree.read().unwrap().ids.get(id) == Some(&d));
        let Some((_, now)) = now else {
            failed += 1;
            todo.push_back(d);
            continue;
        };
        failed = 0;
        let mut t = tree.write().unwrap();
        let mut old: HashMap<String, u32> = kids.remove(&d).unwrap_or_default().into_iter().map(|i| (t.name(i).to_string(), i)).collect();
        for e in now {
            let dir = e.flags as u32 & (DIR | LINK) == DIR;
            if let Some(i) = old.remove(&e.name) {
                let k = i as usize;
                let same = if dir { t.flags[k] as u32 & (DIR | LINK) == DIR && (e.id == 0 || t.ids.get(&e.id) == Some(&i)) } else { t.flags[k] as u32 & DIR == e.flags as u32 & DIR };
                if same {
                    (t.size[k], t.time[k], t.flags[k]) = (e.size, e.time, e.flags);
                    continue;
                }
                gone.push(i);
            }
            // A folder that is known under another name or place comes along with its content.
            if let Some(i) = (dir && e.id != 0).then(|| t.ids.get(&e.id).copied()).flatten().filter(|i| *i != 0 && t.alive(*i) && !moved.contains(i)) {
                let k = i as usize;
                (t.at[k], t.len[k], t.fat[k], t.flen[k]) = t.put_name(&e.name);
                (t.up[k], t.size[k], t.time[k], t.flags[k]) = (d, e.size, e.time, e.flags);
                moved.insert(i);
                continue;
            }
            let i = t.push(d, &e);
            if dir {
                new.push((i, p.join(&e.name)));
            }
        }
        gone.extend(old.into_values());
    }
    {
        let mut t = tree.write().unwrap();
        for i in gone {
            if !moved.contains(&i) {
                t.kill(i);
            }
        }
    }
    if !new.is_empty() {
        walk(tree, new, stop);
    }
}

// --- one drive -------------------------------------------------------------------------------

struct Feed {
    mark: Option<Mark>,
    sizes_only: HashSet<u64>,
    sized: Instant,
    saved: Instant,
    built: Instant,
    changed: bool,
}

pub struct Vol {
    pub root: PathBuf,
    file: PathBuf,
    tree: RwLock<Tree>,
    ready: AtomicBool,
    rebuild: AtomicBool,
    stop: AtomicBool,
    feed: Mutex<Feed>,
    /// For the settings page: how long the first reading and the last catching up took.
    ms: [AtomicU64; 2],
}

impl Vol {
    fn new(root: PathBuf, file: PathBuf) -> Vol {
        let now = Instant::now();
        let tree = RwLock::new(Tree::of(&root));
        Vol {
            root,
            file,
            tree,
            ready: AtomicBool::new(false),
            rebuild: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            feed: Mutex::new(Feed { mark: None, sizes_only: HashSet::new(), sized: now, saved: now, built: now, changed: false }),
            ms: Default::default(),
        }
    }
    /// From the saved file if there is one, else by reading the drive.
    fn open(&self) {
        let mut f = self.feed.lock().unwrap();
        if let Ok((mut t, m)) = load(&self.file, &self.root) {
            t.know_root(&self.root);
            *self.tree.write().unwrap() = t;
            f.mark = m;
            self.ready.store(true, SeqCst);
            self.catch_up(&mut f);
            if f.mark.is_none() {
                self.rebuild.store(true, SeqCst);
            }
        } else {
            let t = Instant::now();
            // The mark first: what changes while reading is then looked at again.
            f.mark = scan::mark(&self.root);
            walk(&self.tree, vec![(0, self.root.clone())], &self.stop);
            self.finish(&mut f, t);
        }
    }
    fn finish(&self, f: &mut Feed, t: Instant) {
        if self.stop.load(SeqCst) {
            return;
        }
        let first = !self.file.exists();
        self.ms[0].store((t.elapsed().as_millis() as u64).max(1), SeqCst);
        f.built = Instant::now();
        self.ready.store(true, SeqCst);
        self.rebuild.store(false, SeqCst);
        self.catch_up(f);
        // A quick drive is read often, but written to the disk only now and then.
        if first || f.mark.is_some() || f.saved.elapsed() > SAVE_EVERY {
            self.save(f);
        } else {
            f.changed = true;
        }
    }
    /// Reads the whole drive again; the old names stay in use until it is done.
    fn read_again(&self, f: &mut Feed) {
        let t = Instant::now();
        f.mark = scan::mark(&self.root);
        f.sizes_only.clear();
        let tree = RwLock::new(Tree::of(&self.root));
        walk(&tree, vec![(0, self.root.clone())], &self.stop);
        if !self.stop.load(SeqCst) {
            *self.tree.write().unwrap() = tree.into_inner().unwrap();
            self.finish(f, t);
        }
    }
    fn catch_up(&self, f: &mut Feed) {
        let Some(m) = f.mark else { return };
        let t0 = Instant::now();
        match scan::changes(&self.root, m) {
            Changes::Lost => {
                f.mark = None;
                self.rebuild.store(true, SeqCst);
            }
            Changes::Known(names, sizes, next) => {
                f.mark = Some(next);
                if names.len() > 50_000 {
                    self.rebuild.store(true, SeqCst);
                    return;
                }
                f.sizes_only.extend(sizes);
                let mut ids: HashSet<u64> = names.into_iter().collect();
                // Programs write to their files all the time; new sizes can wait a little.
                if ids.len() + f.sizes_only.len() < 100 || f.sized.elapsed() > Duration::from_secs(60) {
                    f.sized = t0;
                    ids.extend(f.sizes_only.drain());
                }
                self.renew(f, |t| ids.iter().filter_map(|i| t.ids.get(i).copied()).collect());
                self.ms[1].store(t0.elapsed().as_millis() as u64, SeqCst);
            }
        }
    }
    fn renew(&self, f: &mut Feed, pick: impl Fn(&Tree) -> Vec<u32>) {
        let v = pick(&self.tree.read().unwrap());
        if v.is_empty() {
            return;
        }
        f.changed = true;
        renew(&self.tree, &self.root, &v, &self.stop);
        let (dead, all) = { let t = self.tree.read().unwrap(); (t.dead, t.up.len()) };
        if dead > 50_000 && dead * 4 > all {
            let t = self.tree.read().unwrap().compact();
            *self.tree.write().unwrap() = t;
        }
    }
    fn save(&self, f: &mut Feed) {
        f.saved = Instant::now();
        f.changed = false;
        let t = self.tree.read().unwrap();
        let r = if t.dead > 0 { store(&self.file, &self.root, &t.compact(), f.mark) } else { store(&self.file, &self.root, &t, f.mark) };
        drop(t);
        let _ = r;
    }
}

// --- the file on disk ------------------------------------------------------------------------

const MAGIC: &[u8; 8] = b"TDINDEX1";

fn sum(b: &[u8]) -> u64 {
    let mut h = 0x9e37_79b9_7f4a_7c15u64;
    for c in b.chunks(8) {
        let mut x = [0; 8];
        x[..c.len()].copy_from_slice(c);
        h = (h ^ u64::from_le_bytes(x)).wrapping_mul(0x1000_0000_01b3).rotate_left(23);
    }
    h
}

fn store(file: &Path, root: &Path, t: &Tree, m: Option<Mark>) -> io::Result<()> {
    let n = t.up.len();
    let mut b: Vec<u8> = Vec::with_capacity(64 + n * 29 + t.names.len() + t.ids.len() * 12);
    let r = root.to_string_lossy();
    let m2 = m.unwrap_or_default();
    b.extend(MAGIC);
    for x in [r.len() as u64, m.is_some() as u64, m2.journal, m2.next as u64, n as u64, t.names.len() as u64, t.ids.len() as u64] {
        b.extend(x.to_le_bytes());
    }
    b.extend(r.as_bytes());
    for v in [&t.up, &t.at, &t.fat, &t.time] {
        v.iter().for_each(|x| b.extend(x.to_le_bytes()));
    }
    for v in [&t.len, &t.flen] {
        v.iter().for_each(|x| b.extend(x.to_le_bytes()));
    }
    t.size.iter().for_each(|x| b.extend(x.to_le_bytes()));
    b.extend(&t.flags);
    b.extend(&t.names);
    t.ids.iter().for_each(|(k, v)| {
        b.extend(k.to_le_bytes());
        b.extend(v.to_le_bytes());
    });
    let s = sum(&b);
    b.extend(s.to_le_bytes());
    if let Some(d) = file.parent() {
        fs::create_dir_all(d)?;
    }
    let tmp = file.with_extension("tmp");
    fs::write(&tmp, &b)?;
    fs::rename(&tmp, file)
}

fn load(file: &Path, root: &Path) -> io::Result<(Tree, Option<Mark>)> {
    let b = fs::read(file)?;
    let bad = || io::Error::from(io::ErrorKind::InvalidData);
    if b.len() < 72 || &b[..8] != MAGIC || sum(&b[..b.len() - 8]).to_le_bytes() != b[b.len() - 8..] {
        return Err(bad());
    }
    let mut at = 8;
    let mut take = |n: usize| {
        let r = b.get(at..at + n);
        at += n;
        r.ok_or_else(bad)
    };
    let mut h = [0u64; 7];
    for x in h.iter_mut() {
        *x = u64::from_le_bytes(take(8)?.try_into().unwrap());
    }
    let n = h[4] as usize;
    if take(h[0] as usize)? != root.to_string_lossy().as_bytes() {
        return Err(bad());
    }
    let u32s = |b: &[u8]| b.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>();
    let u16s = |b: &[u8]| b.chunks_exact(2).map(|c| u16::from_le_bytes(c.try_into().unwrap())).collect::<Vec<_>>();
    let (up, a, fat, time) = (u32s(take(n * 4)?), u32s(take(n * 4)?), u32s(take(n * 4)?), u32s(take(n * 4)?));
    let (len, flen) = (u16s(take(n * 2)?), u16s(take(n * 2)?));
    let size = take(n * 8)?.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
    let flags = take(n)?.to_vec();
    let names = take(h[5] as usize)?.to_vec();
    let ids = take(h[6] as usize * 12)?.chunks_exact(12).map(|c| (u64::from_le_bytes(c[..8].try_into().unwrap()), u32::from_le_bytes(c[8..].try_into().unwrap()))).collect();
    if n == 0 || up.iter().any(|u| *u as usize >= n) {
        return Err(bad());
    }
    let t = Tree { up, at: a, len, fat, flen, size, time, flags, names, ids, dead: 0 };
    if (0..n).any(|i| t.at[i] as usize + t.len[i] as usize > t.names.len() || t.fat[i] as usize + t.flen[i] as usize > t.names.len()) {
        return Err(bad());
    }
    Ok((t, (h[1] == 1).then_some(Mark { journal: h[2], next: h[3] as i64 })))
}

// --- all drives ------------------------------------------------------------------------------

pub struct Index {
    dir: PathBuf,
    on: AtomicBool,
    vols: Mutex<Vec<Arc<Vol>>>,
    /// The last search: while the user searches, changes are looked for more often.
    used: Mutex<Instant>,
    wake: (Mutex<bool>, Condvar),
    /// Tests give their own folders instead of the drives.
    fixed: Mutex<Option<Vec<PathBuf>>>,
}

impl Index {
    pub fn new(dir: PathBuf) -> Arc<Index> {
        let ix = Arc::new(Index { dir, on: AtomicBool::new(false), vols: Default::default(), used: Mutex::new(Instant::now()), wake: Default::default(), fixed: Default::default() });
        let w = Arc::downgrade(&ix);
        std::thread::spawn(move || {
            while let Some(ix) = w.upgrade() {
                let wait = ix.tick();
                let mut g = ix.wake.0.lock().unwrap();
                if !*g {
                    g = ix.wake.1.wait_timeout(g, wait).unwrap().0;
                }
                *g = false;
            }
        });
        ix
    }
    fn poke(&self) {
        *self.wake.0.lock().unwrap() = true;
        self.wake.1.notify_all();
    }
    /// Off: the memory is given back and the files are removed.
    pub fn switch(&self, on: bool, roots: Option<Vec<PathBuf>>) {
        if roots.is_some() {
            *self.fixed.lock().unwrap() = roots;
        }
        if self.on.swap(on, SeqCst) && !on {
            for v in self.vols.lock().unwrap().drain(..) {
                v.stop.store(true, SeqCst);
            }
            let _ = fs::remove_dir_all(&self.dir);
        }
        self.poke();
    }
    pub fn rebuild(&self) {
        for v in self.vols.lock().unwrap().iter() {
            v.rebuild.store(true, SeqCst);
        }
        self.poke();
    }
    pub fn status(&self) -> Value {
        let v: Vec<Value> = self
            .vols
            .lock()
            .unwrap()
            .iter()
            .map(|v| {
                let journal = v.feed.try_lock().map(|f| f.mark.is_some()).ok();
                json!({ "root": v.root.to_string_lossy(), "n": v.tree.read().unwrap().len() - 1, "ready": v.ready.load(SeqCst), "journal": journal,
                    "read_ms": v.ms[0].load(SeqCst), "last_ms": v.ms[1].load(SeqCst) })
            })
            .collect();
        json!({ "on": self.on.load(SeqCst), "vols": v })
    }

    fn tick(&self) -> Duration {
        if !self.on.load(SeqCst) {
            return Duration::from_secs(3600);
        }
        let roots = self.fixed.lock().unwrap().clone().unwrap_or_else(|| drives(&["fixed"]));
        let mut fresh = vec![];
        {
            let mut v = self.vols.lock().unwrap();
            v.retain(|x| {
                let stay = roots.contains(&x.root);
                if !stay {
                    x.stop.store(true, SeqCst);
                }
                stay
            });
            for r in roots {
                if !v.iter().any(|x| x.root == r) {
                    let name: String = format!("{}-{}", r.to_string_lossy(), serial(&r)).chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
                    let x = Arc::new(Vol::new(r, self.dir.join(name + ".idx")));
                    v.push(x.clone());
                    fresh.push(x);
                }
            }
        }
        // Saved drives are ready in a moment, so they go first; new ones are read one after another.
        fresh.sort_by_key(|x| !x.file.exists());
        for x in fresh {
            x.open();
        }
        let busy = self.used.lock().unwrap().elapsed() < Duration::from_secs(60);
        for x in self.vols.lock().unwrap().clone() {
            if x.rebuild.load(SeqCst) && !x.stop.load(SeqCst) {
                x.read_again(&mut x.feed.lock().unwrap());
                continue;
            }
            let mut f = x.feed.lock().unwrap();
            x.catch_up(&mut f);
            if f.changed && f.saved.elapsed() > SAVE_EVERY {
                x.save(&mut f);
            }
        }
        Duration::from_secs(if busy { 2 } else { 20 })
    }

    /// The drive that holds `p`, and the rest of the way to it.
    fn vol(&self, p: &Path) -> Option<(Arc<Vol>, PathBuf)> {
        let v = self.vols.lock().unwrap().iter().find(|v| fsutil::is_inside(p, &v.root))?.clone();
        let rel: PathBuf = p.components().skip(v.root.components().count()).collect();
        Some((v, rel))
    }

    /// Our own work, for drives without a journal.
    pub fn touched(&self, dirs: &[PathBuf]) {
        let dirs: HashSet<&PathBuf> = dirs.iter().collect();
        for d in dirs {
            let Some((v, rel)) = self.vol(d) else { continue };
            // Reading may be going on; then it will see the new state, or the next reading will.
            let Ok(mut f) = v.feed.try_lock() else { continue };
            if f.mark.is_none() && v.ready.load(SeqCst) {
                v.renew(&mut f, |t| t.find(&rel).into_iter().collect());
            }
        }
    }

    /// Everything under `at`, tested by `want`, given to `out` in parts. False when the index can not
    /// answer for this place, and the disk has to be searched instead.
    pub fn search(&self, at: &Path, hidden: bool, stop: &AtomicBool, want: &dyn Fn(&str, u8) -> bool, out: &mut dyn FnMut(Vec<Hit>, usize)) -> bool {
        *self.used.lock().unwrap() = Instant::now();
        self.poke();
        let Some((v, rel)) = self.vol(at) else { return false };
        if v.ready.load(SeqCst) {
            // The background may be looking for changes at this moment; that rarely takes long.
            let t = Instant::now();
            let mut f = v.feed.try_lock();
            while f.is_err() && t.elapsed() < Duration::from_millis(400) && !stop.load(SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
                f = v.feed.try_lock();
            }
            if let Ok(mut f) = f {
                v.catch_up(&mut f);
                // Without a journal new things are found only by reading again: at once where that is
                // quick, else in the background, and not again and again while the user types.
                let took = Duration::from_millis(v.ms[0].load(SeqCst));
                if f.mark.is_none() && f.built.elapsed() > (took * 20).max(Duration::from_secs(3)) {
                    if took < QUICK && took > Duration::ZERO {
                        v.read_again(&mut f);
                    } else {
                        v.rebuild.store(true, SeqCst);
                    }
                }
            }
        }
        let Some(top) = v.tree.read().unwrap().find(&rel) else { return false };
        let mut from = 0;
        loop {
            let ready = v.ready.load(SeqCst);
            {
                let t = v.tree.read().unwrap();
                let mut hits = vec![];
                let mut n = 0;
                t.each(from, top, hidden, stop, |t, i| { n += 1; want(t.folded(i), t.flags[i as usize]) }, |t, i| {
                    let k = i as usize;
                    if let Some(path) = t.below(i, top) {
                        hits.push(Hit { path, size: t.size[k], time: t.time[k], flags: t.flags[k] });
                    }
                });
                from = t.up.len();
                out(hits, n);
            }
            if ready || stop.load(SeqCst) || v.stop.load(SeqCst) {
                return true;
            }
            // Still being read for the first time: go on with what comes in.
            std::thread::sleep(Duration::from_millis(150));
        }
    }
}

/// The rank decides which hits are kept when there are too many.
pub fn rank(q: &Query, h: &Hit) -> (u8, usize) {
    let name = h.path.rsplit(['/', '\\']).next().unwrap_or(&h.path);
    (q.rank(&fold(name)), name.len())
}

/// Drives of these kinds that are ready.
pub fn drives(kinds: &[&str]) -> Vec<PathBuf> {
    if cfg!(not(windows)) {
        return vec![];
    }
    let d = crate::places::drives();
    // The test system shows its whole disk as Z:.
    let test = cfg!(feature = "faketrash");
    d.as_array().into_iter().flatten().filter(|d| kinds.iter().any(|k| d["kind"] == *k) && d["ready"] == true && !(test && d["path"] == "Z:\\")).filter_map(|d| d["path"].as_str()).map(PathBuf::from).collect()
}

#[cfg(windows)]
fn serial(root: &Path) -> u32 {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::GetVolumeInformationW;
    let w = fsutil::wide(root);
    let mut n = 0u32;
    let _ = unsafe { GetVolumeInformationW(PCWSTR(w.as_ptr()), None, Some(&mut n), None, None, None) };
    n
}
#[cfg(not(windows))]
fn serial(_: &Path) -> u32 {
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything in the tree as "path flags size", to compare with a fresh reading.
    fn all(t: &Tree) -> Vec<String> {
        let mut v = vec![];
        t.each(0, 0, true, &AtomicBool::new(false), |_, _| true, |t, i| v.push(format!("{} {} {}", t.below(i, 0).unwrap(), t.flags[i as usize] & 9, t.size[i as usize])));
        v.sort();
        v
    }
    fn read(d: &Path) -> RwLock<Tree> {
        let t = RwLock::new(Tree::new());
        walk(&t, vec![(0, d.into())], &AtomicBool::new(false));
        t
    }

    /// Hundreds of random changes; after each round only the changed folders are listed again, the
    /// way the change journal reports them, and the tree has to equal a fresh reading of the disk.
    #[test]
    fn follows_random_changes() {
        let d = std::env::temp_dir().join(format!("tdindex_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a/b/c")).unwrap();
        let mut seed = 7u64;
        let mut rnd = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        // NTFS never gives the number of a deleted folder to a new one; the test disk does, so nothing is really deleted.
        let out = d.with_extension("out");
        let _ = fs::remove_dir_all(&out);
        fs::create_dir_all(&out).unwrap();
        let mut away = 0;
        let tree = read(&d);
        let stop = AtomicBool::new(false);
        for round in 0..if cfg!(windows) { 45 } else { 150 } {
            let mut hit: HashSet<u64> = HashSet::new();
            // The journal names folders by a number that stays with them when they move.
            let id_of = |p: &Path| if p == d { 0 } else { scan::list(p.parent().unwrap()).unwrap().iter().find(|e| p.file_name().unwrap().to_str() == Some(&e.name)).unwrap().id };
            for _ in 0..1 + rnd(12) {
                let mut dirs = vec![d.clone()];
                let mut files = vec![];
                let mut k = 0;
                while k < dirs.len() {
                    for e in fs::read_dir(&dirs[k]).unwrap().flatten() {
                        if e.path().is_dir() { dirs.push(e.path()) } else { files.push(e.path()) }
                    }
                    k += 1;
                }
                let to = dirs[rnd(dirs.len())].clone();
                let name = format!("{}{}", ["x", "ملف", "Y"][rnd(3)], rnd(40));
                match rnd(8) {
                    0 | 1 | 2 if !to.join(&name).is_dir() => { fs::write(to.join(&name), vec![0; rnd(50)]).unwrap(); hit.insert(id_of(&to)); }
                    3 | 4 if !to.join(&name).exists() => { fs::create_dir(to.join(&name)).unwrap(); hit.insert(id_of(&to)); }
                    5 | 6 if dirs.len() > 1 => {
                        let from = dirs[1 + rnd(dirs.len() - 1)].clone();
                        if !to.starts_with(&from) && !to.join(&name).exists() { hit.insert(id_of(from.parent().unwrap())); hit.insert(id_of(&to)); fs::rename(&from, to.join(&name)).unwrap(); }
                    }
                    7 if !files.is_empty() => { let f = &files[rnd(files.len())]; fs::remove_file(f).unwrap(); hit.insert(id_of(f.parent().unwrap())); }
                    _ if dirs.len() > 6 => { let x = &dirs[1 + rnd(dirs.len() - 1)]; hit.insert(id_of(x.parent().unwrap())); away += 1; fs::rename(x, out.join(away.to_string())).unwrap(); }
                    _ => {}
                }
            }
            let ids: Vec<u32> = { let t = tree.read().unwrap(); hit.iter().filter_map(|h| if *h == 0 { Some(0) } else { t.ids.get(h).copied() }).collect() };
            renew(&tree, &d, &ids, &stop);
            if round % 9 == 8 {
                let c = tree.read().unwrap().compact();
                *tree.write().unwrap() = c;
                let f = d.with_extension("idx");
                store(&f, &d, &tree.read().unwrap(), Some(Mark { journal: 3, next: -4 })).unwrap();
                let (t, m) = load(&f, &d).unwrap();
                assert_eq!((all(&t), m), (all(&tree.read().unwrap()), Some(Mark { journal: 3, next: -4 })));
                *tree.write().unwrap() = t;
                let mut b = fs::read(&f).unwrap();
                let n = b.len() / 2;
                b[n] ^= 1;
                fs::write(&f, &b).unwrap();
                assert!(load(&f, &d).is_err() && load(&f, Path::new("other")).is_err());
                fs::remove_file(&f).unwrap();
            }
            assert_eq!(all(&tree.read().unwrap()), all(&read(&d).read().unwrap()), "round {round}");
        }
        fs::remove_dir_all(&d).unwrap();
        fs::remove_dir_all(&out).unwrap();
    }

    /// `cargo test --release --lib speed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn speed() {
        let mut t = Tree::new();
        let words = ["report", "Photo", "مشروع", "node", "invoice", "DSC_", "تقرير", "index", "data", "Setup"];
        let mut dirs = vec![0u32];
        let mut s = 1u64;
        for i in 0..1_000_000u64 {
            s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let r = (s >> 33) as usize;
            let dir = r % 8 == 0;
            let e = Ent { name: format!("{}{} {}{}", words[r % 10], i % 9999, words[r / 16 % 10], if dir { "" } else { ".docx" }), id: i + 10, size: i, time: 1, flags: dir as u8 };
            let k = t.push(dirs[r % dirs.len()], &e);
            if dir { dirs.push(k) }
        }
        println!("names {} MB", t.names.len() >> 20);
        let stop = AtomicBool::new(false);
        for q in ["report", "تقرير 12", "*.docx", "a", "zzz", "invoice 777"] {
            let (q2, a) = (Query::new(q), Instant::now());
            let mut n = 0;
            t.each(0, 0, false, &stop, |t, i| q2.name(t.folded(i)), |_, _| n += 1);
            println!("{q}: {n} in {:?}", a.elapsed());
        }
        let f = std::env::temp_dir().join("speed.idx");
        let a = Instant::now();
        store(&f, Path::new("C:\\"), &t, None).unwrap();
        println!("store {:?} {} MB", a.elapsed(), fs::metadata(&f).unwrap().len() >> 20);
        let a = Instant::now();
        load(&f, Path::new("C:\\")).unwrap();
        println!("load {:?}", a.elapsed());
        let a = Instant::now();
        t.compact();
        println!("compact {:?}", a.elapsed());
        fs::remove_file(&f).unwrap();
    }

    /// The real change journal. Windows only; run on its own because it needs an NTFS drive.
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn real_journal() {
        let d = std::env::temp_dir().join("tdjournal");
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("in")).unwrap();
        let d = fsutil::full_path(&d.join("x")).parent().unwrap().to_path_buf();
        let root: PathBuf = d.components().take(2).collect();
        let mark = scan::mark(&root).expect("the journal can not be read");
        println!("journal {mark:?}");
        fs::write(d.join("in/new.txt"), "x").unwrap();
        let id = scan::list(&d).unwrap().iter().find(|e| e.name == "in").unwrap().id;
        let Changes::Known(names, _, next) = scan::changes(&root, mark) else { panic!("lost") };
        println!("{} folders changed, next {next:?}", names.len());
        assert!(names.contains(&id), "the changed folder is missing");
        assert_eq!(scan::id_of(&d.join("in")), id);
        println!("the drive itself is {:x}", scan::id_of(&root));
        assert_ne!(scan::id_of(&root), 0);
        fs::remove_dir_all(&d).unwrap();
    }
}
