//! 网卡、DNS 预设与 TCP 栈调优。
use std::ffi::CStr;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use windows_sys::Win32::NetworkManagement::IpHelper::{GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH};
use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;
use windows_sys::Win32::Networking::WinSock::{SOCKADDR, SOCKADDR_IN, SOCKADDR_IN6, SOCKET_ADDRESS, AF_INET, AF_INET6, AF_UNSPEC};

use crate::core::{restore_reg_target, set_dword_backup};
use crate::state::AppState;
use crate::util::{from_wide, is_admin, sanitize_dns, sanitize_dns6};
use crate::winreg::{self, RegRoot};

const TCPIP_INTERFACES: &str = "SYSTEM\\CurrentControlSet\\Services\\Tcpip\\Parameters\\Interfaces";
const TCPIP6_INTERFACES: &str = "SYSTEM\\CurrentControlSet\\Services\\Tcpip6\\Parameters\\Interfaces";
const MULTIMEDIA_KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Multimedia\\SystemProfile";

pub fn presets() -> Vec<Value> {
    vec![
        json!({ "id": "dhcp", "name": "自动获取 (DHCP)", "servers": [], "serversV6": [], "region": "auto", "desc": "由路由器或运营商自动分配 IPv4 / IPv6 DNS，最省心。" }),
        json!({ "id": "ali", "name": "阿里公共 DNS", "servers": ["223.5.5.5", "223.6.6.6"], "serversV6": ["2400:3200::1", "2400:3200:baba::1"], "region": "cn", "desc": "国内节点丰富，支持 IPv6，解析延迟低、稳定性好。" }),
        json!({ "id": "dnspod", "name": "腾讯 DNSPod", "servers": ["119.29.29.29", "182.254.116.116"], "serversV6": ["2402:4e00::", "2402:4e00:1::2"], "region": "cn", "desc": "国内解析速度快，支持 IPv6，具备恶意域名拦截能力。" }),
        json!({ "id": "baidu", "name": "百度公共 DNS", "servers": ["180.76.76.76"], "serversV6": ["2400:da00::6666"], "region": "cn", "desc": "百度智能云提供，支持 IPv4 / IPv6 双栈解析。" }),
        json!({ "id": "dns114", "name": "114 DNS", "servers": ["114.114.114.114", "114.114.115.115"], "serversV6": [], "region": "cn", "desc": "老牌国内公共 DNS，覆盖广，适合作为备用。" }),
        json!({ "id": "bytedance", "name": "字节跳动公共 DNS", "servers": ["180.184.1.1", "180.184.2.2"], "serversV6": [], "region": "cn", "desc": "火山引擎提供的公共递归 DNS，国内延迟较低。" }),
        json!({ "id": "cloudflare", "name": "Cloudflare 1.1.1.1", "servers": ["1.1.1.1", "1.0.0.1"], "serversV6": ["2606:4700:4700::1111", "2606:4700:4700::1001"], "region": "global", "desc": "全球任播，注重隐私，支持 IPv6；国内访问延迟可能波动。" }),
        json!({ "id": "google", "name": "Google Public DNS", "servers": ["8.8.8.8", "8.8.4.4"], "serversV6": ["2001:4860:4860::8888", "2001:4860:4860::8844"], "region": "global", "desc": "老牌公共 DNS，支持 IPv6；国内直连可能较慢。" }),
        json!({ "id": "quad9", "name": "Quad9", "servers": ["9.9.9.9", "149.112.112.112"], "serversV6": ["2620:fe::fe", "2620:fe::9"], "region": "global", "desc": "内置威胁情报拦截，支持 IPv6，海外访问更合适。" }),
        json!({ "id": "opendns", "name": "OpenDNS", "servers": ["208.67.222.222", "208.67.220.220"], "serversV6": ["2620:119:35::35", "2620:119:53::53"], "region": "global", "desc": "Cisco 运营的公共 DNS，支持 IPv6 与家长控制。" }),
        json!({ "id": "adguard", "name": "AdGuard DNS", "servers": ["94.140.14.14", "94.140.15.15"], "serversV6": ["2a10:50c0::ad1:ff", "2a10:50c0::ad2:ff"], "region": "global", "desc": "自带广告与追踪拦截的公共 DNS，支持 IPv6。" }),
    ]
}

fn sockaddr_to_ip(addr: &SOCKET_ADDRESS) -> Option<IpAddr> {
    if addr.lpSockaddr.is_null() || addr.iSockaddrLength < 2 {
        return None;
    }
    unsafe {
        let sa = &*(addr.lpSockaddr as *const SOCKADDR);
        if sa.sa_family == AF_INET && addr.iSockaddrLength as usize >= std::mem::size_of::<SOCKADDR_IN>() {
            let sin = &*(addr.lpSockaddr as *const SOCKADDR_IN);
            let b = sin.sin_addr.S_un.S_addr.to_ne_bytes();
            Some(IpAddr::V4(Ipv4Addr::new(b[0], b[1], b[2], b[3])))
        } else if sa.sa_family == AF_INET6 && addr.iSockaddrLength as usize >= std::mem::size_of::<SOCKADDR_IN6>() {
            let sin6 = &*(addr.lpSockaddr as *const SOCKADDR_IN6);
            let b = sin6.sin6_addr.u.Byte;
            Some(IpAddr::V6(Ipv6Addr::from(b)))
        } else {
            None
        }
    }
}

