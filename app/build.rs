//! Embeds `windows.manifest` in the helper CEF runs its child processes from.
//! Chromium needs it: without the Windows 10 entry, Windows tells the process
//! it runs on an older version. The browser itself gets gpui's manifest,
//! which says the same, and a second one would not link.

fn main() {
    build_info();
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

/// What Settings' About tab shows of this build: the commit, its date and
/// the compiler. "unknown" where there is no git, such as a source tarball.
fn build_info() {
    let run = |program: &str, args: &[&str]| {
        std::process::Command::new(program)
            .args(args)
            .output()
            .ok()
            .filter(|out| out.status.success())
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .map(|text| text.trim().to_string())
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| "unknown".into())
    };
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
    println!(
        "cargo:rustc-env=PERSEUS_COMMIT={}",
        run("git", &["rev-parse", "--short", "HEAD"])
    );
    println!(
        "cargo:rustc-env=PERSEUS_COMMIT_DATE={}",
        run("git", &["log", "-1", "--format=%cs"])
    );
    println!(
        "cargo:rustc-env=PERSEUS_RUSTC={}",
        run(&rustc, &["--version"])
    );
    // Every commit and checkout writes this, so a new one gets a new hash.
    let log = run("git", &["rev-parse", "--git-path", "logs/HEAD"]);
    if std::path::Path::new(&log).is_file() {
        println!("cargo:rerun-if-changed={log}");
    }
}
