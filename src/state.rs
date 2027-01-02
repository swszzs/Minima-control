//! 运行时共享状态。
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use serde_json::Value;

use crate::core::{detect_capabilities, Capabilities, Settings};
use crate::db::Db;
use crate::debloat::AppxCache;
use crate::game::{get_active_power_plan, SceneState};
use crate::metrics::{MetricsSnapshot, NvidiaData};
use crate::overlay::OverlayShared;
use crate::processes::{ForegroundInfo, ProcessCache};
use crate::rules::Rules;
use crate::util::now_ms;

pub struct AppState {
    pub db: Db,
    pub settings: RwLock<Settings>,
    pub rules: RwLock<Rules>,
    pub caps: Capabilities,
    pub process_cache: Mutex<ProcessCache>,
    /// 串行化进程扫描；扫描期间释放 process_cache 锁，避免阻塞界面读取
    pub reconcile_lock: Mutex<()>,
    pub foreground: Mutex<ForegroundInfo>,
    pub scene: Mutex<SceneState>,
    pub metrics: Mutex<MetricsSnapshot>,
    pub metrics_history: Mutex<Vec<MetricsSnapshot>>,
    pub overlay: Arc<OverlayShared>,
    pub nvidia: Arc<Mutex<NvidiaData>>,
    pub fps: Mutex<Option<f32>>,
    pub net_loss: Mutex<Option<f32>>,
    pub net_ping_ms: Mutex<Option<f32>>,
    pub appx_cache: Mutex<Option<AppxCache>>,
    pub shutting_down: AtomicBool,
    /// 性能监控模块开关（高频采集线程只读原子变量，避免每秒克隆整份设置）
    pub monitor_enabled: AtomicBool,
    /// 自动内存清理是否需要在窗口隐藏时继续采样（阈值触发依赖实时内存占用）
    pub auto_clean_active: AtomicBool,
    pub power_ac: AtomicBool,
    pub last_reconcile: AtomicU64,
    pub last_rules_fp: Mutex<String>,
    /// 上次检查云端游戏规则的时间（毫秒时间戳）与并发标记
    pub last_rules_check: AtomicU64,
    pub rules_check_running: AtomicBool,
    pub last_maintenance: AtomicU64,
    pub maintenance_running: AtomicBool,
    pub last_memory_clean: AtomicU64,
    pub memory_clean_running: AtomicBool,
    pub last_power_check: AtomicU64,
    /// 上次检查 Windows 更新暂停自动续期的时间（毫秒时间戳）
    pub last_win_update_check: AtomicU64,
    pub started_at: u64,
    /// 健康分缓存（时间戳毫秒, 结果），系统变更时主动失效
    pub health_cache: Mutex<Option<(u64, Value)>>,
    /// 最近一次由 PresentMon 帧时间判定出的卡顿时间（毫秒时间戳）
    pub stutter_ts: AtomicU64,
}

