//! Local AgentBase domain logic. Adapters supply observations for one agent at a time.
#![forbid(unsafe_code)]

pub mod activity;
pub mod codex;
pub mod comparison;
pub mod configuration;
pub mod context;
#[cfg(target_os = "linux")]
pub mod directories;
#[cfg(target_os = "linux")]
pub mod edits;
pub mod health;
pub mod history;
pub mod hooks;
pub mod inbox;
pub mod inventory;
pub mod investigation;
mod json_file;
pub mod layers;
pub mod local;
pub mod model;
#[cfg(target_os = "linux")]
pub mod profiles;
pub mod registry;
#[cfg(target_os = "linux")]
mod replacement;
pub mod settings;
pub mod storage;
pub mod traces;

use serde::{Deserialize, Serialize};

/// Independent observations in a single inventory snapshot.
/// A missing signal means unknown, never a confirmed absence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    SharedResource,
    AgentConfiguration,
    VerifiedInstallation,
    LiveSession,
}

/// Evidence for one integration at the time of a scan.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Presence {
    pub shared_resource: Evidence,
    pub configuration: Evidence,
    pub installation: Evidence,
    pub active_session: Evidence,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Evidence {
    #[default]
    Unknown,
    Observed,
}

impl Presence {
    /// Summarize a fresh snapshot. Do not carry a live signal across scans.
    pub fn from_signals(signals: impl IntoIterator<Item = Signal>) -> Self {
        let mut snapshot = Self::default();
        for signal in signals {
            let field = match signal {
                Signal::SharedResource => &mut snapshot.shared_resource,
                Signal::AgentConfiguration => &mut snapshot.configuration,
                Signal::VerifiedInstallation => &mut snapshot.installation,
                Signal::LiveSession => &mut snapshot.active_session,
            };
            *field = Evidence::Observed;
        }
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::{Evidence::*, Presence, Signal::*};

    #[test]
    fn shared_files_do_not_identify_a_runtime() {
        let snapshot = Presence::from_signals([SharedResource]);
        assert_eq!(snapshot.shared_resource, Observed);
        assert_eq!(snapshot.configuration, Unknown);
        assert_eq!(snapshot.installation, Unknown);
        assert_eq!(snapshot.active_session, Unknown);
    }

    #[test]
    fn a_leftover_config_is_not_installation_or_activity_evidence() {
        let snapshot = Presence::from_signals([AgentConfiguration]);
        assert_eq!(snapshot.configuration, Observed);
        assert_eq!(snapshot.installation, Unknown);
        assert_eq!(snapshot.active_session, Unknown);
    }

    #[test]
    fn installed_agent_may_have_no_session_evidence() {
        let snapshot = Presence::from_signals([AgentConfiguration, VerifiedInstallation]);
        assert_eq!(snapshot.configuration, Observed);
        assert_eq!(snapshot.installation, Observed);
        assert_eq!(snapshot.active_session, Unknown);
    }

    #[test]
    fn a_live_session_does_not_prove_local_installation_or_configuration() {
        let snapshot = Presence::from_signals([LiveSession]);
        assert_eq!(snapshot.active_session, Observed);
        assert_eq!(snapshot.installation, Unknown);
        assert_eq!(snapshot.configuration, Unknown);
        assert_eq!(Presence::from_signals([]).active_session, Unknown);
    }
}
