//! 冲刺冷却指示器快照与本地/仿真同步追踪器。

/// 默认冲刺冷却时长（秒）。
pub const DEFAULT_DASH_COOLDOWN_SECS: f32 = 2.0;

/// 冲刺冷却指示器快照（供 HUD 渲染使用）。
#[derive(Debug, Clone, PartialEq)]
pub struct DashCooldownHud {
    /// 冲刺是否已就绪。
    pub ready: bool,
    /// 充能完成比例（`0.0..=1.0`，`1.0` 表示就绪）。
    pub readiness_ratio: f32,
    /// 剩余冷却秒数（就绪时为 `0.0`）。
    pub remaining_secs: f32,
    /// 总冷却时长（秒）。
    pub total_secs: f32,
}

impl Default for DashCooldownHud {
    fn default() -> Self {
        Self {
            ready: true,
            readiness_ratio: 1.0,
            remaining_secs: 0.0,
            total_secs: DEFAULT_DASH_COOLDOWN_SECS,
        }
    }
}

/// 轻量冲刺冷却追踪器，支持本地步进或外部仿真同步。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DashCooldownTracker {
    remaining_secs: f32,
    total_secs: f32,
}

impl Default for DashCooldownTracker {
    fn default() -> Self {
        Self::new(DEFAULT_DASH_COOLDOWN_SECS)
    }
}

impl DashCooldownTracker {
    /// 以指定总冷却时长创建冲刺追踪器（初始状态为就绪）。
    #[must_use]
    pub const fn new(total_secs: f32) -> Self {
        let clamped_total = if total_secs > 0.05 {
            total_secs
        } else {
            DEFAULT_DASH_COOLDOWN_SECS
        };
        Self {
            remaining_secs: 0.0,
            total_secs: clamped_total,
        }
    }

    /// 尝试触发一次冲刺；若当前就绪则进入冷却并返回 `true`。
    pub fn try_trigger(&mut self) -> bool {
        if self.remaining_secs > 0.0 {
            return false;
        }
        self.remaining_secs = self.total_secs;
        true
    }

    /// 推进冷却计时。
    pub fn tick(&mut self, delta_seconds: f32) {
        if delta_seconds.is_finite() && delta_seconds > 0.0 {
            self.remaining_secs = (self.remaining_secs - delta_seconds).max(0.0);
        }
    }

    /// 重置为完全就绪状态（开局或重开时调用）。
    pub fn reset(&mut self) {
        self.remaining_secs = 0.0;
    }

    /// 直接同步来自仿真或宿主的冲刺冷却数值。
    pub fn sync(&mut self, remaining_secs: f32, total_secs: f32) {
        if total_secs.is_finite() && total_secs > 0.0 {
            self.total_secs = total_secs;
        }
        if remaining_secs.is_finite() {
            self.remaining_secs = remaining_secs.clamp(0.0, self.total_secs);
        }
    }

    /// 生成供 HUD 消费的只读冲刺指示快照。
    #[must_use]
    pub fn snapshot(&self) -> DashCooldownHud {
        let ready = self.remaining_secs <= 1e-4;
        let ratio = if self.total_secs > 0.0 {
            (1.0 - self.remaining_secs / self.total_secs).clamp(0.0, 1.0)
        } else {
            1.0
        };
        DashCooldownHud {
            ready,
            readiness_ratio: if ready { 1.0 } else { ratio },
            remaining_secs: if ready { 0.0 } else { self.remaining_secs },
            total_secs: self.total_secs,
        }
    }
}
