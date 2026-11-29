//! Embeds `windows.manifest` in the helper CEF runs its child processes from.
//! Chromium needs it: without the Windows 10 entry, Windows tells the process
//! it runs on an older version. The browser itself gets gpui's manifest,
//! which says the same, and a second one would not link.

fn main() {
    println!("cargo:rerun-if-changed=windows.manifest");
    println!("cargo:rerun-if-changed=assets/perseus.ico");
    embed_resource::compile_for("perseus.rc", ["perseus"], embed_resource::NONE)
        .manifest_optional()
        .unwrap();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap())
            .join("windows.manifest");
        println!("cargo:rustc-link-arg-bin=perseus_helper=/MANIFEST:EMBED");
        println!(
            "cargo:rustc-link-arg-bin=perseus_helper=/MANIFESTINPUT:{}",
            manifest.display()
        );
    }
}
