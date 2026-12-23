use office_sync::branches::{BranchError, BranchState, SyncBranch};

fn sample_digest(ch: char) -> String {
    format!("sha256:{}", ch.to_string().repeat(64))
}

#[test]
fn issuance_blocks_edit_until_pin_and_activate() {
    let digest = sample_digest('a');
    let mut branch = SyncBranch::issue(
        "br-1",
        "node-1",
        Some("report.docx".to_string()),
        "rev-B1",
        digest.clone(),
        Some("backup-1".to_string()),
    )
    .expect("valid branch");

    assert!(!branch.is_editable());
    assert!(branch.holds_base());
    assert_eq!(
        branch.record_local_edit("rev-L1", "rev-B1", "op-1", "sha256:1"),
        Err(BranchError::NotEditable(BranchState::Issuing))
    );

    // Digest mismatch must fail
    assert_eq!(
        branch.mark_pinned("sync.branch:br-1", &sample_digest('b')),
        Err(BranchError::DigestMismatch)
    );
    assert_eq!(branch.state, BranchState::Issuing);

    branch
        .mark_pinned("sync.branch:br-1", &digest)
        .expect("pin succeeds");
    assert!(!branch.is_editable());
    assert!(branch.holds_base());

    branch.activate().expect("activate succeeds");
    assert!(branch.is_editable());
}

#[test]
fn aborted_issuance_releases_base_and_cannot_be_edited() {
    let digest = sample_digest('c');
    let mut branch = SyncBranch::issue("br-abort", "node-2", None, "rev-B2", digest, None)
        .expect("valid branch");
    branch.abort().expect("abort succeeds");
    assert_eq!(branch.state, BranchState::Aborted);
    assert!(!branch.holds_base());
    assert!(!branch.is_editable());
}

#[test]
fn l2_survives_receipt_of_l_and_rejects_reused_operation_id() {
    let digest = sample_digest('d');
    let mut branch = SyncBranch::issue(
        "br-chain",
        "node-3",
        Some("notes.docx".to_string()),
        "rev-B",
        digest.clone(),
        None,
    )
    .expect("valid branch");
    branch
        .mark_pinned("sync.branch:br-chain", &digest)
        .expect("pin");
    branch.activate().expect("activate");

    branch
        .record_local_edit("rev-L", "rev-B", "op-L", "sha256:l")
        .expect("L");
    assert_eq!(
        branch.record_local_edit("rev-L2", "rev-L", "op-L", "sha256:l2"),
        Err(BranchError::DuplicateOperationId("op-L".to_string()))
    );

    branch
        .record_local_edit("rev-L2", "rev-L", "op-L2", "sha256:l2")
        .expect("L2");

    // Receipt for L arrives after L2 is recorded: L2 must remain unacked
    let unacked = branch.acknowledge_receipt("op-L").expect("ack L");
    assert_eq!(unacked, 1);
    assert_eq!(branch.head_local_revision(), Some("rev-L2"));

    let recomputed_from = branch.record_merge_head("rev-M");
    assert_eq!(recomputed_from, "rev-L2");
    assert_eq!(branch.merged_revision_id.as_deref(), Some("rev-M"));
}
