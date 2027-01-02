//! 注册表读写封装。
use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegEnumKeyExW, RegEnumValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_QUERY_VALUE, KEY_READ, KEY_SET_VALUE, REG_BINARY,
    REG_DWORD, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ,
};

use crate::util::{from_wide, wide};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegRoot {
    HKCU,
    HKLM,
    HKCR,
    HKU,
}

impl RegRoot {
    pub fn hkey(self) -> HKEY {
        match self {
            RegRoot::HKCU => HKEY_CURRENT_USER,
            RegRoot::HKLM => HKEY_LOCAL_MACHINE,
            RegRoot::HKCR => HKEY_CLASSES_ROOT,
            RegRoot::HKU => HKEY_USERS,
        }
    }
    pub fn prefix(self) -> &'static str {
        match self {
            RegRoot::HKCU => "HKCU",
            RegRoot::HKLM => "HKLM",
            RegRoot::HKCR => "HKCR",
            RegRoot::HKU => "HKU",
        }
    }
    pub fn parse(s: &str) -> Option<RegRoot> {
        match s {
            "HKCU" => Some(RegRoot::HKCU),
            "HKLM" => Some(RegRoot::HKLM),
            "HKCR" => Some(RegRoot::HKCR),
            "HKU" => Some(RegRoot::HKU),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum RegValue {
    Dword(u32),
    Sz(String),
    ExpandSz(String),
    Binary(Vec<u8>),
    Other(u32, Vec<u8>),
}

impl RegValue {
    pub fn as_u32(&self) -> Option<u32> {
        match self {
            RegValue::Dword(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            RegValue::Sz(s) | RegValue::ExpandSz(s) => Some(s),
            _ => None,
        }
    }
    pub fn type_id(&self) -> u32 {
        match self {
            RegValue::Dword(_) => REG_DWORD,
            RegValue::Sz(_) => REG_SZ,
            RegValue::ExpandSz(_) => REG_EXPAND_SZ,
            RegValue::Binary(_) => REG_BINARY,
            RegValue::Other(t, _) => *t,
        }
    }
}

pub fn target_string(root: RegRoot, subkey: &str, name: &str) -> String {
    if name.is_empty() {
        format!("{}\\{}\\@", root.prefix(), subkey)
    } else {
        format!("{}\\{}\\{}", root.prefix(), subkey, name)
    }
}

pub fn parse_target(target: &str) -> Option<(RegRoot, String, String)> {
    // 目标格式固定为「根\多级子键\值名」，子键本身可以包含反斜杠；
    // 因此先用第一个反斜杠拆出根键，再从右侧拆出最后一个反斜杠后的值名。
    let (root_s, rest) = target.split_once('\\')?;
    let root = RegRoot::parse(root_s)?;
    if rest.is_empty() {
        return None;
    }
    // 值名本身可能包含反斜杠（例如 GPU 偏好 / 全屏优化以完整 exe 路径作为值名）。
    // 先尝试识别以盘符开头的值名（如 C:\Games\a.exe），将其后的所有段都归还给值名；
    // 普通值名仍按最后一个反斜杠拆分。
    let parts: Vec<&str> = rest.split('\\').collect();
    let drive_idx = parts.iter().position(|p| {
        let b = p.as_bytes();
        b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
    });
    let (subkey, name) = if let Some(i) = drive_idx.filter(|i| *i > 0) {
        (parts[..i].join("\\"), parts[i..].join("\\"))
    } else {
        match rest.rsplit_once('\\') {
            Some((sk, nm)) => (sk.to_string(), nm.to_string()),
            None => (rest.to_string(), String::new()),
        }
    };
    if subkey.is_empty() {
        return None;
    }
    let name = if name == "@" { String::new() } else { name };
    Some((root, subkey, name))
}

unsafe fn read_raw(key: HKEY, name: &str) -> Option<RegValue> {
    let name_w = wide(name);
    let mut ty: u32 = 0;
    let mut len: u32 = 0;
    let rc = RegQueryValueExW(key, name_w.as_ptr(), std::ptr::null_mut(), &mut ty, std::ptr::null_mut(), &mut len);
    if rc != ERROR_SUCCESS {
        return None;
    }
    let mut buf = vec![0u8; len.max(1) as usize + 4];
    let mut len2 = buf.len() as u32;
    let rc = RegQueryValueExW(key, name_w.as_ptr(), std::ptr::null_mut(), &mut ty, buf.as_mut_ptr(), &mut len2);
    if rc != ERROR_SUCCESS {
        return None;
    }
    buf.truncate(len2 as usize);
    Some(decode_value(ty, &buf))
}

fn decode_value(ty: u32, buf: &[u8]) -> RegValue {
    match ty {
        REG_DWORD => {
            let mut b = [0u8; 4];
            for (i, v) in buf.iter().take(4).enumerate() {
                b[i] = *v;
            }
            RegValue::Dword(u32::from_le_bytes(b))
        }
        REG_SZ => {
            let u: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            RegValue::Sz(from_wide(&u))
        }
        REG_EXPAND_SZ => {
            let u: Vec<u16> = buf.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            RegValue::ExpandSz(from_wide(&u))
        }
        REG_BINARY => RegValue::Binary(buf.to_vec()),
        other => RegValue::Other(other, buf.to_vec()),
    }
}

fn encode_value(value: &RegValue) -> Vec<u8> {
    match value {
        RegValue::Dword(v) => v.to_le_bytes().to_vec(),
        RegValue::Sz(s) | RegValue::ExpandSz(s) => s.encode_utf16().chain(std::iter::once(0)).flat_map(|u| u.to_le_bytes()).collect(),
        RegValue::Binary(b) => b.clone(),
        RegValue::Other(_, b) => b.clone(),
    }
}

/// 已打开的注册表键：批量读取同一子键下的多个值时可避免反复打开/关闭（服务、显卡枚举等高频路径）
pub struct RegKey(HKEY);

impl RegKey {
    pub fn open(root: RegRoot, subkey: &str) -> Option<RegKey> {
        unsafe {
            let mut key: HKEY = std::ptr::null_mut();
            let rc = RegOpenKeyExW(root.hkey(), wide(subkey).as_ptr(), 0, KEY_QUERY_VALUE, &mut key);
            if rc == ERROR_SUCCESS {
                Some(RegKey(key))
            } else {
                None
            }
        }
    }

    pub fn get(&self, name: &str) -> Option<RegValue> {
        unsafe { read_raw(self.0, name) }
    }

    pub fn get_dword(&self, name: &str) -> Option<u32> {
        self.get(name).and_then(|v| v.as_u32())
    }

    pub fn get_string(&self, name: &str) -> Option<String> {
        self.get(name).and_then(|v| v.as_str().map(|s| s.to_string()))
    }
}

impl Drop for RegKey {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}

pub fn get(root: RegRoot, subkey: &str, name: &str) -> Option<RegValue> {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(root.hkey(), wide(subkey).as_ptr(), 0, KEY_QUERY_VALUE, &mut key);
        if rc != ERROR_SUCCESS {
            return None;
        }
        let v = read_raw(key, name);
        RegCloseKey(key);
        v
    }
}

pub fn get_dword(root: RegRoot, subkey: &str, name: &str) -> Option<u32> {
    get(root, subkey, name).and_then(|v| v.as_u32())
}

pub fn get_string(root: RegRoot, subkey: &str, name: &str) -> Option<String> {
    get(root, subkey, name).and_then(|v| v.as_str().map(|s| s.to_string()))
}

pub fn key_exists(root: RegRoot, subkey: &str) -> bool {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(root.hkey(), wide(subkey).as_ptr(), 0, KEY_QUERY_VALUE, &mut key);
        if rc == ERROR_SUCCESS {
            RegCloseKey(key);
            true
        } else {
            false
        }
    }
}

pub fn set(root: RegRoot, subkey: &str, name: &str, value: &RegValue) -> Result<(), String> {
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let rc = RegCreateKeyExW(
            root.hkey(),
            wide(subkey).as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_QUERY_VALUE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        );
        if rc != ERROR_SUCCESS {
            return Err(format!("无法打开注册表键 {}\\{}（错误 {rc}，可能需要管理员权限）", root.prefix(), subkey));
        }
        let data = encode_value(value);
        let name_w = wide(name);
        let rc = RegSetValueExW(key, name_w.as_ptr(), 0, value.type_id(), data.as_ptr(), data.len() as u32);
        RegCloseKey(key);
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("写入注册表失败：{}\\{}\\{}（错误 {rc}）", root.prefix(), subkey, name))
        }
    }
}

