pub mod branches;
pub mod expiry;
pub mod file_merge;
pub mod merge;
pub mod outbox;
pub mod pull;
pub mod reconcile;

pub use branches::{BranchError, BranchState, LocalEdit, SyncBranch};
pub use file_merge::{
    compare_file_merge, FileConflict, FileMergeContext, FileMergeDecision, FileMergeResult,
    FileSnapshot, FILE_TREE_PROFILE,
};
pub use merge::{
    decision_digest, validate_commit, CommitRequest, MergeChoice, MergeDecision, MergeError,
    MergeMode, MergePlan,
};

pub use expiry::{
    evaluate_offline_access, AccessDecision, GenerationGate, OfflineGrant, OfflineProfile,
    QueueCheckOutcome,
};
pub use outbox::{
    Binding, OutboxEntry, OutboxError, OutboxQueue, OutboxState, Receipt, ReceiptOutcome,
};
pub use pull::{ChangeEntry, ChangePage, LocalOverlay, PullError, PullState, ServerNode, SyncCheckpoint};
pub use reconcile::{reconcile_node, ReconcileOutcome, ReconcileStatus};
