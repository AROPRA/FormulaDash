use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../build/app.ico");
    println!("cargo:rerun-if-changed=../build/app_logo.png");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");

    let out_dir = env::var("OUT_DIR").unwrap();
    let res_path = Path::new(&out_dir).join("app.res");

    // Copy icon next to OUT_DIR to avoid any non-ASCII path issues in rc.exe
    let ico_dst = Path::new(&out_dir).join("app.ico");
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").unwrap();
    let ico_src = Path::new(&manifest_dir).join("..").join("build").join("app.ico");
    let _ = fs::copy(&ico_src, &ico_dst);
    let manifest_dst = Path::new(&out_dir).join("app.manifest");
    fs::write(
        &manifest_dst,
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
</assembly>
"#,
    )
    .unwrap();

    let rc_path = Path::new(&out_dir).join("app.rc");
    fs::write(
        &rc_path,
        "1 ICON \"app.ico\"\n1 24 \"app.manifest\"\n",
    )
    .unwrap();

    // Locate Windows SDK rc.exe
    let mut rc_exe = None;
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = fs::read_dir(kits) {
        let mut vers: Vec<_> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join("x64").join("rc.exe").is_file())
            .collect();
        vers.sort();
        if let Some(last) = vers.pop() {
            rc_exe = Some(last.join("x64").join("rc.exe"));
        }
    }

    if let Some(rc) = rc_exe {
        let status = Command::new(rc)
            .current_dir(&out_dir)
            .args(["/nologo", "/fo", res_path.to_str().unwrap(), rc_path.to_str().unwrap()])
            .status();
        if let Ok(st) = status {
            if st.success() {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
        }
    }
}
