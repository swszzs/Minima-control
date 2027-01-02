//! 软件更新检查、校验与回滚。
use std::os::windows::process::CommandExt;
use std::process::Command;

use serde_json::{json, Value};

use crate::state::AppState;
use crate::util::{app_data_dir, atomic_write, http_get_https, powershell_exe, ps_encoded_command, sha256_hex};

/// 与打包脚本写入 latest.json 的 version_code 对应
pub const APP_VERSION_CODE: u64 = 20322;

fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

fn validate_url(url: &str) -> Result<(), String> {
    let u = url.trim();
    if u.is_empty() || u.len() > 600 {
        return Err("更新地址为空或过长".into());
    }
    // 更新清单与安装包均来自网络，强制 HTTPS 防止被中间人替换
    if !u.starts_with("https://") {
        return Err("更新地址必须以 https:// 开头".into());
    }
    if u.chars().any(|c| c.is_whitespace() || c == '\'' || c == '"' || c == '`' || c == ';' || c == '|' || c == '@') {
        return Err("更新地址包含非法字符".into());
    }
    Ok(())
}

fn url_host(url: &str) -> String {
    let rest = url.trim().trim_start_matches("https://");
    let authority = rest.split('/').next().unwrap_or("");
    authority.split(':').next().unwrap_or("").to_lowercase()
}

/// 统一的更新包规范地址：内置下载前缀 + Minima_<版本>.exe
/// 与打包脚本生成 latest.json 的命名保持一致，避免清单与安装包链接不一致导致 404
fn canonical_pkg_url(version: &str) -> Option<String> {
    let v = version.trim();
    if v.is_empty() || !v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) {
        return None;
    }
    let base = crate::endpoints::package_base_url();
    let url = format!("{}/Minima_{v}.exe", base.trim_end_matches('/'));
    validate_url(&url).ok()?;
    Some(url)
}

fn preferred_pkg_url(feed_url: &str, version: &str, manifest_url: &str) -> String {
    if let Some(canonical) = canonical_pkg_url(version) {
        if url_host(&canonical) == url_host(feed_url) {
            return canonical;
        }
    }
    manifest_url.to_string()
}

struct Feed {
    version: String,
    version_code: u64,
    pkg_url: String,
    sha256: String,
    size: u64,
    release_time: String,
    notes: Vec<String>,
}

fn fetch_feed(url: &str) -> Result<Feed, String> {
    validate_url(url)?;
    // 通过 WinHTTP 直连获取清单，避免启动 powershell.exe 子进程
    let bytes = http_get_https(url.trim(), 2 * 1024 * 1024).map_err(|e| format!("获取更新清单失败：{e}"))?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}').trim();
    let v: Value = serde_json::from_str(text).map_err(|e| format!("更新清单解析失败：{e}"))?;
    let version = v.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let version_code = v.get("version_code").and_then(|x| x.as_u64()).unwrap_or(0);
    let mut pkg_url = v.get("pkg_url").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    if pkg_url.is_empty() {
        if let Some(canonical) = canonical_pkg_url(&version) {
            pkg_url = canonical;
        }
    }
    let sha256 = v.get("sha256").and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
    let size = v.get("size").and_then(|x| x.as_u64()).unwrap_or(0);
    let release_time = v.get("release_time").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let notes: Vec<String> = match v.get("notes") {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()).collect(),
        Some(Value::String(s)) => s.lines().map(|l| l.trim().trim_start_matches(['-', '*', '·']).trim().to_string()).filter(|l| !l.is_empty()).collect(),
        _ => Vec::new(),
    };
    if version.is_empty() || version_code == 0 || pkg_url.is_empty() {
        return Err("更新清单缺少 version / version_code / pkg_url 字段".into());
    }
    validate_url(&pkg_url)?;
    if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("更新清单中的 sha256 无效".into());
    }
    if size == 0 || size > 256 * 1024 * 1024 {
        return Err("更新清单中的文件大小无效".into());
    }
    // 安装包必须与更新清单同域，避免清单指向任意外部地址
    if url_host(&pkg_url) != url_host(url) {
        return Err("更新包地址与更新清单不在同一域名，已拒绝安装".into());
    }
    Ok(Feed { version, version_code, pkg_url, sha256, size, release_time, notes })
}

pub fn check(_state: &AppState, url_override: Option<String>) -> Result<Value, String> {
    let url = url_override
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(crate::endpoints::update_feed_url);
    let feed = fetch_feed(&url)?;
    let has_update = feed.version_code > APP_VERSION_CODE;
    Ok(json!({
        "currentVersion": env!("CARGO_PKG_VERSION"),
        "currentVersionCode": APP_VERSION_CODE,
        "latest": {
            "version": feed.version,
            "versionCode": feed.version_code,
            "pkgUrl": preferred_pkg_url(&url, &feed.version, &feed.pkg_url),
            "sha256": feed.sha256,
            "size": feed.size,
            "releaseTime": feed.release_time,
            "notes": feed.notes,
        },
        "hasUpdate": has_update,
    }))
}

