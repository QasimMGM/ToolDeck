use serde_json::{json, Value};

pub fn places() -> Value {
    let all = [
        ("desktop", dirs::desktop_dir()),
        ("documents", dirs::document_dir()),
        ("downloads", dirs::download_dir()),
        ("pictures", dirs::picture_dir()),
        ("videos", dirs::video_dir()),
        ("music", dirs::audio_dir()),
    ];
    let v: Vec<Value> = all
        .into_iter()
        .filter_map(|(k, p)| p.filter(|p| p.is_dir()).map(|p| json!({ "key": k, "path": p.to_string_lossy() })))
        .collect();
    json!(v)
}

#[cfg(windows)]
pub fn drives() -> Value {
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::*;
    let mask = unsafe { GetLogicalDrives() };
    let mut v = vec![];
    for i in 0..26u8 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + i) as char);
        let w: Vec<u16> = root.encode_utf16().chain([0]).collect();
        let r = PCWSTR(w.as_ptr());
        let kind = match unsafe { GetDriveTypeW(r) } {
            2 => "removable",
            4 => "network",
            5 => "optical",
            6 => "ram",
            _ => "fixed",
        };
        let (mut free, mut total) = (0u64, 0u64);
        let mut label = [0u16; 261];
        let mut fsname = [0u16; 64];
        // A network drive that is offline would make the list wait, so it is shown without its size.
        let mut ready = kind == "network";
        if kind != "network" {
            ready = unsafe { GetVolumeInformationW(r, Some(&mut label), None, None, None, Some(&mut fsname)) }.is_ok();
            if ready {
                let _ = unsafe { GetDiskFreeSpaceExW(r, None, Some(&mut total), Some(&mut free)) };
            }
        }
        let z = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]);
        v.push(json!({ "path": root, "label": z(&label), "fs": z(&fsname), "kind": kind, "free": free, "total": total, "ready": ready }));
    }
    json!(v)
}

#[cfg(not(windows))]
pub fn drives() -> Value {
    json!([{ "path": "/", "label": "", "fs": "", "kind": "fixed", "free": 60u64 << 30, "total": 250u64 << 30, "ready": true }])
}
