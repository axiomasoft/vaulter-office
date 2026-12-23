use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

pub const DATABASE_NAME: &str = "vaulter_office";
pub const MARKER_FILE: &str = ".vaulter-office-cluster";
pub const INCOMPLETE_FILE: &str = ".init-incomplete";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileState {
    New,
    IncompleteInit(String),
    Existing(OwnershipMarker),
    RecoveryRequired(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClusterRole {
    /// Administrative role used only for initial cluster setup.
    Admin,
    /// Schema owner role used only by migrations.
    SchemaOwner,
    /// Restricted application role: no CREATEDB, no CREATEROLE, no DDL.
    AppRole,
}

impl ClusterRole {
    pub fn role_name(&self) -> &'static str {
        match self {
            Self::Admin => "vaulter_admin",
            Self::SchemaOwner => "vaulter_migrator",
            Self::AppRole => "vaulter_app",
        }
    }

    pub fn can_modify_schema(&self) -> bool {
        matches!(self, Self::SchemaOwner)
    }

    pub fn is_superuser_allowed(&self) -> bool {
        matches!(self, Self::Admin)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnershipMarker {
    pub profile_id: String,
    pub cluster_id: String,
    pub pg_major: u32,
    pub schema_version: u32,
    pub socket_dir: String,
}

impl OwnershipMarker {
    pub fn to_kv_string(&self) -> String {
        format!(
            "profile_id={}\ncluster_id={}\npg_major={}\nschema_version={}\nsocket_dir={}\n",
            self.profile_id, self.cluster_id, self.pg_major, self.schema_version, self.socket_dir
        )
    }

    pub fn parse_kv(raw: &str) -> Result<Self, ClusterError> {
        let mut profile_id = None;
        let mut cluster_id = None;
        let mut pg_major = None;
        let mut schema_version = None;
        let mut socket_dir = None;

        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "profile_id" => profile_id = Some(v.trim().to_string()),
                    "cluster_id" => cluster_id = Some(v.trim().to_string()),
                    "pg_major" => {
                        pg_major = v.trim().parse::<u32>().ok();
                    }
                    "schema_version" => {
                        schema_version = v.trim().parse::<u32>().ok();
                    }
                    "socket_dir" => socket_dir = Some(v.trim().to_string()),
                    _ => {}
                }
            }
        }

        Ok(Self {
            profile_id: profile_id.ok_or_else(|| ClusterError::InvalidMarker("missing profile_id".into()))?,
            cluster_id: cluster_id.ok_or_else(|| ClusterError::InvalidMarker("missing cluster_id".into()))?,
            pg_major: pg_major.ok_or_else(|| ClusterError::InvalidMarker("missing pg_major".into()))?,
            schema_version: schema_version
                .ok_or_else(|| ClusterError::InvalidMarker("missing schema_version".into()))?,
            socket_dir: socket_dir.ok_or_else(|| ClusterError::InvalidMarker("missing socket_dir".into()))?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClusterError {
    Io(String),
    InvalidMarker(String),
    OwnershipMismatch { expected: String, actual: String },
    DataDirNotEmpty(PathBuf),
    WrongState(String),
}

impl fmt::Display for ClusterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(msg) => write!(f, "io error: {msg}"),
            Self::InvalidMarker(msg) => write!(f, "invalid ownership marker: {msg}"),
            Self::OwnershipMismatch { expected, actual } => {
                write!(f, "cluster ownership mismatch: expected {expected}, got {actual}")
            }
            Self::DataDirNotEmpty(p) => write!(f, "refusing to recreate non-empty data dir: {}", p.display()),
            Self::WrongState(msg) => write!(f, "invalid state transition: {msg}"),
        }
    }
}

impl std::error::Error for ClusterError {}

impl From<std::io::Error> for ClusterError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

#[derive(Debug, Clone)]
pub struct ClusterConfig {
    pub profile_id: String,
    pub base_dir: PathBuf,
    pub pg_major: u32,
    pub socket_dir: PathBuf,
    pub port: u16,
    pub schema_version: u32,
}

impl ClusterConfig {
    /// On Unix, PostgreSQL binds only to a private unix socket (`listen_addresses = ''`).
    /// On Windows, it binds only to loopback `127.0.0.1`.
    pub fn listen_addresses(&self) -> &'static str {
        if cfg!(windows) {
            "127.0.0.1"
        } else {
            ""
        }
    }

    pub fn paths(&self) -> ClusterPaths {
        let root = self
            .base_dir
            .join("profiles")
            .join(&self.profile_id)
            .join("postgres")
            .join(self.pg_major.to_string());
        ClusterPaths {
            data_dir: root.join("data"),
            log_dir: root.join("logs"),
            socket_dir: self.socket_dir.clone(),
            marker_path: root.join(MARKER_FILE),
            incomplete_path: root.join(INCOMPLETE_FILE),
            pg_version_path: root.join("data").join("PG_VERSION"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClusterPaths {
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
    pub socket_dir: PathBuf,
    pub marker_path: PathBuf,
    pub incomplete_path: PathBuf,
    pub pg_version_path: PathBuf,
}

pub struct ProfileStateMachine {
    config: ClusterConfig,
    running: bool,
    active_windows: usize,
}

impl ProfileStateMachine {
    pub fn new(config: ClusterConfig) -> Self {
        Self {
            config,
            running: false,
            active_windows: 0,
        }
    }

    pub fn config(&self) -> &ClusterConfig {
        &self.config
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn active_windows(&self) -> usize {
        self.active_windows
    }

    pub fn inspect(&self) -> ProfileState {
        let paths = self.config.paths();

        if paths.incomplete_path.exists() {
            let reason = fs::read_to_string(&paths.incomplete_path)
                .unwrap_or_else(|_| "unknown".to_string());
            return ProfileState::IncompleteInit(reason.trim().to_string());
        }

        let data_exists = paths.data_dir.exists();
        let marker_exists = paths.marker_path.exists();

        if !data_exists && !marker_exists {
            return ProfileState::New;
        }

        if data_exists && !paths.pg_version_path.exists() {
            return ProfileState::RecoveryRequired("missing PG_VERSION in existing data dir".into());
        }

        if data_exists && !marker_exists {
            return ProfileState::RecoveryRequired("missing ownership marker for existing data dir".into());
        }

        match fs::read_to_string(&paths.marker_path) {
            Ok(raw) => match OwnershipMarker::parse_kv(&raw) {
                Ok(marker) => {
                    if marker.profile_id != self.config.profile_id {
                        return ProfileState::RecoveryRequired(format!(
                            "marker profile_id mismatch: {}",
                            marker.profile_id
                        ));
                    }
                    if marker.pg_major != self.config.pg_major {
                        return ProfileState::RecoveryRequired(format!(
                            "marker pg_major mismatch: {}",
                            marker.pg_major
                        ));
                    }
                    ProfileState::Existing(marker)
                }
                Err(e) => ProfileState::RecoveryRequired(e.to_string()),
            },
            Err(e) => ProfileState::RecoveryRequired(format!("cannot read marker: {e}")),
        }
    }

    /// Starts initialization for a new profile. Refuses to touch a non-empty data dir.
    pub fn begin_init(&mut self, cluster_id: &str) -> Result<OwnershipMarker, ClusterError> {
        let paths = self.config.paths();
        if paths.data_dir.exists() {
            let has_entries = fs::read_dir(&paths.data_dir)?.next().is_some();
            if has_entries {
                return Err(ClusterError::DataDirNotEmpty(paths.data_dir));
            }
        }

        if let Some(parent) = paths.marker_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::create_dir_all(&paths.data_dir)?;
        fs::create_dir_all(&paths.log_dir)?;

        fs::write(&paths.incomplete_path, "initdb_started")?;
        let marker = OwnershipMarker {
            profile_id: self.config.profile_id.clone(),
            cluster_id: cluster_id.to_string(),
            pg_major: self.config.pg_major,
            schema_version: 0,
            socket_dir: self.config.socket_dir.to_string_lossy().to_string(),
        };
        fs::write(&paths.marker_path, marker.to_kv_string())?;
        Ok(marker)
    }

    /// Marks initialization as incomplete (e.g. interrupted during role grant step).
    /// Leaves existing data directory intact so it is never blindly recreated.
    pub fn mark_init_incomplete(&mut self, reason: &str) -> Result<(), ClusterError> {
        let paths = self.config.paths();
        if let Some(parent) = paths.incomplete_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&paths.incomplete_path, reason)?;
        Ok(())
    }

    /// Completes initialization after initdb, role setup, and initial migration.
    pub fn complete_init(&mut self, schema_version: u32) -> Result<OwnershipMarker, ClusterError> {
        let paths = self.config.paths();
        let raw = fs::read_to_string(&paths.marker_path)?;
        let mut marker = OwnershipMarker::parse_kv(&raw)?;
        marker.schema_version = schema_version;

        if !paths.pg_version_path.exists() {
            fs::write(&paths.pg_version_path, format!("{}\n", self.config.pg_major))?;
        }
        fs::write(&paths.marker_path, marker.to_kv_string())?;
        if paths.incomplete_path.exists() {
            fs::remove_file(&paths.incomplete_path)?;
        }
        Ok(marker)
    }

    /// Verifies cluster ownership before starting or stopping.
    pub fn verify_ownership(&self, expected_cluster_id: &str) -> Result<OwnershipMarker, ClusterError> {
        match self.inspect() {
            ProfileState::Existing(marker) => {
                if marker.cluster_id != expected_cluster_id {
                    return Err(ClusterError::OwnershipMismatch {
                        expected: expected_cluster_id.to_string(),
                        actual: marker.cluster_id,
                    });
                }
                Ok(marker)
            }
            other => Err(ClusterError::WrongState(format!("expected Existing, got {other:?}"))),
        }
    }

    pub fn attach_window(&mut self, expected_cluster_id: &str) -> Result<usize, ClusterError> {
        self.verify_ownership(expected_cluster_id)?;
        self.running = true;
        self.active_windows += 1;
        Ok(self.active_windows)
    }

    /// Detaches a window; only stops the cluster when the last window exits.
    /// Refuses to stop if ownership verification fails.
    pub fn detach_window(&mut self, expected_cluster_id: &str) -> Result<bool, ClusterError> {
        self.verify_ownership(expected_cluster_id)?;
        if self.active_windows > 0 {
            self.active_windows -= 1;
        }
        if self.active_windows == 0 {
            self.running = false;
            return Ok(true);
        }
        Ok(false)
    }

    /// Generates `pg_hba.conf` restricted to SCRAM-SHA-256 and explicit roles. Never uses `trust`.
    pub fn render_pg_hba(&self) -> String {
        let mut out = String::new();
        out.push_str("# Vaulter Office private cluster pg_hba.conf (SCRAM-SHA-256 only)\n");
        if cfg!(windows) {
            for role in [
                ClusterRole::Admin,
                ClusterRole::SchemaOwner,
                ClusterRole::AppRole,
            ] {
                out.push_str(&format!(
                    "host    {}    {}    127.0.0.1/32    scram-sha-256\n",
                    DATABASE_NAME,
                    role.role_name()
                ));
            }
        } else {
            for role in [
                ClusterRole::Admin,
                ClusterRole::SchemaOwner,
                ClusterRole::AppRole,
            ] {
                out.push_str(&format!(
                    "local   {}    {}                    scram-sha-256\n",
                    DATABASE_NAME,
                    role.role_name()
                ));
            }
        }
        out
    }

    /// Generates `postgresql.conf` fragment enforcing loopback-only or unix-socket-only access.
    pub fn render_postgresql_conf(&self) -> String {
        let listen = self.config.listen_addresses();
        let sock = self.config.socket_dir.to_string_lossy();
        if cfg!(windows) {
            format!(
                "listen_addresses = '{}'\nport = {}\npassword_encryption = 'scram-sha-256'\n",
                listen, self.config.port
            )
        } else {
            format!(
                "listen_addresses = ''\nunix_socket_directories = '{}'\npassword_encryption = 'scram-sha-256'\n",
                sock
            )
        }
    }
}

/// Checks whether a path is inside the expected base directory without following symlinks outside it.
pub fn is_confined_path(base: &Path, candidate: &Path) -> bool {
    candidate.starts_with(base)
}
