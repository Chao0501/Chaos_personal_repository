fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/app.ico");
    resource.set("FileDescription", "快捷显隐");
    resource.set("ProductName", "快捷显隐");
    resource.set("OriginalFilename", "quick-island-toggle.exe");
    resource.set("CompanyName", "Chao0501");
    resource.set("LegalCopyright", "Copyright © 2026 Chao0501");
    resource
        .compile()
        .expect("failed to compile Windows application icon resource");
}
