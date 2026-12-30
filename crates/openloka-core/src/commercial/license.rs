use serde::{Deserialize, Serialize};

/// Clock skew tolerance (24 hours) for offline Ed25519 license `not_before` validation
/// on air-gapped factory or enterprise workstations with drifting CMOS clocks.
pub const LICENSE_CLOCK_SKEW_TOLERANCE_MS: i64 = 24 * 60 * 60 * 1000;

/// Post-expiration grace period (14 days) before enterprise-only shared capabilities soft-degrade.
pub const LICENSE_GRACE_PERIOD_DAYS: u16 = 14;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "snake_case")]
pub enum EditionKind {
    #[default]
    Community,
    Enterprise,
    Oem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LicenseState {
    CommunityDefault,
    Valid,
    GracePeriod {
        #[serde(rename = "daysRemaining")]
        days_remaining: u16,
    },
    Expired,
    InvalidSignature,
    ClockSkewDetected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct Entitlements {
    pub edition: EditionKind,
    pub license_state: LicenseState,
    pub licensed_to: Option<String>,
    pub max_seats: Option<u32>,
    #[cfg_attr(feature = "ts", ts(type = "number | null"))]
    pub expires_at_ms: Option<i64>,
    pub enterprise_policy_enabled: bool,
    pub shared_kb_enabled: bool,
    pub compliance_audit_enabled: bool,
    pub white_label_enabled: bool,
}

impl Default for Entitlements {
    fn default() -> Self {
        Self::community()
    }
}

impl Entitlements {
    /// Default free open-source Community entitlements (zero artificial limits on local usage).
    pub fn community() -> Self {
        Self {
            edition: EditionKind::Community,
            license_state: LicenseState::CommunityDefault,
            licensed_to: None,
            max_seats: None,
            expires_at_ms: None,
            enterprise_policy_enabled: false,
            shared_kb_enabled: false,
            compliance_audit_enabled: false,
            white_label_enabled: false,
        }
    }

    /// Soft-degrade guard: returns `true` when enterprise-exclusive capabilities
    /// (shared `.loka-kb` mounts and signed audit output) are active.
    /// Personal `openloka.db` conversations and local models ALWAYS remain 100% accessible.
    pub fn is_commercial_active(&self) -> bool {
        matches!(
            self.license_state,
            LicenseState::Valid | LicenseState::GracePeriod { .. }
        )
    }

    pub fn can_use_shared_kb(&self) -> bool {
        self.shared_kb_enabled && self.is_commercial_active()
    }

    pub fn can_use_compliance_audit(&self) -> bool {
        self.compliance_audit_enabled && self.is_commercial_active()
    }
}
