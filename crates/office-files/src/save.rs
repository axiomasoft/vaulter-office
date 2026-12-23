use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveTargetKind {
    LocalManaged,
    LocalExternal,
    SharedOrUnknownFs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WritePolicy {
    AtomicReplace,
    CopyOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrashPoint {
    AfterPreparing,
    AfterStageWrite,
    AfterPrepared,
    AfterReplaceBeforeAck,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAction {
    FinalizeReceipt,
    ResumeFromStage,
    ConflictPreserveBoth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileIdentity {
    pub size: u64,
    pub modified_nanos: Option<u128>,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveOutcome {
    pub written_path: PathBuf,
    pub stage_path: Option<PathBuf>,
    pub source_digest: String,
    pub result_digest: String,
    pub used_copy_only: bool,
}

#[derive(Debug)]
pub enum SaveError {
    Io(io::Error),
    DigestMismatch {
        context: &'static str,
        expected: String,
        actual: String,
    },
    SourceModified {
        expected_digest: String,
        actual_digest: String,
    },
    SimulatedCrash(CrashPoint),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(err) => write!(f, "io error: {err}"),
            Self::DigestMismatch {
                context,
                expected,
                actual,
            } => write!(f, "digest mismatch ({context}): expected {expected}, actual {actual}"),
            Self::SourceModified {
                expected_digest,
                actual_digest,
            } => write!(
                f,
                "source file modified externally: expected {expected_digest}, actual {actual_digest}"
            ),
            Self::SimulatedCrash(point) => write!(f, "simulated crash at {point:?}"),
        }
    }
}

impl std::error::Error for SaveError {}

impl From<io::Error> for SaveError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

pub fn recommended_policy(kind: SaveTargetKind) -> WritePolicy {
    match kind {
        SaveTargetKind::SharedOrUnknownFs => WritePolicy::CopyOnly,
        SaveTargetKind::LocalManaged | SaveTargetKind::LocalExternal => WritePolicy::AtomicReplace,
    }
}

/// Deterministic 64-bit hex digest (FNV-1a 64-bit + length tag) for zero-dep verification.
pub fn content_digest(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("fnv64:{hash:016x}:len:{}", bytes.len())
}

pub fn inspect_file(path: &Path) -> io::Result<FileIdentity> {
    let meta = fs::metadata(path)?;
    let modified_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos());
    let mut file = File::open(path)?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    Ok(FileIdentity {
        size: meta.len(),
        modified_nanos,
        digest: content_digest(&buf),
    })
}

fn write_and_sync(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

fn copy_path_for(target: &Path, stage_tag: &str) -> PathBuf {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let stem = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    parent.join(format!("{stem}.copy.{stage_tag}"))
}

fn stage_path_for(target: &Path, stage_tag: &str) -> PathBuf {
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let stem = target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    parent.join(format!(".{stem}.stage.{stage_tag}"))
}

/// Performs an atomic save with optional fault-injection hook at each step.
/// For `WritePolicy::CopyOnly`, writes a sibling copy and leaves `target` untouched.
pub fn atomic_save_with_hook<F>(
    target: &Path,
    new_bytes: &[u8],
    expected_source_digest: &str,
    policy: WritePolicy,
    stage_tag: &str,
    mut hook: F,
) -> Result<SaveOutcome, SaveError>
where
    F: FnMut(CrashPoint) -> Result<(), SaveError>,
{
    let result_digest = content_digest(new_bytes);
    let initial = inspect_file(target)?;

    if policy == WritePolicy::CopyOnly {
        let copy_path = copy_path_for(target, stage_tag);
        write_and_sync(&copy_path, new_bytes)?;
        let verified = inspect_file(&copy_path)?;
        if verified.digest != result_digest {
            return Err(SaveError::DigestMismatch {
                context: "copy_verify",
                expected: result_digest,
                actual: verified.digest,
            });
        }
        return Ok(SaveOutcome {
            written_path: copy_path,
            stage_path: None,
            source_digest: initial.digest,
            result_digest,
            used_copy_only: true,
        });
    }

    if initial.digest != expected_source_digest {
        return Err(SaveError::SourceModified {
            expected_digest: expected_source_digest.to_string(),
            actual_digest: initial.digest,
        });
    }

    hook(CrashPoint::AfterPreparing)?;

    let stage_path = stage_path_for(target, stage_tag);
    write_and_sync(&stage_path, new_bytes)?;
    hook(CrashPoint::AfterStageWrite)?;

    let stage_check = inspect_file(&stage_path)?;
    if stage_check.digest != result_digest {
        return Err(SaveError::DigestMismatch {
            context: "stage_verify",
            expected: result_digest,
            actual: stage_check.digest,
        });
    }
    hook(CrashPoint::AfterPrepared)?;

    // Re-check full content digest under lock before rename (catches same mtime + same size).
    let before_replace = inspect_file(target)?;
    if before_replace.digest != expected_source_digest {
        return Err(SaveError::SourceModified {
            expected_digest: expected_source_digest.to_string(),
            actual_digest: before_replace.digest,
        });
    }

    fs::rename(&stage_path, target)?;
    if let Ok(f) = File::open(target) {
        let _ = f.sync_all();
    }

    let final_check = inspect_file(target)?;
    if final_check.digest != result_digest {
        return Err(SaveError::DigestMismatch {
            context: "final_verify",
            expected: result_digest,
            actual: final_check.digest,
        });
    }

    hook(CrashPoint::AfterReplaceBeforeAck)?;

    Ok(SaveOutcome {
        written_path: target.to_path_buf(),
        stage_path: Some(stage_path),
        source_digest: expected_source_digest.to_string(),
        result_digest,
        used_copy_only: false,
    })
}

/// Determines recovery action from on-disk target digest vs recorded source/result digests.
pub fn recover_save(
    target: &Path,
    source_digest: &str,
    result_digest: &str,
) -> RecoveryAction {
    match inspect_file(target) {
        Ok(id) if id.digest == result_digest => RecoveryAction::FinalizeReceipt,
        Ok(id) if id.digest == source_digest => RecoveryAction::ResumeFromStage,
        _ => RecoveryAction::ConflictPreserveBoth,
    }
}
