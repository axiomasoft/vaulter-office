use office_files::{
    atomic_save_with_hook, content_digest, inspect_file, recommended_policy, recover_save,
    CrashPoint, RecoveryAction, SaveError, SaveTargetKind, WritePolicy,
};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("vaulter-office-dt03-{name}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn atomic_save_replaces_and_verifies_digest() {
    let dir = temp_dir("happy");
    let target = dir.join("doc.txt");
    fs::write(&target, b"hello v1").unwrap();
    let src_digest = content_digest(b"hello v1");
    let dst_digest = content_digest(b"hello version 2");

    let outcome = atomic_save_with_hook(
        &target,
        b"hello version 2",
        &src_digest,
        WritePolicy::AtomicReplace,
        "op1",
        |_| Ok(()),
    )
    .unwrap();

    assert!(!outcome.used_copy_only);
    assert_eq!(outcome.result_digest, dst_digest);
    assert_eq!(inspect_file(&target).unwrap().digest, dst_digest);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn crash_after_prepared_preserves_original_and_stage() {
    let dir = temp_dir("crash-prepared");
    let target = dir.join("doc.txt");
    fs::write(&target, b"orig").unwrap();
    let src_digest = content_digest(b"orig");
    let dst_digest = content_digest(b"updated");

    let err = atomic_save_with_hook(
        &target,
        b"updated",
        &src_digest,
        WritePolicy::AtomicReplace,
        "op2",
        |cp| {
            if cp == CrashPoint::AfterPrepared {
                Err(SaveError::SimulatedCrash(cp))
            } else {
                Ok(())
            }
        },
    )
    .unwrap_err();
    assert!(matches!(
        err,
        SaveError::SimulatedCrash(CrashPoint::AfterPrepared)
    ));

    // Original untouched, stage exists with result digest
    assert_eq!(inspect_file(&target).unwrap().digest, src_digest);
    let stage = dir.join(".doc.txt.stage.op2");
    assert_eq!(inspect_file(&stage).unwrap().digest, dst_digest);
    assert_eq!(
        recover_save(&target, &src_digest, &dst_digest),
        RecoveryAction::ResumeFromStage
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn crash_after_replace_before_ack_finalizes_without_second_replace() {
    let dir = temp_dir("crash-ack");
    let target = dir.join("doc.txt");
    fs::write(&target, b"orig").unwrap();
    let src_digest = content_digest(b"orig");
    let dst_digest = content_digest(b"updated");

    let err = atomic_save_with_hook(
        &target,
        b"updated",
        &src_digest,
        WritePolicy::AtomicReplace,
        "op3",
        |cp| {
            if cp == CrashPoint::AfterReplaceBeforeAck {
                Err(SaveError::SimulatedCrash(cp))
            } else {
                Ok(())
            }
        },
    )
    .unwrap_err();
    assert!(matches!(
        err,
        SaveError::SimulatedCrash(CrashPoint::AfterReplaceBeforeAck)
    ));

    assert_eq!(inspect_file(&target).unwrap().digest, dst_digest);
    assert_eq!(
        recover_save(&target, &src_digest, &dst_digest),
        RecoveryAction::FinalizeReceipt
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn detects_external_tampering_with_same_size_and_mtime() {
    let dir = temp_dir("tamper");
    let target = dir.join("doc.txt");
    fs::write(&target, b"AAAA").unwrap();
    let src_digest = content_digest(b"AAAA");
    let before = inspect_file(&target).unwrap();

    let err = atomic_save_with_hook(
        &target,
        b"ZZZZ",
        &src_digest,
        WritePolicy::AtomicReplace,
        "op4",
        |cp| {
            if cp == CrashPoint::AfterPrepared {
                // Overwrite target with different bytes of the exact same length (4 bytes)
                fs::write(&target, b"BBBB").unwrap();
            }
            let _ = cp;
            Ok(())
        },
    )
    .unwrap_err();

    assert!(matches!(err, SaveError::SourceModified { .. }));
    assert_eq!(inspect_file(&target).unwrap().size, before.size);
    assert_eq!(inspect_file(&target).unwrap().digest, content_digest(b"BBBB"));
    assert_eq!(
        recover_save(&target, &src_digest, &content_digest(b"ZZZZ")),
        RecoveryAction::ConflictPreserveBoth
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shared_or_unknown_fs_uses_copy_only_policy() {
    assert_eq!(
        recommended_policy(SaveTargetKind::SharedOrUnknownFs),
        WritePolicy::CopyOnly
    );

    let dir = temp_dir("copy-only");
    let target = dir.join("doc.txt");
    fs::write(&target, b"original").unwrap();
    let src_digest = content_digest(b"original");

    let outcome = atomic_save_with_hook(
        &target,
        b"new copy",
        &src_digest,
        WritePolicy::CopyOnly,
        "op5",
        |_| Ok(()),
    )
    .unwrap();

    assert!(outcome.used_copy_only);
    assert_eq!(inspect_file(&target).unwrap().digest, src_digest);
    assert_eq!(
        inspect_file(&outcome.written_path).unwrap().digest,
        content_digest(b"new copy")
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_target_during_recovery_reports_conflict() {
    let dir = temp_dir("missing");
    let missing = dir.join("gone.txt");
    assert_eq!(
        recover_save(&missing, "fnv64:a", "fnv64:b"),
        RecoveryAction::ConflictPreserveBoth
    );
    let _ = fs::remove_dir_all(&dir);
}
