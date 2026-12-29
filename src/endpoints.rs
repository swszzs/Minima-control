//! 内置私有端点（更新源、规则同步源、下载地址前缀）。
//! 这些地址属于私有资源，禁止在源码注释、文档、界面、日志或测试中明文出现，
//! 统一在此处编码保存，运行时解码使用。

const KEY: [u8; 7] = [0x5A, 0x3C, 0x91, 0x27, 0xE4, 0x6B, 0xD2];

fn decode(hex: &str) -> String {
    let bytes = hex.as_bytes();
    if bytes.len() % 2 != 0 {
        return String::new();
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for i in 0..bytes.len() / 2 {
        let hi = (bytes[i * 2] as char).to_digit(16).unwrap_or(0) as u8;
        let lo = (bytes[i * 2 + 1] as char).to_digit(16).unwrap_or(0) as u8;
        out.push(((hi << 4) | lo) ^ KEY[i % KEY.len()] ^ ((i as u8).wrapping_mul(31)));
    }
    String::from_utf8(out).unwrap_or_default()
}

/// 软件更新清单地址
pub fn update_feed_url() -> String {
    decode("3257db0aebca47aca7e9629f6c369b971b06a94891a2fb39a38f28e44ae050896ae0be080cc5d13cc7403f7deb3e05b56c")
}

/// 游戏识别规则云端地址
pub fn game_rules_url() -> String {
    decode("3257db0aebca47aca7e9629f6c369b971b06a94891a2fb39a38f28e44ae050896ae0be080cc5cf28df403f26a2351bbf2cdf41d305")
}

/// 云端规则文件地址：由游戏规则地址推导同目录规则前缀，仅允许内置的三个规则文件名
pub fn rules_file_url(file: &str) -> String {
    let name = match file {
        "game.json" => "game.json",
        "apps.json" => "apps.json",
        "services.json" => "services.json",
        _ => return String::new(),
    };
    let game = game_rules_url();
    match game.rsplit_once('/') {
        Some((prefix, _)) => format!("{prefix}/{name}"),
        None => String::new(),
    }
}

/// 更新包下载地址前缀（由打包脚本使用，客户端同域校验也以此为准）
pub fn package_base_url() -> String {
    decode("3257db0aebca47aca7e9629f6c369b971b06a94891a2fb39a38f28e44ae050896ae0be080c")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_decode_to_https() {
        assert!(update_feed_url().starts_with("https://"));
        assert!(update_feed_url().ends_with(".json"));
        assert!(game_rules_url().starts_with("https://"));
        assert!(game_rules_url().ends_with(".json"));
        for name in ["game.json", "apps.json", "services.json"] {
            let url = rules_file_url(name);
            assert!(url.starts_with("https://"));
            assert!(url.ends_with(name));
        }
        assert!(rules_file_url("../secret.json").is_empty());
        assert!(rules_file_url("other.json").is_empty());
        assert!(package_base_url().starts_with("https://"));
        assert!(!package_base_url().ends_with('/'));
    }
}
