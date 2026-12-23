use office_store::{
    CrashPoint, DraftKey, DraftRecord, ObjectRecord, ObjectState, RecoveryPlan, SaveIntentState,
    SaveStore, StorageKind, StoreError,
};

#[test]
fn full_preparing_prepared_committed_produces_single_receipt() {
    let mut store = SaveStore::new();
    store.set_head_revision("ws-1", "res-1", 1);

    let intent = store
        .begin_preparing(
            "ws-1",
            "op-1",
            "res-1",
            StorageKind::Managed,
            1,
            "inode:10",
            "sha256:src",
            Some("sess-1".into()),
            Some(5),
            None,
        )
        .unwrap();
    assert_eq!(intent.state, SaveIntentState::Preparing);

    let intent = store
        .mark_prepared("ws-1", "op-1", "obj-stage-1", "sha256:dst", 128, None)
        .unwrap();
    assert_eq!(intent.state, SaveIntentState::Prepared);
    assert_eq!(
        store.get_object("ws-1", "obj-stage-1").unwrap().state,
        ObjectState::Staged
    );

    let receipt = store
        .commit_intent("ws-1", "op-1", "inode:10", 1, None)
        .unwrap();
    assert_eq!(receipt.revision, 2);
    assert_eq!(store.head_revision("ws-1", "res-1"), 2);
    assert_eq!(store.receipt_count("ws-1"), 1);
    assert_eq!(store.revision_count("ws-1", "res-1"), 1);
    assert_eq!(
        store.get_object("ws-1", "obj-stage-1").unwrap().state,
        ObjectState::Ready
    );
}

#[test]
fn crash_points_leave_recoverable_state_and_preserve_stage_for_gc() {
    let mut store = SaveStore::new();
    store.set_head_revision("ws-1", "res-1", 0);

    // Crash after preparing
    let err = store
        .begin_preparing(
            "ws-1",
            "op-prep",
            "res-1",
            StorageKind::External,
            0,
            "inode:1",
            "src-a",
            None,
            None,
            Some(CrashPoint::AfterPreparing),
        )
        .unwrap_err();
    assert_eq!(err, StoreError::SimulatedCrash(CrashPoint::AfterPreparing));
    assert_eq!(
        store.get_intent("ws-1", "op-prep").unwrap().state,
        SaveIntentState::Preparing
    );

    // Advance and crash after prepared
    let err = store
        .mark_prepared(
            "ws-1",
            "op-prep",
            "obj-prep",
            "dst-a",
            64,
            Some(CrashPoint::AfterPrepared),
        )
        .unwrap_err();
    assert_eq!(err, StoreError::SimulatedCrash(CrashPoint::AfterPrepared));
    assert_eq!(
        store.get_intent("ws-1", "op-prep").unwrap().state,
        SaveIntentState::Prepared
    );

    // GC must NOT remove staged object of an unfinished intent
    store.put_object(ObjectRecord {
        workspace: "ws-1".into(),
        object_ref: "obj-orphan".into(),
        digest: "dead".into(),
        size: 10,
        state: ObjectState::Ready,
    });
    let removed = store.gc_orphaned_objects("ws-1");
    assert_eq!(removed, 1);
    assert!(store.get_object("ws-1", "obj-prep").is_some());
    assert!(store.get_object("ws-1", "obj-orphan").is_none());

    // Crash after committed before UI ACK: receipt is already recorded
    let err = store
        .commit_intent(
            "ws-1",
            "op-prep",
            "inode:1",
            1,
            Some(CrashPoint::AfterCommittedBeforeUiAck),
        )
        .unwrap_err();
    assert_eq!(
        err,
        StoreError::SimulatedCrash(CrashPoint::AfterCommittedBeforeUiAck)
    );
    assert_eq!(
        store.get_intent("ws-1", "op-prep").unwrap().state,
        SaveIntentState::Committed
    );
    assert_eq!(store.receipt_count("ws-1"), 1);
    assert_eq!(store.head_revision("ws-1", "res-1"), 1);
}

#[test]
fn commit_preserves_newer_draft_by_local_version() {
    let mut store = SaveStore::new();
    let dkey = DraftKey::new("ws-1", "res-1", "sess-1");

    store.put_object(ObjectRecord {
        workspace: "ws-1".into(),
        object_ref: "obj-draft-v2".into(),
        digest: "sha256:v2".into(),
        size: 20,
        state: ObjectState::Ready,
    });
    store.put_draft(DraftRecord {
        key: dkey.clone(),
        base_revision: 0,
        local_version: 2,
        object_ref: "obj-draft-v2".into(),
    });

    store
        .begin_preparing(
            "ws-1",
            "op-d",
            "res-1",
            StorageKind::Managed,
            0,
            "id:1",
            "src",
            Some("sess-1".into()),
            Some(1), // saving older draft v1
            None,
        )
        .unwrap();
    store
        .mark_prepared("ws-1", "op-d", "obj-v1", "sha256:v1", 10, None)
        .unwrap();
    store
        .commit_intent("ws-1", "op-d", "id:1", 1, None)
        .unwrap();

    // Newer draft v2 must still exist
    let remaining = store.get_draft(&dkey).expect("newer draft must remain");
    assert_eq!(remaining.local_version, 2);
}

#[test]
fn recovery_plan_distinguishes_result_source_and_conflict() {
    let mut store = SaveStore::new();
    store
        .begin_preparing(
            "ws-1",
            "op-r",
            "res-1",
            StorageKind::External,
            0,
            "id:1",
            "digest-src",
            None,
            None,
            None,
        )
        .unwrap();
    store
        .mark_prepared("ws-1", "op-r", "stage-r", "digest-dst", 42, None)
        .unwrap();

    assert_eq!(
        store.recovery_plan("ws-1", "op-r", Some("digest-dst")).unwrap(),
        RecoveryPlan::FinalizeWithoutReplace
    );
    assert_eq!(
        store.recovery_plan("ws-1", "op-r", Some("digest-src")).unwrap(),
        RecoveryPlan::ResumeFromStage
    );
    assert_eq!(
        store.recovery_plan("ws-1", "op-r", Some("digest-other")).unwrap(),
        RecoveryPlan::PreserveBothConflict
    );
    assert_eq!(
        store.recovery_plan("ws-1", "op-r", None).unwrap(),
        RecoveryPlan::PreserveBothConflict
    );
}