/// 安装更新：不信任渲染层传入的地址/哈希/大小，全部由后端重新读取清单并校验
pub fn install(_state: &AppState) -> Result<Value, String> {
    let feed_url = crate::endpoints::update_feed_url();
    validate_url(&feed_url)?;
    let feed = fetch_feed(&feed_url)?;
    if feed.version_code <= APP_VERSION_CODE {
        return Err("当前已是最新版本，无需安装更新".into());
    }
    // 优先使用统一的规范下载地址，失败时再回退到清单中的地址，避免旧清单链接差异导致 404
    let mut candidates: Vec<String> = Vec::new();
    let preferred = preferred_pkg_url(&feed_url, &feed.version, &feed.pkg_url);
    if validate_url(&preferred).is_ok() && url_host(&preferred) == url_host(&feed_url) {
        candidates.push(preferred);
    }
    if !candidates.iter().any(|u| u == &feed.pkg_url) {
        candidates.push(feed.pkg_url.clone());
    }
    let mut downloaded: Option<Vec<u8>> = None;
    let mut last_err = String::new();
    for candidate in &candidates {
        match http_get_https(candidate, 256 * 1024 * 1024) {
            Ok(bytes) => {
                downloaded = Some(bytes);
                break;
            }
            Err(e) => last_err = e,
        }
    }
    let bytes = downloaded.ok_or_else(|| format!("下载更新包失败：{last_err}"))?;
    if bytes.len() as u64 != feed.size {
        return Err(format!("更新包大小不匹配（期望 {} 字节，实际 {} 字节）", feed.size, bytes.len()));
    }
    let hash = sha256_hex(&bytes).map_err(|e| format!("校验更新包失败：{e}"))?;
    if hash != feed.sha256 {
        return Err("更新包 SHA-256 校验失败，已中止更新".into());
    }

    let dir = app_data_dir().join("updates");
    std::fs::create_dir_all(&dir).map_err(|e| format!("无法创建更新目录：{e}"))?;
    let safe_ver: String = feed.version.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).collect();
    let dest = dir.join(format!("Minima-{}.exe", if safe_ver.is_empty() { "update" } else { &safe_ver }));
    atomic_write(&dest, &bytes).map_err(|e| format!("写入更新包失败：{e}"))?;
    let dest_s = dest.to_string_lossy().to_string();

    let exe = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径：{e}"))?;
    let exe_s = exe.to_string_lossy().to_string();
    let pid = std::process::id();
    let dir_s = dir.to_string_lossy().to_string();
    let ps = build_update_script(pid, &dir_s, &dest_s, &exe_s, &feed.version);
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // 内联 EncodedCommand 执行替换脚本，不落地到可预测/可写目录的 .ps1 文件
    Command::new(powershell_exe())
        .args(ps_encoded_command(&ps))
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("启动更新程序失败：{e}"))?;

    Ok(json!({ "ok": true, "path": dest_s, "version": feed.version, "restart": true }))
}

