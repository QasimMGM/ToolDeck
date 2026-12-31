//! What ToolDeck and its self-extracting files must agree on. `sfx` includes this same file.
//!
//! A self-extracting file: the program | MAGIC | length of the options (u32) | options |
//! length of the logo (u32) | logo | 7z archive. It begins where the last section of the program
//! ends, so a digital signature can be added at the end later.
#![allow(dead_code)]

pub const MAGIC: &[u8; 8] = b"TDSFX\0\0\x01";

/// Where the program itself ends, from its own headers.
pub fn program_end(head: &[u8]) -> Option<u64> {
    let u16_at = |i: usize| head.get(i..i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32_at = |i: usize| head.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let pe = u32_at(0x3c)?;
    if head.get(..2)? != b"MZ" || head.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let first = pe + 24 + u16_at(pe + 20)?;
    let mut end = 0;
    for i in 0..u16_at(pe + 6)? {
        let s = first + i * 40;
        end = end.max(u32_at(s + 16)? as u64 + u32_at(s + 20)? as u64);
    }
    (end > 0).then_some(end)
}

/// Options as `key<tab>value` lines.
pub fn write_options(v: &[(&str, String)]) -> String {
    v.iter().filter(|x| !x.1.is_empty()).map(|(k, x)| format!("{k}\t{}\n", x.replace('\\', "\\\\").replace('\n', "\\n").replace('\r', ""))).collect()
}
pub fn read_options(s: &str) -> Vec<(String, String)> {
    let plain = |x: &str| {
        let mut o = String::new();
        let mut c = x.chars();
        while let Some(a) = c.next() {
            o.push(match a {
                '\\' => if c.next() == Some('n') { '\n' } else { '\\' },
                a => a,
            });
        }
        o
    };
    s.lines().filter_map(|l| l.split_once('\t')).map(|(k, x)| (k.to_string(), plain(x))).collect()
}

/// Names that Windows keeps for devices.
pub fn reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let numbered = stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && matches!(stem.as_bytes()[3], b'1'..=b'9');
    numbered || ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
}

/// A name from an archive as folder and file names that are safe here. Nothing when it tries to leave
/// its folder.
pub fn safe(name: &str) -> Option<Vec<String>> {
    let mut v = vec![];
    for c in name.split(['/', '\\']) {
        match c.trim_end_matches(' ') {
            "" | "." => continue,
            ".." => return None,
            _ => {}
        }
        let mut s: String = c.chars().map(|c| if (c as u32) < 32 || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
        while s.ends_with(['.', ' ']) {
            s.pop();
        }
        if s.is_empty() {
            s.push('_');
        }
        if reserved(&s) {
            s.insert(0, '_');
        }
        while s.encode_utf16().count() > 240 {
            s.pop();
        }
        v.push(s);
    }
    (!v.is_empty()).then_some(v)
}