#[derive(Clone)]
struct AdapterEntry {
    alias: String,
    index: u32,
    guid: String,
    status: String,
    link_speed: String,
    ip: String,
    ip6: String,
    dns: Vec<String>,
    dns6: Vec<String>,
    gateway_v4: Option<[u8; 4]>,
    metric: u32,
    up: bool,
}

fn format_link_speed(bps: u64) -> String {
    if bps == 0 {
        String::new()
    } else if bps >= 1_000_000_000 {
        format!("{:.0} Gbps", bps as f64 / 1_000_000_000.0)
    } else if bps >= 1_000_000 {
        format!("{:.0} Mbps", bps as f64 / 1_000_000.0)
    } else {
        format!("{:.0} Kbps", bps as f64 / 1_000.0)
    }
}

/// 通过 IP Helper API 直接枚举网卡（避免每次冷启动 PowerShell 加载 NetTCPIP 模块）
fn collect_adapters() -> Vec<AdapterEntry> {
    let mut out = Vec::new();
    unsafe {
        let mut size: u32 = 16 * 1024;
        let mut buf: Vec<u64> = Vec::new();
        let mut ok = false;
        for _ in 0..6 {
            buf = vec![0u64; (size as usize + 7) / 8];
            let rc = GetAdaptersAddresses(
                AF_UNSPEC as u32,
                windows_sys::Win32::NetworkManagement::IpHelper::GAA_FLAG_INCLUDE_GATEWAYS,
                std::ptr::null(),
                buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH,
                &mut size,
            );
            if rc == 0 {
                ok = true;
                break;
            }
            if rc != 111 {
                break;
            }
        }
        if !ok {
            return out;
        }
        let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !cur.is_null() {
            let ad = &*cur;
            cur = ad.Next;
            // 过滤回环（24）与隧道（131）等虚拟接口
            if ad.IfType == 24 || ad.IfType == 131 {
                continue;
            }
            let alias = if ad.FriendlyName.is_null() {
                String::new()
            } else {
                let mut len = 0usize;
                while *ad.FriendlyName.add(len) != 0 {
                    len += 1;
                }
                from_wide(std::slice::from_raw_parts(ad.FriendlyName, len))
            };
            let raw_name = if ad.AdapterName.is_null() {
                String::new()
            } else {
                CStr::from_ptr(ad.AdapterName as *const i8).to_string_lossy().to_string()
            };
            let guid = if let (Some(a), Some(b)) = (raw_name.find('{'), raw_name.rfind('}')) {
                raw_name[a..=b].to_string()
            } else if raw_name.len() == 36 {
                format!("{{{raw_name}}}")
            } else {
                raw_name
            };
            let mut ip = String::new();
            let mut ip6 = String::new();
            let mut u = ad.FirstUnicastAddress;
            while !u.is_null() {
                let ua = &*u;
                if let Some(addr) = sockaddr_to_ip(&ua.Address) {
                    match addr {
                        IpAddr::V4(v4) if ip.is_empty() && !v4.is_link_local() => ip = v4.to_string(),
                        IpAddr::V6(v6) if ip6.is_empty() && !v6.is_unicast_link_local() && !v6.is_loopback() => ip6 = v6.to_string(),
                        _ => {}
                    }
                }
                u = ua.Next;
            }
            let mut dns = Vec::new();
            let mut dns6 = Vec::new();
            let mut d = ad.FirstDnsServerAddress;
            while !d.is_null() {
                let da = &*d;
                if let Some(addr) = sockaddr_to_ip(&da.Address) {
                    match addr {
                        IpAddr::V4(v4) => dns.push(v4.to_string()),
                        IpAddr::V6(v6) => dns6.push(v6.to_string()),
                    }
                }
                d = da.Next;
            }
            let mut gateway_v4 = None;
            let mut g = ad.FirstGatewayAddress;
            while !g.is_null() {
                let ga = &*g;
                if let Some(IpAddr::V4(v4)) = sockaddr_to_ip(&ga.Address) {
                    gateway_v4 = Some(v4.octets());
                    break;
                }
                g = ga.Next;
            }
            out.push(AdapterEntry {
                alias,
                index: ad.Anonymous1.Anonymous.IfIndex,
                guid,
                status: if ad.OperStatus == 1 { "Up".into() } else { "Disconnected".into() },
                link_speed: format_link_speed(ad.ReceiveLinkSpeed),
                ip,
                ip6,
                dns,
                dns6,
                gateway_v4,
                metric: ad.Ipv4Metric,
                up: ad.OperStatus == 1,
            });
        }
    }
    out
}

fn pick_active_adapter(list: &[AdapterEntry]) -> Option<&AdapterEntry> {
    let mut ups: Vec<&AdapterEntry> = list.iter().filter(|a| a.up).collect();
    ups.sort_by_key(|a| (if a.gateway_v4.is_some() { 0u8 } else { 1u8 }, a.metric, a.index));
    ups.iter().copied().find(|a| a.gateway_v4.is_some()).or_else(|| ups.iter().copied().find(|a| !a.ip.is_empty())).or_else(|| ups.first().copied())
}

pub fn default_gateway_v4() -> Option<[u8; 4]> {
    let list = collect_adapters();
    pick_active_adapter(&list).and_then(|a| a.gateway_v4)
}

