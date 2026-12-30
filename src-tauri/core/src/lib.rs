//! ToolDeck file engine: everything that touches the disk lives here, with no UI in it.
//! The desktop program and the tests both talk to it through `Engine::call`.

pub mod err;
pub mod fsutil;
pub mod jobs;
pub mod list;
pub mod office;
pub mod places;
pub mod serve;
pub mod settings;
pub mod sizes;
pub mod text;
#[cfg(windows)]
pub mod win;

pub use err::{Fail, Res};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Engine {
    pub jobs: Arc<jobs::Jobs>,
    pub config_dir: PathBuf,
    pub sizes: Arc<sizes::Sizes>,
    pub office: office::Office,
}

fn s<'a>(a: &'a Value, k: &str) -> Res<&'a str> {
    a.get(k).and_then(|v| v.as_str()).ok_or_else(|| Fail::new("args", k))
}
fn paths(a: &Value, k: &str) -> Res<Vec<PathBuf>> {
    let v = a.get(k).and_then(|v| v.as_array()).ok_or_else(|| Fail::new("args", k))?;
    Ok(v.iter().filter_map(|x| x.as_str()).map(PathBuf::from).collect())
}

impl Engine {
    pub fn new(config_dir: PathBuf) -> Self {
        #[cfg(windows)]
        win::quiet_drives();
        let sizes = sizes::Sizes::new();
        let cache = if cfg!(feature = "faketrash") { None } else { dirs::cache_dir() }.map_or_else(|| config_dir.join("preview"), |d| d.join("ToolDeck").join("preview"));
        Engine { jobs: jobs::Jobs::new(sizes.clone()), config_dir, sizes, office: office::Office::new(cache) }
    }

    /// One door for all commands. Returns JSON text.
    pub fn call(&self, cmd: &str, a: &Value) -> Res<String> {
        let out: Value = match cmd {
            "list" => return list::list_json(Path::new(s(a, "path")?)),
            "stat" => list::stat(Path::new(s(a, "path")?))?,
            "stamp" => json!(list::stamp(Path::new(s(a, "path")?))),
            "places" => places::places(),
            "drives" => places::drives(),
            "rename" => {
                let p = fsutil::rename_item(Path::new(s(a, "path")?), s(a, "name")?)?;
                self.jobs.push_undo(jobs::Undo::renamed(PathBuf::from(s(a, "path")?), p.clone()));
                json!(p.to_string_lossy())
            }
            "mkdir" => {
                let p = fsutil::new_folder(Path::new(s(a, "dir")?), s(a, "name")?)?;
                self.jobs.push_undo(jobs::Undo::created(vec![p.clone()], "mkdir"));
                json!(p.to_string_lossy())
            }
            "start" => {
                let op = s(a, "op")?;
                let src = paths(a, "src")?;
                let dst = a.get("dst").and_then(|v| v.as_str()).map(PathBuf::from);
                json!(self.jobs.start(op, src, dst)?)
            }
            "jobs" => self.jobs.status(),
            "job_ctl" => {
                let id = a.get("id").and_then(|v| v.as_u64()).unwrap_or(0);
                self.jobs.control(id, s(a, "action")?, a)?;
                Value::Null
            }
            "undo" => json!(self.jobs.undo()?),
            "redo" => json!(self.jobs.redo()?),
            "sizes_want" => {
                let owner = a.get("owner").and_then(|v| v.as_u64()).unwrap_or(0);
                self.sizes.want(owner, paths(a, "paths")?, a.get("fresh").and_then(|v| v.as_bool()).unwrap_or(false));
                Value::Null
            }
            "sizes_get" => self.sizes.get(a.get("owner").and_then(|v| v.as_u64()).unwrap_or(0)),
            "office_pdf" => json!(self.office.pdf(Path::new(s(a, "path")?))?.to_string_lossy()),
            "undo_info" => self.jobs.undo_info(),
            "settings_load" => settings::load(&self.config_dir),
            "settings_save" => {
                settings::save(&self.config_dir, a.get("data").unwrap_or(&Value::Null))?;
                Value::Null
            }
            "read_text" => text::read_text(Path::new(s(a, "path")?), 1024 * 1024)?,
            #[cfg(windows)]
            "clip_set" => {
                win::clip_set(&paths(a, "paths")?, a.get("cut").and_then(|v| v.as_bool()).unwrap_or(false))?;
                Value::Null
            }
            #[cfg(windows)]
            "clip_get" => win::clip_get()?,
            #[cfg(windows)]
            "clip_clear" => {
                win::clip_clear();
                Value::Null
            }
            #[cfg(windows)]
            "clip_text" => {
                win::clip_text(s(a, "text")?)?;
                Value::Null
            }
            #[cfg(windows)]
            "open" => {
                win::open(Path::new(s(a, "path")?))?;
                Value::Null
            }
            #[cfg(windows)]
            "reveal" => {
                win::reveal(Path::new(s(a, "path")?))?;
                Value::Null
            }
            #[cfg(windows)]
            "mods" => win::mods(),
            _ => return Err(Fail::new("unknown", cmd)),
        };
        Ok(out.to_string())
    }
}
