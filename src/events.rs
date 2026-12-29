//! 应用事件定义与后台事件转发。
use serde_json::Value;

#[derive(Debug, Clone)]
pub enum AppEvent {
    /// 在主线程执行 JS
    Eval(String),
    /// WebView 发来的原始 IPC 消息
    Ipc(String),
    /// 后台线程触发 Worker 重新评估（如前台窗口变化、电源变化）
    Action(String),
    /// 退出应用
    Quit,
}

pub fn js_event(name: &str, payload: &Value) -> String {
    let args = serde_json::to_string(&(name, payload)).unwrap_or_else(|_| "[\"error\",null]".into());
    format!("window.__nexusEvent&&window.__nexusEvent.apply(null,{args});")
}

pub fn js_resolve(id: u64, ok: bool, data: &Value) -> String {
    let data = serde_json::to_string(data).unwrap_or_else(|_| "null".into());
    format!("window.__nexusResolve&&window.__nexusResolve({id},{},{data});", if ok { "true" } else { "false" })
}
