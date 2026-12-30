use super::{Category, Severity};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Quiet {
    pub start: u16,
    pub end: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    pub enabled: bool,
    pub minimum: Severity,
    pub security: bool,
    pub experimental: bool,
    pub failures: bool,
    pub blocked: bool,
    pub milestones: bool,
    pub quiet: Option<Quiet>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            enabled: false,
            minimum: Severity::Medium,
            security: true,
            experimental: false,
            failures: true,
            blocked: true,
            milestones: false,
            quiet: None,
        }
    }
}

impl Preferences {
    pub(super) fn valid(&self) -> bool {
        self.quiet
            .is_none_or(|q| q.start < 1440 && q.end < 1440 && q.start != q.end)
    }

    pub(super) fn allows(&self, category: Category, severity: Severity, now: u64) -> bool {
        if !self.enabled || severity > self.minimum {
            return false;
        }
        if let Some(q) = self.quiet {
            let minute = ((now / 60_000) % 1440) as u16;
            let in_window = if q.start < q.end {
                (q.start..q.end).contains(&minute)
            } else {
                minute >= q.start || minute < q.end
            };
            if in_window {
                return false;
            }
        }
        match category {
            Category::Security => self.security,
            Category::Failure => self.failures,
            Category::Blocked => self.blocked,
            Category::Milestone => self.milestones,
        }
    }
}
