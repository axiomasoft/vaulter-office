/// Canonical profile identifier for file-tree three-way merge.
pub const FILE_TREE_PROFILE: &str = "file-tree@1";

/// Snapshot of a file node used in three-way comparison (B, L, R).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSnapshot {
    pub id: String,
    pub name: String,
    pub parent: String,
    pub blob: String,
    pub deleted: bool,
}

impl FileSnapshot {
    pub fn core_eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.name == other.name
            && self.parent == other.parent
            && self.blob == other.blob
            && self.deleted == other.deleted
    }
}

/// Owner-side verification context carried alongside the remote snapshot R.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileMergeContext {
    pub access: Option<bool>,
    pub target_writable: Option<bool>,
    pub export: Option<bool>,
    pub target_occupied: Option<bool>,
    pub cross_drive: Option<bool>,
    pub volume: Option<String>,
    pub held: Option<bool>,
    pub digest_verified: Option<bool>,
    pub new_policy_verified: Option<bool>,
}

/// Structured conflict entry emitted for `decision = "conflict"`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileConflict {
    pub code: String,
}

/// Decision returned by the pure `file-tree@1` merge evaluator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileMergeDecision {
    Noop,
    Merge,
    Copy,
    Conflict,
    Blocked,
}

/// Output of `compare_file_merge`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMergeResult {
    pub decision: FileMergeDecision,
    pub reason: Option<String>,
    pub candidate: Option<FileSnapshot>,
    pub conflicts: Vec<FileConflict>,
    pub losses: Vec<String>,
}

impl FileMergeResult {
    fn noop() -> Self {
        Self {
            decision: FileMergeDecision::Noop,
            reason: None,
            candidate: None,
            conflicts: Vec::new(),
            losses: Vec::new(),
        }
    }

    fn merge(candidate: FileSnapshot) -> Self {
        Self {
            decision: FileMergeDecision::Merge,
            reason: None,
            candidate: Some(candidate),
            conflicts: Vec::new(),
            losses: Vec::new(),
        }
    }

    fn copy(reason: &str) -> Self {
        Self {
            decision: FileMergeDecision::Copy,
            reason: Some(reason.to_string()),
            candidate: None,
            conflicts: Vec::new(),
            losses: Vec::new(),
        }
    }

    fn conflict(code: &str) -> Self {
        Self {
            decision: FileMergeDecision::Conflict,
            reason: Some(code.to_string()),
            candidate: None,
            conflicts: vec![FileConflict {
                code: code.to_string(),
            }],
            losses: Vec::new(),
        }
    }

    fn blocked(reason: &str) -> Self {
        Self {
            decision: FileMergeDecision::Blocked,
            reason: Some(reason.to_string()),
            candidate: None,
            conflicts: Vec::new(),
            losses: Vec::new(),
        }
    }
}

/// Pure, deterministic three-way comparison for `file-tree@1`.
///
/// Never mutates `base`, `local`, or `remote`, and never uses device clocks.
pub fn compare_file_merge(
    base: &FileSnapshot,
    local: &FileSnapshot,
    remote: &FileSnapshot,
    ctx: &FileMergeContext,
) -> FileMergeResult {
    // 1. Owner-side access, volume, digest, retention, and policy checks.
    if ctx.access == Some(false) {
        return FileMergeResult::blocked("revoked");
    }
    if ctx.volume.as_deref() == Some("missing") {
        return FileMergeResult::blocked("unavailable");
    }
    if ctx.digest_verified == Some(false) {
        return FileMergeResult::blocked("invalid_digest");
    }
    if ctx.held == Some(true) {
        return FileMergeResult::blocked("retention");
    }
    if ctx.new_policy_verified == Some(false) {
        return FileMergeResult::blocked("revalidate");
    }
    if ctx.target_writable == Some(false) {
        return FileMergeResult::blocked("destination_denied");
    }

    // 2. Identity replacement check (ID separated from path/name/size).
    if remote.id != base.id || local.id != base.id {
        if ctx.export == Some(false) {
            return FileMergeResult::blocked("copy_denied");
        }
        return FileMergeResult::copy("replaced_identity");
    }

    // 3. Cross-drive move requires separate copy.
    if ctx.cross_drive == Some(true) {
        if ctx.export == Some(false) {
            return FileMergeResult::blocked("copy_denied");
        }
        return FileMergeResult::copy("cross_drive");
    }

    // 4. No-op checks.
    if local.core_eq(base) || local.core_eq(remote) {
        return FileMergeResult::noop();
    }

    // 5. Tombstone / delete handling.
    if local.deleted && remote.deleted {
        return FileMergeResult::noop();
    }
    if local.deleted != remote.deleted {
        return FileMergeResult::conflict("delete_edit");
    }

    // 6. Destination name collision check.
    if ctx.target_occupied == Some(true) {
        return FileMergeResult::conflict("name_occupied");
    }

    // 7. Independent field deltas relative to base.
    let local_name_changed = local.name != base.name;
    let remote_name_changed = remote.name != base.name;
    let local_parent_changed = local.parent != base.parent;
    let remote_parent_changed = remote.parent != base.parent;
    let local_blob_changed = local.blob != base.blob;
    let remote_blob_changed = remote.blob != base.blob;

    if local_blob_changed && remote_blob_changed && local.blob != remote.blob {
        if ctx.export == Some(false) {
            return FileMergeResult::blocked("copy_denied");
        }
        return FileMergeResult::copy("binary_diverged");
    }

    if local_name_changed && remote_name_changed && local.name != remote.name {
        return FileMergeResult::conflict("rename_rename");
    }

    if local_parent_changed && remote_parent_changed && local.parent != remote.parent {
        return FileMergeResult::conflict("move_move");
    }

    // 8. Build merged candidate from independent changes.
    let candidate = FileSnapshot {
        id: base.id.clone(),
        name: if local_name_changed {
            local.name.clone()
        } else {
            remote.name.clone()
        },
        parent: if local_parent_changed {
            local.parent.clone()
        } else {
            remote.parent.clone()
        },
        blob: if local_blob_changed {
            local.blob.clone()
        } else {
            remote.blob.clone()
        },
        deleted: local.deleted || remote.deleted,
    };

    FileMergeResult::merge(candidate)
}
