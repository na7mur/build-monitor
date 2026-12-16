// Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
// Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
// Gives the exe its name in Task Manager ("Spine") using the Windows SDK's resource compiler.
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());
    // spine_setup carries the real installer: SPINE_PAYLOAD names it.  Empty makes it the uninstaller.
    println!("cargo:rerun-if-env-changed=SPINE_PAYLOAD");
    let payload = env::var_os("SPINE_PAYLOAD").map(PathBuf::from);
    if let Some(p) = &payload {
        println!("cargo:rerun-if-changed={}", p.display());
    }
    let bytes = payload.and_then(|p| fs::read(p).ok()).unwrap_or_default();
    if fs::write(out.join("payload.bin"), bytes).is_err() {
        println!("cargo:warning=could not write the payload");
    }
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut found: Vec<PathBuf> = fs::read_dir(&kits)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path().join(r"x64\rc.exe"))
                .filter(|p| p.exists())
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    let Some(rc) = found.pop() else {
        println!("cargo:warning=rc.exe not found: the exe has no description");
        return;
    };
    let icon = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default())
        .join("assets")
        .join("spine.ico");
    println!("cargo:rerun-if-changed=assets/spine.ico");
    let script = r#"1 VERSIONINFO
FILEVERSION 0,5,0,0
PRODUCTVERSION 0,5,0,0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Spine"
      VALUE "ProductName", "Spine"
      VALUE "CompanyName", "Red CodeK"
      VALUE "LegalCopyright", "Copyright (c) 2026 Red CodeK and na7mur. All rights reserved."
      VALUE "FileVersion", "0.5.0"
      VALUE "ProductVersion", "0.5.0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#;
    let source = out.join("version.rc");
    let compiled = out.join("version.res");
    if fs::write(
        &source,
        format!(
            "2 ICON \"{}\"\n{script}",
            icon.display().to_string().replace('\\', "/")
        ),
    )
    .is_ok()
    {
        let ok = Command::new(rc)
            .arg("/nologo")
            .arg("/fo")
            .arg(&compiled)
            .arg(&source)
            .status();
        if ok.map(|s| s.success()).unwrap_or(false) {
            println!("cargo:rustc-link-arg-bins={}", compiled.display());
        }
    }
}
