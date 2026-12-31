//! Archives: every kind, passwords, names that try to escape, damage, cancelling and undo.
use serde_json::{json, Value};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::{Duration, Instant};
use tdcore::Engine;

static N: AtomicU32 = AtomicU32::new(0);
struct Box_ {
    e: Engine,
    d: PathBuf,
}
impl Drop for Box_ {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.d);
    }
}
impl Box_ {
    fn new() -> Self {
        let d = std::env::temp_dir().join(format!("tdarc_{}_{}", std::process::id(), N.fetch_add(1, SeqCst)));
        fs::create_dir_all(d.join("out")).unwrap();
        Box_ { e: Engine::new(d.join("conf")), d }
    }
    fn p(&self, s: &str) -> PathBuf {
        s.split('/').fold(self.d.clone(), |a, x| a.join(x))
    }
    fn put(&self, s: &str, t: impl AsRef<[u8]>) {
        let p = self.p(s);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }
    fn get(&self, s: &str) -> String {
        fs::read(self.p(s)).map(|b| String::from_utf8_lossy(&b).into()).unwrap_or_else(|_| "<none>".into())
    }
    fn call(&self, c: &str, a: Value) -> Value {
        serde_json::from_str(&self.e.call(c, &a).unwrap_or_else(|f| panic!("{c}: {f:?}"))).unwrap()
    }
    fn job(&self, id: u64) -> Value {
        self.call("jobs", json!({})).as_array().unwrap().iter().find(|j| j["id"] == id).unwrap().clone()
    }
    /// `answers`: passwords, "!" to skip, "retry", "skip"...
    fn end(&self, id: u64, answers: &[&str]) -> Value {
        let t = Instant::now();
        let mut a = answers.iter();
        loop {
            let j = self.job(id);
            match j["status"].as_str().unwrap() {
                "done" | "cancelled" => {
                    assert!(a.next().is_none(), "fewer questions than expected: {j}");
                    return j;
                }
                "ask" => {
                    let c = a.next().unwrap_or_else(|| panic!("unexpected question: {}", j["ask"]));
                    let mut q = json!({ "id": id, "action": "answer", "choice": c });
                    if j["ask"]["kind"] == "password" {
                        q = if *c == "!" { json!({ "id": id, "action": "answer", "choice": "skip" }) } else { json!({ "id": id, "action": "answer", "choice": "password", "text": c }) };
                    }
                    self.call("job_ctl", q);
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
            assert!(t.elapsed() < Duration::from_secs(120), "stuck: {j}");
        }
    }
    fn unpack(&self, src: &str, answers: &[&str]) -> Value {
        self.unpack_as(src, false, answers)
    }
    fn unpack_as(&self, src: &str, folder: bool, answers: &[&str]) -> Value {
        let id = self.call("start", json!({ "op": "extract", "src": [self.p(src)], "dst": self.p("out"), "opts": { "folder": folder } })).as_u64().unwrap();
        self.end(id, answers)
    }
    fn pack(&self, src: &[&str], to: &str, o: Value, answers: &[&str]) -> Value {
        let src: Vec<_> = src.iter().map(|s| self.p(s)).collect();
        let id = self.call("start", json!({ "op": "compress", "src": src, "dst": self.p(to), "opts": o })).as_u64().unwrap();
        self.end(id, answers)
    }
    fn undo(&self) {
        let id = self.call("undo", json!({})).as_u64().unwrap();
        self.end(id, &[]);
    }
    fn tree(&self, s: &str) -> Vec<String> {
        fn w(p: &Path, base: &Path, v: &mut Vec<String>) {
            for e in fs::read_dir(p).unwrap().flatten() {
                v.push(e.path().strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
                if e.path().is_dir() {
                    w(&e.path(), base, v);
                }
            }
        }
        let mut v = vec![];
        w(&self.p(s), &self.p(s), &mut v);
        v.sort();
        v
    }
}
fn codes(j: &Value) -> Vec<String> {
    j["fails"].as_array().unwrap().iter().map(|f| f["code"].as_str().unwrap().to_string()).collect()
}
fn zip_of(v: &[(&str, &str)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    for (n, t) in v {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn tar_of(v: &[(&str, &str)]) -> Vec<u8> {
    let mut t = tar::Builder::new(vec![]);
    for (n, s) in v {
        let mut h = tar::Header::new_ustar();
        h.as_old_mut().name[..n.len()].copy_from_slice(n.as_bytes());
        h.set_size(s.len() as u64);
        h.set_mtime(1_700_000_000);
        h.set_mode(0o644);
        h.set_cksum();
        t.append(&h, s.as_bytes()).unwrap();
    }
    t.into_inner().unwrap()
}
/// Random enough that it does not become tiny.
fn noise(n: usize) -> Vec<u8> {
    let mut x = 88172645463325252u64;
    (0..n).map(|_| { x ^= x << 13; x ^= x >> 7; x ^= x << 17; x as u8 }).collect()
}

#[test]
fn there_and_back() {
    for (fmt, pw) in [("zip", ""), ("zip", "سر 12"), ("7z", ""), ("7z", "سر 12")] {
        for level in ["fast", "normal", "small"] {
            let b = Box_::new();
            b.put("مشروع/تقرير ١.txt", "واحد ".repeat(5000));
            b.put("مشروع/فارغ.txt", "");
            b.put("مشروع/pic.jpg", noise(300_000));
            fs::create_dir_all(b.p("مشروع/empty dir")).unwrap();
            b.put("one.txt", "1");
            let old = std::time::UNIX_EPOCH + Duration::from_secs(1_600_000_000);
            fs::File::options().write(true).open(b.p("one.txt")).unwrap().set_times(fs::FileTimes::new().set_modified(old)).unwrap();
            let to = format!("ملفات.{fmt}");
            let j = b.pack(&["مشروع", "one.txt"], &to, json!({ "format": fmt, "level": level, "password": pw }), &[]);
            assert_eq!((j["fail_n"].as_u64(), j["made"][0].as_str()), (Some(0), b.p(&to).to_str()), "{j}");
            assert_eq!(j["done_b"], j["total_b"]);
            let ans: Vec<&str> = if pw.is_empty() { vec![] } else { vec!["wrong", pw] };
            let j = b.unpack_as(&to, true, &ans);
            assert_eq!(codes(&j), Vec::<String>::new(), "{fmt} {level}: {j}");
            assert_eq!(b.tree("out"), ["ملفات", "ملفات/one.txt", "ملفات/مشروع", "ملفات/مشروع/empty dir", "ملفات/مشروع/pic.jpg", "ملفات/مشروع/تقرير ١.txt", "ملفات/مشروع/فارغ.txt"]);
            assert_eq!(b.get("out/ملفات/مشروع/تقرير ١.txt"), "واحد ".repeat(5000));
            assert!(fs::read(b.p("out/ملفات/مشروع/pic.jpg")).unwrap() == noise(300_000));
            assert_eq!(fs::metadata(b.p("out/ملفات/one.txt")).unwrap().modified().unwrap(), old);
            // Undo takes the folder away, and then the archive.
            b.undo();
            assert!(b.tree("out").is_empty());
            b.undo();
            assert!(!b.p(&to).exists());
        }
    }
}

#[test]
fn as_it_is_or_in_a_folder() {
    let b = Box_::new();
    b.put("site.zip", zip_of(&[("site/x.txt", "new"), ("site/y.txt", "y")]));
    b.put("loose.zip", zip_of(&[("1.txt", "1"), ("d/2.txt", "2")]));
    // As it is: no folder is added.
    b.unpack("loose.zip", &[]);
    assert_eq!(b.tree("out"), ["1.txt", "d", "d/2.txt"]);
    b.undo();
    assert!(b.tree("out").is_empty());
    // In a folder: always, also when there is only one folder of the same name inside.
    b.unpack_as("site.zip", true, &[]);
    b.unpack_as("site.zip", true, &[]);
    assert_eq!(b.tree("out"), ["site", "site (2)", "site (2)/site", "site (2)/site/x.txt", "site (2)/site/y.txt", "site/site", "site/site/x.txt", "site/site/y.txt"]);
    b.undo();
    b.undo();
    assert!(b.tree("out").is_empty());
}

#[test]
fn what_is_there_already() {
    for (answer, x, extra) in [("replace", "new", 0), ("skip", "old", 0), ("both", "old", 1)] {
        let b = Box_::new();
        b.put("a.zip", zip_of(&[("site/x.txt", "new"), ("site/y.txt", "y"), ("site/deep/z.txt", "z")]));
        b.put("out/site/x.txt", "old");
        b.put("out/site/mine.txt", "mine");
        let j = b.unpack("a.zip", &[answer]);
        assert_eq!((j["fail_n"].as_u64(), j["made"].as_array().unwrap().len()), (Some(0), 1), "{j}");
        assert_eq!((b.get("out/site/x.txt").as_str(), b.get("out/site/y.txt").as_str(), b.get("out/site/mine.txt").as_str()), (x, "y", "mine"));
        assert_eq!(b.tree("out").len(), 6 + extra, "{:?}", b.tree("out"));
        // Undo takes only what came from the archive.
        b.undo();
        assert_eq!(b.tree("out"), ["site", "site/mine.txt", "site/x.txt"]);
    }
    let b = Box_::new();
    b.put("s.txt", "s");
    b.put("a.zip", "x");
    b.pack(&["s.txt"], "a.zip", json!({ "format": "zip" }), &[]);
    assert!(b.p("a (2).zip").exists());
}

#[test]
fn tar_of_every_kind() {
    let raw = tar_of(&[("d/a.txt", "aa"), ("d/b.txt", "bb")]);
    let gz = |d: &[u8]| { let mut w = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()); w.write_all(d).unwrap(); w.finish().unwrap() };
    let bz = { let mut w = bzip2::write::BzEncoder::new(vec![], bzip2::Compression::fast()); w.write_all(&raw).unwrap(); w.finish().unwrap() };
    let xz = { let mut w = lzma_rust2::XzWriter::new(vec![], lzma_rust2::XzOptions::with_preset(1)).unwrap(); w.write_all(&raw).unwrap(); w.finish().unwrap() };
    let zs = zstd::encode_all(&raw[..], 1).unwrap();
    for (n, d) in [("k.tar", raw.clone()), ("k.tar.gz", gz(&raw)), ("k.tbz2", bz), ("k.tar.xz", xz), ("k.tar.zst", zs)] {
        let b = Box_::new();
        b.put(n, d);
        let j = b.unpack(n, &[]);
        assert_eq!((codes(&j).len(), b.tree("out")), (0, vec!["d".to_string(), "d/a.txt".into(), "d/b.txt".into()]), "{n} {j}");
        assert_eq!(b.get("out/d/b.txt"), "bb");
        let t = fs::metadata(b.p("out/d/b.txt")).unwrap().modified().unwrap();
        assert_eq!(t.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs(), 1_700_000_000);
        assert_eq!(b.call("archive_list", json!({ "path": b.p(n) }))["n"], json!(["d/a.txt", "d/b.txt"]));
    }
    // One compressed file, without a tar in it.
    let b = Box_::new();
    b.put("notes.txt.gz", gz(b"hello"));
    b.unpack("notes.txt.gz", &[]);
    assert_eq!(b.get("out/notes.txt"), "hello");
}

#[test]
fn nothing_gets_out_of_its_folder() {
    let bad = [("../evil.txt", "x"), ("a/../../evil.txt", "x"), ("..\\evil.txt", "x"), ("ok/fine.txt", "fine"), ("/abs.txt", "abs"), ("C:\\drive.txt", "c"), ("con.txt", "con"), ("z.txt:hidden", "s")];
    for (n, d) in [("e.zip", zip_of(&bad)), ("e.tar", tar_of(&bad))] {
        let b = Box_::new();
        b.put(&format!("in/{n}"), d);
        let j = b.unpack_as(&format!("in/{n}"), true, &[]);
        assert_eq!(codes(&j), ["escape", "escape", "escape"], "{j}");
        assert_eq!(b.tree("out"), ["e", "e/C_", "e/C_/drive.txt", "e/_con.txt", "e/abs.txt", "e/ok", "e/ok/fine.txt", "e/z.txt_hidden"]);
        assert!(!b.p("evil.txt").exists() && !b.p("out/evil.txt").exists());
    }
    // A link first, then a file through it.
    let mut t = tar::Builder::new(vec![]);
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Symlink);
    h.set_size(0);
    t.append_link(&mut h, "door", "/tmp").unwrap();
    let mut h = tar::Header::new_gnu();
    h.set_size(1);
    h.set_mode(0o644);
    t.append_data(&mut h, "door/x_td_evil", &b"x"[..]).unwrap();
    let b = Box_::new();
    b.put("l.tar", t.into_inner().unwrap());
    let j = b.unpack("l.tar", &[]);
    assert_eq!(codes(&j), ["link"]);
    assert!(b.p("out/door/x_td_evil").exists() && !Path::new("/tmp/x_td_evil").exists());
    assert!(!fs::symlink_metadata(b.p("out/door")).unwrap().file_type().is_symlink());
}

#[test]
fn names_that_only_differ_in_case_are_both_kept() {
    let b = Box_::new();
    b.put("c.tar", tar_of(&[("d/a.txt", "1"), ("d/a.txt", "2"), ("d/b", "file"), ("d/b/c", "under a file")]));
    let j = b.unpack("c.tar", &[]);
    assert_eq!(j["fail_n"], 1, "{j}");
    assert_eq!((b.get("out/d/a.txt").as_str(), b.get("out/d/a (2).txt").as_str(), b.get("out/d/b").as_str()), ("1", "2", "file"));
}

#[test]
fn rar_files() {
    let b = Box_::new();
    for (n, d) in [("c", &include_bytes!("data/crypted.rar")[..]), ("u", include_bytes!("data/unicode-entry.rar")), ("s", include_bytes!("data/solid.rar")), ("v", include_bytes!("data/version.rar")), ("h", include_bytes!("data/locked-names.rar")), ("archive.part1", include_bytes!("data/archive.part1.rar"))] {
        b.put(&format!("{n}.rar"), d);
    }
    let j = b.unpack("v.rar", &[]);
    assert_eq!((codes(&j).len(), b.get("out/VERSION").as_str()), (0, "unrar-0.4.0"));
    let j = b.unpack("c.rar", &["wrong", "unrar"]);
    assert_eq!((codes(&j).len(), b.get("out/.gitignore").as_str()), (0, "target\nCargo.lock\n"), "{j}");
    let j = b.unpack("u.rar", &[]);
    assert_eq!(codes(&j).len(), 0);
    assert!(b.tree("out").iter().any(|n| n.contains('\u{2764}')), "{:?}", b.tree("out"));
    // Links are left out, except a second name for a file that is here.
    b.put("l.rar", include_bytes!("data/links.rar"));
    let j = b.unpack_as("l.rar", true, &[]);
    assert_eq!((codes(&j), b.tree("out/l")), (vec!["link".to_string(); 3], ["a", "b", "b/copy.txt", "b/hard.txt", "c", "c/target.txt", "local.txt"].map(String::from).to_vec()), "{j}");
    assert_eq!(b.get("out/l/b/hard.txt"), b.get("out/l/c/target.txt"));
    // The names themselves are locked.
    assert_eq!(b.e.call("archive_list", &json!({ "path": b.p("h.rar") })).unwrap_err().code, "needpw");
    let l = b.call("archive_list", json!({ "path": b.p("h.rar"), "password": "password" }));
    assert_eq!(l["files"], 1, "{l}");
    let j = b.unpack("h.rar", &["no", "password", "both"]);
    assert_eq!((codes(&j).len(), j["made"].as_array().unwrap().len()), (0, 1), "{j}");
    // A wrong password must not leave the archive open.
    fs::remove_file(b.p("h.rar")).unwrap();
    // The next volume is missing: said so, and nothing half finished stays.
    let j = b.unpack("archive.part1.rar", &[]);
    assert_eq!(codes(&j)[0], "novolume", "{j}");
    assert!(!b.tree("out").iter().any(|n| n.contains("~td")));
}

#[test]
fn damage_is_reported_and_the_rest_is_kept() {
    // Zip: one file broken in the middle, the others come out.
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for n in ["1.txt", "2.txt", "3.txt"] {
        z.start_file(n, o).unwrap();
        z.write_all(format!("content of {n}").as_bytes()).unwrap();
    }
    let mut d = z.finish().unwrap().into_inner();
    let i = d.windows(10).position(|w| w == b"t of 2.txt").unwrap();
    d[i] ^= 1;
    let b = Box_::new();
    b.put("z.zip", d);
    let j = b.unpack_as("z.zip", true, &[]);
    assert_eq!((codes(&j), b.tree("out")), (vec!["damaged".to_string()], vec!["z".into(), "z/1.txt".into(), "z/3.txt".into()]), "{j}");
    // 7z: a broken byte in the data.
    b.put("s/a.bin", noise(200_000));
    b.pack(&["s/a.bin"], "x.7z", json!({ "format": "7z" }), &[]);
    let mut d = fs::read(b.p("x.7z")).unwrap();
    d[100_000] ^= 1;
    b.put("x.7z", &d);
    let j = b.unpack("x.7z", &[]);
    assert!(j["fail_n"].as_u64().unwrap() >= 1 && !b.p("out/a.bin").exists(), "{j}");
    // Cut off, or not an archive at all.
    d.truncate(150_000);
    b.put("cut.7z", &d);
    b.put("no.zip", "just text");
    b.put("nothing.zip", "");
    assert_eq!(codes(&b.unpack("cut.7z", &[])), ["damaged"]);
    assert_eq!(codes(&b.unpack("no.zip", &[])), ["notarchive"]);
    assert_eq!(codes(&b.unpack("nothing.zip", &[])), ["notarchive"]);
    assert!(!b.tree("out").iter().any(|n| n.contains("~td")));
}

#[test]
fn volumes_of_7z_and_the_first_rar_volume() {
    let b = Box_::new();
    b.put("s/a.bin", noise(200_000));
    b.pack(&["s/a.bin"], "v.7z", json!({ "format": "7z" }), &[]);
    let d = fs::read(b.p("v.7z")).unwrap();
    for (i, c) in d.chunks(70_000).enumerate() {
        b.put(&format!("v.7z.{:03}", i + 1), c);
    }
    let j = b.unpack("v.7z.001", &[]);
    assert_eq!((codes(&j).len(), fs::read(b.p("out/a.bin")).unwrap() == noise(200_000)), (0, true), "{j}");
}

#[test]
fn cancelling_and_skipping_leave_nothing() {
    let b = Box_::new();
    for i in 0..40 {
        b.put(&format!("big/{i}.bin"), noise(1_000_000));
    }
    let start = |op: &str, src: &str, dst: &str, o: Value| b.call("start", json!({ "op": op, "src": [b.p(src)], "dst": b.p(dst), "opts": o })).as_u64().unwrap();
    let stop = |id: u64, at: u64| {
        while b.job(id)["done_b"].as_u64().unwrap() < at && b.job(id)["status"] != "done" {
            std::thread::sleep(Duration::from_millis(1));
        }
        b.call("job_ctl", json!({ "id": id, "action": "cancel" }));
        b.end(id, &[])
    };
    for f in ["7z", "zip"] {
        let j = stop(start("compress", "big", "out/big.x", json!({ "format": f, "level": "small" })), 2_000_000);
        assert_eq!(j["status"], "cancelled");
        assert!(b.tree("out").is_empty(), "{f} {:?}", b.tree("out"));
    }
    b.pack(&["big"], "big.7z", json!({ "format": "7z", "level": "fast", "password": "p" }), &[]);
    let id = start("extract", "big.7z", "out", Value::Null);
    while b.job(id)["status"] != "ask" {
        std::thread::sleep(Duration::from_millis(1));
    }
    b.call("job_ctl", json!({ "id": id, "action": "answer", "choice": "password", "text": "p" }));
    let j = stop(id, 1_000_000);
    assert_eq!(j["status"], "cancelled");
    assert!(b.tree("out").is_empty(), "{:?}", b.tree("out"));
    let j = b.unpack("big.7z", &["!"]);
    assert_eq!((j["skipped"].as_u64(), b.tree("out").len()), (Some(1), 0));
}

#[test]
fn same_names_from_two_folders() {
    let b = Box_::new();
    b.put("x/a.txt", "1");
    b.put("y/a.txt", "2");
    b.pack(&["x/a.txt", "y/a.txt"], "t.zip", json!({ "format": "zip" }), &[]);
    b.unpack_as("t.zip", true, &[]);
    assert_eq!(b.tree("out"), ["t", "t/a (2).txt", "t/a.txt"]);
}

#[test]
fn the_list() {
    let b = Box_::new();
    b.put("m.zip", zip_of(&[("مجلد/a.txt", "123"), ("b.txt", "12")]));
    let l = b.call("archive_list", json!({ "path": b.p("m.zip") }));
    assert_eq!((l["files"].as_u64(), l["size"].as_u64(), &l["n"], &l["s"]), (Some(2), Some(5), &json!(["مجلد/a.txt", "b.txt"]), &json!([3, 2])));
    assert_eq!(b.call("free_name", json!({ "dir": b.d, "name": "m.zip" })), "m (2).zip");
}

/// The mark of a file from the internet goes on to what comes out of it.
#[cfg(windows)]
#[test]
fn the_internet_mark() {
    let b = Box_::new();
    b.put("m.zip", zip_of(&[("d/a.exe", "MZ")]));
    let mark = |p: PathBuf| format!("{}:Zone.Identifier", p.display());
    if fs::write(mark(b.p("m.zip")), "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://x\r\n").is_err() {
        return;
    }
    b.unpack("m.zip", &[]);
    assert_eq!(fs::read_to_string(mark(b.p("out/d/a.exe"))).unwrap(), "[ZoneTransfer]\r\nZoneId=3\r\n");
    b.put("n.zip", zip_of(&[("e/a.exe", "MZ")]));
    b.unpack("n.zip", &[]);
    assert!(fs::read(mark(b.p("out/e/a.exe"))).is_err());
}
