use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/skin/so_what.ico");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");

    let target = env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res_obj = out_dir.join("app_icon.o");
    let home = env::var("HOME").unwrap_or_default();
    let windres = format!("{}/mingw-root/usr/bin/x86_64-w64-mingw32-windres", home);

    let status = Command::new(&windres)
        .args(["--use-temp-file", "--preprocessor=/bin/cat", "app.rc", "-O", "coff", "-o"])
        .arg(&res_obj)
        .status()
        .expect("failed to invoke windres");
    assert!(status.success(), "windres failed");

    println!("cargo:rustc-link-arg={}", res_obj.display());
}
