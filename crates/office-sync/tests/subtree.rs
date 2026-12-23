use office_sync::{
    reconcile_node, ChangeEntry, ChangePage, LocalOverlay, PullError, PullState, ReconcileStatus,
    ServerNode,
};

fn node(id: &str, parent: Option<&str>, rev: &str, pinned: bool, deleted: bool) -> ServerNode {
    ServerNode {
        node_id: id.to_string(),
        parent_id: parent.map(str::to_string),
        name: format!("name-{id}"),
        revision: rev.to_string(),
        deleted,
        pinned,
        stale: false,
    }
}

#[test]
fn replay_page_is_idempotent_and_preserves_local_overlays() {
    let mut state = PullState::new("reader-1", "drive-1");
    state.set_local_overlay(LocalOverlay {
        node_id: "doc-1".to_string(),
        base_revision: "r7".to_string(),
        local_revision: "L8".to_string(),
        digest: "sha256:local".to_string(),
    });

    let page = ChangePage {
        entries: vec![ChangeEntry {
            feed_id: "feed-1".to_string(),
            node: node("doc-1", Some("root-a"), "r7", false, false),
        }],
        next_cursor: "c1".to_string(),
        has_more: false,
    };

    state.apply_page(&page, 100);
    assert_eq!(state.applied_feed_count(), 1);
    assert_eq!(state.pending_count(), 1);
    assert_eq!(state.checkpoint.cursor.as_deref(), Some("c1"));

    // Replaying the same page does not duplicate feeds or alter local overlay.
    state.apply_page(&page, 105);
    assert_eq!(state.applied_feed_count(), 1);
    assert_eq!(state.pending_count(), 1);
    assert_eq!(state.local_overlay("doc-1").unwrap().local_revision, "L8");
}

#[test]
fn cursor_loss_triggers_bootstrap_without_dropping_local_overlay() {
    let mut state = PullState::new("reader-1", "drive-1");
    state.checkpoint.cursor = Some("c1".to_string());
    state.set_local_overlay(LocalOverlay {
        node_id: "doc-1".to_string(),
        base_revision: "r7".to_string(),
        local_revision: "L8".to_string(),
        digest: "sha256:local".to_string(),
    });

    state.handle_cursor_loss(PullError::CursorExpired("410".to_string()));
    assert_eq!(state.checkpoint.cursor, None);
    assert!(state.checkpoint.reconcile);
    assert!(state.checkpoint.revalidate);
    assert_eq!(state.pending_count(), 1);
}

#[test]
fn subtree_reconcile_waits_for_all_roots_and_pinned_nodes() {
    let mut state = PullState::new("reader-1", "drive-1");
    state.apply_page(
        &ChangePage {
            entries: vec![
                ChangeEntry {
                    feed_id: "f1".to_string(),
                    node: node("child-a", Some("root-a"), "r1", false, false),
                },
                ChangeEntry {
                    feed_id: "f2".to_string(),
                    node: node("pinned-b", Some("root-b"), "r2", true, false),
                },
            ],
            next_cursor: "c1".to_string(),
            has_more: false,
        },
        10,
    );

    // Start subtree reconcile: pending_cursor is saved, cursor stays at c1.
    state.begin_subtree_reconcile(
        "c2",
        vec!["root-a".to_string(), "root-b".to_string()],
    );
    assert_eq!(state.checkpoint.cursor.as_deref(), Some("c1"));
    assert_eq!(state.checkpoint.pending_cursor.as_deref(), Some("c2"));
    assert!(state.server_node("child-a").unwrap().stale);
    assert!(state.server_node("pinned-b").unwrap().stale);

    // Confirming only one root must fail to advance checkpoint.
    state.confirm_root("root-a", vec![node("child-a", Some("root-a"), "r3", false, false)]);
    assert_eq!(
        state.commit_subtree_reconcile(20),
        Err(PullError::SubtreeIncomplete(vec!["root-b".to_string()]))
    );
    assert_eq!(state.checkpoint.cursor.as_deref(), Some("c1"));

    // Confirming root-b without re-verifying the pinned child still blocks commit.
    state.confirm_root("root-b", vec![]);
    assert_eq!(
        state.commit_subtree_reconcile(21),
        Err(PullError::PinnedUnverified(vec!["pinned-b".to_string()]))
    );

    // Once pinned-b is individually verified (access revoked -> removed), commit succeeds.
    state.confirm_pinned("pinned-b", false);
    assert_eq!(state.commit_subtree_reconcile(22), Ok(()));
    assert_eq!(state.checkpoint.cursor.as_deref(), Some("c2"));
    assert_eq!(state.checkpoint.pending_cursor, None);
    assert!(!state.checkpoint.reconcile);
    assert!(state.server_node("pinned-b").is_none());
}

#[test]
fn divergence_marks_needs_decision_and_forbids_background_put() {
    let remote = node("doc-1", Some("root-a"), "r9", false, false);
    let local = LocalOverlay {
        node_id: "doc-1".to_string(),
        base_revision: "r7".to_string(),
        local_revision: "L8".to_string(),
        digest: "sha256:local".to_string(),
    };

    let outcome = reconcile_node(&remote, Some(&local));
    assert_eq!(outcome.status, ReconcileStatus::NeedsDecision);
    assert!(!outcome.allow_background_put);
    assert_eq!(outcome.remote_revision.as_deref(), Some("r9"));
    assert_eq!(outcome.local_revision.as_deref(), Some("L8"));
}

#[test]
fn remote_deletion_with_local_edit_requires_decision() {
    let remote = node("doc-1", Some("root-a"), "r10", false, true);
    let local = LocalOverlay {
        node_id: "doc-1".to_string(),
        base_revision: "r7".to_string(),
        local_revision: "L8".to_string(),
        digest: "sha256:local".to_string(),
    };

    let outcome = reconcile_node(&remote, Some(&local));
    assert_eq!(outcome.status, ReconcileStatus::NeedsDecision);
    assert!(!outcome.allow_background_put);
}
