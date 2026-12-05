//! Embeds the icon and version resources, and says which build this is.
//! The executable's manifest is gpui's, which tells Windows it is made for
//! Windows 10 and later: Chromium's child processes need that too, and they
//! are this same executable.

fn main() {
    build_info();
    println!("cargo:rerun-if-changed=assets/perseus.ico");
    embed_resource::compile_for("perseus.rc", ["perseus"], embed_resource::NONE)
        .manifest_optional()
        .unwrap();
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
