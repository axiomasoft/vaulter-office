use std::collections::{HashMap, HashSet};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageKind {
    Managed,
    External,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveIntentState {
    Preparing,
    Prepared,
    Committed,
    Conflict,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectState {
    Staged,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrashPoint {
    AfterPreparing,
    AfterPrepared,
    AfterCommittedBeforeUiAck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryPlan {
    FinalizeWithoutReplace,
    ResumeFromStage,
    PreserveBothConflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResourceKey {
    pub workspace: String,
    pub resource: String,
}

impl ResourceKey {
    pub fn new(workspace: impl Into<String>, resource: impl Into<String>) -> Self {
        Self {
            workspace: workspace.into(),
            resource: resource.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DraftKey {
    pub workspace: String,
    pub resource: String,
    pub editor_session: String,
}

impl DraftKey {
    pub fn new(
        workspace: impl Into<String>,
        resource: impl Into<String>,
        editor_session: impl Into<String>,
    ) -> Self {
        Self {
            workspace: workspace.into(),
            resource: resource.into(),
            editor_session: editor_session.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectRecord {
    pub workspace: String,
    pub object_ref: String,
    pub digest: String,
    pub size: u64,
    pub state: ObjectState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionRecord {
    pub workspace: String,
    pub resource: String,
    pub revision: u64,
    pub parent_revision: Option<u64>,
    pub object_ref: String,
    pub size: u64,
    pub checksum: String,
    pub schema_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRecord {
    pub key: DraftKey,
    pub base_revision: u64,
    pub local_version: u64,
    pub object_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveReceipt {
    pub workspace: String,
    pub operation_id: String,
    pub resource: String,
    pub revision: u64,
    pub result_digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveIntent {
    pub workspace: String,
    pub operation_id: String,
    pub resource: String,
    pub storage_kind: StorageKind,
    pub base_revision: u64,
    pub expected_file_identity: String,
    pub source_digest: String,
    pub stage_ref: Option<String>,
    pub result_digest: Option<String>,
    pub result_size: u64,
    pub state: SaveIntentState,
    pub receipt: Option<SaveReceipt>,
    pub draft_editor_session: Option<String>,
    pub draft_local_version: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    AlreadyExists(String),
    NotFound(String),
    InvalidTransition {
        from: SaveIntentState,
        to: SaveIntentState,
    },
    RevisionConflict {
        expected: u64,
        actual: u64,
    },
    FileIdentityConflict {
        expected: String,
        actual: String,
    },
    SimulatedCrash(CrashPoint),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyExists(id) => write!(f, "already exists: {id}"),
            Self::NotFound(id) => write!(f, "not found: {id}"),
            Self::InvalidTransition { from, to } => {
                write!(f, "invalid save intent transition: {from:?} -> {to:?}")
            }
            Self::RevisionConflict { expected, actual } => {
                write!(f, "revision conflict: expected {expected}, actual {actual}")
            }
            Self::FileIdentityConflict { expected, actual } => {
                write!(
                    f,
                    "file identity conflict: expected {expected}, actual {actual}"
                )
            }
            Self::SimulatedCrash(point) => write!(f, "simulated crash at {point:?}"),
        }
    }
}

impl std::error::Error for StoreError {}

#[derive(Default)]
pub struct SaveStore {
    heads: HashMap<ResourceKey, u64>,
    objects: HashMap<(String, String), ObjectRecord>,
    revisions: HashMap<(String, String, u64), RevisionRecord>,
    drafts: HashMap<DraftKey, DraftRecord>,
    intents: HashMap<(String, String), SaveIntent>,
    receipts: HashMap<(String, String), SaveReceipt>,
}

impl SaveStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_head_revision(&mut self, workspace: &str, resource: &str, rev: u64) {
        self.heads
            .insert(ResourceKey::new(workspace, resource), rev);
    }

    pub fn head_revision(&self, workspace: &str, resource: &str) -> u64 {
        self.heads
            .get(&ResourceKey::new(workspace, resource))
            .copied()
            .unwrap_or(0)
    }

    pub fn put_object(&mut self, obj: ObjectRecord) {
        self.objects
            .insert((obj.workspace.clone(), obj.object_ref.clone()), obj);
    }

    pub fn get_object(&self, workspace: &str, object_ref: &str) -> Option<&ObjectRecord> {
        self.objects
            .get(&(workspace.to_string(), object_ref.to_string()))
    }

    pub fn put_draft(&mut self, draft: DraftRecord) {
        self.drafts.insert(draft.key.clone(), draft);
    }

    pub fn get_draft(&self, key: &DraftKey) -> Option<&DraftRecord> {
        self.drafts.get(key)
    }

    pub fn get_intent(&self, workspace: &str, operation_id: &str) -> Option<&SaveIntent> {
        self.intents
            .get(&(workspace.to_string(), operation_id.to_string()))
    }

    pub fn get_receipt(&self, workspace: &str, operation_id: &str) -> Option<&SaveReceipt> {
        self.receipts
            .get(&(workspace.to_string(), operation_id.to_string()))
    }

    /// Returns the committed receipt only if the intent is in `Committed` state
    /// (excluding drafts and uncommitted intents from sync outbox enqueueing).
    pub fn committed_outbox_candidate(&self, workspace: &str, operation_id: &str) -> Option<&SaveReceipt> {
        let intent = self.get_intent(workspace, operation_id)?;
        if intent.state == SaveIntentState::Committed {
            intent.receipt.as_ref()
        } else {
            None
        }
    }

    pub fn receipt_count(&self, workspace: &str) -> usize {
        self.receipts
            .keys()
            .filter(|(ws, _)| ws == workspace)
            .count()
    }

    pub fn revision_count(&self, workspace: &str, resource: &str) -> usize {
        self.revisions
            .keys()
            .filter(|(ws, res, _)| ws == workspace && res == resource)
            .count()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn begin_preparing(
        &mut self,
        workspace: impl Into<String>,
        operation_id: impl Into<String>,
        resource: impl Into<String>,
        storage_kind: StorageKind,
        base_revision: u64,
        expected_file_identity: impl Into<String>,
        source_digest: impl Into<String>,
        draft_editor_session: Option<String>,
        draft_local_version: Option<u64>,
        crash_at: Option<CrashPoint>,
    ) -> Result<SaveIntent, StoreError> {
        let workspace = workspace.into();
        let operation_id = operation_id.into();
        let resource = resource.into();
        let key = (workspace.clone(), operation_id.clone());

        if self.intents.contains_key(&key) {
            return Err(StoreError::AlreadyExists(operation_id));
        }

        let actual_head = self.head_revision(&workspace, &resource);
        if actual_head != base_revision {
            return Err(StoreError::RevisionConflict {
                expected: base_revision,
                actual: actual_head,
            });
        }

        let intent = SaveIntent {
            workspace,
            operation_id,
            resource,
            storage_kind,
            base_revision,
            expected_file_identity: expected_file_identity.into(),
            source_digest: source_digest.into(),
            stage_ref: None,
            result_digest: None,
            result_size: 0,
            state: SaveIntentState::Preparing,
            receipt: None,
            draft_editor_session,
            draft_local_version,
        };
        self.intents.insert(key, intent.clone());

        if crash_at == Some(CrashPoint::AfterPreparing) {
            return Err(StoreError::SimulatedCrash(CrashPoint::AfterPreparing));
        }
        Ok(intent)
    }

    pub fn mark_prepared(
        &mut self,
        workspace: &str,
        operation_id: &str,
        stage_ref: impl Into<String>,
        result_digest: impl Into<String>,
        result_size: u64,
        crash_at: Option<CrashPoint>,
    ) -> Result<SaveIntent, StoreError> {
        let key = (workspace.to_string(), operation_id.to_string());
        let stage_ref = stage_ref.into();
        let result_digest = result_digest.into();

        let intent = self
            .intents
            .get_mut(&key)
            .ok_or_else(|| StoreError::NotFound(operation_id.to_string()))?;

        if intent.state != SaveIntentState::Preparing {
            return Err(StoreError::InvalidTransition {
                from: intent.state,
                to: SaveIntentState::Prepared,
            });
        }

        intent.stage_ref = Some(stage_ref.clone());
        intent.result_digest = Some(result_digest.clone());
        intent.result_size = result_size;
        intent.state = SaveIntentState::Prepared;
        let snapshot = intent.clone();

        self.put_object(ObjectRecord {
            workspace: workspace.to_string(),
            object_ref: stage_ref,
            digest: result_digest,
            size: result_size,
            state: ObjectState::Staged,
        });

        if crash_at == Some(CrashPoint::AfterPrepared) {
            return Err(StoreError::SimulatedCrash(CrashPoint::AfterPrepared));
        }
        Ok(snapshot)
    }

    pub fn commit_intent(
        &mut self,
        workspace: &str,
        operation_id: &str,
        observed_file_identity: &str,
        schema_version: u32,
        crash_at: Option<CrashPoint>,
    ) -> Result<SaveReceipt, StoreError> {
        let key = (workspace.to_string(), operation_id.to_string());
        let (resource, base_revision, expected_id, stage_ref, result_digest, result_size, draft_session, draft_ver) = {
            let intent = self
                .intents
                .get(&key)
                .ok_or_else(|| StoreError::NotFound(operation_id.to_string()))?;

            if intent.state != SaveIntentState::Prepared {
                return Err(StoreError::InvalidTransition {
                    from: intent.state,
                    to: SaveIntentState::Committed,
                });
            }

            (
                intent.resource.clone(),
                intent.base_revision,
                intent.expected_file_identity.clone(),
                intent.stage_ref.clone().unwrap_or_default(),
                intent.result_digest.clone().unwrap_or_default(),
                intent.result_size,
                intent.draft_editor_session.clone(),
                intent.draft_local_version,
            )
        };

        let actual_head = self.head_revision(workspace, &resource);
        if actual_head != base_revision {
            if let Some(intent) = self.intents.get_mut(&key) {
                intent.state = SaveIntentState::Conflict;
            }
            return Err(StoreError::RevisionConflict {
                expected: base_revision,
                actual: actual_head,
            });
        }

        if expected_id != observed_file_identity {
            if let Some(intent) = self.intents.get_mut(&key) {
                intent.state = SaveIntentState::Conflict;
            }
            return Err(StoreError::FileIdentityConflict {
                expected: expected_id,
                actual: observed_file_identity.to_string(),
            });
        }

        let new_revision = base_revision + 1;
        let receipt = SaveReceipt {
            workspace: workspace.to_string(),
            operation_id: operation_id.to_string(),
            resource: resource.clone(),
            revision: new_revision,
            result_digest: result_digest.clone(),
        };

        if let Some(obj) = self
            .objects
            .get_mut(&(workspace.to_string(), stage_ref.clone()))
        {
            obj.state = ObjectState::Ready;
        }

        self.revisions.insert(
            (workspace.to_string(), resource.clone(), new_revision),
            RevisionRecord {
                workspace: workspace.to_string(),
                resource: resource.clone(),
                revision: new_revision,
                parent_revision: if base_revision == 0 {
                    None
                } else {
                    Some(base_revision)
                },
                object_ref: stage_ref,
                size: result_size,
                checksum: result_digest,
                schema_version,
            },
        );
        self.set_head_revision(workspace, &resource, new_revision);

        if let Some(intent) = self.intents.get_mut(&key) {
            intent.state = SaveIntentState::Committed;
            intent.receipt = Some(receipt.clone());
        }
        self.receipts.insert(key, receipt.clone());

        // Remove draft only if its local_version matches the committed version.
        if let (Some(sess), Some(ver)) = (draft_session, draft_ver) {
            let dkey = DraftKey::new(workspace, &resource, sess);
            let should_remove = self
                .drafts
                .get(&dkey)
                .map(|d| d.local_version == ver)
                .unwrap_or(false);
            if should_remove {
                self.drafts.remove(&dkey);
            }
        }

        if crash_at == Some(CrashPoint::AfterCommittedBeforeUiAck) {
            return Err(StoreError::SimulatedCrash(
                CrashPoint::AfterCommittedBeforeUiAck,
            ));
        }
        Ok(receipt)
    }

    pub fn recovery_plan(
        &self,
        workspace: &str,
        operation_id: &str,
        actual_digest: Option<&str>,
    ) -> Result<RecoveryPlan, StoreError> {
        let intent = self
            .get_intent(workspace, operation_id)
            .ok_or_else(|| StoreError::NotFound(operation_id.to_string()))?;

        match actual_digest {
            Some(actual)
                if intent.result_digest.as_deref() == Some(actual) =>
            {
                Ok(RecoveryPlan::FinalizeWithoutReplace)
            }
            Some(actual) if actual == intent.source_digest => Ok(RecoveryPlan::ResumeFromStage),
            _ => Ok(RecoveryPlan::PreserveBothConflict),
        }
    }

    /// Removes orphaned objects in `workspace` that are not referenced by any
    /// revision, draft, or non-committed save intent. Returns removed count.
    pub fn gc_orphaned_objects(&mut self, workspace: &str) -> usize {
        let mut live: HashSet<String> = HashSet::new();
        for ((ws, _, _), rev) in &self.revisions {
            if ws == workspace {
                live.insert(rev.object_ref.clone());
            }
        }
        for (dkey, draft) in &self.drafts {
            if dkey.workspace == workspace {
                live.insert(draft.object_ref.clone());
            }
        }
        for ((ws, _), intent) in &self.intents {
            if ws == workspace && intent.state != SaveIntentState::Committed {
                if let Some(stage_ref) = &intent.stage_ref {
                    live.insert(stage_ref.clone());
                }
            }
        }

        let before = self.objects.len();
        self.objects
            .retain(|(ws, obj_ref), _| ws != workspace || live.contains(obj_ref));
        before - self.objects.len()
    }
}
