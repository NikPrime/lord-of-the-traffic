use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
        let res_path = out_dir.join("app.res");

        let status = Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&res_path)
            .arg("app.rc")
            .status()
            .expect("Failed to execute rc.exe (Windows SDK required)");

        assert!(status.success(), "rc.exe failed");
        println!("cargo:rustc-link-arg={}", res_path.display());
    }
}
