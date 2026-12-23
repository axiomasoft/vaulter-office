use office_core::{CommandDispatcher, IpcError, SessionContext};
use std::sync::Mutex;

pub struct AppState {
    pub dispatcher: Mutex<CommandDispatcher>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            dispatcher: Mutex::new(CommandDispatcher::new()),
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
