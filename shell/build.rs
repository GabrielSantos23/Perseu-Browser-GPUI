//! Embeds the icon Windows shows for perseus.exe, its taskbar button and its shortcuts.

fn main() {
    println!("cargo:rerun-if-changed=assets/perseus.ico");
    println!("cargo:rerun-if-changed=perseus.rc");
    // The commit, for Settings › About and bug reports; a build outside a checkout says so. A debug build says "dev":
    // following the commit, each one made built the whole crate again.
    println!("cargo:rerun-if-changed=build.rs");
    let release = std::env::var("PROFILE").as_deref() == Ok("release");
    let mut commit = Some("dev".to_string());
    if release {
        println!("cargo:rerun-if-changed=../.git/HEAD");
        println!("cargo:rerun-if-changed=../.git/logs/HEAD");
        commit = std::process::Command::new("git").args(["rev-parse", "--short=8", "HEAD"]).output().ok()
            .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    }
    println!("cargo:rustc-env=PERSEUS_COMMIT={}", commit.unwrap_or_else(|| "unknown".into()));
    // libcef loads at its first call, not with the program: the launch that only starts the browser again with its
    // DevTools pipe (pipe.rs) never maps it.
    for kind in ["bins", "cdylib"] {
        println!("cargo:rustc-link-arg-{kind}=/DELAYLOAD:libcef.dll");
        println!("cargo:rustc-link-arg-{kind}=delayimp.lib");
    }
    embed_resource::compile("perseus.rc", embed_resource::NONE).manifest_optional().unwrap();
}
