fn main() {
    // Every control is drawn by our own components, so no other style's
    // widgets are needed. Fluent only provides the scroll bars.
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("src/ui/slint/main_window.slint", config)
        .expect("slint compilation failed");

    // The target, not the build host: this also works when cross-compiling.
    println!("cargo:rerun-if-changed=resources/icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("resources/icons/icon.ico");
        res.set("ProductName", "StreamStitch");
        res.set("FileDescription", "StreamStitch");
        res.set("LegalCopyright", "MIT License");
        if let Err(e) = res.compile() {
            println!("cargo:warning=could not embed the icon: {e}");
        }
    }
}
