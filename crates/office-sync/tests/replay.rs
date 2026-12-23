use office_sync::{OutboxError, OutboxQueue, OutboxState, Receipt, ReceiptOutcome};

#[test]
fn dependency_order_enforces_folder_then_file_then_rename() {
    let mut q = OutboxQueue::new();
    q.enqueue("ws-1", "conn-a", "op-folder", "folder-1", None, None, "ref-1", "d1")
        .unwrap();
    q.enqueue(
        "ws-1",
        "conn-a",
        "op-file",
        "file-1",
        Some("op-folder".into()),
        None,
        "ref-2",
        "d2",
    )
    .unwrap();
    q.enqueue(
        "ws-1",
        "conn-a",
        "op-rename",
        "file-1",
        Some("op-file".into()),
        None,
        "ref-3",
        "d3",
    )
    .unwrap();

    // Cannot lease file before folder is acknowledged.
    assert_eq!(
        q.lease("ws-1", "conn-a", "op-file"),
        Err(OutboxError::DependencyNotAcknowledged("op-folder".into()))
    );

    let g1 = q.lease("ws-1", "conn-a", "op-folder").unwrap();
    q.mark_sending("ws-1", "conn-a", "op-folder", g1).unwrap();
    q.acknowledge(
        "ws-1",
        "conn-a",
        "op-folder",
        g1,
        Receipt {
            operation_id: "op-folder".into(),
            connection: "conn-a".into(),
            outcome: ReceiptOutcome::Applied,
            owner_revision: Some("rev-1".into()),
        },
    )
    .unwrap();

    let g2 = q.lease("ws-1", "conn-a", "op-file").unwrap();
    q.mark_sending("ws-1", "conn-a", "op-file", g2).unwrap();
    q.acknowledge(
        "ws-1",
        "conn-a",
        "op-file",
        g2,
        Receipt {
            operation_id: "op-file".into(),
            connection: "conn-a".into(),
            outcome: ReceiptOutcome::Applied,
            owner_revision: Some("rev-2".into()),
        },
    )
    .unwrap();

    let g3 = q.lease("ws-1", "conn-a", "op-rename").unwrap();
    q.mark_sending("ws-1", "conn-a", "op-rename", g3).unwrap();
    assert_eq!(
        q.get("ws-1", "conn-a", "op-rename").unwrap().state,
        OutboxState::Sending
    );
}

#[test]
fn payload_is_immutable_after_send_and_stale_lease_is_rejected() {
    let mut q = OutboxQueue::new();
    q.enqueue("ws-1", "conn-a", "op-1", "doc-1", None, None, "ref-1", "d1")
        .unwrap();

    // Before send, payload can be updated.
    q.replace_payload("ws-1", "conn-a", "op-1", "ref-1b", "d1b")
        .unwrap();

    let g1 = q.lease("ws-1", "conn-a", "op-1").unwrap();
    q.mark_sending("ws-1", "conn-a", "op-1", g1).unwrap();

    // After send, payload replacement is forbidden.
    assert_eq!(
        q.replace_payload("ws-1", "conn-a", "op-1", "ref-2", "d2"),
        Err(OutboxError::PayloadImmutable("op-1".into()))
    );

    // Response lost -> uncertain -> reconcile -> new lease.
    q.mark_uncertain("ws-1", "conn-a", "op-1", g1).unwrap();
    assert_eq!(q.pending_reconciliation("ws-1", "conn-a").len(), 1);

    let g2 = q.lease("ws-1", "conn-a", "op-1").unwrap();
    assert!(g2 > g1);

    // Stale worker with generation g1 cannot acknowledge.
    assert_eq!(
        q.acknowledge(
            "ws-1",
            "conn-a",
            "op-1",
            g1,
            Receipt {
                operation_id: "op-1".into(),
                connection: "conn-a".into(),
                outcome: ReceiptOutcome::Applied,
                owner_revision: Some("rev-old".into()),
            }
        ),
        Err(OutboxError::StaleLease {
            expected: g2,
            actual: g1,
        })
    );

    // Current lease g2 succeeds.
    q.mark_sending("ws-1", "conn-a", "op-1", g2).unwrap();
    q.acknowledge(
        "ws-1",
        "conn-a",
        "op-1",
        g2,
        Receipt {
            operation_id: "op-1".into(),
            connection: "conn-a".into(),
            outcome: ReceiptOutcome::Duplicate,
            owner_revision: Some("rev-1".into()),
        },
    )
    .unwrap();
    assert_eq!(
        q.get("ws-1", "conn-a", "op-1").unwrap().state,
        OutboxState::Acknowledged
    );
}

#[test]
fn connection_isolation_prevents_cross_account_ack() {
    let mut q = OutboxQueue::new();
    q.enqueue("ws-1", "conn-a", "op-1", "doc-1", None, None, "ref-1", "d1")
        .unwrap();
    let g1 = q.lease("ws-1", "conn-a", "op-1").unwrap();

    // Another account's connection cannot acknowledge conn-a's operation.
    assert_eq!(
        q.acknowledge(
            "ws-1",
            "conn-a",
            "op-1",
            g1,
            Receipt {
                operation_id: "op-1".into(),
                connection: "conn-b".into(),
                outcome: ReceiptOutcome::Applied,
                owner_revision: Some("rev-1".into()),
            }
        ),
        Err(OutboxError::WrongConnection {
            expected: "conn-a".into(),
            actual: "conn-b".into(),
        })
    );
    assert!(q.get("ws-1", "conn-b", "op-1").is_none());
}
