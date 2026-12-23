pub mod identity;

use std::collections::HashMap;
use std::fmt;

pub const ALLOWED_COMMANDS: &[&str] = &[
    "sessionDescribe",
    "openResource",
    "readChunk",
    "closeHandle",
    "checkpointDraft",
    "executeCommand",
    "getOperation",
    "startJob",
    "cancelJob",
    "subscribeEvents",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionContext {
    pub window_id: String,
    pub session_id: String,
    pub epoch: u64,
    pub profile_id: String,
    pub workspace_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandleGrant {
    pub session_id: String,
    pub profile_id: String,
    pub issued_epoch: u64,
    pub token: String,
    pub window_id: String,
    pub workspace_id: String,
    pub rights: String,
    pub display_name: String,
    pub file_identity: String,
    pub expires_at_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationReceipt {
    pub operation_id: String,
    pub profile_id: String,
    pub workspace_id: String,
    pub epoch: u64,
    pub committed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IpcError {
    UnknownCommand(String),
    StaleHandle(String),
    CrossWindowAccess,
    CrossWorkspaceAccess,
    ExpiredHandle,
    InvalidEpoch,
    EmptyField(&'static str),
}

impl fmt::Display for IpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCommand(cmd) => write!(f, "unknown IPC command: {cmd}"),
            Self::StaleHandle(tok) => write!(f, "stale or closed handle: {tok}"),
            Self::CrossWindowAccess => write!(f, "handle belongs to another window"),
            Self::CrossWorkspaceAccess => write!(f, "handle belongs to another workspace"),
            Self::ExpiredHandle => write!(f, "handle has expired"),
            Self::InvalidEpoch => write!(f, "invalid session epoch"),
            Self::EmptyField(field) => write!(f, "required field is empty: {field}"),
        }
    }
}

impl std::error::Error for IpcError {}

pub fn is_allowed_command(command: &str) -> bool {
    ALLOWED_COMMANDS.contains(&command)
}

pub fn validate_session(ctx: &SessionContext) -> Result<(), IpcError> {
    if ctx.window_id.is_empty() {
        return Err(IpcError::EmptyField("window_id"));
    }
    if ctx.session_id.is_empty() {
        return Err(IpcError::EmptyField("session_id"));
    }
    if ctx.profile_id.is_empty() {
        return Err(IpcError::EmptyField("profile_id"));
    }
    if ctx.workspace_id.is_empty() {
        return Err(IpcError::EmptyField("workspace_id"));
    }
    if ctx.epoch == 0 {
        return Err(IpcError::InvalidEpoch);
    }
    Ok(())
}

#[derive(Default)]
pub struct HandleStore {
    next_id: u64,
    handles: HashMap<String, HandleGrant>,
}

impl HandleStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn open_resource(
        &mut self,
        ctx: &SessionContext,
        display_name: &str,
        file_identity: &str,
        rights: &str,
        ttl_epochs: u64,
    ) -> Result<HandleGrant, IpcError> {
        validate_session(ctx)?;
        self.next_id += 1;
        let token = format!("h_{}_{}", ctx.epoch, self.next_id);
        let grant = HandleGrant {
            session_id: ctx.session_id.clone(),
            profile_id: ctx.profile_id.clone(),
            issued_epoch: ctx.epoch,
            token: token.clone(),
            window_id: ctx.window_id.clone(),
            workspace_id: ctx.workspace_id.clone(),
            rights: rights.to_string(),
            display_name: display_name.to_string(),
            file_identity: file_identity.to_string(),
            expires_at_epoch: ctx.epoch.saturating_add(ttl_epochs.max(1)),
        };
        self.handles.insert(token, grant.clone());
        Ok(grant)
    }

    pub fn resolve_handle(&self, ctx: &SessionContext, token: &str) -> Result<&HandleGrant, IpcError> {
        validate_session(ctx)?;
        let grant = self
            .handles
            .get(token)
            .ok_or_else(|| IpcError::StaleHandle(token.to_string()))?;
        if grant.window_id != ctx.window_id {
            return Err(IpcError::CrossWindowAccess);
        }
        if grant.workspace_id != ctx.workspace_id {
            return Err(IpcError::CrossWorkspaceAccess);
        }
        if ctx.epoch > grant.expires_at_epoch {
            return Err(IpcError::ExpiredHandle);
        }
        if grant.session_id != ctx.session_id || grant.profile_id != ctx.profile_id
            || grant.issued_epoch != ctx.epoch {
            return Err(IpcError::StaleHandle(token.into()));
        }
        Ok(grant)
    }

    pub fn close_handle(&mut self, ctx: &SessionContext, token: &str) -> Result<(), IpcError> {
        let _ = self.resolve_handle(ctx, token)?;
        self.handles.remove(token);
        Ok(())
    }

    pub fn release_window(&mut self, window_id: &str) {
        self.handles.retain(|_, g| g.window_id != window_id);
    }

    pub fn release_workspace(&mut self, workspace_id: &str) {
        self.handles.retain(|_, g| g.workspace_id != workspace_id);
    }

    pub fn active_count(&self) -> usize {
        self.handles.len()
    }
}

pub struct CommandDispatcher {
    handles: HandleStore,
    receipts: HashMap<(String, String, u64, String), OperationReceipt>,
}

impl Default for CommandDispatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandDispatcher {
    pub fn new() -> Self {
        Self {
            handles: HandleStore::new(),
            receipts: HashMap::new(),
        }
    }

    pub fn check_command(&self, ctx: &SessionContext, command: &str) -> Result<(), IpcError> {
        if !is_allowed_command(command) {
            return Err(IpcError::UnknownCommand(command.to_string()));
        }
        validate_session(ctx)
    }

    pub fn handles_mut(&mut self) -> &mut HandleStore {
        &mut self.handles
    }

    pub fn record_receipt(&mut self, receipt: OperationReceipt) {
        let key = (
            receipt.profile_id.clone(), receipt.workspace_id.clone(),
            receipt.epoch, receipt.operation_id.clone(),
        );
        self.receipts.insert(key, receipt);
    }

    pub fn get_receipt(&self, ctx: &SessionContext, operation_id: &str) -> Option<&OperationReceipt> {
        self.receipts.get(&(
            ctx.profile_id.clone(), ctx.workspace_id.clone(), ctx.epoch, operation_id.into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(window: &str, workspace: &str, epoch: u64) -> SessionContext {
        SessionContext {
            window_id: window.to_string(),
            session_id: "sess-1".to_string(),
            epoch,
            profile_id: "prof-1".to_string(),
            workspace_id: workspace.to_string(),
        }
    }

    #[test]
    fn rejects_unknown_command() {
        let disp = CommandDispatcher::new();
        let err = disp.check_command(&ctx("main", "ws-1", 1), "execShell").unwrap_err();
        assert!(matches!(err, IpcError::UnknownCommand(_)));
        assert!(disp.check_command(&ctx("main", "ws-1", 1), "openResource").is_ok());
    }

    #[test]
    fn handle_enforces_window_workspace_and_expiry() {
        let mut store = HandleStore::new();
        let c1 = ctx("main", "ws-1", 1);
        let grant = store
            .open_resource(&c1, "doc.txt", "inode:42", "read", 2)
            .unwrap();

        assert!(store.resolve_handle(&c1, &grant.token).is_ok());
        assert!(matches!(
            store.resolve_handle(&ctx("other", "ws-1", 1), &grant.token),
            Err(IpcError::CrossWindowAccess)
        ));
        assert!(matches!(
            store.resolve_handle(&ctx("main", "ws-2", 1), &grant.token),
            Err(IpcError::CrossWorkspaceAccess)
        ));
        assert!(matches!(
            store.resolve_handle(&ctx("main", "ws-1", 5), &grant.token),
            Err(IpcError::ExpiredHandle)
        ));

        let mut other = c1.clone();
        other.session_id = "another".into();
        assert!(store.resolve_handle(&other, &grant.token).is_err());
        assert!(store.resolve_handle(&ctx("main", "ws-1", 2), &grant.token).is_err());
        store.close_handle(&c1, &grant.token).unwrap();
        assert!(matches!(
            store.resolve_handle(&c1, &grant.token),
            Err(IpcError::StaleHandle(_))
        ));
    }

    #[test]
    fn release_workspace_clears_only_matching_handles() {
        let mut store = HandleStore::new();
        let _ = store.open_resource(&ctx("main", "ws-1", 1), "a", "id:a", "read", 5).unwrap();
        let _ = store.open_resource(&ctx("main", "ws-2", 1), "b", "id:b", "read", 5).unwrap();
        assert_eq!(store.active_count(), 2);

        store.release_workspace("ws-1");
        assert_eq!(store.active_count(), 1);
    }

    #[test]
    fn records_operation_receipt_for_recovery() {
        let mut disp = CommandDispatcher::new();
        disp.record_receipt(OperationReceipt {
            operation_id: "op-1".into(),
            profile_id: "prof-1".into(),
            workspace_id: "ws-1".into(),
            epoch: 3,
            committed: true,
        });
        assert!(disp.get_receipt(&ctx("main", "ws-1", 3), "op-1").unwrap().committed);
        assert!(disp.get_receipt(&ctx("main", "ws-2", 3), "op-1").is_none());
    }
}