pub fn set_dword(root: RegRoot, subkey: &str, name: &str, value: u32) -> Result<(), String> {
    set(root, subkey, name, &RegValue::Dword(value))
}

pub fn set_string(root: RegRoot, subkey: &str, name: &str, value: &str) -> Result<(), String> {
    set(root, subkey, name, &RegValue::Sz(value.to_string()))
}

pub fn delete_value(root: RegRoot, subkey: &str, name: &str) -> Result<(), String> {
    const ERROR_FILE_NOT_FOUND: u32 = 2;
    const ERROR_PATH_NOT_FOUND: u32 = 3;
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(root.hkey(), wide(subkey).as_ptr(), 0, KEY_SET_VALUE, &mut key);
        if rc != ERROR_SUCCESS {
            // 键本身不存在说明值不存在，视为已删除；其余错误（如拒绝访问）必须如实返回失败
            if rc == ERROR_FILE_NOT_FOUND || rc == ERROR_PATH_NOT_FOUND {
                return Ok(());
            }
            return Err(format!(
                "无法打开注册表键 {}\\{} 删除值 {}（错误 {rc}，可能需要管理员权限）",
                root.prefix(),
                subkey,
                name
            ));
        }
        let rc = RegDeleteValueW(key, wide(name).as_ptr());
        RegCloseKey(key);
        if rc == ERROR_SUCCESS || rc == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(format!("删除注册表值失败：{}\\{}\\{}（错误 {rc}，可能需要管理员权限）", root.prefix(), subkey, name))
        }
    }
}

