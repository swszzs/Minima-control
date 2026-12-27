use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/minima.ico");
    // 允许在自动化测试时临时关闭管理员清单（仅构建期开关，默认发布包始终要求管理员）
    println!("cargo:rerun-if-env-changed=MINIMA_TEST_NO_MANIFEST");

    // 默认始终要求以管理员身份运行
    let level = if env::var("MINIMA_TEST_NO_MANIFEST").is_ok() { "asInvoker" } else { "requireAdministrator" };

    let manifest = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="amd64" name="Minima" type="win32"/>
  <description>Minima Control - Windows 11 Performance Console</description>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="{level}" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
</assembly>
"#
    );

    // Windows 版本资源：签名与发布要求 product name / product version 元数据可校验。
    // 字符串统一保持 ASCII，避免 GNU windres 在非英文代码页下解析出错。
    let pkg_name = env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "minima-control".into());
    let pkg_version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let bin_name = env::var("CARGO_BIN_NAME").unwrap_or_else(|_| "Minima".into());

    let mut nums = [0u32; 4];
    for (i, part) in pkg_version.split('.').take(4).enumerate() {
        // 预发布后缀（如 1.2.3-beta）只取数字前缀
        let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
        nums[i] = digits.parse::<u32>().unwrap_or(0);
    }

    let version_rc = format!(
        r#"
1 VERSIONINFO
FILEVERSION {},{},{},{}
PRODUCTVERSION {},{},{},{}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Minima"
      VALUE "FileDescription", "Minima Control - Windows 11 Performance Console"
      VALUE "FileVersion", "{ver}"
      VALUE "InternalName", "{bin}"
      VALUE "LegalCopyright", "MIT License"
      VALUE "OriginalFilename", "{bin}.exe"
      VALUE "ProductName", "Minima"
      VALUE "ProductVersion", "{ver}"
      VALUE "ProjectSlug", "{pkg}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        nums[0], nums[1], nums[2], nums[3],
        nums[0], nums[1], nums[2], nums[3],
        ver = pkg_version,
        bin = bin_name,
        pkg = pkg_name,
    );

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let manifest_path = out_dir.join("minima.manifest");
    fs::write(&manifest_path, manifest).expect("write manifest");

    let icon_src = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"))
        .join("assets")
        .join("minima.ico");
    // GNU windres 无法读取含中文的路径，先复制到 ASCII 的 OUT_DIR 再引用。
    let icon_local = out_dir.join("minima.ico");
    fs::copy(&icon_src, &icon_local).expect("copy icon");
    let rc_path = out_dir.join("minima.rc");
    let manifest_rc = manifest_path.to_string_lossy().replace('\\', "/");
    let icon_rc = icon_local.to_string_lossy().replace('\\', "/");
    let rc = format!("1 24 \"{manifest_rc}\"\n1 ICON \"{icon_rc}\"\n{version_rc}");
    fs::write(&rc_path, rc).expect("write rc");

    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_required()
        .expect("embed Windows resources");
}
