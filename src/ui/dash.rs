pub const DEFAULT_DASH_COOLDOWN_SECS: f32 = 2.0;

#[derive(Debug, Clone, PartialEq)]
pub struct DashCooldownHud {
    pub ready: bool,
    pub readiness_ratio: f32,
    pub remaining_secs: f32,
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

    pub fn try_trigger(&mut self) -> bool {
        if self.remaining_secs > 0.0 {
            return false;
        }
        self.remaining_secs = self.total_secs;
        true
    }

    pub fn tick(&mut self, delta_seconds: f32) {
        if delta_seconds.is_finite() && delta_seconds > 0.0 {
            self.remaining_secs = (self.remaining_secs - delta_seconds).max(0.0);
        }
    }

    pub fn reset(&mut self) {
        self.remaining_secs = 0.0;
    }

    pub fn sync(&mut self, remaining_secs: f32, total_secs: f32) {
        if total_secs.is_finite() && total_secs > 0.0 {
            self.total_secs = total_secs;
        }
        if remaining_secs.is_finite() {
            self.remaining_secs = remaining_secs.clamp(0.0, self.total_secs);
        }
    }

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