/// 将备份中保存的网卡 GUID（或旧记录的索引）解析为当前接口索引
pub fn resolve_interface_index(target: &str) -> Option<u32> {
    let t = target.trim();
    if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
        return t.parse::<u32>().ok().filter(|v| *v > 0);
    }
    let g = crate::game::guid_from_str(t.trim_matches(|c| c == '{' || c == '}'))?;
    unsafe {
        let mut luid: NET_LUID_LH = std::mem::zeroed();
        if windows_sys::Win32::NetworkManagement::IpHelper::ConvertInterfaceGuidToLuid(&g, &mut luid) != 0 {
            return None;
        }
        let mut idx: u32 = 0;
        if windows_sys::Win32::NetworkManagement::IpHelper::ConvertInterfaceLuidToIndex(&luid, &mut idx) != 0 || idx == 0 {
            return None;
        }
        Some(idx)
    }
}

fn active_adapter() -> Value {
    let list = collect_adapters();
    let Some(ad) = pick_active_adapter(&list) else {
        return json!({ "ok": false });
    };
    json!({
        "ok": true,
        "alias": ad.alias,
        "index": ad.index,
        "guid": ad.guid,
        "status": ad.status,
        "linkSpeed": ad.link_speed,
        "ip": ad.ip,
        "ip6": ad.ip6,
        "dns": ad.dns,
        "dns6": ad.dns6,
    })
}

fn string_array(v: &Value, key: &str) -> Vec<String> {
    match v.get(key) {
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect(),
        Some(Value::String(s)) if !s.is_empty() => vec![s.clone()],
        _ => vec![],
    }
}

fn reg_interface_state(base: &str, guid: &str, fallback_dns: &[String]) -> (Vec<String>, bool) {
    if guid.is_empty() {
        return (fallback_dns.to_vec(), fallback_dns.is_empty());
    }
    let key = format!("{}\\{}", base, guid);
    let name_server = winreg::get_string(RegRoot::HKLM, &key, "NameServer").unwrap_or_default();
    if !name_server.trim().is_empty() {
        let servers: Vec<String> = name_server.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        (servers, false)
    } else {
        let dhcp = winreg::get_string(RegRoot::HKLM, &key, "DhcpNameServer").unwrap_or_default();
        let servers: Vec<String> = dhcp.split(&[',', ' '][..]).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
        (if servers.is_empty() { fallback_dns.to_vec() } else { servers }, true)
    }
}

fn interface_state(guid: &str, fallback_dns: &[String]) -> (Vec<String>, bool) {
    reg_interface_state(TCPIP_INTERFACES, guid, fallback_dns)
}

fn interface_state_v6(guid: &str, fallback_dns: &[String]) -> (Vec<String>, bool) {
    reg_interface_state(TCPIP6_INTERFACES, guid, fallback_dns)
}

fn tweaks_state(guid: &str) -> Vec<Value> {
    let nagle_active = if guid.is_empty() {
        false
    } else {
        let key = format!("{}\\{}", TCPIP_INTERFACES, guid);
        winreg::get_dword(RegRoot::HKLM, &key, "TcpAckFrequency") == Some(1)
            && winreg::get_dword(RegRoot::HKLM, &key, "TCPNoDelay") == Some(1)
            && winreg::get_dword(RegRoot::HKLM, &key, "TcpDelAckTicks") == Some(0)
    };
    let throttle_off = winreg::get_dword(RegRoot::HKLM, MULTIMEDIA_KEY, "NetworkThrottlingIndex") == Some(0xFFFF_FFFF)
        && winreg::get_dword(RegRoot::HKLM, MULTIMEDIA_KEY, "SystemResponsiveness") == Some(10);
    vec![
        json!({
            "id": "nagle",
            "name": "禁用 Nagle 算法",
            "desc": "对当前活动网卡关闭 Nagle 聚合与延迟确认，降低竞技游戏的小包延迟；可能略微增加带宽占用。",
            "risk": "caution",
            "needsAdmin": true,
            "active": nagle_active,
            "note": "仅作用于当前活动网卡；更换网卡后需重新设置。",
        }),
        json!({
            "id": "network_throttling",
            "name": "关闭网络节流 · 优化多媒体调度",
            "desc": "将 NetworkThrottlingIndex 设为 0xFFFFFFFF，并把 SystemResponsiveness 调整为 10，优先保障游戏与影音数据包。",
            "risk": "caution",
            "needsAdmin": true,
            "active": throttle_off,
            "note": "重启或重新登录后完全生效。",
        }),
    ]
}

pub fn info(_state: &AppState) -> Value {
    let ad = active_adapter();
    let ok = ad.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    if !ok {
        return json!({
            "ok": false,
            "alias": "未检测到活动网卡",
            "index": 0,
            "guid": "",
            "status": "Disconnected",
            "linkSpeed": "",
            "ip": "",
            "ip6": "",
            "dns": [],
            "dns6": [],
            "dhcp": true,
            "dhcp6": true,
            "presets": presets(),
            "tweaks": tweaks_state(""),
            "isAdmin": is_admin(),
            "error": "未检测到已连接的网络适配器",
        });
    }
    let guid = ad.get("guid").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let fallback4 = string_array(&ad, "dns");
    let fallback6 = string_array(&ad, "dns6");
    let (dns, dhcp) = interface_state(&guid, &fallback4);
    let (dns6, dhcp6) = interface_state_v6(&guid, &fallback6);
    json!({
        "ok": true,
        "alias": ad.get("alias").and_then(|v| v.as_str()).unwrap_or("以太网"),
        "index": ad.get("index").and_then(|v| v.as_u64()).unwrap_or(0),
        "guid": guid,
        "status": ad.get("status").and_then(|v| v.as_str()).unwrap_or("Up"),
        "linkSpeed": ad.get("linkSpeed").and_then(|v| v.as_str()).unwrap_or(""),
        "ip": ad.get("ip").and_then(|v| v.as_str()).unwrap_or(""),
        "ip6": ad.get("ip6").and_then(|v| v.as_str()).unwrap_or(""),
        "dns": dns,
        "dns6": dns6,
        "dhcp": dhcp,
        "dhcp6": dhcp6,
        "presets": presets(),
        "tweaks": tweaks_state(&guid),
        "isAdmin": is_admin(),
    })
}

