//! Searches through the same door as the interface, with the index and without it.
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tdcore::Engine;

struct T {
    e: Engine,
    d: PathBuf,
}
impl Drop for T {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.d);
    }
}
impl T {
    fn new(n: &str) -> T {
        let d = std::env::temp_dir().join(format!("tdfind_{}_{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        T { e: Engine::new(d.join("conf")), d }
    }
    fn p(&self, s: &str) -> PathBuf {
        s.split('/').fold(self.d.clone(), |a, x| a.join(x))
    }
    fn put(&self, s: &str, b: &[u8]) {
        fs::create_dir_all(self.p(s).parent().unwrap()).unwrap();
        fs::write(self.p(s), b).unwrap();
    }
    fn call(&self, c: &str, a: Value) -> Value {
        serde_json::from_str(&self.e.call(c, &a).unwrap()).unwrap()
    }
    fn wait(&self, mut ok: impl FnMut() -> bool) {
        let t = Instant::now();
        while !ok() {
            assert!(t.elapsed() < Duration::from_secs(20), "waited too long");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    /// Names found, PDF candidates, and "slow" (searched on the disk).
    fn find(&self, at: &str, q: &str, inside: bool, hidden: bool) -> (Vec<String>, Vec<String>, bool) {
        let mut r = self.call("find_start", json!({ "owner": 1, "root": self.p(at), "q": q, "inside": inside, "hidden": hidden }));
        let names = |r: &Value, k: &str| r[k]["n"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().replace('\\', "/")).collect::<Vec<_>>();
        let (mut v, mut pdf) = (names(&r, "items"), names(&r, "pdf"));
        self.wait(|| {
            if r["done"] == true {
                return true;
            }
            r = self.call("find_poll", json!({ "owner": 1, "from": v.len(), "pdf": pdf.len() }));
            v.extend(names(&r, "items"));
            pdf.extend(names(&r, "pdf"));
            false
        });
        assert_eq!(r["total"].as_u64().unwrap() as usize, v.len());
        v.sort();
        (v, pdf, r["slow"] == true)
    }
    fn index(&self) {
        self.call("index_on", json!({ "on": true, "roots": [self.p("z")] }));
        self.wait(|| self.call("index_status", json!({}))["vols"][0]["ready"] == true);
    }
}
fn zip(parts: &[(&str, &str)]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
    for (n, t) in parts {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(t.as_bytes()).unwrap();
    }
    z.finish().unwrap().into_inner()
}
fn fill(t: &T) {
    t.put("z/تقرير الإجازة.txt", "نص عن العقد".as_bytes());
    t.put("z/a/report 2026.txt", b"hello world");
    t.put("z/a/b/Annual Report.docx", &zip(&[("word/document.xml", "<w:p><w:t>Second con</w:t><w:t>tract</w:t></w:p>")]));
    t.put("z/a/b/table.xlsx", &zip(&[("xl/sharedStrings.xml", "<si><t>اجمالي العقد</t></si>"), ("xl/worksheets/sheet1.xml", "<c r=\"A1\" t=\"s\"><v>4821</v></c><c><v>7750</v></c>")]));
    t.put("z/a/b/old.txt", &encoding_rs::WINDOWS_1256.encode("عقد قديم بترميز ويندوز").0);
    t.put("z/a/b/paper.pdf", b"%PDF");
    t.put("z/a/b/bad.docx", b"not a zip");
    t.put("z/a/b/photo contract.jpg", b"contract");
    t.put("z/a/b/x.bin", b"contract");
}
fn same(t: &T, slow: bool) {
    let f = |at: &str, q: &str| {
        let r = t.find(at, q, false, false);
        assert_eq!(r.2, slow);
        r.0
    };
    assert_eq!(f("z", "report"), ["a/b/Annual Report.docx", "a/report 2026.txt"]);
    assert_eq!(f("z/a", "2026 REP"), ["report 2026.txt"]);
    assert_eq!(f("z/a/b", "report"), ["Annual Report.docx"]);
    assert_eq!(f("z", "اجازه"), ["تقرير الإجازة.txt"]);
    assert_eq!(f("z", "*.xls*"), ["a/b/table.xlsx"]);
    assert_eq!(f("z", "b"), ["a/b", "a/b/bad.docx", "a/b/table.xlsx", "a/b/x.bin"]);
    let c = |q: &str| t.find("z", q, true, false).0;
    assert_eq!(c("contract"), ["a/b/Annual Report.docx", "a/b/photo contract.jpg"]);
    assert_eq!(c("عقد"), ["a/b/old.txt", "a/b/table.xlsx", "تقرير الإجازة.txt"]);
    assert_eq!((c("7750"), c("4821").len(), c("world hello")), (vec!["a/b/table.xlsx".to_string()], 0, vec!["a/report 2026.txt".to_string()]));
    assert_eq!(c("\"world hello\"").len(), 0);
    assert_eq!(t.find("z", "zzz", true, false).1, ["a/b/paper.pdf"]);
}

#[test]
fn on_the_disk_and_in_the_index() {
    let t = T::new("both");
    fill(&t);
    same(&t, true);
    t.index();
    same(&t, false);
}

#[test]
fn hidden_things() {
    let t = T::new("hidden");
    t.put("z/.h/in.txt", b"");
    t.put("z/.in.txt", b"");
    t.put("z/v/in.txt", b"");
    #[cfg(windows)]
    for p in ["z/.h", "z/.in.txt"] {
        assert!(std::process::Command::new("attrib").arg("+h").arg(t.p(p)).status().unwrap().success());
    }
    for indexed in [false, true] {
        if indexed {
            t.index();
        }
        assert_eq!(t.find("z", "in", false, false).0, ["v/in.txt"], "{indexed}");
        assert_eq!(t.find("z", "in", false, true).0, [".h/in.txt", ".in.txt", "v/in.txt"]);
        // Inside a hidden folder the user is already there.
        assert_eq!(t.find("z/.h", "in", false, false).0, ["in.txt"]);
    }
}

#[test]
fn own_work_and_a_restart() {
    let t = T::new("work");
    fill(&t);
    t.index();
    let f = |t: &T, q: &str| { let r = t.find("z", q, false, false); assert!(!r.2); r.0 };
    t.call("rename", json!({ "path": t.p("z/a/b"), "name": "moved" }));
    assert_eq!(f(&t, "annual"), ["a/moved/Annual Report.docx"]);
    t.call("mkdir", json!({ "dir": t.p("z"), "name": "fresh" }));
    let job = |op: &str, src: &str, dst: &str| {
        let id = t.call("start", json!({ "op": op, "src": [t.p(src)], "dst": t.p(dst) }));
        t.wait(|| t.call("jobs", json!({})).as_array().unwrap().iter().any(|j| j["id"] == id && j["status"] == "done"));
    };
    job("move", "z/a/moved", "z/fresh");
    assert_eq!(f(&t, "annual"), ["fresh/moved/Annual Report.docx"]);
    job("delete", "z/fresh/moved/table.xlsx", "z");
    assert!(f(&t, "table").is_empty());
    let id = t.call("undo", json!({}));
    t.wait(|| t.call("jobs", json!({})).as_array().unwrap().iter().any(|j| j["id"] == id && j["status"] == "done"));
    assert_eq!(f(&t, "annual"), ["a/moved/Annual Report.docx"]);
    // A new start finds the saved names, then reads again what changed meanwhile.
    t.put("z/while closed.txt", b"");
    let e = Engine::new(t.d.join("conf"));
    let t2 = T { e, d: t.d.clone() };
    t2.index();
    assert_eq!(f(&t2, "2026"), ["a/report 2026.txt"]);
    t2.wait(|| f(&t2, "while").len() == 1);
    t2.call("index_on", json!({ "on": false }));
    assert!(t2.find("z", "2026", false, false).2);
    assert!(!t.d.join("conf").join("index").exists());
    std::mem::forget(t2);
}

#[test]
fn stop_and_replace() {
    let t = T::new("stop");
    for i in 0..300 {
        t.put(&format!("z/{i}/file {i}.txt"), b"x");
    }
    t.call("find_start", json!({ "owner": 1, "root": t.p("z"), "q": "file", "inside": false }));
    assert_eq!(t.find("z", "file 29", false, false).0.len(), 13);
    t.call("find_stop", json!({ "owner": 1 }));
    assert_eq!(t.call("find_poll", json!({ "owner": 1 }))["no"], 0);
}

/// Something new from another program is found, on drives with a journal and on those without.
#[test]
fn new_things_from_outside() {
    let t = T::new("outside");
    t.put("z/a/one.txt", b"");
    t.index();
    t.put("z/a/two.txt", b"");
    t.put("z/new/three.txt", b"");
    std::thread::sleep(Duration::from_millis(3100));
    assert_eq!(t.find("z", "*.txt", false, false), (vec!["a/one.txt".into(), "a/two.txt".into(), "new/three.txt".into()], vec![], false));
}
