//! Embeds the icon, the manifest and version info in the executable (Windows builds only).
fn main() {
    println!("cargo:rerun-if-changed=assets/sticky-frog.ico");
    println!("cargo:rerun-if-changed=assets/sticky-frog.manifest");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/sticky-frog.ico") // icon resource with id 1
        .set_manifest_file("assets/sticky-frog.manifest")
        .set("ProductName", "Sticky Frog")
        .set("FileDescription", "Sticky Frog - notas autocolantes")
        .set("InternalName", "sticky-frog");
    res.compile()
        .expect("Falha ao compilar os recursos do Windows (rc.exe / windres)");
}
