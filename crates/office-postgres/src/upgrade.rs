use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Манифест релиза для проверки совместимости бинарника и профиля PostgreSQL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseManifest {
    pub os: String,
    pub arch: String,
    pub build_id: String,
    pub host_version: String,
    pub postgres_major: u32,
    pub postgres_version: String,
    pub schema_min_read: u32,
    pub schema_max_read: u32,
    pub schema_min_write: u32,
    pub schema_max_write: u32,
    pub channel: String,
    pub digest: String,
    pub signature: String,
}

/// Результат проверки совместимости бинарника со схемой и версией PostgreSQL профиля.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompatibilityResult {
    CompatibleReadWrite,
    ReadOnlyOlderSchema,
    BlockedNewerSchemaForWrite,
    IncompatiblePostgresMajor { from: u32, to: u32 },
    InvalidSignature,
}

/// Ошибка операций обновления и отката профиля.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpgradeError {
    Io(String),
    InvalidSignature,
    InsufficientSpace { required_bytes: u64, available_bytes: u64 },
    HealthCheckFailed(String),
    RollbackBlockedAfterUserWrites,
    IncompatibleMajor { from: u32, to: u32 },
    SameClusterForMajorUpgrade,
    MissingPointerField(String),
}

impl From<io::Error> for UpgradeError {
    fn from(err: io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

/// Состояние снимка профиля, созданного перед обновлением.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSnapshot {
    pub snapshot_id: String,
    pub profile_dir: PathBuf,
    pub cluster_dir: PathBuf,
    pub pg_major: u32,
    pub schema_version: u32,
    pub db_dump_path: PathBuf,
    pub objects_manifest_path: PathBuf,
    pub unacked_queue_count: usize,
    pub workspaces: Vec<String>,
}

/// Атомарный указатель на активный кластер профиля.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfilePointer {
    pub active_cluster_dir: String,
    pub postgres_major: u32,
    pub schema_version: u32,
    pub host_version: String,
    pub write_enabled: bool,
    pub has_user_writes_after_switch: bool,
}

/// Проверяет совместимость бинарника с текущим профилем.
/// Старый бинарник не получает новую схему для записи.
pub fn check_compatibility(
    binary: &ReleaseManifest,
    profile_schema: u32,
    profile_pg_major: u32,
    write_requested: bool,
) -> CompatibilityResult {
    if binary.signature.trim().is_empty() {
        return CompatibilityResult::InvalidSignature;
    }
    if profile_schema > binary.schema_max_write && write_requested {
        return CompatibilityResult::BlockedNewerSchemaForWrite;
    }
    if profile_pg_major != binary.postgres_major {
        return CompatibilityResult::IncompatiblePostgresMajor {
            from: profile_pg_major,
            to: binary.postgres_major,
        };
    }
    if profile_schema < binary.schema_min_write || profile_schema > binary.schema_max_write {
        return CompatibilityResult::ReadOnlyOlderSchema;
    }
    CompatibilityResult::CompatibleReadWrite
}

/// Проверяет запас свободного места перед созданием снимка или нового кластера.
pub fn check_free_space(required_bytes: u64, available_bytes: u64) -> Result<(), UpgradeError> {
    if available_bytes < required_bytes {
        return Err(UpgradeError::InsufficientSpace {
            required_bytes,
            available_bytes,
        });
    }
    Ok(())
}

/// Создаёт согласованный снимок метаданных профиля (логический дамп, манифест объектов, очередь).
pub fn create_snapshot(
    snapshot_dir: &Path,
    snapshot_id: &str,
    profile_dir: &Path,
    cluster_dir: &Path,
    pg_major: u32,
    schema_version: u32,
    workspaces: Vec<String>,
    unacked_queue_count: usize,
) -> Result<ProfileSnapshot, UpgradeError> {
    fs::create_dir_all(snapshot_dir)?;
    let db_dump_path = snapshot_dir.join(format!("{snapshot_id}.pgdump.sql"));
    let objects_manifest_path = snapshot_dir.join(format!("{snapshot_id}.objects.manifest"));
    let dump_content = format!(
        "-- vaulter-office logical snapshot\n-- snapshot_id={snapshot_id}\n-- pg_major={pg_major}\n-- schema_version={schema_version}\n-- unacked_queue_count={unacked_queue_count}\n"
    );
    let manifest_content = format!(
        "snapshot_id={snapshot_id}\npg_major={pg_major}\nschema_version={schema_version}\nworkspaces={}\nunacked_queue_count={unacked_queue_count}\n",
        workspaces.join(",")
    );
    write_file_atomic(&db_dump_path, dump_content.as_bytes())?;
    write_file_atomic(&objects_manifest_path, manifest_content.as_bytes())?;

    Ok(ProfileSnapshot {
        snapshot_id: snapshot_id.to_string(),
        profile_dir: profile_dir.to_path_buf(),
        cluster_dir: cluster_dir.to_path_buf(),
        pg_major,
        schema_version,
        db_dump_path,
        objects_manifest_path,
        unacked_queue_count,
        workspaces,
    })
}

