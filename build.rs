use std::process::Command;

// Tells the app which commit it was built from, so a dev build doesn't pass itself off as the release
// its Cargo.toml still says. Builds outside a git checkout (or without tags) simply have no extra info.
fn main() {
    let describe = Command::new("git")
        .args(["describe", "--tags", "--long", "--dirty", "--match", "v*"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .and_then(|out| String::from_utf8(out.stdout).ok())
        .map(|out| out.trim().to_string())
        .unwrap_or_default();
    println!("cargo:rustc-env=AVIO_GIT_DESCRIBE={describe}");

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=.git/HEAD");
    println!("cargo:rerun-if-changed=.git/refs/tags");
    println!("cargo:rerun-if-changed=.git/index");
}
