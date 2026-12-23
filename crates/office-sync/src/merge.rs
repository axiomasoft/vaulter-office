use std::collections::BTreeSet;

/// Snapshot of a merge plan returned by the owner's preview endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergePlan {
    pub plan_id: String,
    pub tenant: String,
    pub actor: String,
    pub client_binding: String,
    pub document_id: String,
    pub base_revision_id: String,
    pub local_revision_id: String,
    pub expected_remote_revision_id: String,
    pub digest: String,
    pub rules_version: String,
    pub mode: MergeMode,
    pub expires_at_unix: i64,
    pub conflict_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMode {
    Snapshot,
    Live,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeChoice {
    KeepLocal,
    KeepRemote,
    Manual { content_digest: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeDecision {
    pub conflict_id: String,
    pub choice: MergeChoice,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitRequest {
    pub plan_id: String,
    pub operation_id: String,
    pub digest: String,
    pub tenant: String,
    pub actor: String,
    pub client_binding: String,
    pub expected_remote_revision_id: String,
    pub mode: MergeMode,
    pub decisions: Vec<MergeDecision>,
    pub now_unix: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeError {
    ForeignPlan,
    PlanExpired,
    DigestMismatch,
    ModeMismatch,
    IncompleteDecisions,
    DuplicateDecision,
    UnknownConflict,
    RemoteRevisionMoved,
    ManualContentConflict,
}

impl MergeError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::ForeignPlan => "foreign_plan",
            Self::PlanExpired => "plan_expired",
            Self::DigestMismatch => "digest_mismatch",
            Self::ModeMismatch => "mode_mismatch",
            Self::IncompleteDecisions => "incomplete_decisions",
            Self::DuplicateDecision => "duplicate_decision",
            Self::UnknownConflict => "unknown_conflict",
            Self::RemoteRevisionMoved => "remote_revision_moved",
            Self::ManualContentConflict => "manual_content_conflict",
        }
    }
}

/// Validates a commit request against an immutable preview plan without mutating B, L, or R.
/// Never chooses a winner by device wall clock.
pub fn validate_commit(
    plan: &MergePlan,
    request: &CommitRequest,
    current_remote_revision_id: &str,
    current_mode: MergeMode,
) -> Result<(), MergeError> {
    if plan.plan_id != request.plan_id
        || plan.tenant != request.tenant
        || plan.actor != request.actor
        || plan.client_binding != request.client_binding
    {
        return Err(MergeError::ForeignPlan);
    }

    if request.now_unix >= plan.expires_at_unix {
        return Err(MergeError::PlanExpired);
    }

    if plan.digest != request.digest {
        return Err(MergeError::DigestMismatch);
    }

    if plan.mode != request.mode || plan.mode != current_mode {
        return Err(MergeError::ModeMismatch);
    }

    let expected: BTreeSet<&str> = plan.conflict_ids.iter().map(String::as_str).collect();
    let mut seen = BTreeSet::new();
    for decision in &request.decisions {
        let id = decision.conflict_id.as_str();
        if !expected.contains(id) {
            return Err(MergeError::UnknownConflict);
        }
        if !seen.insert(id) {
            return Err(MergeError::DuplicateDecision);
        }
    }
    if seen.len() != expected.len() {
        return Err(MergeError::IncompleteDecisions);
    }

    if plan.expected_remote_revision_id != request.expected_remote_revision_id
        || current_remote_revision_id != plan.expected_remote_revision_id
    {
        return Err(MergeError::RemoteRevisionMoved);
    }

    Ok(())
}

/// Computes a deterministic decision digest independent of decision order or device timestamps.
pub fn decision_digest(decisions: &[MergeDecision]) -> String {
    let mut items: Vec<String> = decisions
        .iter()
        .map(|d| match &d.choice {
            MergeChoice::KeepLocal => format!("{}:local", d.conflict_id),
            MergeChoice::KeepRemote => format!("{}:remote", d.conflict_id),
            MergeChoice::Manual { content_digest } => {
                format!("{}:manual:{}", d.conflict_id, content_digest)
            }
        })
        .collect();
    items.sort();
    items.join("|")
}
