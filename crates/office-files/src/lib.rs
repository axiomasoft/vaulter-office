pub mod identity;
pub mod save;

pub use identity::{is_replaced_identity, ResourceIdentity};
pub use save::{
    atomic_save_with_hook, content_digest, inspect_file, recommended_policy, recover_save,
    CrashPoint, FileIdentity, RecoveryAction, SaveError, SaveOutcome, SaveTargetKind, WritePolicy,
};