fn run_netsh(args: &[&str]) -> Result<(), String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = Command::new(crate::util::system32_exe("netsh.exe"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("无法调用 netsh: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        Err(format!("设置 DNS 失败：{}", text.trim()))
    }
}

fn apply_family(index: &str, family: &str, servers: Option<&[String]>) -> Result<(), String> {
    match servers {
        None => run_netsh(&["interface", family, "set", "dnsservers", &format!("name={index}"), "source=dhcp"]),
        Some(list) => {
            if list.is_empty() {
                return Err("DNS 服务器列表为空".into());
            }
            run_netsh(&["interface", family, "set", "dnsservers", &format!("name={index}"), "source=static", &format!("address={}", list[0]), "register=primary"])?;
            for (i, s) in list.iter().enumerate().skip(1) {
                let _ = run_netsh(&["interface", family, "add", "dnsservers", &format!("name={index}"), &format!("address={s}"), &format!("index={}", i + 1)]);
            }
            Ok(())
        }
    }
}

fn apply_dns_selective(index: &str, v4: Option<&[String]>, touch4: bool, v6: Option<&[String]>, touch6: bool) -> Result<(), String> {
    if index.is_empty() || !index.chars().all(|c| c.is_ascii_digit()) {
        return Err("无效的网卡索引".into());
    }
    if !is_admin() {
        return Err("修改 DNS 需要管理员权限".into());
    }
    let mut valid4 = Vec::new();
    if touch4 {
        if let Some(list) = v4 {
            if list.is_empty() {
                return Err("IPv4 DNS 服务器列表为空".into());
            }
            for s in list {
                valid4.push(sanitize_dns(s).ok_or_else(|| "DNS 地址格式无效，请输入形如 223.5.5.5 的 IPv4 地址".to_string())?);
            }
        }
    }
    let mut valid6 = Vec::new();
    if touch6 {
        if let Some(list) = v6 {
            for s in list {
                valid6.push(sanitize_dns6(s).ok_or_else(|| "IPv6 DNS 地址格式无效，例如 2400:3200::1".to_string())?);
            }
        }
    }
    if touch4 {
        apply_family(index, "ipv4", if v4.is_some() { Some(&valid4) } else { None })?;
    }
    if touch6 {
        // IPv6 失败不应阻断 IPv4（部分系统禁用了 IPv6 协议栈）
        let _ = apply_family(index, "ipv6", if valid6.is_empty() { None } else { Some(&valid6) });
    }
    Ok(())
}

/// 同时应用 IPv4 / IPv6 DNS：None 表示恢复 DHCP 自动获取（用于还原备份）。
pub fn apply_dns_full(index: &str, v4: Option<&[String]>, v6: Option<&[String]>) -> Result<(), String> {
    apply_dns_selective(index, v4, true, v6, true)
}

/// 还原 DNS 备份：优先按网卡 GUID 定位当前接口索引，兼容旧记录中的数字索引。
pub fn apply_dns_for_target(target: &str, v4: Option<&[String]>, v6: Option<&[String]>) -> Result<(), String> {
    let idx = resolve_interface_index(target).ok_or_else(|| format!("原网卡已不存在（{target}），无法自动还原 DNS，请手动设置"))?;
    apply_dns_full(&idx.to_string(), v4, v6)
}

pub fn set_dns(state: &AppState, preset_id: &str, custom4: Option<Vec<String>>, custom6: Option<Vec<String>>) -> Result<Value, String> {
    let ad = active_adapter();
    if !ad.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Err("未检测到活动网卡，无法设置 DNS".into());
    }
    let index = ad.get("index").and_then(|v| v.as_u64()).unwrap_or(0).to_string();
    let guid = ad.get("guid").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let fallback4 = string_array(&ad, "dns");
    let fallback6 = string_array(&ad, "dns6");
    let (before4, before_dhcp) = interface_state(&guid, &fallback4);
    let (before6, before_dhcp6) = interface_state_v6(&guid, &fallback6);

    // touch4 / touch6 表示本次是否修改对应协议族；未填写的协议族保持原设置不变
    let (after4, after6, touch4, touch6, label): (Option<Vec<String>>, Option<Vec<String>>, bool, bool, String) = if preset_id == "dhcp" {
        (None, None, true, true, "恢复 DNS 自动获取 (DHCP)".into())
    } else if preset_id == "custom" {
        let list4: Vec<String> = custom4
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let list6: Vec<String> = custom6
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if list4.is_empty() && list6.is_empty() {
            return Err("请至少填写一个 IPv4 或 IPv6 DNS 地址".into());
        }
        if list4.len() > 2 || list6.len() > 2 {
            return Err("每种协议最多填写 2 个 DNS 地址".into());
        }
        let valid4: Vec<String> = list4.iter().filter_map(|s| sanitize_dns(s)).collect();
        if valid4.len() != list4.len() {
            return Err("IPv4 DNS 地址格式无效".into());
        }
        let valid6: Vec<String> = list6.iter().filter_map(|s| sanitize_dns6(s)).collect();
        if valid6.len() != list6.len() {
            return Err("IPv6 DNS 地址格式无效".into());
        }
        let mut parts = Vec::new();
        if !valid4.is_empty() {
            parts.push(format!("IPv4 {}", valid4.join(" / ")));
        }
        if !valid6.is_empty() {
            parts.push(format!("IPv6 {}", valid6.join(" / ")));
        }
        let t4 = !valid4.is_empty();
        let t6 = !valid6.is_empty();
        (
            if t4 { Some(valid4) } else { None },
            if t6 { Some(valid6) } else { None },
            t4,
            t6,
            format!("设置自定义 DNS：{}", parts.join(" · ")),
        )
    } else {
        let p = presets();
        let preset = p.iter().find(|p| p.get("id").and_then(|v| v.as_str()) == Some(preset_id)).ok_or_else(|| "未知的 DNS 预设".to_string())?;
        let list4: Vec<String> = preset.get("servers").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        let list6: Vec<String> = preset.get("serversV6").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        let name = preset.get("name").and_then(|v| v.as_str()).unwrap_or(preset_id);
        let t4 = !list4.is_empty();
        let t6 = !list6.is_empty();
        (
            if t4 { Some(list4) } else { None },
            if t6 { Some(list6) } else { None },
            t4,
            t6,
            format!("切换 DNS：{name}"),
        )
    };
    apply_dns_selective(&index, after4.as_deref(), touch4, after6.as_deref(), touch6)?;
    let before = json!({
        "servers": before4,
        "dhcp": before_dhcp,
        "servers_v6": before6,
        "dhcp_v6": before_dhcp6,
    });
    let (after_servers, after_dhcp) = if touch4 {
        (after4.clone().unwrap_or_default(), after4.is_none())
    } else {
        (before4.clone(), before_dhcp)
    };
    let (after_servers6, after_dhcp6) = if touch6 {
        (after6.clone().unwrap_or_default(), after6.is_none())
    } else {
        (before6.clone(), before_dhcp6)
    };
    let after = json!({
        "servers": after_servers,
        "dhcp": after_dhcp,
        "servers_v6": after_servers6,
        "dhcp_v6": after_dhcp6,
    });
    // 备份记录保存网卡 GUID，避免系统重启/重插网卡后接口索引变化导致还原到错误网卡
    let target = if guid.is_empty() { index.as_str() } else { guid.as_str() };
    state.db.add_change("dns", target, &label, &before, &after)?;
    Ok(info(state))
}