fn build_update_script(pid: u32, dir: &str, src: &str, dst: &str, version: &str) -> String {
    format!(
        "$ErrorActionPreference='SilentlyContinue'\r\n\
try {{ Wait-Process -Id {pid} -Timeout 30 }} catch {{}}\r\n\
Start-Sleep -Milliseconds 500\r\n\
$failLog = '{dir}\\update_failed.txt'\r\n\
$probe = '{dir}\\update_health.txt'\r\n\
$bak = '{dst}.bak'\r\n\
Remove-Item -LiteralPath $probe -Force\r\n\
if (Test-Path -LiteralPath $bak) {{ Remove-Item -LiteralPath $bak -Force }}\r\n\
if (Test-Path -LiteralPath '{dst}') {{ Copy-Item -LiteralPath '{dst}' -Destination $bak -Force }}\r\n\
$ok = $false\r\n\
for ($i = 0; $i -lt 30; $i++) {{\r\n\
  try {{\r\n\
    Copy-Item -LiteralPath '{src}' -Destination '{dst}' -Force -ErrorAction Stop\r\n\
    $ok = $true\r\n\
    break\r\n\
  }} catch {{ Start-Sleep -Milliseconds 400 }}\r\n\
}}\r\n\
if (-not $ok) {{\r\n\
  Set-Content -LiteralPath $failLog -Value '替换程序文件失败（文件被占用或权限不足），已继续使用旧版本' -Encoding UTF8\r\n\
  if (Test-Path -LiteralPath $bak) {{ Copy-Item -LiteralPath $bak -Destination '{dst}' -Force }}\r\n\
  Start-Process -FilePath '{dst}'\r\n\
  exit\r\n\
}}\r\n\
$probeArg = '--update-health=\"' + $probe + '\"'\r\n\
$p = Start-Process -FilePath '{dst}' -ArgumentList $probeArg -PassThru\r\n\
$healthy = $false\r\n\
for ($i = 0; $i -lt 40; $i++) {{\r\n\
  Start-Sleep -Milliseconds 500\r\n\
  if (Test-Path -LiteralPath $probe) {{ $healthy = $true; break }}\r\n\
  if ($p.HasExited) {{ break }}\r\n\
}}\r\n\
if ($healthy) {{\r\n\
  Remove-Item -LiteralPath $probe -Force\r\n\
  Remove-Item -LiteralPath $bak -Force\r\n\
  Remove-Item -LiteralPath $failLog -Force\r\n\
  Get-ChildItem -LiteralPath '{dir}' -Filter 'Minima-*.exe' | Remove-Item -Force\r\n\
  $verKey = 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Minima'\r\n\
  if (Test-Path $verKey) {{ Set-ItemProperty -Path $verKey -Name DisplayVersion -Value '{ver}' }}\r\n\
}} else {{\r\n\
  if (-not $p.HasExited) {{ try {{ $p.Kill() }} catch {{}} }}\r\n\
  try {{ Stop-Process -Id $p.Id -Force }} catch {{}}\r\n\
  if (Test-Path -LiteralPath $bak) {{ Copy-Item -LiteralPath $bak -Destination '{dst}' -Force }}\r\n\
  Remove-Item -LiteralPath $probe -Force\r\n\
  Set-Content -LiteralPath $failLog -Value '新版本启动健康检查失败，已自动回滚到上一版本' -Encoding UTF8\r\n\
  Start-Process -FilePath '{dst}'\r\n\
}}\r\n",
        pid = pid,
        dir = ps_escape(dir),
        src = ps_escape(src),
        dst = ps_escape(dst),
        ver = ps_escape(version),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_urls_must_be_https() {
        assert!(validate_url("https://update.example.com/app/latest.json").is_ok());
        assert!(validate_url("http://update.example.com/latest.json").is_err());
        assert!(validate_url("file:///C:/latest.json").is_err());
        assert!(validate_url("https://user@evil.example/latest.json").is_err());
        assert!(validate_url("").is_err());
    }

    #[test]
    fn canonical_package_url_is_unified() {
        let feed = crate::endpoints::update_feed_url();
        let version = env!("CARGO_PKG_VERSION");
        let canonical = canonical_pkg_url(version).expect("应生成规范更新包地址");
        assert!(canonical.starts_with("https://"));
        assert_eq!(url_host(&canonical), url_host(&feed));
        assert!(canonical.ends_with(&format!("/Minima_{version}.exe")));
        assert_eq!(preferred_pkg_url(&feed, version, "https://example.invalid/old.exe"), canonical);
        assert!(canonical_pkg_url("../evil").is_none());
    }

    #[test]
    fn update_script_probes_health_and_rolls_back() {
        let body = build_update_script(1234, "C:\\Temp\\Minima\\updates", "C:\\Temp\\new.exe", "C:\\App\\Minima.exe", "0.1.11");
        assert!(body.contains("DisplayVersion"));
        assert!(body.contains("0.1.11"));
        assert!(body.contains("Wait-Process -Id 1234"));
        assert!(body.contains("--update-health="));
        assert!(body.contains("新版本启动健康检查失败，已自动回滚到上一版本"));
        assert!(body.contains("Minima.exe.bak"), "body={body}");
    }

    #[test]
    fn update_script_is_valid_powershell() {
        let body = build_update_script(4321, "C:\\Temp\\Minima\\updates", "C:\\Temp\\updates\\Minima-0.1.11.exe", "C:\\Program Files\\Minima\\Minima.exe", "0.1.11");
        let tmp = std::env::temp_dir().join(format!("minima_update_parse_{}.ps1", std::process::id()));
        // 仅用于 PowerShell 5.1 语法解析校验的文件需要 UTF-8 BOM；实际执行走 EncodedCommand 不受编码影响
        let mut bytes = vec![0xEFu8, 0xBB, 0xBF];
        bytes.extend_from_slice(body.as_bytes());
        std::fs::write(&tmp, &bytes).unwrap();
        let check = format!(
            "$errs=$null; [void][System.Management.Automation.Language.Parser]::ParseFile('{}',[ref]$null,[ref]$errs); if ($errs) {{ $errs | ForEach-Object {{ Write-Output $_.Message }}; exit 1 }}",
            tmp.display()
        );
        let result = crate::util::run_ps(&check);
        let _ = std::fs::remove_file(&tmp);
        assert!(result.is_ok(), "PowerShell 语法检查失败: {result:?}");
    }

    #[test]
    fn sha256_hex_matches_known_vector() {
        let h = sha256_hex(b"abc").unwrap();
        assert_eq!(h, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
