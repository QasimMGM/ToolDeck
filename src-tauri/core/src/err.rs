use serde::Serialize;
use std::path::Path;

/// `code` is what the interface translates; `detail` is the system's own message.
#[derive(Debug, Clone, Serialize)]
pub struct Fail {
    pub code: String,
    pub detail: String,
    pub path: String,
}
pub type Res<T> = Result<T, Fail>;

impl Fail {
    pub fn new(code: &str, detail: &str) -> Self {
        Fail { code: code.into(), detail: detail.into(), path: String::new() }
    }
    pub fn at(code: &str, p: &Path) -> Self {
        Fail { code: code.into(), detail: String::new(), path: p.to_string_lossy().into() }
    }
    pub fn io(e: &std::io::Error, p: &Path) -> Self {
        use std::io::ErrorKind as K;
        let win = if cfg!(windows) { e.raw_os_error().unwrap_or(0) } else { 0 };
        let code = match win {
            5 | 19 | 1314 => "denied",
            32 | 33 => "inuse",
            2 | 3 | 53 | 67 => "notfound",
            39 | 112 => "nospace",
            80 | 183 => "exists",
            15 | 21 => "notready",
            1235 | 1223 => "cancelled",
            206 => "toolong",
            223 => "toobig",
            0 => match e.kind() {
                K::PermissionDenied => "denied",
                K::NotFound => "notfound",
                K::AlreadyExists => "exists",
                K::StorageFull => "nospace",
                _ => "other",
            },
            _ => "other",
        };
        Fail { code: code.into(), detail: e.to_string(), path: p.to_string_lossy().into() }
    }
}
