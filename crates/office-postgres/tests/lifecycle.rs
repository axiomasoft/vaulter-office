use office_postgres::{
    ClusterConfig, ClusterError, ClusterRole, ProfileState, ProfileStateMachine,
};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("vaulter_office_dt02_{label}_{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn config_for(base: PathBuf, profile_id: &str) -> ClusterConfig {
    let socket_dir = base.join("sock");
    fs::create_dir_all(&socket_dir).unwrap();
    ClusterConfig {
        profile_id: profile_id.to_string(),
        base_dir: base,
        pg_major: 16,
        socket_dir,
        port: 55432,
        schema_version: 1,
    }
}

#[test]
fn new_profile_lifecycle_and_incomplete_init_preserves_data() {
    let base = temp_dir("lifecycle");
    let cfg = config_for(base.clone(), "prof-1");
    let data_dir = cfg.paths().data_dir;
    let mut sm = ProfileStateMachine::new(cfg);

    assert_eq!(sm.inspect(), ProfileState::New);

    sm.begin_init("cluster-aaa").unwrap();
    sm.mark_init_incomplete("interrupted_during_role_grant").unwrap();

    match sm.inspect() {
        ProfileState::IncompleteInit(reason) => {
            assert_eq!(reason, "interrupted_during_role_grant");
        }
        other => panic!("expected IncompleteInit, got {other:?}"),
    }

    // Simulate existing data files so begin_init refuses to recreate.
    fs::write(data_dir.join("sentinel"), b"keep-me").unwrap();
    let err = sm.begin_init("cluster-bbb").unwrap_err();
    assert!(matches!(err, ClusterError::DataDirNotEmpty(_)));
    assert_eq!(fs::read_to_string(data_dir.join("sentinel")).unwrap(), "keep-me");

    let marker = sm.complete_init(1).unwrap();
    assert_eq!(marker.cluster_id, "cluster-aaa");
    assert_eq!(marker.schema_version, 1);
    assert!(matches!(sm.inspect(), ProfileState::Existing(_)));

    let _ = fs::remove_dir_all(base);
}

#[test]
fn missing_pg_version_requires_recovery() {
    let base = temp_dir("recovery");
    let cfg = config_for(base.clone(), "prof-2");
    let mut sm = ProfileStateMachine::new(cfg.clone());
    sm.begin_init("cluster-2").unwrap();
    sm.complete_init(1).unwrap();

    fs::remove_file(cfg.paths().pg_version_path).unwrap();
    assert!(matches!(sm.inspect(), ProfileState::RecoveryRequired(_)));

    let _ = fs::remove_dir_all(base);
}

#[test]
fn pg_hba_and_postgresql_conf_are_locked_down() {
    let base = temp_dir("conf");
    let cfg = config_for(base.clone(), "prof-3");
    let sm = ProfileStateMachine::new(cfg);

    let hba = sm.render_pg_hba();
    assert!(hba.contains("scram-sha-256"));
    assert!(!hba.contains("trust"));
    assert!(hba.contains("vaulter_office"));
    assert!(hba.contains(ClusterRole::Admin.role_name()));
    assert!(hba.contains(ClusterRole::SchemaOwner.role_name()));
    assert!(hba.contains(ClusterRole::AppRole.role_name()));

    let conf = sm.render_postgresql_conf();
    assert!(conf.contains("scram-sha-256"));
    if cfg!(unix) {
        assert!(conf.contains("listen_addresses = ''"));
        assert!(conf.contains("unix_socket_directories ="));
    } else {
        assert!(conf.contains("listen_addresses = '127.0.0.1'"));
    }

    assert!(ClusterRole::SchemaOwner.can_modify_schema());
    assert!(!ClusterRole::AppRole.can_modify_schema());
    assert!(!ClusterRole::AppRole.is_superuser_allowed());

    let _ = fs::remove_dir_all(base);
}

#[test]
fn two_windows_share_cluster_and_mismatch_refuses_shutdown() {
    let base = temp_dir("windows");
    let cfg = config_for(base.clone(), "prof-4");
    let mut sm = ProfileStateMachine::new(cfg);
    sm.begin_init("cluster-owner").unwrap();
    sm.complete_init(1).unwrap();

    assert_eq!(sm.attach_window("cluster-owner").unwrap(), 1);
    assert_eq!(sm.attach_window("cluster-owner").unwrap(), 2);
    assert!(sm.is_running());

    // Wrong cluster id must refuse shutdown.
    let err = sm.detach_window("foreign-cluster").unwrap_err();
    assert!(matches!(err, ClusterError::OwnershipMismatch { .. }));
    assert!(sm.is_running());

    // Detaching first window keeps cluster running.
    assert!(!sm.detach_window("cluster-owner").unwrap());
    assert!(sm.is_running());
    assert_eq!(sm.active_windows(), 1);

    // Detaching last window stops cluster.
    assert!(sm.detach_window("cluster-owner").unwrap());
    assert!(!sm.is_running());
    assert_eq!(sm.active_windows(), 0);

    let _ = fs::remove_dir_all(base);
}