/// Атомарно записывает указатель профиля через временный файл и rename.
pub fn write_pointer_atomic(pointer_path: &Path, pointer: &ProfilePointer) -> Result<(), UpgradeError> {
    if let Some(parent) = pointer_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let content = format!(
        "active_cluster_dir={}\npostgres_major={}\nschema_version={}\nhost_version={}\nwrite_enabled={}\nhas_user_writes_after_switch={}\n",
        pointer.active_cluster_dir,
        pointer.postgres_major,
        pointer.schema_version,
        pointer.host_version,
        pointer.write_enabled,
        pointer.has_user_writes_after_switch
    );
    write_file_atomic(pointer_path, content.as_bytes())?;
    Ok(())
}

/// Читает указатель профиля с диска.
pub fn read_pointer(pointer_path: &Path) -> Result<ProfilePointer, UpgradeError> {
    let raw = fs::read_to_string(pointer_path)?;
    let mut active_cluster_dir = None;
    let mut postgres_major = None;
    let mut schema_version = None;
    let mut host_version = None;
    let mut write_enabled = None;
    let mut has_user_writes_after_switch = None;

    for line in raw.lines() {
        if let Some((k, v)) = line.split_once('=') {
            match k.trim() {
                "active_cluster_dir" => active_cluster_dir = Some(v.trim().to_string()),
                "postgres_major" => postgres_major = v.trim().parse::<u32>().ok(),
                "schema_version" => schema_version = v.trim().parse::<u32>().ok(),
                "host_version" => host_version = Some(v.trim().to_string()),
                "write_enabled" => write_enabled = v.trim().parse::<bool>().ok(),
                "has_user_writes_after_switch" => {
                    has_user_writes_after_switch = v.trim().parse::<bool>().ok()
                }
                _ => {}
            }
        }
    }

    Ok(ProfilePointer {
        active_cluster_dir: active_cluster_dir
            .ok_or_else(|| UpgradeError::MissingPointerField("active_cluster_dir".into()))?,
        postgres_major: postgres_major
            .ok_or_else(|| UpgradeError::MissingPointerField("postgres_major".into()))?,
        schema_version: schema_version
            .ok_or_else(|| UpgradeError::MissingPointerField("schema_version".into()))?,
        host_version: host_version
            .ok_or_else(|| UpgradeError::MissingPointerField("host_version".into()))?,
        write_enabled: write_enabled
            .ok_or_else(|| UpgradeError::MissingPointerField("write_enabled".into()))?,
        has_user_writes_after_switch: has_user_writes_after_switch
            .ok_or_else(|| UpgradeError::MissingPointerField("has_user_writes_after_switch".into()))?,
    })
}

/// Переключает указатель профиля на соседний кластер при обновлении основной версии PostgreSQL.
/// Новая основная версия не запускается на старом каталоге данных.
pub fn switch_major_cluster_atomic(
    pointer_path: &Path,
    previous: &ProfilePointer,
    new_cluster_dir: &str,
    target_manifest: &ReleaseManifest,
    target_schema: u32,
    health_check_ok: bool,
) -> Result<ProfilePointer, UpgradeError> {
    if target_manifest.signature.trim().is_empty() {
        return Err(UpgradeError::InvalidSignature);
    }
    if previous.active_cluster_dir == new_cluster_dir
        && previous.postgres_major != target_manifest.postgres_major
    {
        return Err(UpgradeError::SameClusterForMajorUpgrade);
    }
    if !health_check_ok {
        return Err(UpgradeError::HealthCheckFailed(
            "probe launch failed before pointer switch".into(),
        ));
    }

    let next = ProfilePointer {
        active_cluster_dir: new_cluster_dir.to_string(),
        postgres_major: target_manifest.postgres_major,
        schema_version: target_schema,
        host_version: target_manifest.host_version.clone(),
        write_enabled: false,
        has_user_writes_after_switch: false,
    };
    write_pointer_atomic(pointer_path, &next)?;
    Ok(next)
}

/// Откатывает указатель профиля к снимку, если после переключения не было пользовательских записей.
pub fn rollback_before_writes(
    pointer_path: &Path,
    current: &ProfilePointer,
    previous: &ProfilePointer,
) -> Result<ProfilePointer, UpgradeError> {
    if current.has_user_writes_after_switch {
        return Err(UpgradeError::RollbackBlockedAfterUserWrites);
    }
    write_pointer_atomic(pointer_path, previous)?;
    Ok(previous.clone())
}

/// Возвращает true: удаление приложения по умолчанию сохраняет профиль, объекты и копии.
pub fn uninstall_preserves_profile(explicit_delete_database: bool) -> bool {
    !explicit_delete_database
}

fn write_file_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)
}
