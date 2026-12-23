use office_core::identity::IdentityManager;
use office_core::{CommandDispatcher, IpcError, SessionContext};
use office_files::{recommended_policy, SaveTargetKind, WritePolicy};
use office_jobs::{ExtractionLimits, SearchIndex};
use office_store::{SaveStore, TabStore};
use std::sync::Mutex;

pub struct AppState {
    pub dispatcher: Mutex<CommandDispatcher>,
    pub identity: Mutex<IdentityManager>,
    pub save_store: Mutex<SaveStore>,
    pub tab_store: Mutex<TabStore>,
    pub search_index: Mutex<SearchIndex>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            dispatcher: Mutex::new(CommandDispatcher::new()),
            identity: Mutex::new(IdentityManager::new()),
            save_store: Mutex::new(SaveStore::new()),
            tab_store: Mutex::new(TabStore::new()),
            search_index: Mutex::new(SearchIndex::new(ExtractionLimits::default())),
        }
    }
}

pub fn validate_ipc_call(
    state: &AppState,
    ctx: &SessionContext,
    command: &str,
) -> Result<(), IpcError> {
    let disp = state
        .dispatcher
        .lock()
        .map_err(|_| IpcError::UnknownCommand("state_poisoned".into()))?;
    disp.check_command(ctx, command)
}

pub fn save_policy_for_target(kind: SaveTargetKind) -> WritePolicy {
    recommended_policy(kind)
}
