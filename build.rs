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
    let rc = format!("1 24 \"{manifest_rc}\"\n1 ICON \"{icon_rc}\"\n");
    fs::write(&rc_path, rc).expect("write rc");

    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_required()
        .expect("embed Windows resources");
}
