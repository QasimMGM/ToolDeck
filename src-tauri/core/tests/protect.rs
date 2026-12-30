//! System folders stay where they are. A file of its own, because it changes this process's variables.
use serde_json::{json, Value};
use std::{fs, time::Duration};
use tdcore::Engine;

#[test]
fn system_folders_are_refused() {
    let d = std::env::temp_dir().join(format!("tdprotect_{}", std::process::id()));
    for p in ["Users/me/docs", "Windows/System32", "free", "to"] {
        fs::create_dir_all(d.join(p)).unwrap();
        fs::write(d.join(p).join("x.txt"), "x").unwrap();
    }
    std::env::set_var("USERPROFILE", d.join("Users").join("me"));
    std::env::set_var("SystemRoot", d.join("Windows"));
    let e = Engine::new(d.join("conf"));
    for op in ["delete", "trash", "move"] {
        for p in ["Users", "Users/me", "Windows", "Windows/System32", "windows"] {
            if p == "windows" && !cfg!(windows) {
                continue;
            }
            let p = p.split('/').fold(d.clone(), |a, x| a.join(x));
            let id = e.call("start", &json!({ "op": op, "src": [p], "dst": d.join("to") })).unwrap();
            let j = loop {
                std::thread::sleep(Duration::from_millis(5));
                let v: Value = serde_json::from_str(&e.call("jobs", &json!({})).unwrap()).unwrap();
                let j = v.as_array().unwrap().iter().find(|j| j["id"].to_string() == id).unwrap().clone();
                if j["status"] == "done" {
                    break j;
                }
            };
            assert_eq!(j["fails"][0]["code"], "protected", "{op} {j}");
        }
    }
    assert!(d.join("Users/me/docs/x.txt").exists() && d.join("Windows/System32/x.txt").exists());
    // What is inside them is the user's own business.
    assert!(!tdcore::fsutil::is_protected(&d.join("Users").join("me").join("docs")) && !tdcore::fsutil::is_protected(&d.join("free")));
    let _ = fs::remove_dir_all(&d);
}
