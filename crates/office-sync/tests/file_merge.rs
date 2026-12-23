use office_sync::{compare_file_merge, FileConflict, FileMergeContext, FileMergeDecision, FileSnapshot};

fn snap(id: &str, name: &str, parent: &str, blob: &str, deleted: bool) -> FileSnapshot {
    FileSnapshot {
        id: id.to_string(),
        name: name.to_string(),
        parent: parent.to_string(),
        blob: blob.to_string(),
        deleted,
    }
}

fn assert_case(
    id: &str,
    base: FileSnapshot,
    local: FileSnapshot,
    remote: FileSnapshot,
    ctx: FileMergeContext,
    expected_decision: FileMergeDecision,
    expected_reason: Option<&str>,
    expected_candidate: Option<FileSnapshot>,
    expected_conflict_code: Option<&str>,
) {
    let base_before = base.clone();
    let local_before = local.clone();
    let remote_before = remote.clone();

    let actual = compare_file_merge(&base, &local, &remote, &ctx);
    let repeated = compare_file_merge(&base, &local, &remote, &ctx);

    assert_eq!(base, base_before, "{id}: base mutated");
    assert_eq!(local, local_before, "{id}: local mutated");
    assert_eq!(remote, remote_before, "{id}: remote mutated");
    assert_eq!(actual, repeated, "{id}: non-deterministic result");

    assert_eq!(actual.decision, expected_decision, "{id}: decision");
    assert_eq!(actual.reason.as_deref(), expected_reason, "{id}: reason");
    assert_eq!(actual.candidate, expected_candidate, "{id}: candidate");
    let expected_conflicts = expected_conflict_code
        .map(|code| vec![FileConflict { code: code.to_string() }])
        .unwrap_or_default();
    assert_eq!(actual.conflicts, expected_conflicts, "{id}: conflicts");
    assert!(actual.losses.is_empty(), "{id}: losses");
}

