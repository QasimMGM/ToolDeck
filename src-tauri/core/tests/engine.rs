//! Real operations on real (temporary) files. Runs on every build on GitHub.
use serde_json::{json, Value};
use std::fs;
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
        let d = std::env::temp_dir().join(format!("tdtest_{}_{}", std::process::id(), N.fetch_add(1, SeqCst)));
        fs::create_dir_all(&d).unwrap();
        Box_ { e: Engine::new(d.join("conf")), d }
    }
    fn p(&self, s: &str) -> PathBuf {
        s.split('/').fold(self.d.clone(), |a, x| a.join(x))
    }
    fn put(&self, s: &str, t: &str) {
        let p = self.p(s);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }
    fn get(&self, s: &str) -> String {
        fs::read_to_string(self.p(s)).unwrap_or_else(|_| "<none>".into())
    }
    fn has(&self, s: &str) -> bool {
        self.p(s).exists()
    }
    fn call(&self, c: &str, a: Value) -> Value {
        serde_json::from_str(&self.e.call(c, &a).unwrap_or_else(|f| panic!("{c}: {f:?}"))).unwrap()
    }
    fn code(&self, c: &str, a: Value) -> String {
        self.e.call(c, &a).unwrap_err().code
    }
    fn start(&self, op: &str, src: &[&str], dst: &str) -> u64 {
        let src: Vec<_> = src.iter().map(|s| self.p(s)).collect();
        self.call("start", json!({ "op": op, "src": src, "dst": self.p(dst) })).as_u64().unwrap()
    }
    fn job(&self, id: u64) -> Value {
        self.call("jobs", json!({})).as_array().unwrap().iter().find(|j| j["id"] == id).unwrap().clone()
    }
    /// Waits for the end, giving `answers` to the questions in order.
    fn end(&self, id: u64, answers: &[(&str, bool)]) -> Value {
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
                    let (c, all) = a.next().unwrap_or_else(|| panic!("unexpected question: {}", j["ask"]));
                    self.call("job_ctl", json!({ "id": id, "action": "answer", "choice": c, "all": all }));
                    std::thread::sleep(Duration::from_millis(20));
                }
                _ => std::thread::sleep(Duration::from_millis(5)),
            }
            assert!(t.elapsed() < Duration::from_secs(60), "stuck: {j}");
        }
    }
    fn go(&self, op: &str, src: &[&str], dst: &str, answers: &[(&str, bool)]) -> Value {
        let id = self.start(op, src, dst);
        self.end(id, answers)
    }
    fn undo(&self) -> Value {
        let id = self.call("undo", json!({})).as_u64().unwrap();
        self.end(id, &[])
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

#[test]
fn copy_tree_arabic_names_and_dates() {
    let b = Box_::new();
    b.put("a/مشروع/صورة ١.txt", "واحد");
    b.put("a/مشروع/فرعي/x.bin", &"z".repeat(3_000_000));
    fs::create_dir_all(b.p("a/مشروع/فارغ")).unwrap();
    fs::create_dir_all(b.p("b")).unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(864000);
    fs::File::options().write(true).open(b.p("a/مشروع/صورة ١.txt")).unwrap().set_modified(old).unwrap();
    let j = b.go("copy", &["a/مشروع"], "b", &[]);
    assert_eq!(j["fail_n"], 0, "{j}");
    assert_eq!(j["done_b"], j["total_b"]);
    assert_eq!(j["done_n"], j["total_n"]);
    assert_eq!(b.tree("a"), b.tree("b"));
    assert_eq!(b.get("b/مشروع/صورة ١.txt"), "واحد");
    let m = fs::metadata(b.p("b/مشروع/صورة ١.txt")).unwrap().modified().unwrap();
    assert!(m.duration_since(old).map(|d| d.as_secs() < 3).unwrap_or(true));
    b.undo();
    assert!(b.tree("b").is_empty() && b.has("a/مشروع/فرعي/x.bin"));
}

#[test]
fn copy_beside_itself_gets_a_number() {
    let b = Box_::new();
    b.put("a/f.txt", "1");
    b.put("a/d.v1/in.txt", "2");
    b.go("copy", &["a/f.txt", "a/d.v1"], "a", &[]);
    b.go("copy", &["a/f.txt", "a/f (2).txt"], "a", &[]);
    assert_eq!(b.tree("a"), ["d.v1", "d.v1 (2)", "d.v1 (2)/in.txt", "d.v1/in.txt", "f (2).txt", "f (3).txt", "f (4).txt", "f.txt"]);
}

#[test]
fn conflicts() {
    let b = Box_::new();
    for f in ["1.txt", "2.txt", "3.txt", "4.txt"] {
        b.put(&format!("a/{f}"), "new");
        b.put(&format!("b/{f}"), "old");
    }
    let src = ["a/1.txt", "a/2.txt", "a/3.txt", "a/4.txt"];
    let j = b.go("copy", &src, "b", &[("replace", false), ("skip", false), ("both", true)]);
    assert_eq!(j["skipped"], 1);
    assert_eq!((b.get("b/1.txt"), b.get("b/2.txt"), b.get("b/3.txt"), b.get("b/3 (2).txt"), b.get("b/4 (2).txt")),
        ("new".into(), "old".into(), "old".into(), "new".into(), "new".into()));
    // Undo takes away what was added. A replaced file must not be deleted too.
    b.undo();
    assert_eq!(b.tree("b"), ["1.txt", "2.txt", "3.txt", "4.txt"]);
}

#[test]
fn cancel_at_a_question_changes_nothing() {
    let b = Box_::new();
    b.put("a/1.txt", "new");
    b.put("b/1.txt", "old");
    for op in ["copy", "move"] {
        let j = b.go(op, &["a/1.txt"], "b", &[("cancel", false)]);
        assert_eq!(j["status"], "cancelled");
        assert_eq!((b.get("a/1.txt"), b.get("b/1.txt")), ("new".into(), "old".into()));
    }
    assert_eq!(b.tree("b"), ["1.txt"]);
}

#[test]
fn file_against_folder_is_never_replaced() {
    let b = Box_::new();
    b.put("a/x", "file");
    b.put("b/x/in.txt", "keep");
    b.go("copy", &["a/x"], "b", &[("replace", true)]);
    assert_eq!(b.get("b/x/in.txt"), "keep");
    b.go("move", &["a/x"], "b", &[("both", false)]);
    assert_eq!((b.get("b/x (2)"), b.get("b/x/in.txt"), b.has("a/x")), ("file".into(), "keep".into(), false));
}

#[test]
fn move_merge_and_undo() {
    let b = Box_::new();
    b.put("a/d/1.txt", "a1");
    b.put("a/d/sub/2.txt", "a2");
    b.put("a/d/same.txt", "a3");
    b.put("b/d/same.txt", "b3");
    b.put("b/d/sub/9.txt", "b9");
    let before = (b.tree("a"), b.tree("b"));
    let j = b.go("move", &["a/d"], "b", &[("skip", false)]);
    assert_eq!(j["fail_n"], 0, "{j}");
    assert_eq!(b.tree("a"), ["d", "d/same.txt"]);
    assert_eq!(b.tree("b"), ["d", "d/1.txt", "d/same.txt", "d/sub", "d/sub/2.txt", "d/sub/9.txt"]);
    assert_eq!(b.get("b/d/same.txt"), "b3");
    b.undo();
    assert_eq!((b.tree("a"), b.tree("b")), before);
}

#[test]
fn move_replace_readonly_target() {
    let b = Box_::new();
    b.put("a/1.txt", "new");
    b.put("b/1.txt", "old");
    let mut p = fs::metadata(b.p("b/1.txt")).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(b.p("b/1.txt"), p).unwrap();
    let j = b.go("move", &["a/1.txt"], "b", &[("replace", false)]);
    assert_eq!((b.get("b/1.txt"), b.has("a/1.txt")), ("new".into(), false), "{j}");
}

#[test]
fn folder_into_itself_is_refused() {
    let b = Box_::new();
    b.put("a/d/in/x.txt", "1");
    for op in ["copy", "move"] {
        let j = b.go(op, &["a/d"], "a/d/in", &[]);
        assert_eq!(j["fails"][0]["code"], "inside");
    }
    b.go("move", &["a/d"], "a", &[]);
    assert_eq!(b.tree("a"), ["d", "d/in", "d/in/x.txt"]);
}

#[test]
fn missing_file_asks_then_goes_on() {
    let b = Box_::new();
    b.put("a/1.txt", "1");
    fs::create_dir_all(b.p("b")).unwrap();
    let j = b.go("copy", &["a/none.txt", "a/1.txt"], "b", &[("retry", false), ("skip", false)]);
    assert_eq!((j["fail_n"].clone(), j["fails"][0]["code"].clone()), (json!(1), json!("notfound")));
    assert_eq!(b.get("b/1.txt"), "1");
}

#[test]
fn trash_restore_and_permanent_delete() {
    let b = Box_::new();
    b.put("a/1.txt", "1");
    b.put("a/d/2.txt", "2");
    b.put("a/d/e/3.txt", "3");
    b.go("trash", &["a/1.txt", "a/d"], "", &[]);
    assert!(b.tree("a").is_empty());
    let j = b.undo();
    assert_eq!(j["fail_n"], 0, "{j}");
    assert_eq!((b.get("a/1.txt"), b.get("a/d/e/3.txt")), ("1".into(), "3".into()));
    let mut p = fs::metadata(b.p("a/d/2.txt")).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(b.p("a/d/2.txt"), p).unwrap();
    let j = b.go("delete", &["a/d"], "", &[]);
    assert_eq!((j["fail_n"].clone(), b.tree("a")), (json!(0), vec!["1.txt".to_string()]));
    assert_eq!(b.call("undo_info", json!({}))["n"], 0);
}

#[test]
fn rename_and_new_folder() {
    let b = Box_::new();
    b.put("a/ملف.txt", "1");
    b.put("a/b.txt", "2");
    b.call("rename", json!({ "path": b.p("a/ملف.txt"), "name": "جديد.txt" }));
    assert_eq!(b.get("a/جديد.txt"), "1");
    assert_eq!(b.code("rename", json!({ "path": b.p("a/b.txt"), "name": "جديد.txt" })), "exists");
    for (n, c) in [("a:b", "badname"), ("x.", "badname"), ("..", "badname"), ("con.txt", "reserved"), ("", "badname")] {
        assert_eq!(b.code("rename", json!({ "path": b.p("a/b.txt"), "name": n })), c, "{n}");
    }
    b.call("rename", json!({ "path": b.p("a/b.txt"), "name": "B.TXT" }));
    // Wine, used while developing, does not change the case of a name. Windows does.
    assert!(std::env::var("TDWINE").is_ok() || b.tree("a").contains(&"B.TXT".to_string()));
    b.undo();
    b.undo();
    assert_eq!(b.tree("a"), ["b.txt", "ملف.txt"]);
    b.call("mkdir", json!({ "dir": b.p("a"), "name": "مجلد" }));
    b.call("mkdir", json!({ "dir": b.p("a"), "name": "مجلد" }));
    assert!(b.has("a/مجلد") && b.has("a/مجلد (2)"));
}

#[test]
fn pause_and_cancel_a_big_copy() {
    let b = Box_::new();
    fs::create_dir_all(b.p("a")).unwrap();
    fs::create_dir_all(b.p("b")).unwrap();
    for i in 0..400 {
        b.put(&format!("a/{i}.bin"), &"x".repeat(200_000));
    }
    let id = b.start("copy", &["a"], "b");
    while b.job(id)["done_n"].as_u64().unwrap() < 3 {
        std::thread::sleep(Duration::from_millis(1));
    }
    b.call("job_ctl", json!({ "id": id, "action": "pause" }));
    std::thread::sleep(Duration::from_millis(150));
    let j = b.job(id);
    assert_eq!(j["status"], "paused", "{j}");
    let n = j["done_n"].clone();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(b.job(id)["done_n"], n);
    assert_eq!(b.code("undo", json!({})), "busy");
    b.call("job_ctl", json!({ "id": id, "action": "resume" }));
    b.call("job_ctl", json!({ "id": id, "action": "cancel" }));
    assert_eq!(b.end(id, &[])["status"], "cancelled");
    // Whatever arrived is complete, and the source is untouched.
    for e in fs::read_dir(b.p("b/a")).unwrap().flatten() {
        assert_eq!(e.metadata().unwrap().len(), 200_000, "{:?}", e.path());
    }
    assert_eq!(b.tree("a").len(), 400);
    b.undo();
    assert!(b.tree("b").is_empty());
}

#[test]
fn listing_and_text() {
    let b = Box_::new();
    for i in 0..3000 {
        fs::write(b.p(&format!("f{i}.txt")), "x").unwrap();
    }
    fs::create_dir(b.p("مجلد")).unwrap();
    let l = b.call("list", json!({ "path": b.d }));
    assert_eq!(l["n"].as_array().unwrap().len(), 3001);
    assert_eq!(b.code("list", json!({ "path": b.p("nope") })), "notfound");
    fs::write(b.p("w.txt"), [0xE3u8, 0xD1, 0xCD, 0xC8, 0xC7]).unwrap();
    assert_eq!(b.call("read_text", json!({ "path": b.p("w.txt") }))["text"], "مرحبا");
    fs::write(b.p("u.txt"), "مرحبا").unwrap();
    assert_eq!(b.call("read_text", json!({ "path": b.p("u.txt") }))["encoding"], "UTF-8");
    fs::write(b.p("z.bin"), [0u8, 1, 2]).unwrap();
    assert_eq!(b.call("read_text", json!({ "path": b.p("z.bin") }))["binary"], true);
    b.call("settings_save", json!({ "data": { "a": 1 } }));
    assert_eq!(b.call("settings_load", json!({}))["a"], 1);
}

#[test]
fn very_long_paths() {
    let b = Box_::new();
    let part = "طويل".repeat(12);
    let deep = (0..7).fold("a/d".to_string(), |a, _| format!("{a}/{part}"));
    b.put(&format!("{deep}/f.txt"), "deep");
    fs::create_dir_all(b.p("b")).unwrap();
    let j = b.go("copy", &["a/d"], "b", &[]);
    assert_eq!(j["fail_n"], 0, "{j}");
    assert_eq!(b.get(&format!("{}/f.txt", deep.replacen('a', "b", 1))), "deep");
    let j = b.go("delete", &["a/d"], "", &[]);
    assert_eq!(j["fail_n"], 0, "{j}");
}

#[test]
fn links_are_not_followed() {
    let b = Box_::new();
    b.put("safe/keep.txt", "keep");
    fs::create_dir_all(b.p("a/d")).unwrap();
    #[cfg(unix)]
    let ok = std::os::unix::fs::symlink(b.p("safe"), b.p("a/d/link")).is_ok();
    #[cfg(windows)]
    let ok = std::os::windows::fs::symlink_dir(b.p("safe"), b.p("a/d/link")).is_ok();
    if !ok {
        return; // Windows without the right to make links.
    }
    b.go("delete", &["a/d"], "", &[]);
    assert_eq!((b.has("a/d"), b.get("safe/keep.txt")), (false, "keep".into()));
}

#[test]
fn ranges() {
    let b = Box_::new();
    b.put("ملف 1.mp4", "0123456789");
    let u: String = b.p("ملف 1.mp4").to_string_lossy().bytes().map(|c| format!("%{c:02X}")).collect();
    let g = |r| tdcore::serve::serve(&format!("/file?p={u}"), r);
    assert_eq!((g(None).code, g(None).body.len()), (200, 10));
    assert_eq!((g(Some("bytes=2-4")).code, g(Some("bytes=2-4")).body), (206, b"234".to_vec()));
    assert_eq!(g(Some("bytes=-3")).body, b"789".to_vec());
    assert_eq!(g(Some("bytes=50-")).code, 416);
}

#[cfg(windows)]
#[test]
fn clipboard_files() {
    let b = Box_::new();
    b.put("نص.txt", "1");
    b.call("clip_set", json!({ "paths": [b.p("نص.txt")], "cut": true }));
    let c = b.call("clip_get", json!({}));
    assert_eq!((c["cut"].clone(), c["paths"][0].clone()), (json!(true), json!(b.p("نص.txt"))));
}
