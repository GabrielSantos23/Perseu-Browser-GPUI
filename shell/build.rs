//! Embeds the icon Windows shows for perseus.exe, its taskbar button and its shortcuts.

fn main() {
    println!("cargo:rerun-if-changed=assets/perseus.ico");
    println!("cargo:rerun-if-changed=perseus.rc");
    embed_resource::compile("perseus.rc", embed_resource::NONE).manifest_optional().unwrap();
}
