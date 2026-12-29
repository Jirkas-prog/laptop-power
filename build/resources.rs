use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-env-changed=RC_EXE");
    for name in ["app.ico", "app.manifest", "app.rc"] {
        println!("cargo:rerun-if-changed=build/{name}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let rc = env::var_os("RC_EXE").unwrap_or_else(|| "rc.exe".into());
    let res = out.join("app.res");
    assert!(Command::new(rc)
        .current_dir("build")
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("app.rc")
        .status()
        .expect("Set RC_EXE to the Windows SDK rc.exe")
        .success());
    let obj = out.join("app.obj");
    let cvt = PathBuf::from(env::var_os("WINDIR").unwrap())
        .join(r"Microsoft.NET\Framework64\v4.0.30319\cvtres.exe");
    assert!(Command::new(cvt)
        .args(["/nologo", "/machine:x64"])
        .arg(format!("/out:{}", obj.display()))
        .arg(res)
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg={}", obj.display());
}