// ------------------------- DNS 测速 -------------------------

static QUERY_ID: AtomicU16 = AtomicU16::new(0x1a2b);

fn build_dns_query(id: u16, qtype: u16) -> Vec<u8> {
    let mut q = Vec::with_capacity(32);
    q.extend_from_slice(&id.to_be_bytes());
    q.extend_from_slice(&0x0100u16.to_be_bytes()); // RD
    q.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT
    q.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // AN/NS/AR
    for label in ["www", "baidu", "com"] {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.push(0);
    q.extend_from_slice(&qtype.to_be_bytes());
    q.extend_from_slice(&1u16.to_be_bytes()); // IN
    q
}

const DNS_PROBE_ROUNDS: usize = 4;
const DNS_PROBE_TIMEOUT_MS: u64 = 700;

#[derive(Clone, Debug, Default)]
struct ServerProbe {
    samples: Vec<f64>,
    attempts: usize,
}

impl ServerProbe {
    fn success_rate(&self) -> f64 {
        if self.attempts == 0 {
            0.0
        } else {
            self.samples.len() as f64 / self.attempts as f64
        }
    }
    fn avg(&self) -> Option<f64> {
        if self.samples.is_empty() {
            None
        } else {
            Some(self.samples.iter().sum::<f64>() / self.samples.len() as f64)
        }
    }
    fn jitter(&self) -> f64 {
        let Some(avg) = self.avg() else { return 0.0 };
        if self.samples.len() < 2 {
            return 0.0;
        }
        let var = self.samples.iter().map(|x| (x - avg).powi(2)).sum::<f64>() / self.samples.len() as f64;
        var.sqrt()
    }
    /// 综合评分：平均延迟 + 抖动惩罚 + 失败率惩罚，越小越好
    fn score(&self) -> Option<f64> {
        let avg = self.avg()?;
        let rate = self.success_rate();
        if rate < 0.5 {
            return None;
        }
        Some(avg + self.jitter() * 1.5 + (1.0 - rate) * 160.0)
    }
}

fn probe_once(sock: &UdpSocket, target: SocketAddr, id: u16, qtype: u16, timeout: Duration) -> Option<f64> {
    let packet = build_dns_query(id, qtype);
    let start = Instant::now();
    if sock.send_to(&packet, target).is_err() {
        return None;
    }
    let deadline = start + timeout;
    let mut buf = [0u8; 512];
    // 在同一 attempt 内持续等待，直到收到匹配本次 id 的响应或超时；不会把错包当作一次失败
    loop {
        let now = Instant::now();
        if now >= deadline {
            return None;
        }
        let remaining = deadline.saturating_duration_since(now).max(Duration::from_millis(1));
        let _ = sock.set_read_timeout(Some(remaining));
        match sock.recv_from(&mut buf) {
            Ok((n, from)) if n >= 12 && from == target => {
                let rid = u16::from_be_bytes([buf[0], buf[1]]);
                let flags = u16::from_be_bytes([buf[2], buf[3]]);
                if rid == id && (flags & 0x8000) != 0 {
                    return Some(start.elapsed().as_secs_f64() * 1000.0);
                }
            }
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => return None,
            Err(_) => return None,
        }
    }
}

/// 对单个 DNS 服务器做多轮探测：先预热缓存，再连续测量多次，返回样本用于计算平均值与抖动
fn probe_server(server: &str, ipv6: bool) -> ServerProbe {
    let mut probe = ServerProbe::default();
    let Ok(addr) = server.trim().parse::<IpAddr>() else { return probe };
    let bind = if ipv6 { "[::]:0" } else { "0.0.0.0:0" };
    let Ok(sock) = UdpSocket::bind(bind) else { return probe };
    let _ = sock.set_write_timeout(Some(Duration::from_millis(500)));
    let target = SocketAddr::new(addr, 53);
    let qtype = if ipv6 { 28 } else { 1 };
    let timeout = Duration::from_millis(DNS_PROBE_TIMEOUT_MS);
    // 预热缓存并判断可达性；不可达时只重试一次，避免不可用服务器拖慢整轮测速
    let warm_ok = probe_once(&sock, target, QUERY_ID.fetch_add(1, Ordering::Relaxed), qtype, timeout).is_some()
        || probe_once(&sock, target, QUERY_ID.fetch_add(1, Ordering::Relaxed), qtype, timeout).is_some();
    if !warm_ok {
        probe.attempts = 2;
        return probe;
    }
    let mut timeouts_in_row = 0;
    for i in 0..DNS_PROBE_ROUNDS {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
        probe.attempts += 1;
        match probe_once(&sock, target, QUERY_ID.fetch_add(1, Ordering::Relaxed), qtype, timeout) {
            Some(ms) => {
                probe.samples.push(ms);
                timeouts_in_row = 0;
            }
            None => {
                timeouts_in_row += 1;
                if timeouts_in_row >= 2 {
                    break;
                }
            }
        }
    }
    probe
}

/// 从同一协议族的多个服务器中选出综合评分最优的一个作为该协议族的代表
fn best_probe(list: &[ServerProbe]) -> Option<ServerProbe> {
    list.iter()
        .filter(|p| p.score().is_some())
        .min_by(|a, b| a.score().unwrap_or(f64::MAX).partial_cmp(&b.score().unwrap_or(f64::MAX)).unwrap_or(std::cmp::Ordering::Equal))
        .cloned()
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// 识别当前网卡正在使用的 DNS 预设，用于推荐时的稳定性保护（避免在成绩接近时来回跳）
fn current_preset_id() -> Option<String> {
    let ad = active_adapter();
    if !ad.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    let guid = ad.get("guid").and_then(|v| v.as_str()).unwrap_or("");
    let fallback4 = string_array(&ad, "dns");
    let fallback6 = string_array(&ad, "dns6");
    let (dns4, dhcp4) = interface_state(guid, &fallback4);
    let (dns6, dhcp6) = interface_state_v6(guid, &fallback6);
    if dhcp4 && dhcp6 {
        return Some("dhcp".into());
    }
    let norm = |v: &[String]| {
        let mut x: Vec<String> = v.iter().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect();
        x.sort();
        x.join(",")
    };
    let cur4 = norm(&dns4);
    let cur6 = norm(&dns6);
    for p in presets() {
        let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("");
        if id == "dhcp" {
            continue;
        }
        let p4: Vec<String> = p.get("servers").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        let p6: Vec<String> = p.get("serversV6").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        if norm(&p4) == cur4 && norm(&p6) == cur6 {
            return Some(id.to_string());
        }
    }
    None
}

pub fn test_dns() -> Value {
    let presets = presets();
    let has_v6 = {
        let ad = active_adapter();
        let ip6 = ad.get("ip6").and_then(|v| v.as_str()).unwrap_or("");
        !ip6.is_empty() && !ip6.to_lowercase().starts_with("fe80")
    };
    // 使用固定数量工作线程 + 任务队列，避免为每个 DNS 服务器各开一个线程
    let mut tasks: Vec<(String, bool, String)> = Vec::new();
    for p in &presets {
        let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if id == "dhcp" {
            continue;
        }
        let v4: Vec<String> = p.get("servers").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        let v6: Vec<String> = p.get("serversV6").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect()).unwrap_or_default();
        for s in v4.into_iter().take(2) {
            tasks.push((id.clone(), false, s));
        }
        // 无可用 IPv6 地址时跳过 IPv6 探测，避免无意义的超时等待
        if has_v6 {
            for s in v6.into_iter().take(2) {
                tasks.push((id.clone(), true, s));
            }
        }
    }
    let (task_tx, task_rx) = mpsc::channel::<(String, bool, String)>();
    for t in tasks {
        let _ = task_tx.send(t);
    }
    drop(task_tx);
    let task_rx = Arc::new(Mutex::new(task_rx));
    let (res_tx, res_rx) = mpsc::channel::<(String, bool, ServerProbe)>();
    let workers = 10usize.min(4.max(presets.len()));
    for _ in 0..workers {
        let rx = task_rx.clone();
        let tx = res_tx.clone();
        std::thread::spawn(move || loop {
            let task = {
                let guard = match rx.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                match guard.recv() {
                    Ok(t) => t,
                    Err(_) => break,
                }
            };
            let (id, ipv6, server) = task;
            let probe = probe_server(&server, ipv6);
            let _ = tx.send((id, ipv6, probe));
        });
    }
    drop(res_tx);
    let mut by_v4: std::collections::HashMap<String, Vec<ServerProbe>> = std::collections::HashMap::new();
    let mut by_v6: std::collections::HashMap<String, Vec<ServerProbe>> = std::collections::HashMap::new();
    for (id, ipv6, probe) in res_rx {
        if ipv6 {
            by_v6.entry(id).or_default().push(probe);
        } else {
            by_v4.entry(id).or_default().push(probe);
        }
    }

    struct Metrics {
        id: String,
        name: String,
        avg: f64,
        jitter: f64,
        success_rate: f64,
        score: f64,
        v4_ms: Option<f64>,
        v6_ms: Option<f64>,
        samples: usize,
        rounds: usize,
    }
    let mut metrics: Vec<Metrics> = Vec::new();
    for p in &presets {
        let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if id == "dhcp" {
            continue;
        }
        let name = p.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
        let p4 = by_v4.get(&id).map(|v| v.as_slice()).unwrap_or(&[]);
        let p6 = by_v6.get(&id).map(|v| v.as_slice()).unwrap_or(&[]);
        let v4_best = best_probe(p4);
        let v6_best = best_probe(p6);
        let v4_ms = v4_best.as_ref().and_then(|b| b.avg()).map(round1);
        let v6_ms = v6_best.as_ref().and_then(|b| b.avg()).map(round1);
        let chosen = match (&v4_best, &v6_best) {
            (Some(a), Some(b)) => {
                if a.score().unwrap_or(f64::MAX) <= b.score().unwrap_or(f64::MAX) {
                    Some(a.clone())
                } else {
                    Some(b.clone())
                }
            }
            (Some(a), None) => Some(a.clone()),
            (None, Some(b)) => Some(b.clone()),
            (None, None) => None,
        };
        let Some(chosen) = chosen else { continue };
        let Some(avg) = chosen.avg() else { continue };
        let Some(score) = chosen.score() else { continue };
        metrics.push(Metrics {
            id,
            name,
            avg: round1(avg),
            jitter: round1(chosen.jitter()),
            success_rate: chosen.success_rate(),
            score,
            v4_ms,
            v6_ms,
            samples: chosen.samples.len(),
            rounds: chosen.attempts,
        });
    }
    metrics.sort_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal));

    let cur_id = current_preset_id();
    let mut recommended_id: Option<String> = None;
    let mut recommended_name: Option<String> = None;
    let mut reason = String::new();
    let mut kept_current = false;
    if let Some(best) = metrics.first() {
        recommended_id = Some(best.id.clone());
        recommended_name = Some(best.name.clone());
        reason = format!("综合延迟与稳定性最优：平均 {:.1} ms，抖动 {:.1} ms，成功率 {:.0}%", best.avg, best.jitter, best.success_rate * 100.0);
        if let Some(cur) = cur_id.as_deref().and_then(|c| metrics.iter().find(|m| m.id == c)) {
            if cur.id != best.id && cur.score <= best.score * 1.15 + 5.0 {
                // 当前 DNS 与最优成绩非常接近，保持当前选择，避免每次测速结果来回跳
                recommended_id = Some(cur.id.clone());
                recommended_name = Some(cur.name.clone());
                kept_current = true;
                reason = format!("当前 DNS 与最优成绩接近（平均 {:.1} ms，抖动 {:.1} ms），为避免频繁切换，保持当前设置", cur.avg, cur.jitter);
            } else if cur.id == best.id {
                kept_current = true;
            }
        }
    }
    let rec_score = recommended_id
        .as_deref()
        .and_then(|id| metrics.iter().find(|m| m.id == id))
        .map(|m| m.score)
        .unwrap_or(0.0);

    let mut results: Vec<Value> = Vec::new();
    for p in &presets {
        let id = p.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if id == "dhcp" {
            continue;
        }
        let Some(m) = metrics.iter().find(|m| m.id == id) else {
            results.push(json!({
                "id": id,
                "latencyMs": Value::Null,
                "avgMs": Value::Null,
                "jitterMs": Value::Null,
                "successRate": 0.0,
                "samples": 0,
                "rounds": 2,
                "v4Ms": Value::Null,
                "v6Ms": Value::Null,
                "score": Value::Null,
                "ok": false,
                "verdict": "unreachable",
                "verdictLabel": "不可用",
            }));
            continue;
        };
        let is_rec = recommended_id.as_deref() == Some(id.as_str());
        let unstable = m.success_rate < 0.75 || m.jitter > (m.avg * 0.8).max(30.0);
        let verdict = if is_rec {
            "recommended"
        } else if unstable {
            "unstable"
        } else if m.score <= rec_score * 1.25 + 10.0 {
            "good"
        } else if m.score <= rec_score * 1.8 + 30.0 {
            "fair"
        } else {
            "slow"
        };
        let label = match verdict {
            "recommended" => "推荐",
            "good" => "可用",
            "unstable" => "不稳定",
            "fair" => "一般",
            _ => "较慢",
        };
        results.push(json!({
            "id": id,
            "latencyMs": m.avg,
            "avgMs": m.avg,
            "jitterMs": m.jitter,
            "successRate": (m.success_rate * 100.0).round() / 100.0,
            "samples": m.samples,
            "rounds": m.rounds,
            "v4Ms": m.v4_ms,
            "v6Ms": m.v6_ms,
            "score": (m.score * 10.0).round() / 10.0,
            "ok": true,
            "verdict": verdict,
            "verdictLabel": label,
        }));
    }
    results.sort_by(|a, b| {
        let av = a.get("score").and_then(|v| v.as_f64()).unwrap_or(f64::MAX);
        let bv = b.get("score").and_then(|v| v.as_f64()).unwrap_or(f64::MAX);
        av.partial_cmp(&bv).unwrap_or(std::cmp::Ordering::Equal)
    });
    json!({
        "results": results,
        "recommendedId": recommended_id,
        "recommendedName": recommended_name,
        "reason": reason,
        "keptCurrent": kept_current,
        "rounds": DNS_PROBE_ROUNDS,
        "ts": crate::util::now_ms(),
    })
}

