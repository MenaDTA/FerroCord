//! Embeds the icon and version information into the Windows .exe.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=FERROCORD_SKIP_RESOURCES");

    let for_windows = env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    if !for_windows || env::var_os("FERROCORD_SKIP_RESOURCES").is_some() {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let version = env::var("CARGO_PKG_VERSION").unwrap();

    // 0.1.0 -> 0,1,0,0
    let mut parts: Vec<&str> = version.split('.').collect();
    parts.resize(4, "0");
    let numeric = parts.join(",");
    let icon = manifest_dir.join("assets/icon.ico");
    let icon = icon.to_string_lossy().replace('\\', "/");

    let script = format!(
        r#"1 ICON "{icon}"

1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "ProductName", "FerroCord"
      VALUE "FileDescription", "FerroCord installer"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "ferrocord.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
    );
    let script_path = out_dir.join("ferrocord.rc");
    fs::write(&script_path, script).unwrap();

    embed_resource::compile(&script_path, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
