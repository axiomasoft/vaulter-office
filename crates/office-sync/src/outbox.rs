use std::collections::{HashMap, HashSet};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutboxState {
    Queued,
    Leased,
    Sending,
    Acknowledged,
    Uncertain,
    Retry,
    NeedsDecision,
    Locked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReceiptOutcome {
    Applied,
    Duplicate,
    Conflict,
    InProgress,
    Unknown,
    Rejected,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub workspace: String,
    pub connection: String,
    pub local_id: String,
    pub remote_drive: String,
    pub remote_id: String,
    pub remote_revision: Option<String>,
    pub local_base: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxEntry {
    pub workspace: String,
    pub connection: String,
    pub operation_id: String,
    pub resource: String,
    pub depends_on: Option<String>,
    pub base_remote_revision: Option<String>,
    pub payload_ref: String,
    pub digest: String,
    pub state: OutboxState,
    pub attempt: u64,
    pub lease_generation: u64,
    pub sent_once: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt {
    pub operation_id: String,
    pub connection: String,
    pub outcome: ReceiptOutcome,
    pub owner_revision: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutboxError {
    AlreadyExists(String),
    NotFound(String),
    PayloadImmutable(String),
    StaleLease { expected: u64, actual: u64 },
    DependencyNotAcknowledged(String),
    ResourceBusy(String),
    WrongConnection { expected: String, actual: String },
    InvalidTransition { from: OutboxState, to: OutboxState },
}

impl fmt::Display for OutboxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyExists(id) => write!(f, "outbox entry already exists: {id}"),
            Self::NotFound(id) => write!(f, "outbox entry not found: {id}"),
            Self::PayloadImmutable(id) => write!(f, "payload is immutable after send: {id}"),
            Self::StaleLease { expected, actual } => {
                write!(f, "stale lease generation: expected {expected}, actual {actual}")
            }
            Self::DependencyNotAcknowledged(dep) => {
                write!(f, "dependency not acknowledged: {dep}")
            }
            Self::ResourceBusy(res) => write!(f, "resource already has active sender: {res}"),
            Self::WrongConnection { expected, actual } => {
                write!(f, "connection mismatch: expected {expected}, actual {actual}")
            }
            Self::InvalidTransition { from, to } => {
                write!(f, "invalid outbox transition: {from:?} -> {to:?}")
            }
        }
    }
}

impl std::error::Error for OutboxError {}

#[derive(Default)]
pub struct OutboxQueue {
    entries: HashMap<(String, String, String), OutboxEntry>,
    receipts: HashMap<(String, String), Receipt>,
    bindings: HashMap<(String, String, String), Binding>,
    active_resources: HashSet<(String, String, String)>,
}

impl OutboxQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put_binding(&mut self, binding: Binding) {
        self.bindings.insert(
            (
                binding.workspace.clone(),
                binding.connection.clone(),
                binding.local_id.clone(),
            ),
            binding,
        );
    }

    pub fn enqueue(
        &mut self,
        workspace: impl Into<String>,
        connection: impl Into<String>,
        operation_id: impl Into<String>,
        resource: impl Into<String>,
        depends_on: Option<String>,
        base_remote_revision: Option<String>,
        payload_ref: impl Into<String>,
        digest: impl Into<String>,
    ) -> Result<OutboxEntry, OutboxError> {
        let workspace = workspace.into();
        let connection = connection.into();
        let operation_id = operation_id.into();
        let key = (workspace.clone(), connection.clone(), operation_id.clone());

        if self.entries.contains_key(&key) {
            return Err(OutboxError::AlreadyExists(operation_id));
        }

        let entry = OutboxEntry {
            workspace,
            connection,
            operation_id,
            resource: resource.into(),
            depends_on,
            base_remote_revision,
            payload_ref: payload_ref.into(),
            digest: digest.into(),
            state: OutboxState::Queued,
            attempt: 0,
            lease_generation: 0,
            sent_once: false,
        };
        self.entries.insert(key, entry.clone());
        Ok(entry)
    }

    /// Replace payload only before the entry has ever been sent.
    pub fn replace_payload(
        &mut self,
        workspace: &str,
        connection: &str,
        operation_id: &str,
        new_payload_ref: impl Into<String>,
        new_digest: impl Into<String>,
    ) -> Result<(), OutboxError> {
        let key = (
            workspace.to_string(),
            connection.to_string(),
            operation_id.to_string(),
        );
        let entry = self
            .entries
            .get_mut(&key)
            .ok_or_else(|| OutboxError::NotFound(operation_id.to_string()))?;

        if entry.sent_once || entry.state != OutboxState::Queued {
            return Err(OutboxError::PayloadImmutable(operation_id.to_string()));
        }

        entry.payload_ref = new_payload_ref.into();
        entry.digest = new_digest.into();
        Ok(())
    }

    /// Lease an entry for sending, enforcing dependency order and one active sender per resource.
    pub fn lease(
        &mut self,
        workspace: &str,
        connection: &str,
        operation_id: &str,
    ) -> Result<u64, OutboxError> {
        let key = (
            workspace.to_string(),
            connection.to_string(),
            operation_id.to_string(),
        );
        let (dep, resource, state) = {
            let entry = self
                .entries
                .get(&key)
                .ok_or_else(|| OutboxError::NotFound(operation_id.to_string()))?;
            (
                entry.depends_on.clone(),
                entry.resource.clone(),
                entry.state,
            )
        };

        if !matches!(
            state,
            OutboxState::Queued | OutboxState::Retry | OutboxState::Uncertain
        ) {
            return Err(OutboxError::InvalidTransition {
                from: state,
                to: OutboxState::Leased,
            });
        }

        if let Some(dep_id) = dep {
            let dep_key = (workspace.to_string(), connection.to_string(), dep_id.clone());
            let dep_ok = self
                .entries
                .get(&dep_key)
                .map(|e| e.state == OutboxState::Acknowledged)
                .unwrap_or(false);
            if !dep_ok {
                return Err(OutboxError::DependencyNotAcknowledged(dep_id));
            }
        }

        let res_key = (workspace.to_string(), connection.to_string(), resource.clone());
        if self.active_resources.contains(&res_key) {
            return Err(OutboxError::ResourceBusy(resource));
        }

        let entry = self.entries.get_mut(&key).unwrap();
        entry.attempt += 1;
        entry.lease_generation += 1;
        entry.state = OutboxState::Leased;
        let gen = entry.lease_generation;
        self.active_resources.insert(res_key);
        Ok(gen)
    }

    pub fn mark_sending(
        &mut self,
        workspace: &str,
        connection: &str,
        operation_id: &str,
        generation: u64,
    ) -> Result<(), OutboxError> {
        let key = (
            workspace.to_string(),
            connection.to_string(),
            operation_id.to_string(),
        );
        let entry = self
            .entries
            .get_mut(&key)
            .ok_or_else(|| OutboxError::NotFound(operation_id.to_string()))?;

        if entry.lease_generation != generation {
            return Err(OutboxError::StaleLease {
                expected: entry.lease_generation,
                actual: generation,
            });
        }
        if entry.state != OutboxState::Leased {
            return Err(OutboxError::InvalidTransition {
                from: entry.state,
                to: OutboxState::Sending,
            });
        }

        entry.state = OutboxState::Sending;
        entry.sent_once = true;
        Ok(())
    }

    /// Lost response / timeout moves a sending entry into `Uncertain` and releases the active lock.
    pub fn mark_uncertain(
        &mut self,
        workspace: &str,
        connection: &str,
        operation_id: &str,
        generation: u64,
    ) -> Result<(), OutboxError> {
        let key = (
            workspace.to_string(),
            connection.to_string(),
            operation_id.to_string(),
        );
        let entry = self
            .entries
            .get_mut(&key)
            .ok_or_else(|| OutboxError::NotFound(operation_id.to_string()))?;

        if entry.lease_generation != generation {
            return Err(OutboxError::StaleLease {
                expected: entry.lease_generation,
                actual: generation,
            });
        }
        let resource = entry.resource.clone();
        entry.state = OutboxState::Uncertain;
        self.active_resources
            .remove(&(workspace.to_string(), connection.to_string(), resource));
        Ok(())
    }

    /// Acknowledge an entry only if the lease generation matches the current active lease.
    pub fn acknowledge(
        &mut self,
        workspace: &str,
        connection: &str,
        operation_id: &str,
        generation: u64,
        receipt: Receipt,
    ) -> Result<(), OutboxError> {
        if receipt.connection != connection {
            return Err(OutboxError::WrongConnection {
                expected: connection.to_string(),
                actual: receipt.connection,
            });
        }

        let key = (
            workspace.to_string(),
            connection.to_string(),
            operation_id.to_string(),
        );
        let entry = self
            .entries
            .get_mut(&key)
            .ok_or_else(|| OutboxError::NotFound(operation_id.to_string()))?;

        if entry.lease_generation != generation {
            return Err(OutboxError::StaleLease {
                expected: entry.lease_generation,
                actual: generation,
            });
        }

        let resource = entry.resource.clone();
        entry.state = match receipt.outcome {
            ReceiptOutcome::Applied | ReceiptOutcome::Duplicate => OutboxState::Acknowledged,
            ReceiptOutcome::Conflict | ReceiptOutcome::Unknown => OutboxState::NeedsDecision,
            ReceiptOutcome::InProgress => OutboxState::Retry,
            ReceiptOutcome::Rejected => OutboxState::Locked,
        };
        self.active_resources
            .remove(&(workspace.to_string(), connection.to_string(), resource));
        self.receipts
            .insert((operation_id.to_string(), connection.to_string()), receipt);
        Ok(())
    }

    /// Entries that a restarted client must reconcile via status before sending new work.
    pub fn pending_reconciliation(&self, workspace: &str, connection: &str) -> Vec<&OutboxEntry> {
        self.entries
            .values()
            .filter(|e| {
                e.workspace == workspace
                    && e.connection == connection
                    && matches!(e.state, OutboxState::Sending | OutboxState::Uncertain)
            })
            .collect()
    }

    pub fn get(&self, workspace: &str, connection: &str, operation_id: &str) -> Option<&OutboxEntry> {
        self.entries
            .get(&(
                workspace.to_string(),
                connection.to_string(),
                operation_id.to_string(),
            ))
    }

    pub fn get_receipt(&self, operation_id: &str, connection: &str) -> Option<&Receipt> {
        self.receipts
            .get(&(operation_id.to_string(), connection.to_string()))
    }
}
