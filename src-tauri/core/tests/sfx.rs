//! Self-extracting files: made by the engine, then really started.
#![cfg(windows)]
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::time::Duration;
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
        let d = std::env::temp_dir().join(format!("tdsfx_{}_{}", std::process::id(), N.fetch_add(1, SeqCst)));
        let b = Box_ { e: Engine::new(d.join("conf")), d };
        b.put("App/data.txt", "data ".repeat(9000));
        b.put("App/sub/نص.txt", "عربي");
        b.put("App/empty.txt", "");
        // Tells whether the files were there when it ran, and whether its companion was.
        b.put("App/first.bat", "@echo off\r\nif exist \"%SFX_TARGET%\\App\\data.txt\" (echo late> \"%SFX_FILE%.log\") else (echo early> \"%SFX_FILE%.log\")\r\nif exist helper.txt echo helper>> \"%SFX_FILE%.log\"\r\nif exist data.txt echo toomuch>> \"%SFX_FILE%.log\"\r\n");
        b.put("App/helper.txt", "h");
        b.put("App/bad.bat", "@exit /b 7\r\n");
        b.put("App/last.bat", "@echo off\r\necho %1 %2> \"%SFX_FILE%.after\"\r\ncd >> \"%SFX_FILE%.after\"\r\nif exist data.txt echo all>> \"%SFX_FILE%.after\"\r\n");
        b
    }
    fn p(&self, s: &str) -> PathBuf {
        s.split('/').fold(self.d.clone(), |a, x| a.join(x))
    }
    fn put(&self, s: &str, t: impl AsRef<[u8]>) {
        fs::create_dir_all(self.p(s).parent().unwrap()).unwrap();
        fs::write(self.p(s), t).unwrap();
    }
    fn get(&self, s: &str) -> String {
        fs::read_to_string(self.p(s)).unwrap_or("<none>".into())
    }
    fn make(&self, name: &str, mut o: Value) -> Value {
        o["mode"] = json!("all");
        let a = json!({ "op": "compress", "src": [self.p("App")], "dst": self.p(name), "opts": { "format": "7z", "level": "fast", "sfx": o } });
        let id: u64 = self.e.call("start", &a).unwrap().parse().unwrap();
        loop {
            let v: Value = serde_json::from_str(&self.e.call("jobs", &json!({})).unwrap()).unwrap();
            let j = v.as_array().unwrap().iter().find(|j| j["id"] == id).unwrap().clone();
            assert_ne!(j["status"], "ask", "{j}");
            if j["status"] == "done" {
                return j;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn run(&self, name: &str) -> i32 {
        Command::new(self.p(name)).env("SFX_QUIET", "1").status().unwrap().code().unwrap()
    }
    fn wait(&self, f: &str) -> String {
        for _ in 0..100 {
            if self.p(f).exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        std::thread::sleep(Duration::from_millis(300));
        self.get(f)
    }
}

#[test]
fn plain() {
    let b = Box_::new();
    let j = b.make("Setup.exe", json!({}));
    assert_eq!((j["fail_n"].as_u64(), j["made"][0].as_str()), (Some(0), b.p("Setup.exe").to_str()), "{j}");
    assert_eq!(b.run("Setup.exe"), 0);
    // Without a path: a folder with its own name, next to it.
    assert_eq!((b.get("Setup/App/data.txt"), b.get("Setup/App/sub/نص.txt").as_str(), b.get("Setup/App/empty.txt").as_str()), ("data ".repeat(9000), "عربي", ""));
    let t = |s: &str| fs::metadata(b.p(s)).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert!(t("Setup/App/data.txt").abs_diff(t("App/data.txt")) <= 1);
}

#[test]
fn before_and_after() {
    let b = Box_::new();
    b.make("s.exe", json!({ "path": "%HERE%\\to\\here", "before": "App/first.bat", "with": ["App/helper.txt"], "after": "App/last.bat", "args": "one two" }));
    assert_eq!(b.run("s.exe"), 0);
    assert_eq!(b.get("s.exe.log").split_whitespace().collect::<Vec<_>>(), ["early", "helper"]);
    assert!(b.p("to/here/App/data.txt").exists());
    let a = b.wait("s.exe.after");
    assert!(a.starts_with("one two") && a.contains("to\\here\\App") && a.contains("all"), "{a}");
}

#[test]
fn before_that_fails() {
    let b = Box_::new();
    b.make("stop.exe", json!({ "before": "App/bad.bat" }));
    assert_eq!((b.run("stop.exe"), b.p("stop").exists()), (2, false));
    b.make("go.exe", json!({ "before": "App/bad.bat", "before_go": true }));
    assert_eq!((b.run("go.exe"), b.p("go/App/data.txt").exists()), (0, true));
}

#[test]
fn temporary_folder() {
    let b = Box_::new();
    b.make("t.exe", json!({ "temp": true, "after": "App/last.bat", "args": "x y" }));
    assert_eq!(b.run("t.exe"), 0);
    let a = b.get("t.exe.after");
    let dir = PathBuf::from(a.lines().nth(1).unwrap().trim());
    assert!(a.contains("all") && !dir.exists() && !b.p("t").exists(), "{a}");
}

#[test]
fn files_that_exist() {
    let b = Box_::new();
    for (rule, x) in [("replace", "data data"), ("skip", "mine")] {
        b.put(&format!("{rule}/App/data.txt"), "mine");
        b.put(&format!("{rule}/App/other.txt"), "other");
        b.make(&format!("{rule}.exe"), json!({ "exist": rule }));
        assert_eq!(b.run(&format!("{rule}.exe")), 0);
        assert!(b.get(&format!("{rule}/App/data.txt")).starts_with(x));
        assert_eq!(b.get(&format!("{rule}/App/other.txt")), "other");
    }
}

#[test]
fn icon_rights_and_damage() {
    let b = Box_::new();
    b.put("i.ico", include_bytes!("../../sfx/sfx.ico"));
    b.put("no.ico", "text");
    assert_eq!(b.make("x.exe", json!({ "icon": b.p("no.ico") }))["fails"][0]["code"], "badicon");
    b.make("i.exe", json!({ "icon": b.p("i.ico"), "title": "عنوان", "text": "سطر\nثان" }));
    assert_eq!(b.run("i.exe"), 0);
    assert!(b.p("i/App/data.txt").exists());
    b.make("a.exe", json!({ "admin": true }));
    let has = |f: &str, s: &[u8]| fs::read(b.p(f)).unwrap().windows(s.len()).any(|w| w == s);
    assert!(has("a.exe", b"requireAdministrator") && !has("a.exe", b"asInvoker") && has("i.exe", b"asInvoker"));
    // Cut off, as after a broken download.
    let d = fs::read(b.p("i.exe")).unwrap();
    b.put("cut.exe", &d[..d.len() - 300]);
    assert_eq!((b.run("cut.exe"), b.p("cut").exists()), (2, false));
}

#[test]
fn the_names_to_choose_from() {
    let b = Box_::new();
    let v: Vec<String> = serde_json::from_str(&b.e.call("pack_names", &json!({ "src": [b.p("App")] })).unwrap()).unwrap();
    assert!(v.contains(&"App/first.bat".to_string()) && v.contains(&"App/sub/نص.txt".to_string()), "{v:?}");
}
