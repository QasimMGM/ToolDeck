//! The engine behind a small local web server, so that the real interface can be tested in a
//! browser with real files. Never part of the program that users get.
use serde_json::Value;
use std::sync::Arc;
use tdcore::{serve, Engine};
use tiny_http::{Header, Method, Response, Server};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let ui = a.get(1).cloned().unwrap_or("../../ui".into());
    let conf = a.get(2).cloned().unwrap_or("devconf".into());
    let srv = Arc::new(Server::http("127.0.0.1:4177").unwrap());
    let eng = Arc::new(Engine::new(conf.into()));
    println!("ready");
    let mut t = vec![];
    for _ in 0..6 {
        let (srv, eng, ui) = (srv.clone(), eng.clone(), ui.clone());
        t.push(std::thread::spawn(move || loop {
            let Ok(mut rq) = srv.recv() else { return };
            let url = rq.url().to_string();
            let h = |k: &str, v: &str| Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap();
            let r = if *rq.method() == Method::Post {
                let mut b = String::new();
                let _ = rq.as_reader().read_to_string(&mut b);
                let args: Value = serde_json::from_str(&b).unwrap_or(Value::Null);
                match eng.call(url.trim_start_matches("/api/"), &args) {
                    Ok(s) => Response::from_data(s).with_header(h("Content-Type", "application/json")),
                    Err(f) => Response::from_data(serde_json::to_vec(&f).unwrap()).with_status_code(500),
                }
            } else if let Some(u) = url.strip_prefix("/td") {
                let range = rq.headers().iter().find(|x| x.field.equiv("Range")).map(|x| x.value.to_string());
                let r = serve::serve(u, range.as_deref());
                let mut o = Response::from_data(r.body).with_status_code(r.code).with_header(h("Content-Type", r.mime));
                for (k, v) in r.extra {
                    o = o.with_header(h(k, &v));
                }
                o
            } else {
                let p = url.split('?').next().unwrap();
                let p = if p == "/" { "/index.html" } else { p };
                let m = match p.rsplit('.').next().unwrap_or("") {
                    "html" => "text/html; charset=utf-8",
                    "js" | "mjs" => "text/javascript; charset=utf-8",
                    "css" => "text/css; charset=utf-8",
                    "svg" => "image/svg+xml",
                    "wasm" => "application/wasm",
                    _ => "application/octet-stream",
                };
                match std::fs::read(format!("{ui}{p}")) {
                    Ok(b) => Response::from_data(b).with_header(h("Content-Type", m)),
                    Err(_) => Response::from_data("").with_status_code(404),
                }
            };
            let _ = rq.respond(r);
        }));
    }
    for x in t {
        let _ = x.join();
    }
}
