use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TabState {
    Loading,
    Clean,
    Dirty,
    Saving,
    Conflict,
    Recovering,
    Sleeping,
    Failed,
}

impl TabState {
    pub fn as_str(self) -> &'static str {
        match self {
            TabState::Loading => "loading",
            TabState::Clean => "clean",
            TabState::Dirty => "dirty",
            TabState::Saving => "saving",
            TabState::Conflict => "conflict",
            TabState::Recovering => "recovering",
            TabState::Sleeping => "sleeping",
            TabState::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ViewSnapshot {
    pub generation: u64,
    pub revision_id: u64,
    pub scroll_x: f64,
    pub scroll_y: f64,
    pub zoom: f64,
    pub focus_target: Option<String>,
    pub selection: Option<String>,
}

impl Default for ViewSnapshot {
    fn default() -> Self {
        Self {
            generation: 0,
            revision_id: 0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            zoom: 1.0,
            focus_target: None,
            selection: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenMarker {
    pub workspace: String,
    pub tab_id: String,
    pub resource: String,
    pub crash_count: u32,
    pub isolated: bool,
    pub safe_frame_ready: bool,
    pub checkpoint_ready: bool,
    pub phase: String,
    pub last_error_code: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TabRecord {
    pub workspace: String,
    pub tab_id: String,
    pub resource: String,
    pub title: String,
    pub state: TabState,
    pub pinned: bool,
    pub active: bool,
    pub in_collab: bool,
    pub pending_ack: bool,
    pub favorite: bool,
    pub view: ViewSnapshot,
    pub last_confirmed_at: Option<u64>,
    pub crash_count: u32,
    pub isolated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WakeResult {
    Restored,
    Conflict { expected: u64, actual: u64 },
    AccessDenied,
    NotFound,
}

pub const ISOLATION_CRASH_THRESHOLD: u32 = 2;

#[derive(Debug, Default)]
pub struct TabStore {
    tabs: HashMap<(String, String), TabRecord>,
    markers: HashMap<(String, String), OpenMarker>,
    workspace_cache_cleared: HashMap<String, u64>,
}

impl TabStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Persist open marker before attempting to open the tab.
    pub fn open_tab(
        &mut self,
        workspace: impl Into<String>,
        tab_id: impl Into<String>,
        resource: impl Into<String>,
        title: impl Into<String>,
        revision_id: u64,
    ) -> &TabRecord {
        let ws = workspace.into();
        let id = tab_id.into();
        let res = resource.into();
        let key = (ws.clone(), id.clone());

        let existing_crashes = self.markers.get(&key).map(|m| m.crash_count).unwrap_or(0);
        let isolated = existing_crashes >= ISOLATION_CRASH_THRESHOLD;

        self.markers.insert(
            key.clone(),
            OpenMarker {
                workspace: ws.clone(),
                tab_id: id.clone(),
                resource: res.clone(),
                crash_count: existing_crashes,
                isolated,
                safe_frame_ready: false,
                checkpoint_ready: false,
                phase: if isolated {
                    "isolated".to_string()
                } else {
                    "opening".to_string()
                },
                last_error_code: None,
            },
        );

        let state = if isolated {
            TabState::Failed
        } else {
            TabState::Loading
        };

        let record = TabRecord {
            workspace: ws,
            tab_id: id,
            resource: res,
            title: title.into(),
            state,
            pinned: false,
            active: false,
            in_collab: false,
            pending_ack: false,
            favorite: false,
            view: ViewSnapshot {
                revision_id,
                ..ViewSnapshot::default()
            },
            last_confirmed_at: None,
            crash_count: existing_crashes,
            isolated,
        };

        self.tabs.entry(key).or_insert(record)
    }

    pub fn get_tab(&self, workspace: &str, tab_id: &str) -> Option<&TabRecord> {
        self.tabs.get(&(workspace.to_string(), tab_id.to_string()))
    }

    pub fn get_tab_mut(&mut self, workspace: &str, tab_id: &str) -> Option<&mut TabRecord> {
        self.tabs
            .get_mut(&(workspace.to_string(), tab_id.to_string()))
    }

    pub fn get_marker(&self, workspace: &str, tab_id: &str) -> Option<&OpenMarker> {
        self.markers
            .get(&(workspace.to_string(), tab_id.to_string()))
    }

    /// Clear open marker only after BOTH first safe frame AND first checkpoint are ready.
    pub fn mark_ready(&mut self, workspace: &str, tab_id: &str, safe_frame: bool, checkpoint: bool) -> bool {
        let key = (workspace.to_string(), tab_id.to_string());
        let mut cleared = false;
        if let Some(marker) = self.markers.get_mut(&key) {
            if safe_frame {
                marker.safe_frame_ready = true;
            }
            if checkpoint {
                marker.checkpoint_ready = true;
            }
            if marker.safe_frame_ready && marker.checkpoint_ready {
                cleared = true;
            }
        }
        if cleared {
            self.markers.remove(&key);
            if let Some(tab) = self.tabs.get_mut(&key) {
                tab.state = TabState::Clean;
            }
        }
        cleared
    }

    /// Record a tab crash. After two crashes the tab is isolated from auto-restore.
    pub fn record_crash(
        &mut self,
        workspace: &str,
        tab_id: &str,
        phase: &str,
        error_code: &str,
    ) -> bool {
        let key = (workspace.to_string(), tab_id.to_string());
        let marker = self.markers.entry(key.clone()).or_insert_with(|| {
            let resource = self
                .tabs
                .get(&key)
                .map(|t| t.resource.clone())
                .unwrap_or_default();
            OpenMarker {
                workspace: workspace.to_string(),
                tab_id: tab_id.to_string(),
                resource,
                crash_count: 0,
                isolated: false,
                safe_frame_ready: false,
                checkpoint_ready: false,
                phase: phase.to_string(),
                last_error_code: None,
            }
        });

        marker.crash_count += 1;
        marker.phase = phase.to_string();
        marker.last_error_code = Some(error_code.to_string());
        marker.isolated = marker.crash_count >= ISOLATION_CRASH_THRESHOLD;
        let isolated = marker.isolated;
        let count = marker.crash_count;

        if let Some(tab) = self.tabs.get_mut(&key) {
            tab.crash_count = count;
            tab.isolated = isolated;
            if isolated {
                tab.state = TabState::Failed;
            }
        }

        isolated
    }

    /// Tabs eligible for automatic session restoration (excludes isolated tabs).
    pub fn auto_restore_candidates(&self, workspace: &str) -> Vec<&TabRecord> {
        self.tabs
            .values()
            .filter(|t| t.workspace == workspace && !t.isolated)
            .collect()
    }

    /// Blocks silent close when a tab has unsaved changes, an in-flight save, or a conflict.
    pub fn can_close_silently(&self, workspace: &str, tab_id: &str) -> bool {
        match self.get_tab(workspace, tab_id) {
            Some(tab) => !matches!(
                tab.state,
                TabState::Dirty | TabState::Saving | TabState::Conflict
            ),
            None => true,
        }
    }

    /// Pure selection of inactive tabs eligible for hibernation.
    /// Excludes active, dirty, pinned, saving, collab, pending_ack, and non-clean states.
    pub fn select_hibernation_candidates(&self, workspace: &str, max_count: usize) -> Vec<String> {
        let mut ids: Vec<String> = self
            .tabs
            .values()
            .filter(|t| {
                t.workspace == workspace
                    && !t.active
                    && !t.pinned
                    && !t.in_collab
                    && !t.pending_ack
                    && t.state == TabState::Clean
            })
            .map(|t| t.tab_id.clone())
            .collect();
        ids.sort();
        ids.truncate(max_count);
        ids
    }

    /// Marks view generation and moves an eligible tab to Sleeping.
    pub fn hibernate_tab(&mut self, workspace: &str, tab_id: &str) -> bool {
        let key = (workspace.to_string(), tab_id.to_string());
        let Some(tab) = self.tabs.get_mut(&key) else {
            return false;
        };
        if tab.active || tab.pinned || tab.in_collab || tab.pending_ack || tab.state != TabState::Clean {
            return false;
        }
        tab.view.generation += 1;
        tab.state = TabState::Sleeping;
        true
    }

    /// Wakes a sleeping tab after verifying access and resource revision.
    pub fn wake_tab(
        &mut self,
        workspace: &str,
        tab_id: &str,
        current_revision_id: u64,
        access_granted: bool,
    ) -> WakeResult {
        let key = (workspace.to_string(), tab_id.to_string());
        let Some(tab) = self.tabs.get_mut(&key) else {
            return WakeResult::NotFound;
        };
        if !access_granted {
            tab.state = TabState::Failed;
            return WakeResult::AccessDenied;
        }
        if tab.view.revision_id != current_revision_id {
            tab.state = TabState::Conflict;
            return WakeResult::Conflict {
                expected: tab.view.revision_id,
                actual: current_revision_id,
            };
        }
        tab.state = TabState::Clean;
        WakeResult::Restored
    }

    /// Clears cached view state on workspace switch.
    pub fn switch_workspace(&mut self, from_workspace: &str) -> u64 {
        let counter = self
            .workspace_cache_cleared
            .entry(from_workspace.to_string())
            .or_insert(0);
        *counter += 1;
        *counter
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_marker_clears_only_after_safe_frame_and_checkpoint() {
        let mut store = TabStore::new();
        store.open_tab("ws1", "t1", "res1", "Doc 1", 1);
        assert!(store.get_marker("ws1", "t1").is_some());
        assert_eq!(store.get_tab("ws1", "t1").unwrap().state, TabState::Loading);

        // Only safe frame ready -> marker stays
        assert!(!store.mark_ready("ws1", "t1", true, false));
        assert!(store.get_marker("ws1", "t1").is_some());

        // Now checkpoint ready -> marker cleared and tab is Clean
        assert!(store.mark_ready("ws1", "t1", false, true));
        assert!(store.get_marker("ws1", "t1").is_none());
        assert_eq!(store.get_tab("ws1", "t1").unwrap().state, TabState::Clean);
    }

    #[test]
    fn two_crashes_isolate_tab_without_blocking_others() {
        let mut store = TabStore::new();
        store.open_tab("ws1", "bad", "res-bad", "Bad", 1);
        store.open_tab("ws1", "good", "res-good", "Good", 1);

        assert!(!store.record_crash("ws1", "bad", "opening", "ERR_PARSE"));
        assert!(store.record_crash("ws1", "bad", "opening", "ERR_PARSE"));
        assert!(store.get_tab("ws1", "bad").unwrap().isolated);
        assert_eq!(store.get_tab("ws1", "bad").unwrap().state, TabState::Failed);

        let restore = store.auto_restore_candidates("ws1");
        assert_eq!(restore.len(), 1);
        assert_eq!(restore[0].tab_id, "good");
    }

    #[test]
    fn hibernation_excludes_protected_tabs() {
        let mut store = TabStore::new();
        for id in ["active", "dirty", "pinned", "saving", "collab", "pending", "idle"] {
            store.open_tab("ws1", id, id, id, 1);
            store.mark_ready("ws1", id, true, true);
        }
        store.get_tab_mut("ws1", "active").unwrap().active = true;
        store.get_tab_mut("ws1", "dirty").unwrap().state = TabState::Dirty;
        store.get_tab_mut("ws1", "pinned").unwrap().pinned = true;
        store.get_tab_mut("ws1", "saving").unwrap().state = TabState::Saving;
        store.get_tab_mut("ws1", "collab").unwrap().in_collab = true;
        store.get_tab_mut("ws1", "pending").unwrap().pending_ack = true;

        let candidates = store.select_hibernation_candidates("ws1", 10);
        assert_eq!(candidates, vec!["idle".to_string()]);
        assert!(store.hibernate_tab("ws1", "idle"));
        assert_eq!(store.get_tab("ws1", "idle").unwrap().state, TabState::Sleeping);
        assert_eq!(store.get_tab("ws1", "idle").unwrap().view.generation, 1);
    }

    #[test]
    fn silent_close_blocked_for_dirty_saving_conflict() {
        let mut store = TabStore::new();
        store.open_tab("ws1", "t1", "r1", "T1", 1);
        store.mark_ready("ws1", "t1", true, true);
        assert!(store.can_close_silently("ws1", "t1"));

        store.get_tab_mut("ws1", "t1").unwrap().state = TabState::Dirty;
        assert!(!store.can_close_silently("ws1", "t1"));

        store.get_tab_mut("ws1", "t1").unwrap().state = TabState::Saving;
        assert!(!store.can_close_silently("ws1", "t1"));

        store.get_tab_mut("ws1", "t1").unwrap().state = TabState::Conflict;
        assert!(!store.can_close_silently("ws1", "t1"));
    }

    #[test]
    fn wake_checks_access_and_revision() {
        let mut store = TabStore::new();
        store.open_tab("ws1", "t1", "r1", "T1", 3);
        store.mark_ready("ws1", "t1", true, true);
        assert!(store.hibernate_tab("ws1", "t1"));

        assert_eq!(store.wake_tab("ws1", "t1", 3, true), WakeResult::Restored);
        assert!(store.hibernate_tab("ws1", "t1"));
        assert_eq!(
            store.wake_tab("ws1", "t1", 4, true),
            WakeResult::Conflict { expected: 3, actual: 4 }
        );
        assert_eq!(
            store.wake_tab("ws1", "t1", 3, false),
            WakeResult::AccessDenied
        );
    }
}
