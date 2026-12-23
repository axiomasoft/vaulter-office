use office_sync::merge::{
    decision_digest, validate_commit, CommitRequest, MergeChoice, MergeDecision, MergeError,
    MergeMode, MergePlan,
};

fn sample_plan() -> MergePlan {
    MergePlan {
        plan_id: "plan-001".into(),
        tenant: "tenant-a".into(),
        actor: "actor-1".into(),
        client_binding: "device-1".into(),
        document_id: "doc-1".into(),
        base_revision_id: "B".into(),
        local_revision_id: "L".into(),
        expected_remote_revision_id: "R1".into(),
        digest: "sha256:plan-digest".into(),
        rules_version: "1".into(),
        mode: MergeMode::Snapshot,
        expires_at_unix: 2000,
        conflict_ids: vec!["c1".into(), "c2".into()],
    }
}

fn sample_request() -> CommitRequest {
    CommitRequest {
        plan_id: "plan-001".into(),
        operation_id: "op-1".into(),
        digest: "sha256:plan-digest".into(),
        tenant: "tenant-a".into(),
        actor: "actor-1".into(),
        client_binding: "device-1".into(),
        expected_remote_revision_id: "R1".into(),
        mode: MergeMode::Snapshot,
        decisions: vec![
            MergeDecision {
                conflict_id: "c1".into(),
                choice: MergeChoice::KeepLocal,
            },
            MergeDecision {
                conflict_id: "c2".into(),
                choice: MergeChoice::KeepRemote,
            },
        ],
        now_unix: 1000,
    }
}

#[test]
fn valid_commit_keeps_plan_immutable_and_passes() {
    let plan = sample_plan();
    let req = sample_request();
    assert_eq!(validate_commit(&plan, &req, "R1", MergeMode::Snapshot), Ok(()));
    assert_eq!(plan.base_revision_id, "B");
    assert_eq!(plan.local_revision_id, "L");
    assert_eq!(plan.expected_remote_revision_id, "R1");
}

#[test]
fn rejects_foreign_plan_expired_digest_and_mode_change() {
    let plan = sample_plan();

    let mut foreign = sample_request();
    foreign.actor = "actor-2".into();
    assert_eq!(
        validate_commit(&plan, &foreign, "R1", MergeMode::Snapshot),
        Err(MergeError::ForeignPlan)
    );

    let mut expired = sample_request();
    expired.now_unix = 2000;
    assert_eq!(
        validate_commit(&plan, &expired, "R1", MergeMode::Snapshot),
        Err(MergeError::PlanExpired)
    );

    let mut bad_digest = sample_request();
    bad_digest.digest = "sha256:other".into();
    assert_eq!(
        validate_commit(&plan, &bad_digest, "R1", MergeMode::Snapshot),
        Err(MergeError::DigestMismatch)
    );

    let req = sample_request();
    assert_eq!(
        validate_commit(&plan, &req, "R1", MergeMode::Live),
        Err(MergeError::ModeMismatch)
    );
}

#[test]
fn rejects_incomplete_duplicate_unknown_decisions_and_third_author() {
    let plan = sample_plan();

    let mut incomplete = sample_request();
    incomplete.decisions.pop();
    assert_eq!(
        validate_commit(&plan, &incomplete, "R1", MergeMode::Snapshot),
        Err(MergeError::IncompleteDecisions)
    );

    let mut dup = sample_request();
    dup.decisions[1].conflict_id = "c1".into();
    assert_eq!(
        validate_commit(&plan, &dup, "R1", MergeMode::Snapshot),
        Err(MergeError::DuplicateDecision)
    );

    let mut unknown = sample_request();
    unknown.decisions[1].conflict_id = "c99".into();
    assert_eq!(
        validate_commit(&plan, &unknown, "R1", MergeMode::Snapshot),
        Err(MergeError::UnknownConflict)
    );

    let req = sample_request();
    assert_eq!(
        validate_commit(&plan, &req, "R2", MergeMode::Snapshot),
        Err(MergeError::RemoteRevisionMoved)
    );
}

#[test]
fn decision_digest_is_order_independent() {
    let a = vec![
        MergeDecision {
            conflict_id: "c2".into(),
            choice: MergeChoice::Manual {
                content_digest: "sha256:m1".into(),
            },
        },
        MergeDecision {
            conflict_id: "c1".into(),
            choice: MergeChoice::KeepLocal,
        },
    ];
    let b = vec![a[1].clone(), a[0].clone()];
    assert_eq!(decision_digest(&a), decision_digest(&b));
}
