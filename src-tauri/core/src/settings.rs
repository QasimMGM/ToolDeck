use crate::err::{Fail, Res};
use serde_json::Value;
use std::fs;
use std::path::Path;

pub fn load(dir: &Path) -> Value {
    fs::read_to_string(dir.join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

/// Written to a second file first, so a power cut can not leave half a settings file.
pub fn save(dir: &Path, v: &Value) -> Res<()> {
    fs::create_dir_all(dir).map_err(|e| Fail::io(&e, dir))?;
    let (tmp, dst) = (dir.join("settings.json.tmp"), dir.join("settings.json"));
    fs::write(&tmp, serde_json::to_string_pretty(v).unwrap_or_default()).map_err(|e| Fail::io(&e, &tmp))?;
    fs::rename(&tmp, &dst).map_err(|e| Fail::io(&e, &dst))
}
