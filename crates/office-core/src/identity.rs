use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct AccountKey {
    pub issuer: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountRecord {
    pub account_id: String,
    pub key: AccountKey,
    pub email: String,
    pub workspace_id: String,
    pub drive_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceBinding {
    pub device_id: String,
    pub account_id: String,
    pub workspace_id: String,
    pub name: String,
    pub token_generation: u64,
    pub revoked: bool,
    pub notifications_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthRequest {
    pub state: String,
    pub issuer: String,
    pub redirect_uri: String,
    pub code_challenge: String,
    pub expires_at_epoch: u64,
    pub consumed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectMode {
    EmptyDrive,
    UploadFolder,
    AttachExistingDrive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectPreviewItem {
    pub name: String,
    pub bytes: u64,
    pub conflict: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectPreview {
    pub mode: ConnectMode,
    pub direction: &'static str,
    pub file_count: usize,
    pub total_bytes: u64,
    pub conflict_names: Vec<String>,
    pub mutated_local: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentityError {
    EmptyField(&'static str),
    UnknownState,
    ReplayedState,
    ExpiredState,
    IssuerMismatch,
    RedirectUriMismatch,
    DeviceNotFound,
    CrossWorkspaceAccess,
    DeviceRevoked,
}

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyField(field) => write!(f, "required field is empty: {field}"),
            Self::UnknownState => write!(f, "unknown authorization state"),
            Self::ReplayedState => write!(f, "authorization state already consumed"),
            Self::ExpiredState => write!(f, "authorization state expired"),
            Self::IssuerMismatch => write!(f, "authorization issuer mismatch"),
            Self::RedirectUriMismatch => write!(f, "authorization redirect_uri mismatch"),
            Self::DeviceNotFound => write!(f, "device binding not found"),
            Self::CrossWorkspaceAccess => write!(f, "cross-workspace action rejected"),
            Self::DeviceRevoked => write!(f, "device connection has been revoked"),
        }
    }
}

impl std::error::Error for IdentityError {}

#[derive(Default)]
pub struct IdentityManager {
    next_id: u64,
    auth_requests: HashMap<String, AuthRequest>,
    accounts: HashMap<AccountKey, AccountRecord>,
    devices: HashMap<String, DeviceBinding>,
}

impl IdentityManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_login(
        &mut self,
        issuer: &str,
        redirect_uri: &str,
        code_challenge: &str,
        state: &str,
        now_epoch: u64,
        ttl_epochs: u64,
    ) -> Result<AuthRequest, IdentityError> {
        if issuer.is_empty() {
            return Err(IdentityError::EmptyField("issuer"));
        }
        if redirect_uri.is_empty() {
            return Err(IdentityError::EmptyField("redirect_uri"));
        }
        if code_challenge.is_empty() {
            return Err(IdentityError::EmptyField("code_challenge"));
        }
        if state.is_empty() {
            return Err(IdentityError::EmptyField("state"));
        }
        let req = AuthRequest {
            state: state.to_string(),
            issuer: issuer.to_string(),
            redirect_uri: redirect_uri.to_string(),
            code_challenge: code_challenge.to_string(),
            expires_at_epoch: now_epoch.saturating_add(ttl_epochs.max(1)),
            consumed: false,
        };
        self.auth_requests.insert(state.to_string(), req.clone());
        Ok(req)
    }

    pub fn complete_callback(
        &mut self,
        state: &str,
        issuer: &str,
        redirect_uri: &str,
        subject: &str,
        email: &str,
        device_name: &str,
        now_epoch: u64,
    ) -> Result<(AccountRecord, DeviceBinding), IdentityError> {
        let req = self
            .auth_requests
            .get_mut(state)
            .ok_or(IdentityError::UnknownState)?;
        if req.consumed {
            return Err(IdentityError::ReplayedState);
        }
        if now_epoch > req.expires_at_epoch {
            return Err(IdentityError::ExpiredState);
        }
        if req.issuer != issuer {
            return Err(IdentityError::IssuerMismatch);
        }
        if req.redirect_uri != redirect_uri {
            return Err(IdentityError::RedirectUriMismatch);
        }
        req.consumed = true;

        let key = AccountKey {
            issuer: issuer.to_string(),
            subject: subject.to_string(),
        };
        let account = if let Some(existing) = self.accounts.get(&key) {
            existing.clone()
        } else {
            self.next_id += 1;
            let rec = AccountRecord {
                account_id: format!("acc_{}", self.next_id),
                key: key.clone(),
                email: email.to_string(),
                workspace_id: format!("ws_{}", self.next_id),
                drive_id: format!("drv_{}", self.next_id),
            };
            self.accounts.insert(key, rec.clone());
            rec
        };

        self.next_id += 1;
        let device = DeviceBinding {
            device_id: format!("dev_{}", self.next_id),
            account_id: account.account_id.clone(),
            workspace_id: account.workspace_id.clone(),
            name: device_name.to_string(),
            token_generation: 1,
            revoked: false,
            notifications_enabled: true,
        };
        self.devices.insert(device.device_id.clone(), device.clone());
        Ok((account, device))
    }

    pub fn rotate_token(&mut self, device_id: &str) -> Result<u64, IdentityError> {
        let dev = self
            .devices
            .get_mut(device_id)
            .ok_or(IdentityError::DeviceNotFound)?;
        if dev.revoked {
            return Err(IdentityError::DeviceRevoked);
        }
        dev.token_generation += 1;
        Ok(dev.token_generation)
    }

    pub fn revoke_device(&mut self, device_id: &str, workspace_id: &str) -> Result<(), IdentityError> {
        let dev = self
            .devices
            .get_mut(device_id)
            .ok_or(IdentityError::DeviceNotFound)?;
        if dev.workspace_id != workspace_id {
            return Err(IdentityError::CrossWorkspaceAccess);
        }
        dev.revoked = true;
        dev.notifications_enabled = false;
        dev.token_generation += 1;
        Ok(())
    }

    pub fn preview_connect(
        &self,
        mode: ConnectMode,
        items: &[ConnectPreviewItem],
    ) -> ConnectPreview {
        let direction = match mode {
            ConnectMode::EmptyDrive => "none",
            ConnectMode::UploadFolder => "local_to_cloud",
            ConnectMode::AttachExistingDrive => "cloud_to_local_ref",
        };
        let total_bytes = items.iter().map(|i| i.bytes).sum();
        let conflict_names = items
            .iter()
            .filter(|i| i.conflict)
            .map(|i| i.name.clone())
            .collect();
        ConnectPreview {
            mode,
            direction,
            file_count: items.len(),
            total_bytes,
            conflict_names,
            mutated_local: false,
        }
    }

    pub fn device(&self, device_id: &str) -> Option<&DeviceBinding> {
        self.devices.get(device_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_same_email_different_issuers_creates_distinct_owners() {
        let mut mgr = IdentityManager::new();
        mgr.begin_login("https://id-a.test", "vaulter://cb", "ch1", "st-a", 1, 10)
            .unwrap();
        let (acc_a, _) = mgr
            .complete_callback("st-a", "https://id-a.test", "vaulter://cb", "u1", "x@example.com", "pc", 2)
            .unwrap();

        mgr.begin_login("https://id-b.test", "vaulter://cb", "ch2", "st-b", 1, 10)
            .unwrap();
        let (acc_b, _) = mgr
            .complete_callback("st-b", "https://id-b.test", "vaulter://cb", "u1", "x@example.com", "pc", 2)
            .unwrap();

        assert_ne!(acc_a.account_id, acc_b.account_id);
        assert_ne!(acc_a.workspace_id, acc_b.workspace_id);
    }

    #[test]
    fn identity_rejects_expired_and_replayed_state() {
        let mut mgr = IdentityManager::new();
        mgr.begin_login("https://id.test", "vaulter://cb", "ch1", "st-1", 10, 5)
            .unwrap();
        let _ = mgr
            .complete_callback("st-1", "https://id.test", "vaulter://cb", "u1", "a@b.c", "pc", 12)
            .unwrap();

        assert_eq!(
            mgr.complete_callback("st-1", "https://id.test", "vaulter://cb", "u1", "a@b.c", "pc", 13)
                .unwrap_err(),
            IdentityError::ReplayedState
        );

        mgr.begin_login("https://id.test", "vaulter://cb", "ch2", "st-exp", 10, 5)
            .unwrap();
        assert_eq!(
            mgr.complete_callback("st-exp", "https://id.test", "vaulter://cb", "u1", "a@b.c", "pc", 20)
                .unwrap_err(),
            IdentityError::ExpiredState
        );
    }

    #[test]
    fn identity_preview_does_not_mutate_and_revoke_disables_notifications() {
        let mut mgr = IdentityManager::new();
        mgr.begin_login("https://id.test", "vaulter://cb", "ch1", "st-1", 1, 10)
            .unwrap();
        let (acc, dev) = mgr
            .complete_callback("st-1", "https://id.test", "vaulter://cb", "u1", "a@b.c", "pc", 2)
            .unwrap();

        let preview = mgr.preview_connect(
            ConnectMode::UploadFolder,
            &[
                ConnectPreviewItem {
                    name: "report.docx".into(),
                    bytes: 4096,
                    conflict: true,
                },
                ConnectPreviewItem {
                    name: "notes.txt".into(),
                    bytes: 1024,
                    conflict: false,
                },
            ],
        );
        assert_eq!(preview.file_count, 2);
        assert_eq!(preview.total_bytes, 5120);
        assert_eq!(preview.conflict_names, vec!["report.docx"]);
        assert!(!preview.mutated_local);

        assert_eq!(mgr.rotate_token(&dev.device_id).unwrap(), 2);
        mgr.revoke_device(&dev.device_id, &acc.workspace_id).unwrap();
        let after = mgr.device(&dev.device_id).unwrap();
        assert!(after.revoked);
        assert!(!after.notifications_enabled);
        assert_eq!(
            mgr.rotate_token(&dev.device_id).unwrap_err(),
            IdentityError::DeviceRevoked
        );
    }
}
