//! ToolDeck file engine: everything that touches the disk lives here, with no UI in it.
//! The desktop program and the tests both talk to it through `Engine::call`.

pub mod archive;
pub mod content;
pub mod err;
pub mod find;
pub mod foldericon;
pub mod fsutil;
pub mod index;
pub mod jobs;
pub mod list;
pub mod office;
pub mod places;
pub mod query;
pub mod scan;
pub mod serve;
pub mod settings;
pub mod sfx;
pub mod shared;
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
    pub index: Arc<index::Index>,
    pub finds: find::Finds,
    pub icons: PathBuf,
}

fn s<'a>(a: &'a Value, k: &str) -> Res<&'a str> {
    a.get(k).and_then(|v| v.as_str()).ok_or_else(|| Fail::new("args", k))
}
fn num(a: &Value, k: &str) -> u64 {
    a.get(k).and_then(|v| v.as_u64()).unwrap_or(0)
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
        let cache = if cfg!(feature = "faketrash") { None } else { dirs::cache_dir() }.map_or_else(|| config_dir.clone(), |d| d.join("ToolDeck"));
        let index = index::Index::new(cache.join("index"));
        let finds = find::Finds::new(index.clone());
        Engine { jobs: jobs::Jobs::new(sizes.clone(), index.clone()), config_dir, sizes, office: office::Office::new(cache.join("preview")), index, finds, icons: if cfg!(feature = "faketrash") { cache.join("ToolDeck") } else { cache }.join("folders") }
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
                json!(self.jobs.start(op, src, dst, a.get("opts").cloned().unwrap_or(Value::Null))?)
            }
            "archive_list" => archive::list(Path::new(s(a, "path")?), a.get("password").and_then(|v| v.as_str()), 5000)?,
            "pack_names" => json!(sfx::names(&paths(a, "src")?, 20_000)),
            "free_name" => {
                let p = fsutil::free_name(Path::new(s(a, "dir")?), s(a, "name")?, false);
                json!(p.file_name().unwrap_or_default().to_string_lossy())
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
            "find_start" => {
                let b = |k: &str| a.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
                self.finds.start(find::Ask { owner: num(a, "owner"), root: s(a, "root")?.into(), q: s(a, "q")?.into(), inside: b("inside"), hidden: b("hidden") })
            }
            "find_poll" => self.finds.poll(num(a, "owner"), num(a, "from") as usize, num(a, "pdf") as usize),
            "find_stop" => {
                self.finds.stop(num(a, "owner"));
                Value::Null
            }
            "index_on" => {
                self.index.switch(a.get("on").and_then(|v| v.as_bool()).unwrap_or(false), paths(a, "roots").ok());
                Value::Null
            }
            "folder_icons" => {
                let dir = self.icons.clone();
                let v = a.get("list").and_then(|v| v.as_array()).ok_or_else(|| Fail::new("args", "list"))?;
                let bad: Vec<Fail> = v.iter().filter_map(|x| foldericon::set(Path::new(x["path"].as_str()?), x["color"].as_str(), &dir).err()).collect();
                json!(bad)
            }
            "index_status" => self.index.status(),
            "still" => json!(paths(a, "paths")?.iter().map(|p| fsutil::exists(p)).collect::<Vec<_>>()),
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
