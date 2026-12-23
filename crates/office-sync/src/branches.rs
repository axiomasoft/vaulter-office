use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchState {
    Issuing,
    Pinned,
    Active,
    Expired,
    Released,
    Aborted,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalEdit {
    pub sequence_no: u64,
    pub revision_id: String,
    pub parent_revision: String,
    pub operation_id: String,
    pub digest: String,
    pub receipt_acked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncBranch {
    pub branch_id: String,
    pub node_id: String,
    pub external_name: Option<String>,
    pub base_revision_id: String,
    pub base_digest: String,
    pub backup_epoch: Option<String>,
    pub pin_reference_key: Option<String>,
    pub state: BranchState,
    pub remote_revision_id: Option<String>,
    pub merged_revision_id: Option<String>,
    pub edits: Vec<LocalEdit>,
    used_operation_ids: HashSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BranchError {
    InvalidDigest,
    InvalidState { expected: &'static str, actual: BranchState },
    DigestMismatch,
    NotEditable(BranchState),
    DuplicateOperationId(String),
    ParentMismatch { expected: String, actual: String },
    EditNotFound(String),
}

impl SyncBranch {
    pub fn issue(
        branch_id: impl Into<String>,
        node_id: impl Into<String>,
        external_name: Option<String>,
        base_revision_id: impl Into<String>,
        base_digest: impl Into<String>,
        backup_epoch: Option<String>,
    ) -> Result<Self, BranchError> {
        let base_digest = base_digest.into();
        if !base_digest.starts_with("sha256:") || base_digest.len() <= 7 {
            return Err(BranchError::InvalidDigest);
        }

        Ok(Self {
            branch_id: branch_id.into(),
            node_id: node_id.into(),
            external_name,
            base_revision_id: base_revision_id.into(),
            base_digest,
            backup_epoch,
            pin_reference_key: None,
            state: BranchState::Issuing,
            remote_revision_id: None,
            merged_revision_id: None,
            edits: Vec::new(),
            used_operation_ids: HashSet::new(),
        })
    }

    pub fn mark_pinned(
        &mut self,
        pin_reference_key: impl Into<String>,
        verified_digest: &str,
    ) -> Result<(), BranchError> {
        if self.state != BranchState::Issuing {
            return Err(BranchError::InvalidState {
                expected: "Issuing",
                actual: self.state.clone(),
            });
        }
        if self.base_digest != verified_digest {
            return Err(BranchError::DigestMismatch);
        }
        self.pin_reference_key = Some(pin_reference_key.into());
        self.state = BranchState::Pinned;
        Ok(())
    }

    pub fn activate(&mut self) -> Result<(), BranchError> {
        if self.state != BranchState::Pinned {
            return Err(BranchError::InvalidState {
                expected: "Pinned",
                actual: self.state.clone(),
            });
        }
        self.state = BranchState::Active;
        Ok(())
    }

    pub fn abort(&mut self) -> Result<(), BranchError> {
        match self.state {
            BranchState::Issuing | BranchState::Pinned => {
                self.state = BranchState::Aborted;
                Ok(())
            }
            _ => Err(BranchError::InvalidState {
                expected: "Issuing|Pinned",
                actual: self.state.clone(),
            }),
        }
    }

    pub fn is_editable(&self) -> bool {
        self.state == BranchState::Active
    }

    pub fn holds_base(&self) -> bool {
        matches!(
            self.state,
            BranchState::Issuing | BranchState::Pinned | BranchState::Active
        )
    }

    /// Record a local edit (L, L2, ...) with a unique operation_id.
    /// Never allows reusing an operation_id across L and L2.
    pub fn record_local_edit(
        &mut self,
        revision_id: impl Into<String>,
        parent_revision: impl Into<String>,
        operation_id: impl Into<String>,
        digest: impl Into<String>,
    ) -> Result<&LocalEdit, BranchError> {
        if !self.is_editable() {
            return Err(BranchError::NotEditable(self.state.clone()));
        }

        let operation_id = operation_id.into();
        if self.used_operation_ids.contains(&operation_id) {
            return Err(BranchError::DuplicateOperationId(operation_id));
        }

        let expected_parent = self
            .edits
            .last()
            .map(|e| e.revision_id.as_str())
            .unwrap_or(self.base_revision_id.as_str())
            .to_string();
        let parent_revision = parent_revision.into();
        if parent_revision != expected_parent {
            return Err(BranchError::ParentMismatch {
                expected: expected_parent,
                actual: parent_revision,
            });
        }

        let sequence_no = (self.edits.len() as u64) + 1;
        self.used_operation_ids.insert(operation_id.clone());
        self.edits.push(LocalEdit {
            sequence_no,
            revision_id: revision_id.into(),
            parent_revision,
            operation_id,
            digest: digest.into(),
            receipt_acked: false,
        });

        Ok(self.edits.last().expect("just pushed"))
    }

    /// Acknowledge receipt for L without removing or discarding any newer edit L2.
    pub fn acknowledge_receipt(&mut self, operation_id: &str) -> Result<usize, BranchError> {
        let edit = self
            .edits
            .iter_mut()
            .find(|e| e.operation_id == operation_id)
            .ok_or_else(|| BranchError::EditNotFound(operation_id.to_string()))?;
        edit.receipt_acked = true;

        let remaining_unacked = self.edits.iter().filter(|e| !e.receipt_acked).count();
        Ok(remaining_unacked)
    }

    /// Record a merge result M against the current head L (never overwriting unacked edits).
    pub fn record_merge_head(&mut self, merged_revision_id: impl Into<String>) -> &str {
        self.merged_revision_id = Some(merged_revision_id.into());
        self.edits
            .last()
            .map(|e| e.revision_id.as_str())
            .unwrap_or(self.base_revision_id.as_str())
    }

    pub fn head_local_revision(&self) -> Option<&str> {
        self.edits.last().map(|e| e.revision_id.as_str())
    }
}