#[test]
fn mg08_all_20_contract_cases_match_expected() {
    let b = || snap("f7", "Смета.bin", "p1", "a", false);
    let d = FileMergeContext::default;

    // MG08-01: blob edit vs rename -> merge
    assert_case(
        "MG08-01",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        snap("f7", "Смета 2.bin", "p1", "a", false),
        d(),
        FileMergeDecision::Merge,
        None,
        Some(snap("f7", "Смета 2.bin", "p1", "b", false)),
        None,
    );

    // MG08-02: rename vs move -> merge
    assert_case(
        "MG08-02",
        b(),
        snap("f7", "Новая.bin", "p1", "a", false),
        snap("f7", "Смета.bin", "p2", "a", false),
        d(),
        FileMergeDecision::Merge,
        None,
        Some(snap("f7", "Новая.bin", "p2", "a", false)),
        None,
    );

    // MG08-03: binary diverged -> copy
    assert_case(
        "MG08-03",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        snap("f7", "Смета.bin", "p1", "c", false),
        d(),
        FileMergeDecision::Copy,
        Some("binary_diverged"),
        None,
        None,
    );

    // MG08-04: local edit vs remote delete -> conflict delete_edit
    assert_case(
        "MG08-04",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        snap("f7", "Смета.bin", "p1", "a", true),
        d(),
        FileMergeDecision::Conflict,
        Some("delete_edit"),
        None,
        Some("delete_edit"),
    );

    // MG08-05: local delete vs remote edit -> conflict delete_edit
    assert_case(
        "MG08-05",
        b(),
        snap("f7", "Смета.bin", "p1", "a", true),
        snap("f7", "Смета.bin", "p1", "c", false),
        d(),
        FileMergeDecision::Conflict,
        Some("delete_edit"),
        None,
        Some("delete_edit"),
    );

    // MG08-06: both deleted -> noop
    assert_case(
        "MG08-06",
        b(),
        snap("f7", "Смета.bin", "p1", "a", true),
        snap("f7", "Смета.bin", "p1", "a", true),
        d(),
        FileMergeDecision::Noop,
        None,
        None,
        None,
    );

    // MG08-07: both identical edit -> noop
    assert_case(
        "MG08-07",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        snap("f7", "Смета.bin", "p1", "b", false),
        d(),
        FileMergeDecision::Noop,
        None,
        None,
        None,
    );

    // MG08-08: rename vs rename -> conflict
    assert_case(
        "MG08-08",
        b(),
        snap("f7", "A", "p1", "a", false),
        snap("f7", "B", "p1", "a", false),
        d(),
        FileMergeDecision::Conflict,
        Some("rename_rename"),
        None,
        Some("rename_rename"),
    );

    // MG08-09: move vs move -> conflict
    assert_case(
        "MG08-09",
        b(),
        snap("f7", "Смета.bin", "p2", "a", false),
        snap("f7", "Смета.bin", "p3", "a", false),
        d(),
        FileMergeDecision::Conflict,
        Some("move_move"),
        None,
        Some("move_move"),
    );

    // MG08-10: replaced identity -> copy
    assert_case(
        "MG08-10",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        snap("f8", "Смета.bin", "p1", "a", false),
        d(),
        FileMergeDecision::Copy,
        Some("replaced_identity"),
        None,
        None,
    );

    // MG08-11: revoked access -> blocked
    assert_case(
        "MG08-11",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        b(),
        FileMergeContext {
            access: Some(false),
            ..d()
        },
        FileMergeDecision::Blocked,
        Some("revoked"),
        None,
        None,
    );

    // MG08-12: destination denied -> blocked
    assert_case(
        "MG08-12",
        b(),
        snap("f7", "Смета.bin", "p2", "a", false),
        b(),
        FileMergeContext {
            target_writable: Some(false),
            ..d()
        },
        FileMergeDecision::Blocked,
        Some("destination_denied"),
        None,
        None,
    );

    // MG08-13: copy denied -> blocked
    assert_case(
        "MG08-13",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        snap("f7", "Смета.bin", "p1", "c", false),
        FileMergeContext {
            export: Some(false),
            ..d()
        },
        FileMergeDecision::Blocked,
        Some("copy_denied"),
        None,
        None,
    );

    // MG08-14: target name occupied -> conflict
    assert_case(
        "MG08-14",
        b(),
        snap("f7", "а.bin", "p1", "a", false),
        b(),
        FileMergeContext {
            target_occupied: Some(true),
            ..d()
        },
        FileMergeDecision::Conflict,
        Some("name_occupied"),
        None,
        Some("name_occupied"),
    );

    // MG08-15: cross drive -> copy
    assert_case(
        "MG08-15",
        b(),
        snap("f7", "Смета.bin", "d2", "a", false),
        b(),
        FileMergeContext {
            cross_drive: Some(true),
            ..d()
        },
        FileMergeDecision::Copy,
        Some("cross_drive"),
        None,
        None,
    );

    // MG08-16: missing volume -> blocked
    assert_case(
        "MG08-16",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        b(),
        FileMergeContext {
            volume: Some("missing".to_string()),
            ..d()
        },
        FileMergeDecision::Blocked,
        Some("unavailable"),
        None,
        None,
    );

    // MG08-17: retention hold -> blocked
    assert_case(
        "MG08-17",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        snap("f7", "Смета.bin", "p1", "a", true),
        FileMergeContext {
            held: Some(true),
            ..d()
        },
        FileMergeDecision::Blocked,
        Some("retention"),
        None,
        None,
    );

    // MG08-18: invalid digest -> blocked
    assert_case(
        "MG08-18",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        b(),
        FileMergeContext {
            digest_verified: Some(false),
            ..d()
        },
        FileMergeDecision::Blocked,
        Some("invalid_digest"),
        None,
        None,
    );

    // MG08-19: revalidate new policy -> blocked
    assert_case(
        "MG08-19",
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        snap("f7", "Смета.bin", "p2", "a", false),
        FileMergeContext {
            new_policy_verified: Some(false),
            ..d()
        },
        FileMergeDecision::Blocked,
        Some("revalidate"),
        None,
        None,
    );

    // MG08-20: local unchanged vs remote edit -> noop
    assert_case(
        "MG08-20",
        b(),
        b(),
        snap("f7", "Смета.bin", "p1", "b", false),
        d(),
        FileMergeDecision::Noop,
        None,
        None,
        None,
    );
}
