use office_postgres::upgrade::{
    check_compatibility, check_free_space, create_snapshot, read_pointer, rollback_before_writes,
    switch_major_cluster_atomic, uninstall_preserves_profile, write_pointer_atomic,
    CompatibilityResult, ProfilePointer, ReleaseManifest, UpgradeError,
};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("vaulter-office-dt06-{name}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn sample_manifest(pg_major: u32, max_write: u32, signature: &str) -> ReleaseManifest {
    ReleaseManifest {
        os: "linux".into(),
        arch: "x64".into(),
        build_id: "build-001".into(),
        host_version: "0.2.0".into(),
        postgres_major: pg_major,
        postgres_version: format!("{pg_major}.2"),
        schema_min_read: 1,
        schema_max_read: max_write,
        schema_min_write: 1,
        schema_max_write: max_write,
        channel: "stable".into(),
        digest: "sha256:abc123".into(),
        signature: signature.into(),
    }
}

#[test]
fn compatibility_blocks_old_binary_from_writing_newer_schema() {
    let old_bin = sample_manifest(16, 4, "sig-valid");
    assert_eq!(
        check_compatibility(&old_bin, 5, 16, true),
        CompatibilityResult::BlockedNewerSchemaForWrite
    );
    assert_eq!(
        check_compatibility(&old_bin, 4, 16, true),
        CompatibilityResult::CompatibleReadWrite
    );
    assert_eq!(
        check_compatibility(&old_bin, 4, 15, true),
        CompatibilityResult::IncompatiblePostgresMajor { from: 15, to: 16 }
    );
    let unsigned = sample_manifest(16, 4, "");
    assert_eq!(
        check_compatibility(&unsigned, 4, 16, true),
        CompatibilityResult::InvalidSignature
    );
}

#[test]
fn snapshot_and_space_check_persist_two_workspaces_and_queue() {
    let dir = temp_dir("snapshot");
    assert!(check_free_space(1024, 512).is_err());
    assert!(check_free_space(512, 1024).is_ok());

    let snap = create_snapshot(
        &dir.join("snapshots"),
        "snap-001",
        &dir.join("profile"),
        &dir.join("data-pg16"),
        16,
        4,
        vec!["ws-alpha".into(), "ws-beta".into()],
        3,
    )
    .unwrap();

    assert!(snap.db_dump_path.exists());
    assert!(snap.objects_manifest_path.exists());
    assert_eq!(snap.workspaces.len(), 2);
    assert_eq!(snap.unacked_queue_count, 3);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn major_upgrade_switches_to_sibling_cluster_and_supports_pre_write_rollback() {
    let dir = temp_dir("major-switch");
    let pointer_path = dir.join("profile/active-cluster.conf");
    let prev = ProfilePointer {
        active_cluster_dir: "data-pg16".into(),
        postgres_major: 16,
        schema_version: 4,
        host_version: "0.1.0".into(),
        write_enabled: true,
        has_user_writes_after_switch: false,
    };
    write_pointer_atomic(&pointer_path, &prev).unwrap();

    let next_bin = sample_manifest(17, 5, "sig-valid");

    // Same data dir for major upgrade must be rejected.
    let same_dir_err =
        switch_major_cluster_atomic(&pointer_path, &prev, "data-pg16", &next_bin, 5, true)
            .unwrap_err();
    assert_eq!(same_dir_err, UpgradeError::SameClusterForMajorUpgrade);

    // Failed health check must not switch pointer.
    let health_err =
        switch_major_cluster_atomic(&pointer_path, &prev, "data-pg17", &next_bin, 5, false)
            .unwrap_err();
    assert!(matches!(health_err, UpgradeError::HealthCheckFailed(_)));
    assert_eq!(read_pointer(&pointer_path).unwrap(), prev);

    // Successful switch writes sibling cluster in read-only probe mode.
    let switched =
        switch_major_cluster_atomic(&pointer_path, &prev, "data-pg17", &next_bin, 5, true).unwrap();
    assert_eq!(switched.active_cluster_dir, "data-pg17");
    assert_eq!(switched.postgres_major, 17);
    assert!(!switched.write_enabled);
    assert_eq!(read_pointer(&pointer_path).unwrap(), switched);

    // Rollback before user writes succeeds.
    let rolled = rollback_before_writes(&pointer_path, &switched, &prev).unwrap();
    assert_eq!(rolled, prev);
    assert_eq!(read_pointer(&pointer_path).unwrap(), prev);

    // Rollback after user writes is blocked.
    let mut after_write = switched.clone();
    after_write.has_user_writes_after_switch = true;
    assert_eq!(
        rollback_before_writes(&pointer_path, &after_write, &prev).unwrap_err(),
        UpgradeError::RollbackBlockedAfterUserWrites
    );

    assert!(uninstall_preserves_profile(false));
    assert!(!uninstall_preserves_profile(true));
    let _ = fs::remove_dir_all(&dir);
}
