//! Puts the program for self-extracting files inside. It is built first, from `../sfx`.
use std::path::Path;
fn main() {
    println!("cargo:rerun-if-env-changed=TD_SFX");
    let own = std::env::var("TD_SFX").unwrap_or_default();
    let all = [own.as_str(), "../sfx/target/release/tdsfx.exe", "../sfx/target/x86_64-pc-windows-gnu/release/tdsfx.exe"];
    let found = all.iter().find(|p| !p.is_empty() && Path::new(p).is_file());
    let bytes = match found {
        Some(p) => {
            println!("cargo:rerun-if-changed={p}");
            std::fs::read(p).unwrap()
        }
        None => {
            println!("cargo:rerun-if-changed=../sfx/target");
            println!("cargo:warning=build ../sfx first, or this build can not make self-extracting files");
            vec![]
        }
    };
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("sfx.bin"), bytes).unwrap();
}
