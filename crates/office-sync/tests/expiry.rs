use office_sync::{
    evaluate_offline_access, AccessDecision, GenerationGate, OfflineGrant, OfflineProfile,
};

#[test]
fn company_profiles_disable_persistent_local_copy() {
    assert!(OfflineProfile::LocalOnly.persistent_local_copy_default());
    assert!(OfflineProfile::PersonalCloud.persistent_local_copy_default());
    assert!(!OfflineProfile::CompanyOnline.persistent_local_copy_default());
    assert!(!OfflineProfile::CompanyOffline.persistent_local_copy_default());
}

#[test]
fn offline_expiry_policy_change_and_untrusted_clock() {
    let grant = OfflineGrant {
        device_id: "dev-1".into(),
        workspace_id: "ws-1".into(),
        profile: OfflineProfile::CompanyOffline,
        offline_until: 1600,
        policy_version: 2,
        revoked: false,
    };

    assert_eq!(
        evaluate_offline_access(&grant, 1200, 2, true, false),
        AccessDecision::Allow
    );
    assert_eq!(
        evaluate_offline_access(&grant, 1200, 2, false, false),
        AccessDecision::RequireReauthUntrustedClock
    );
    assert_eq!(
        evaluate_offline_access(&grant, 1600, 2, true, false),
        AccessDecision::DenyExpired
    );
    assert_eq!(
        evaluate_offline_access(&grant, 1200, 3, true, true),
        AccessDecision::DenyPolicyChanged
    );

    let revoked = OfflineGrant {
        revoked: true,
        ..grant
    };
    assert_eq!(
        evaluate_offline_access(&revoked, 1200, 2, true, true),
        AccessDecision::DenyRevoked
    );
}

#[test]
fn generation_gate_blocks_stale_tail_after_restore() {
    let gate = GenerationGate::new(2, vec!["op-1".to_string()]);
    let dev_a = gate.check_queue(1, &["op-1".into(), "op-2".into()]);
    assert!(dev_a.generation_mismatch);
    assert!(dev_a.must_reread_feed);
    assert_eq!(dev_a.already_receipted, vec!["op-1".to_string()]);
    assert_eq!(dev_a.blocked_operations, vec!["op-2".to_string()]);
    assert!(dev_a.allowed_operations.is_empty());

    let dev_b = gate.check_queue(2, &["op-3".into()]);
    assert!(!dev_b.generation_mismatch);
    assert!(!dev_b.must_reread_feed);
    assert_eq!(dev_b.allowed_operations, vec!["op-3".to_string()]);
}