pub fn enum_values(root: RegRoot, subkey: &str) -> Vec<(String, RegValue)> {
    let mut out = Vec::new();
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(root.hkey(), wide(subkey).as_ptr(), 0, KEY_READ, &mut key);
        if rc != ERROR_SUCCESS {
            return out;
        }
        let mut index = 0u32;
        let mut name_buf = vec![0u16; 1024];
        let mut data = vec![0u8; 4096];
        loop {
            let mut name_len = name_buf.len() as u32;
            let mut ty: u32 = 0;
            // 直接提供数据缓冲区；部分 Windows 版本在 lpData 为 NULL 时不会返回有效数据长度
            let mut data_len = data.len() as u32;
            let mut rc = RegEnumValueW(
                key,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                &mut ty,
                data.as_mut_ptr(),
                &mut data_len,
            );
            if rc == ERROR_NO_MORE_ITEMS {
                break;
            }
            if rc == ERROR_MORE_DATA {
                data.resize(data_len as usize + 4, 0);
                let mut data_len2 = data.len() as u32;
                name_len = name_buf.len() as u32;
                rc = RegEnumValueW(
                    key,
                    index,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null_mut(),
                    &mut ty,
                    data.as_mut_ptr(),
                    &mut data_len2,
                );
                data_len = data_len2;
            }
            if rc == ERROR_SUCCESS {
                let name = from_wide(&name_buf[..name_len as usize]);
                let val = decode_value(ty, &data[..(data_len as usize).min(data.len())]);
                out.push((name, val));
            }
            index += 1;
            if index > 4096 {
                break;
            }
        }
        RegCloseKey(key);
    }
    out
}

pub fn enum_subkeys(root: RegRoot, subkey: &str) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut key: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(root.hkey(), wide(subkey).as_ptr(), 0, KEY_READ, &mut key);
        if rc != ERROR_SUCCESS {
            return out;
        }
        let mut index = 0u32;
        let mut name_buf = vec![0u16; 512];
        loop {
            let mut name_len = name_buf.len() as u32;
            let rc = RegEnumKeyExW(
                key,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if rc == ERROR_NO_MORE_ITEMS {
                break;
            }
            if rc == ERROR_SUCCESS {
                out.push(from_wide(&name_buf[..name_len as usize]));
            }
            index += 1;
            if index > 8192 {
                break;
            }
        }
        RegCloseKey(key);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_roundtrip_deep_subkey() {
        let t = target_string(RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications", "ToastEnabled");
        assert_eq!(parse_target(&t), Some((RegRoot::HKCU, "Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications".into(), "ToastEnabled".into())));
    }

    #[test]
    fn target_roundtrip_default_value() {
        let t = target_string(RegRoot::HKLM, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection", "");
        assert_eq!(t, "HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection\\@");
        assert_eq!(parse_target(&t), Some((RegRoot::HKLM, "SOFTWARE\\Policies\\Microsoft\\Windows\\DataCollection".into(), String::new())));
    }

    #[test]
    fn target_roundtrip_exe_value_name() {
        let t = target_string(RegRoot::HKCU, "Software\\Microsoft\\DirectX\\UserGpuPreferences", "C:\\Games\\a.exe");
        assert_eq!(parse_target(&t), Some((RegRoot::HKCU, "Software\\Microsoft\\DirectX\\UserGpuPreferences".into(), "C:\\Games\\a.exe".into())));
    }

    #[test]
    fn target_rejects_invalid_root() {
        assert!(parse_target("HKXX\\Software\\Value").is_none());
        assert!(parse_target("HKCU\\").is_none());
    }

    #[test]
    fn enum_values_reads_hkcu_run() {
        let key = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
        set_string(RegRoot::HKCU, key, "MinimaEnumTest", "notepad.exe").unwrap();
        let names: Vec<String> = enum_values(RegRoot::HKCU, key).into_iter().map(|(n, _)| n).collect();
        let _ = delete_value(RegRoot::HKCU, key, "MinimaEnumTest");
        assert!(names.iter().any(|n| n == "MinimaEnumTest"), "names={names:?}");
    }

    #[test]
    fn delete_missing_value_is_ok() {
        let key = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
        assert!(delete_value(RegRoot::HKCU, key, "MinimaNotExistsValue").is_ok());
        assert!(delete_value(RegRoot::HKCU, "Software\\MinimaNotExistsKey", "x").is_ok());
        // 拒绝访问必须返回错误，而不是伪装成功
        assert!(delete_value(RegRoot::HKLM, "SECURITY", "x").is_err());
    }
}
