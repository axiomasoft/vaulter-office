use crate::pull::{LocalOverlay, ServerNode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconcileStatus {
    Clean,
    NeedsDecision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileOutcome {
    pub node_id: String,
    pub status: ReconcileStatus,
    pub base_revision: Option<String>,
    pub local_revision: Option<String>,
    pub remote_revision: Option<String>,
    pub allow_background_put: bool,
    pub reason: String,
}

/// Compare the confirmed server node `R` against an optional local overlay
/// `(B, L)`. Whenever `R` has diverged from `B` (or was deleted remotely while
/// local edits exist), mark the node as `needs_decision` and forbid background
/// `PUT` so the client never silently overwrites another author's revision.
pub fn reconcile_node(remote: &ServerNode, local: Option<&LocalOverlay>) -> ReconcileOutcome {
    let Some(local) = local else {
        return ReconcileOutcome {
            node_id: remote.node_id.clone(),
            status: ReconcileStatus::Clean,
            base_revision: None,
            local_revision: None,
            remote_revision: Some(remote.revision.clone()),
            allow_background_put: false,
            reason: "remote snapshot only".to_string(),
        };
    };

    if remote.deleted {
        return ReconcileOutcome {
            node_id: remote.node_id.clone(),
            status: ReconcileStatus::NeedsDecision,
            base_revision: Some(local.base_revision.clone()),
            local_revision: Some(local.local_revision.clone()),
            remote_revision: Some(remote.revision.clone()),
            allow_background_put: false,
            reason: "remote deleted while local edits exist".to_string(),
        };
    }

    if remote.revision != local.base_revision {
        return ReconcileOutcome {
            node_id: remote.node_id.clone(),
            status: ReconcileStatus::NeedsDecision,
            base_revision: Some(local.base_revision.clone()),
            local_revision: Some(local.local_revision.clone()),
            remote_revision: Some(remote.revision.clone()),
            allow_background_put: false,
            reason: format!(
                "divergence: remote {} != local base {}",
                remote.revision, local.base_revision
            ),
        };
    }

    ReconcileOutcome {
        node_id: remote.node_id.clone(),
        status: ReconcileStatus::Clean,
        base_revision: Some(local.base_revision.clone()),
        local_revision: Some(local.local_revision.clone()),
        remote_revision: Some(remote.revision.clone()),
        allow_background_put: true,
        reason: "local overlay based on current remote revision".to_string(),
    }
}
