use std::collections::BTreeSet;

/// Offline data profile matching cloud policy (SY05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfflineProfile {
    LocalOnly,
    PersonalCloud,
    CompanyOnline,
    CompanyOffline,
}

impl OfflineProfile {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::LocalOnly => "local-only",
            Self::PersonalCloud => "personal-cloud",
            Self::CompanyOnline => "company-online",
            Self::CompanyOffline => "company-offline",
        }
    }

    /// Company profiles disable persistent local copy by default.
    pub fn persistent_local_copy_default(&self) -> bool {
        match self {
            Self::LocalOnly | Self::PersonalCloud => true,
            Self::CompanyOnline | Self::CompanyOffline => false,
        }
    }
}

/// Offline lease grant issued to a device with fixed `offline_until` and `policy_version`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfflineGrant {
    pub device_id: String,
    pub workspace_id: String,
    pub profile: OfflineProfile,
    pub offline_until: i64,
    pub policy_version: u64,
    pub revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessDecision {
    Allow,
    DenyRevoked,
    DenyPolicyChanged,
    DenyOfflineDisallowed,
    DenyExpired,
    RequireReauthUntrustedClock,
}

pub fn evaluate_offline_access(
    grant: &OfflineGrant,
    now: i64,
    current_policy_version: u64,
    clock_trusted: bool,
    online: bool,
) -> AccessDecision {
    if grant.revoked {
        return AccessDecision::DenyRevoked;
    }
    if grant.policy_version != current_policy_version {
        return AccessDecision::DenyPolicyChanged;
    }
    if online {
        return AccessDecision::Allow;
    }
    if !clock_trusted {
        return AccessDecision::RequireReauthUntrustedClock;
    }
    if grant.profile == OfflineProfile::CompanyOnline {
        return AccessDecision::DenyOfflineDisallowed;
    }
    if now >= grant.offline_until {
        return AccessDecision::DenyExpired;
    }
    AccessDecision::Allow
}

/// Outcome of comparing a device's pending queue against the server sync generation after restore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueCheckOutcome {
    pub generation_mismatch: bool,
    pub must_reread_feed: bool,
    pub already_receipted: Vec<String>,
    pub blocked_operations: Vec<String>,
    pub allowed_operations: Vec<String>,
}

/// Gate that prevents stale or disputed client queues from replaying after a snapshot restore.
#[derive(Debug, Clone)]
pub struct GenerationGate {
    pub server_generation: u64,
    known_receipts: BTreeSet<String>,
}

impl GenerationGate {
    pub fn new(server_generation: u64, known_receipts: impl IntoIterator<Item = String>) -> Self {
        Self {
            server_generation,
            known_receipts: known_receipts.into_iter().collect(),
        }
    }

    pub fn check_queue(
        &self,
        client_generation: u64,
        pending_operations: &[String],
    ) -> QueueCheckOutcome {
        let mismatch = client_generation != self.server_generation;
        let mut already_receipted = Vec::new();
        let mut blocked_operations = Vec::new();
        let mut allowed_operations = Vec::new();

        for op in pending_operations {
            if self.known_receipts.contains(op) {
                already_receipted.push(op.clone());
            } else if mismatch {
                blocked_operations.push(op.clone());
            } else {
                allowed_operations.push(op.clone());
            }
        }

        QueueCheckOutcome {
            generation_mismatch: mismatch,
            must_reread_feed: mismatch,
            already_receipted,
            blocked_operations,
            allowed_operations,
        }
    }
}