impl AppState {
    pub fn new() -> Result<Arc<AppState>, String> {
        let db = Db::open()?;
        let mut settings: Settings = db
            .get_setting("app_settings")
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .unwrap_or_default();
        // 迁移只做数据结构升级，不覆盖用户已保存的开关状态；默认关闭仅对首次安装生效
        settings.clamp();
        // 上次若在游戏模式下关闭/异常退出导致高性能电源方案未还原，启动时先自动恢复
        crate::game::recover_pending_power_plan_on_startup(&db);
        let rules = Rules::load();
        let fp = rules.fingerprint.clone();
        let plan = get_active_power_plan();
        let caps = detect_capabilities(plan.guid.clone(), plan.name.clone());
        let overlay = OverlayShared::new(&settings.overlay);
        let ac = unsafe {
            let mut s: windows_sys::Win32::System::Power::SYSTEM_POWER_STATUS = std::mem::zeroed();
            windows_sys::Win32::System::Power::GetSystemPowerStatus(&mut s);
            s.ACLineStatus != 0
        };
        let init_now = now_ms();
        // 默认开启自动维护/自动内存清理时，首次启动从当前时间开始计时，避免启动后立即清理
        let last_maintenance = if settings.last_maintenance > 0 {
            settings.last_maintenance.saturating_mul(1000)
        } else {
            init_now
        };
        let last_memory_clean = if settings.last_memory_clean > 0 {
            settings.last_memory_clean.saturating_mul(1000)
        } else {
            init_now
        };
        let auto_clean_active = settings.auto_memory_clean && settings.modules.memory && !settings.memory_clean_methods.is_empty();
        let state = Arc::new(AppState {
            monitor_enabled: AtomicBool::new(settings.modules.monitor),
            auto_clean_active: AtomicBool::new(auto_clean_active),
            db,
            settings: RwLock::new(settings),
            rules: RwLock::new(rules),
            caps,
            process_cache: Mutex::new(ProcessCache::new()?),
            reconcile_lock: Mutex::new(()),
            foreground: Mutex::new(ForegroundInfo::default()),
            scene: Mutex::new(SceneState::default()),
            metrics: Mutex::new(MetricsSnapshot { gpu_name: plan.name.clone(), ..Default::default() }),
            metrics_history: Mutex::new(Vec::new()),
            overlay,
            nvidia: Arc::new(Mutex::new(NvidiaData::default())),
            fps: Mutex::new(None),
            net_loss: Mutex::new(None),
            net_ping_ms: Mutex::new(None),
            appx_cache: Mutex::new(None),
            shutting_down: AtomicBool::new(false),
            power_ac: AtomicBool::new(ac),
            last_reconcile: AtomicU64::new(0),
            last_rules_fp: Mutex::new(fp),
            last_rules_check: AtomicU64::new(0),
            rules_check_running: AtomicBool::new(false),
            last_maintenance: AtomicU64::new(last_maintenance),
            maintenance_running: AtomicBool::new(false),
            last_memory_clean: AtomicU64::new(last_memory_clean),
            memory_clean_running: AtomicBool::new(false),
            last_power_check: AtomicU64::new(0),
            last_win_update_check: AtomicU64::new(0),
            started_at: now_ms(),
            health_cache: Mutex::new(None),
            stutter_ts: AtomicU64::new(0),
        });
        // 用真实 GPU 名称初始化指标快照
        if let Ok(mut m) = state.metrics.lock() {
            m.gpu_name = state
                .caps
                .gpu_names
                .iter()
                .find(|n| {
                    let l = n.to_lowercase();
                    l.contains("nvidia") || l.contains("geforce") || l.contains("rtx") || l.contains("radeon") || l.contains("arc")
                })
                .cloned()
                .or_else(|| state.caps.gpu_names.first().cloned())
                .unwrap_or_else(|| "GPU".into());
            m.mem_total_gb = state.caps.total_ram_gb;
        }
        Ok(state)
    }

    pub fn settings_snapshot(&self) -> Settings {
        self.settings.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn save_settings(&self, settings: &Settings) {
        let mut s = settings.clone();
        s.clamp();
        self.monitor_enabled.store(s.modules.monitor, Ordering::Relaxed);
        self.auto_clean_active
            .store(s.auto_memory_clean && s.modules.memory && !s.memory_clean_methods.is_empty(), Ordering::Relaxed);
        if let Ok(mut guard) = self.settings.write() {
            *guard = s.clone();
        }
        if let Ok(text) = serde_json::to_string(&s) {
            let _ = self.db.put_setting("app_settings", &text);
        }
    }

    pub fn process_counts(&self) -> (u32, u32) {
        match self.process_cache.lock() {
            Ok(c) => (c.items.len() as u32, c.items.values().filter(|p| p.eco).count() as u32),
            Err(_) => (0, 0),
        }
    }

    pub fn update_rules_if_changed(&self) -> bool {
        let fresh_fp = crate::rules::fingerprint();
        let mut fp = self.last_rules_fp.lock().unwrap_or_else(|e| e.into_inner());
        if *fp == fresh_fp {
            return false;
        }
        *fp = fresh_fp;
        drop(fp);
        // 解析失败时保留上一份有效规则，避免半截 JSON 让自定义规则瞬时丢失
        match Rules::load_checked() {
            Ok(fresh) => {
                if let Ok(mut guard) = self.rules.write() {
                    *guard = fresh;
                }
                true
            }
            Err(_) => false,
        }
    }

    pub fn reload_rules(&self) {
        if let Ok(fresh) = Rules::load_checked() {
            if let Ok(mut fp) = self.last_rules_fp.lock() {
                *fp = fresh.fingerprint.clone();
            }
            if let Ok(mut guard) = self.rules.write() {
                *guard = fresh;
            }
        } else if let Ok(mut fp) = self.last_rules_fp.lock() {
            *fp = crate::rules::fingerprint();
        }
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::Relaxed)
    }

    pub fn last_power_check_ms(&self) -> u64 {
        self.last_power_check.load(Ordering::Relaxed)
    }

    pub fn set_last_power_check(&self, ms: u64) {
        self.last_power_check.store(ms, Ordering::Relaxed);
    }

    pub fn invalidate_health(&self) {
        if let Ok(mut cache) = self.health_cache.lock() {
            *cache = None;
        }
    }
}
