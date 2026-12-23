pub mod cluster;
pub mod upgrade;

pub use cluster::{
    ClusterConfig, ClusterError, ClusterPaths, ClusterRole, OwnershipMarker, ProfileState,
    ProfileStateMachine,
};
pub use upgrade::{
    check_compatibility, check_free_space, create_snapshot, read_pointer, rollback_before_writes,
    switch_major_cluster_atomic, uninstall_preserves_profile, write_pointer_atomic,
    CompatibilityResult, ProfilePointer, ProfileSnapshot, ReleaseManifest, UpgradeError,
};
