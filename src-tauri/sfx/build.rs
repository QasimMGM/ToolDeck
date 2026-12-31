fn main() {
    println!("cargo:rerun-if-changed=sfx.manifest");
    println!("cargo:rerun-if-changed=sfx.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_language(0x0409)
        .set_icon_with_id("sfx.ico", "1")
        .set_manifest_file("sfx.manifest")
        .set("FileDescription", "Self-extracting archive")
        .set("ProductName", "Self-extracting archive")
        .set("LegalCopyright", "Made with ToolDeck");
    r.compile().expect("resources");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // System libraries come only from the system folder, not from the folder of the file,
        // which is often Downloads.
        println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}
