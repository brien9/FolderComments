use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path) = env::var("RC") {
        let p = PathBuf::from(path);
        if p.exists() {
            return Some(p);
        }
    }
    let kits_root = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(kits_root) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path().join("x64").join("rc.exe"))
            .filter(|p| p.exists())
            .collect();
        versions.sort();
        if let Some(latest) = versions.pop() {
            return Some(latest);
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/logo44.png");
    println!("cargo:rerun-if-changed=assets/logo50.png");
    println!("cargo:rerun-if-changed=assets/logo150.png");
    println!("cargo:rerun-if-changed=assets/resources.pri");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_file = out_dir.join("app.res");
    let rc_exe = find_rc_exe().expect("未找到 Windows SDK rc.exe");

    let status = Command::new(&rc_exe)
        .args([
            "/nologo",
            "/fo",
            res_file.to_str().unwrap(),
            "assets/app.rc",
        ])
        .status()
        .expect("执行 rc.exe 失败");
    assert!(status.success(), "rc.exe 编译资源失败");

    println!("cargo:rustc-link-arg-bins={}", res_file.display());
}
