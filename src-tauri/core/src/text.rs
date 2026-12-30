use crate::err::{Fail, Res};
use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;

/// First part of a text file. Old Arabic files without a mark are read as Windows-1256.
pub fn read_text(p: &Path, max: u64) -> Res<Value> {
    let f = std::fs::File::open(p).map_err(|e| Fail::io(&e, p))?;
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut b = Vec::new();
    f.take(max).read_to_end(&mut b).map_err(|e| Fail::io(&e, p))?;
    let cut = size > b.len() as u64;
    let (enc, binary) = guess(&b, cut);
    if binary {
        return Ok(json!({ "binary": true, "size": size }));
    }
    let (t, used, _) = enc.decode(&b);
    Ok(json!({ "text": t, "encoding": used.name(), "cut": cut, "size": size, "binary": false }))
}

fn guess(b: &[u8], cut: bool) -> (&'static encoding_rs::Encoding, bool) {
    if let Some((e, _)) = encoding_rs::Encoding::for_bom(b) {
        return (e, false);
    }
    if b.iter().take(8192).any(|c| *c == 0) {
        return (encoding_rs::UTF_8, true);
    }
    match std::str::from_utf8(b) {
        Ok(_) => (encoding_rs::UTF_8, false),
        // The cut may fall in the middle of a letter.
        Err(e) if cut && b.len() - e.valid_up_to() < 4 => (encoding_rs::UTF_8, false),
        Err(_) => (encoding_rs::WINDOWS_1256, false),
    }
}
