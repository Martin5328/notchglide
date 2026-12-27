use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/NotchGlide.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-env-changed=RC");
    if env::var("TARGET").unwrap() != "x86_64-pc-windows-msvc" {
        panic!("Build for x86_64-pc-windows-msvc");
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("NotchGlide.res");
    let rc = env::var_os("RC").map(PathBuf::from).unwrap_or_else(|| {
        let kits = PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap_or_default())
            .join(r"Windows Kits\10\bin");
        std::fs::read_dir(kits)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path().join(r"x64\rc.exe"))
            .filter(|p| p.is_file())
            .max()
            .unwrap_or_else(|| PathBuf::from("rc.exe"))
    });
    let status = Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&output)
        .arg("assets/app.rc")
        .status()
        .expect("Install the Windows SDK or set RC to rc.exe");
    assert!(status.success(), "Windows resource compilation failed");
    println!("cargo:rustc-link-arg-bin=NotchGlide={}", output.display());
}
