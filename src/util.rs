//! 路径、注册表、HTTP、提权等公共工具。
use std::ffi::{c_void, OsStr};
use std::os::windows::process::CommandExt;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts, INTERNET_DEFAULT_HTTPS_PORT,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows_sys::Win32::Security::Cryptography::{
    BCryptCloseAlgorithmProvider, BCryptHash, BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE, BCRYPT_SHA256_ALGORITHM,
};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn now_secs() -> u64 {
    now_ms() / 1000
}

pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) {
    let _ = std::fs::create_dir_all(dst);
    let Ok(entries) = std::fs::read_dir(src) else { return };
    for entry in entries.flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir_all(&from, &to);
        } else if !to.exists() {
            let _ = std::fs::copy(&from, &to);
        }
    }
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("Minima");
    let legacy = base.join("NexusControl");
    if !dir.exists() && legacy.exists() {
        // 从旧版 NEXUS 数据目录迁移配置、规则与备份库
        copy_dir_all(&legacy, &dir);
    }
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub fn app_dir(name: &str) -> PathBuf {
    let dir = app_data_dir().join(name);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn env_path(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).unwrap_or_default())
}

fn base64_utf16(script: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// 统一使用 System32 下的绝对路径调用系统程序，避免当前目录/应用目录劫持（CWE-426）
pub fn powershell_exe() -> PathBuf {
    system32_exe("WindowsPowerShell\\v1.0\\powershell.exe")
}

pub fn system32_exe(name: &str) -> PathBuf {
    let root = env_path("SystemRoot");
    if !root.as_os_str().is_empty() {
        let p = root.join("System32").join(name);
        if p.is_file() {
            return p;
        }
    }
    PathBuf::from(name)
}

/// 以 UTF-16LE Base64 编码脚本，供 powershell -EncodedCommand 内联执行，不落地可写脚本文件
pub fn ps_encoded_command(script: &str) -> Vec<String> {
    let full = format!(
        "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $OutputEncoding=[System.Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'; {}",
        script
    );
    vec!["-NoLogo".into(), "-NoProfile".into(), "-NonInteractive".into(), "-EncodedCommand".into(), base64_utf16(&full)]
}

/// 运行 PowerShell（隐藏窗口、UTF-8 输出）。仅用于用户触发的低频管理操作，不进入指标热路径。
pub fn run_ps(script: &str) -> Result<String, String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = Command::new(powershell_exe())
        .args(ps_encoded_command(script))
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("无法启动 PowerShell: {e}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let out = String::from_utf8_lossy(&output.stdout).trim().to_string();
        Err(if err.is_empty() { format!("命令执行失败: {out}") } else { err })
    }
}

/// 原子写入文件：先写同目录临时文件再重命名，避免轮询读取到半截 JSON
pub fn atomic_write(path: &Path, data: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or_else(|| "目标路径缺少父目录".to_string())?;
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let tmp = parent.join(format!(".{name}.tmp-{}-{}", std::process::id(), now_ms()));
    std::fs::write(&tmp, data).map_err(|e| format!("写入临时文件失败: {e}"))?;
    match std::fs::rename(&tmp, path) {
        Ok(_) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(format!("替换目标文件失败: {e}"))
        }
    }
}

struct InternetHandle(*mut c_void);
impl Drop for InternetHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// 解析 HTTPS URL 为 (主机, 端口, 路径)
fn parse_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url.strip_prefix("https://").ok_or_else(|| "仅支持 https:// 地址".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') || authority.contains('?') || authority.contains('#') {
        return Err("更新地址格式无效".into());
    }
    let (host, port) = if let Some((h, p)) = authority.rsplit_once(':') {
        if h.contains(':') {
            return Err("不支持 IPv6 直连更新地址".into());
        }
        let port: u16 = p.parse().map_err(|_| "更新地址端口无效".to_string())?;
        (h.to_string(), port)
    } else {
        (authority.to_string(), INTERNET_DEFAULT_HTTPS_PORT)
    };
    if host.is_empty() || host.chars().any(|c| c.is_whitespace()) {
        return Err("更新地址主机无效".into());
    }
    Ok((host, port, path.to_string()))
}