pub fn set_tweak(state: &AppState, id: &str, enabled: bool) -> Result<Value, String> {
    if !is_admin() {
        return Err("该网络调优需要管理员权限".into());
    }
    match id {
        "nagle" => {
            let ad = active_adapter();
            if !ad.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                return Err("未检测到活动网卡".into());
            }
            let guid = ad.get("guid").and_then(|v| v.as_str()).unwrap_or("");
            if guid.is_empty() {
                return Err("无法获取活动网卡 GUID".into());
            }
            let key = format!("{}\\{}", TCPIP_INTERFACES, guid);
            let values = [("TcpAckFrequency", 1u32), ("TCPNoDelay", 1u32), ("TcpDelAckTicks", 0u32)];
            if enabled {
                for (name, v) in values {
                    set_dword_backup(state, RegRoot::HKLM, &key, name, v, "禁用 Nagle 算法")?;
                }
            } else {
                for (name, _) in values {
                    if !restore_reg_target(state, RegRoot::HKLM, &key, name)? {
                        let _ = winreg::delete_value(RegRoot::HKLM, &key, name);
                    }
                }
            }
        }
        "network_throttling" => {
            let values = [("NetworkThrottlingIndex", 0xFFFF_FFFFu32), ("SystemResponsiveness", 10u32)];
            if enabled {
                for (name, v) in values {
                    set_dword_backup(state, RegRoot::HKLM, MULTIMEDIA_KEY, name, v, "关闭网络节流并优化多媒体调度")?;
                }
            } else {
                for (name, _) in values {
                    if !restore_reg_target(state, RegRoot::HKLM, MULTIMEDIA_KEY, name)? {
                        let _ = winreg::delete_value(RegRoot::HKLM, MULTIMEDIA_KEY, name);
                    }
                }
            }
        }
        _ => return Err("未知的网络调优项".into()),
    }
    Ok(info(state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ip_helper_enumerates_active_adapter() {
        let v = active_adapter();
        assert_eq!(v.get("ok").and_then(|x| x.as_bool()), Some(true), "active adapter: {v}");
        let guid = v.get("guid").and_then(|x| x.as_str()).unwrap_or("");
        let idx = v.get("index").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        assert!(idx > 0);
        assert!(guid.starts_with('{') && guid.ends_with('}'), "guid={guid}");
        assert_eq!(resolve_interface_index(guid), Some(idx));
        assert_eq!(resolve_interface_index(&idx.to_string()), Some(idx));
        let _ = default_gateway_v4();
    }

    #[test]
    fn dns_probe_score_prefers_stable_server() {
        let fast_stable = ServerProbe { samples: vec![20.0, 22.0, 21.0, 19.0], attempts: 4 };
        let fast_unstable = ServerProbe { samples: vec![12.0, 80.0, 15.0, 90.0], attempts: 4 };
        let lossy = ServerProbe { samples: vec![18.0, 19.0], attempts: 4 };
        assert!((fast_stable.avg().unwrap() - 20.5).abs() < 1e-6);
        assert!(fast_stable.jitter() < 2.0);
        assert!(fast_stable.score().unwrap() < fast_unstable.score().unwrap(), "稳定优先于抖动大的低均值");
        assert!(fast_stable.score().unwrap() < lossy.score().unwrap(), "丢包/超时应被惩罚");
        assert!(ServerProbe { samples: vec![], attempts: 2 }.score().is_none());
    }

    #[test]
    fn dns_presets_and_query_builder() {
        let p = presets();
        assert!(p.len() >= 8);
        assert!(p.iter().any(|x| x.get("id").and_then(|v| v.as_str()) == Some("dhcp")));
        let packet = build_dns_query(0x1234, 1);
        assert!(packet.len() > 12);
        assert_eq!(&packet[0..2], &[0x12, 0x34]);
        assert_eq!(packet[2] & 0x01, 0x01, "RD flag should be set");
        assert_ne!(build_dns_query(1, 1), build_dns_query(1, 28), "A/AAAA query should differ");
    }
}
