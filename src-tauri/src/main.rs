#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State};
use tdcore::{serve, Engine, Fail};

type Eng = Arc<Engine>;

/// Every disk command goes through here, away from the window's thread so it never freezes.
#[tauri::command]
async fn call(eng: State<'_, Eng>, cmd: String, args: Value) -> Result<Response, Fail> {
    let eng = eng.inner().clone();
    tauri::async_runtime::spawn_blocking(move || eng.call(&cmd, &args))
        .await
        .map_err(|e| Fail::new("other", &e.to_string()))?
        .map(Response::new)
}

/// Windows shell parts that only work on the thread that owns the window.
#[tauri::command]
async fn shell(app: AppHandle, what: String, paths: Vec<PathBuf>, extended: Option<bool>) -> Result<bool, Fail> {
    let (tx, rx) = std::sync::mpsc::channel();
    let h = app.clone();
    app.run_on_main_thread(move || {
        let _ = tx.send(on_window_thread(&h, &what, &paths, extended.unwrap_or(false)));
    })
    .map_err(|e| Fail::new("other", &e.to_string()))?;
    tauri::async_runtime::spawn_blocking(move || rx.recv())
        .await
        .map_err(|e| Fail::new("other", &e.to_string()))?
        .map_err(|e| Fail::new("other", &e.to_string()))?
}

#[cfg(windows)]
fn on_window_thread(app: &AppHandle, what: &str, paths: &[PathBuf], extended: bool) -> Result<bool, Fail> {
    use tdcore::win;
    let w = app.get_webview_window("main").ok_or_else(|| Fail::new("other", "window"))?;
    let hwnd = w.hwnd().map_err(|e| Fail::new("other", &e.to_string()))?.0 as isize;
    let first = paths.first().ok_or_else(|| Fail::new("args", "paths"))?;
    match what {
        "menu" => win::native_menu(paths, hwnd, extended),
        "drag" => win::drag_out(paths, hwnd),
        "properties" => win::properties(first, hwnd).map(|_| true),
        "open_with" => win::open_with(first, hwnd).map(|_| true),
        _ => Err(Fail::new("unknown", what)),
    }
}
#[cfg(not(windows))]
fn on_window_thread(_: &AppHandle, what: &str, _: &[PathBuf], _: bool) -> Result<bool, Fail> {
    Err(Fail::new("unknown", what))
}

/// The Windows dialog that chooses a folder or a file.
#[tauri::command]
async fn pick(app: AppHandle, start: String, kind: String) -> Result<Option<PathBuf>, Fail> {
    let (tx, rx) = std::sync::mpsc::channel();
    let h = app.clone();
    app.run_on_main_thread(move || {
        #[cfg(windows)]
        let r = {
            let hwnd = h.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
            tdcore::win::pick(std::path::Path::new(&start), &kind, hwnd)
        };
        #[cfg(not(windows))]
        let r = { let _ = (&h, start, kind); Ok(None) };
        let _ = tx.send(r);
    })
    .map_err(|e| Fail::new("other", &e.to_string()))?;
    tauri::async_runtime::spawn_blocking(move || rx.recv())
        .await
        .map_err(|e| Fail::new("other", &e.to_string()))?
        .map_err(|e| Fail::new("other", &e.to_string()))?
}

/// A folder given on the command line opens at start.
#[tauri::command]
fn start_path() -> Option<String> {
    let p = std::env::args().nth(1)?;
    PathBuf::from(&p).is_dir().then_some(p)
}

type Work = Box<dyn FnOnce() + Send>;
/// Pictures are made by a few threads, the newest request first: after a fast scroll, what is on
/// the screen now matters more than what already passed.
struct Pool(Arc<(Mutex<Vec<Work>>, Condvar)>);
impl Pool {
    fn new(n: usize) -> Self {
        let s: Arc<(Mutex<Vec<Work>>, Condvar)> = Arc::default();
        for _ in 0..n {
            let s = s.clone();
            std::thread::spawn(move || loop {
                let w = {
                    let mut q = s.0.lock().unwrap();
                    while q.is_empty() {
                        q = s.1.wait(q).unwrap();
                    }
                    q.pop().unwrap()
                };
                w();
            });
        }
        Pool(s)
    }
    fn add(&self, w: Work) {
        self.0 .0.lock().unwrap().push(w);
        self.0 .1.notify_one();
    }
}

fn main() {
    let pictures = Pool::new(4);
    let files = Pool::new(4);
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("td", move |_ctx, rq, responder| {
            let url = rq.uri().path_and_query().map(|p| p.to_string()).unwrap_or_default();
            let range = rq.headers().get("range").and_then(|v| v.to_str().ok()).map(String::from);
            let pool = if url.starts_with("/file") { &files } else { &pictures };
            pool.add(Box::new(move || {
                let r = serve::serve(&url, range.as_deref());
                let mut b = tauri::http::Response::builder()
                    .status(r.code)
                    .header("Content-Type", r.mime)
                    .header("Access-Control-Allow-Origin", "*")
                    .header("Access-Control-Expose-Headers", "Content-Range, Accept-Ranges, Content-Length");
                for (k, v) in &r.extra {
                    b = b.header(*k, v);
                }
                if let Ok(x) = b.body(r.body) {
                    responder.respond(x);
                }
            }));
        })
        .setup(|app| {
            let dir = dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("ToolDeck");
            app.manage::<Eng>(Arc::new(Engine::new(dir)));
            #[cfg(windows)]
            if let Some(h) = app.get_webview_window("main").and_then(|w| w.hwnd().ok()) {
                tdcore::win::set_owner(h.0 as isize);
            }
            // The interface shows the window when it is ready. If it never does, show it anyway.
            let h = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(6));
                if let Some(w) = h.get_webview_window("main") {
                    let _ = w.show();
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![call, shell, pick, start_path])
        .run(tauri::generate_context!())
        .expect("ToolDeck could not start");
}