/// 通过 WinHTTP 直接发起 HTTPS GET，避免拉起 PowerShell 子进程
pub fn http_get_https(url: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let (host, port, path) = parse_https_url(url.trim())?;
    let host_w = wide(&host);
    let path_w = wide(&path);
    let ua_w = wide("Minima/1.0");
    let verb_w = wide("GET");
    unsafe {
        let session = InternetHandle(WinHttpOpen(ua_w.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, std::ptr::null(), std::ptr::null(), 0));
        if session.0.is_null() {
            return Err(format!("初始化 WinHTTP 失败: {}", std::io::Error::last_os_error()));
        }
        WinHttpSetTimeouts(session.0, 15000, 15000, 30000, 30000);
        let conn = InternetHandle(WinHttpConnect(session.0, host_w.as_ptr(), port, 0));
        if conn.0.is_null() {
            return Err(format!("连接更新服务器失败: {}", std::io::Error::last_os_error()));
        }
        let req = InternetHandle(WinHttpOpenRequest(
            conn.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if req.0.is_null() {
            return Err(format!("创建 HTTP 请求失败: {}", std::io::Error::last_os_error()));
        }
        if WinHttpSendRequest(req.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) == 0 {
            return Err(format!("发送 HTTP 请求失败: {}", std::io::Error::last_os_error()));
        }
        if WinHttpReceiveResponse(req.0, std::ptr::null_mut()) == 0 {
            return Err(format!("读取 HTTP 响应失败: {}", std::io::Error::last_os_error()));
        }
        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status as *mut u32 as *mut c_void,
            &mut status_len,
            std::ptr::null_mut(),
        );
        if status != 200 {
            return Err(format!("服务器返回 HTTP {status}"));
        }
        let mut out: Vec<u8> = Vec::new();
        let mut buf = [0u8; 16384];
        loop {
            let mut read: u32 = 0;
            if WinHttpReadData(req.0, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read) == 0 {
                return Err(format!("读取响应数据失败: {}", std::io::Error::last_os_error()));
            }
            if read == 0 {
                break;
            }
            if out.len().saturating_add(read as usize) > max_bytes {
                return Err("响应数据超过大小限制".into());
            }
            out.extend_from_slice(&buf[..read as usize]);
        }
        Ok(out)
    }
}

/// 使用 Windows CNG（BCrypt）计算 SHA-256 十六进制摘要
pub fn sha256_hex(data: &[u8]) -> Result<String, String> {
    unsafe {
        let mut alg: BCRYPT_ALG_HANDLE = std::ptr::null_mut();
        let status = BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, std::ptr::null(), 0);
        if status < 0 {
            return Err(format!("无法初始化 SHA-256（0x{:08X}）", status as u32));
        }
        let mut digest = [0u8; 32];
        let status = BCryptHash(alg, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, digest.as_mut_ptr(), digest.len() as u32);
        BCryptCloseAlgorithmProvider(alg, 0);
        if status < 0 {
            return Err(format!("计算 SHA-256 失败（0x{:08X}）", status as u32));
        }
        Ok(digest.iter().map(|b| format!("{b:02x}")).collect())
    }
}

pub fn open_target(target: &str) -> Result<(), String> {
    let verb = wide("open");
    let file = wide(target);
    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut::<std::ffi::c_void>() as HWND,
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if rc as isize > 32 {
        Ok(())
    } else {
        Err(format!("无法打开 {target}"))
    }
}

pub fn sanitize_dns(server: &str) -> Option<String> {
    let parts: Vec<&str> = server.trim().split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    for p in &parts {
        if p.is_empty() || p.len() > 3 || !p.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        p.parse::<u16>().ok().filter(|v| *v <= 255)?;
    }
    Some(parts.join("."))
}

pub fn sanitize_dns6(server: &str) -> Option<String> {
    let trimmed = server.trim();
    let addr_part = trimmed.split('%').next().unwrap_or("").trim();
    let addr: std::net::Ipv6Addr = addr_part.parse().ok()?;
    Some(addr.to_string())
}

pub fn exe_name(path: &str) -> String {
    // 热路径（进程对账、前台检测）避免构造 PathBuf：直接取最后一个分隔符之后并转小写
    let base = match path.rfind(|c| c == '\\' || c == '/') {
        Some(i) => &path[i + 1..],
        None => path,
    };
    base.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_dns_v4() {
        assert_eq!(sanitize_dns(" 223.5.5.5 ").as_deref(), Some("223.5.5.5"));
        assert!(sanitize_dns("256.1.1.1").is_none());
        assert!(sanitize_dns("1.2.3").is_none());
        assert!(sanitize_dns("1.2.3.4;calc").is_none());
    }

    #[test]
    fn sanitize_dns_v6() {
        assert_eq!(sanitize_dns6("2400:3200::1").as_deref(), Some("2400:3200::1"));
        assert_eq!(sanitize_dns6("fe80::1%12").as_deref(), Some("fe80::1"));
        assert!(sanitize_dns6("not-an-ip").is_none());
    }

    #[test]
    #[ignore]
    fn live_https_get_fetches_feed() {
        let bytes = http_get_https(&crate::endpoints::update_feed_url(), 2 * 1024 * 1024).expect("https get");
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("version"));
        println!("{text}");
    }

    #[test]
    fn exe_name_is_lowercase_basename() {
        assert_eq!(exe_name("C:\\Games\\Demo.EXE"), "demo.exe");
        assert_eq!(exe_name("game.exe"), "game.exe");
    }
}
