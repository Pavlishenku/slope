use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/slope_graphique.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let release = env::var("PROFILE").as_deref() == Ok("release");
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu") {
        println!("cargo:warning=Windows resources (icon, version, manifest) are only embedded with the GNU toolchain");
        if release {
            println!("cargo:rustc-link-arg-bins=/SUBSYSTEM:WINDOWS");
            println!("cargo:rustc-link-arg-bins=/ENTRY:mainCRTStartup");
        }
        return;
    }
    if release {
        println!("cargo:rustc-link-arg-bins=-Wl,--subsystem,windows");
    }

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let nums: Vec<u32> = version
        .split(['.', '-', '+'])
        .take(3)
        .map(|s| s.parse().unwrap_or(0))
        .collect();
    let (ma, mi, pa) = (nums[0], nums[1], nums[2]);
    let ico = dir.join("assets").join("slope_graphique.ico");

    let manifest = out.join("slope-graphique.manifest");
    fs::write(
        &manifest,
        MANIFEST.replace("@VERSION@", &format!("{ma}.{mi}.{pa}.0")),
    )
    .unwrap();
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{ico}"
1 24 "{manifest}"
1 VERSIONINFO
FILEVERSION {ma},{mi},{pa},0
PRODUCTVERSION {ma},{mi},{pa},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040C04B0"
    BEGIN
      VALUE "CompanyName", "{authors}"
      VALUE "FileDescription", "slope graphique"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "slope-graphique"
      VALUE "LegalCopyright", "Licence MIT"
      VALUE "OriginalFilename", "slope-graphique.exe"
      VALUE "ProductName", "slope"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x040C, 1200
  END
END
"#,
        ico = rc_path(&ico),
        manifest = rc_path(&manifest),
        authors = env::var("CARGO_PKG_AUTHORS")
            .unwrap_or_default()
            .replace(':', ", "),
    );
    let rc_file = out.join("slope-graphique.rc");
    fs::write(&rc_file, rc).unwrap();

    let windres = env::var("WINDRES").unwrap_or_else(|_| {
        let target = env::var("TARGET").unwrap();
        let cross = if target.starts_with("x86_64") {
            "x86_64-w64-mingw32-windres"
        } else if target.starts_with("i686") {
            "i686-w64-mingw32-windres"
        } else {
            "windres"
        };

        if cfg!(windows) {
            "windres".into()
        } else {
            cross.into()
        }
    });
    let obj = out.join("slope-graphique-res.o");
    let status = Command::new(&windres)
        .arg("--input-format=rc")
        .arg("--output-format=coff")
        .arg("-c")
        .arg("65001")
        .arg("-i")
        .arg(&rc_file)
        .arg("-o")
        .arg(&obj)
        .status()
        .unwrap_or_else(|e| panic!("cannot run the resource compiler `{windres}`: {e}"));
    assert!(
        status.success(),
        "`{windres}` failed on {}",
        rc_file.display()
    );
    println!("cargo:rustc-link-arg-bins={}", obj.display());
}

fn rc_path(p: &std::path::Path) -> String {
    p.display()
        .to_string()
        .replace('\\', "/")
        .replace('"', "\"\"")
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="slope.graphique" version="@VERSION@" processorArchitecture="amd64"/>
  <description>slope graphique</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
</assembly>
"#;
