use std::collections::{HashMap, HashSet};
use std::fmt;

/// Checkpoint state persisted per `(reader_id, drive_id)` pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncCheckpoint {
    pub reader_id: String,
    pub drive_id: String,
    pub cursor: Option<String>,
    pub pending_cursor: Option<String>,
    pub reconcile: bool,
    pub revalidate: bool,
    pub key_generation: u64,
    pub last_successful_pull: Option<u64>,
}

impl SyncCheckpoint {
    pub fn new(reader_id: impl Into<String>, drive_id: impl Into<String>) -> Self {
        Self {
            reader_id: reader_id.into(),
            drive_id: drive_id.into(),
            cursor: None,
            pending_cursor: None,
            reconcile: false,
            revalidate: false,
            key_generation: 0,
            last_successful_pull: None,
        }
    }
}

/// Confirmed server snapshot row (separate from local overlay).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerNode {
    pub node_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub revision: String,
    pub deleted: bool,
    pub pinned: bool,
    pub stale: bool,
}

/// Unconfirmed local edit layered on top of a base revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalOverlay {
    pub node_id: String,
    pub base_revision: String,
    pub local_revision: String,
    pub digest: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeEntry {
    pub feed_id: String,
    pub node: ServerNode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangePage {
    pub entries: Vec<ChangeEntry>,
    pub next_cursor: String,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullError {
    InvalidCursor(String),
    CursorExpired(String),
    SubtreeIncomplete(Vec<String>),
    PinnedUnverified(Vec<String>),
}

impl fmt::Display for PullError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCursor(msg) => write!(f, "invalid cursor: {msg}"),
            Self::CursorExpired(msg) => write!(f, "cursor expired: {msg}"),
            Self::SubtreeIncomplete(roots) => {
                write!(f, "subtree reconcile incomplete for roots: {roots:?}")
            }
            Self::PinnedUnverified(nodes) => {
                write!(f, "pinned nodes not re-verified: {nodes:?}")
            }
        }
    }
}

impl std::error::Error for PullError {}

/// In-memory transactional model of the separated server read model and checkpoint.
#[derive(Debug, Clone)]
pub struct PullState {
    pub checkpoint: SyncCheckpoint,
    server_projection: HashMap<String, ServerNode>,
    local_overlays: HashMap<String, LocalOverlay>,
    applied_feeds: HashSet<String>,
    pending_roots: HashSet<String>,
    confirmed_roots: HashSet<String>,
    confirmed_pinned: HashSet<String>,
}

impl PullState {
    pub fn new(reader_id: impl Into<String>, drive_id: impl Into<String>) -> Self {
        Self {
            checkpoint: SyncCheckpoint::new(reader_id, drive_id),
            server_projection: HashMap::new(),
            local_overlays: HashMap::new(),
            applied_feeds: HashSet::new(),
            pending_roots: HashSet::new(),
            confirmed_roots: HashSet::new(),
            confirmed_pinned: HashSet::new(),
        }
    }

    pub fn set_local_overlay(&mut self, overlay: LocalOverlay) {
        self.local_overlays
            .insert(overlay.node_id.clone(), overlay);
    }

    pub fn local_overlay(&self, node_id: &str) -> Option<&LocalOverlay> {
        self.local_overlays.get(node_id)
    }

    pub fn server_node(&self, node_id: &str) -> Option<&ServerNode> {
        self.server_projection.get(node_id)
    }

    pub fn server_nodes(&self) -> impl Iterator<Item = &ServerNode> {
        self.server_projection.values()
    }

    pub fn pending_count(&self) -> usize {
        self.local_overlays.len()
    }

    pub fn applied_feed_count(&self) -> usize {
        self.applied_feeds.len()
    }

    /// Apply a page atomically into the server projection and advance `cursor`.
    /// Empty continuation pages are valid. Replaying already-applied feeds is
    /// idempotent and never changes local overlays (B and L).
    pub fn apply_page(&mut self, page: &ChangePage, pulled_at: u64) {
        for entry in &page.entries {
            if self.applied_feeds.insert(entry.feed_id.clone()) {
                let mut node = entry.node.clone();
                node.stale = false;
                self.server_projection.insert(node.node_id.clone(), node);
            }
        }
        self.checkpoint.cursor = Some(page.next_cursor.clone());
        self.checkpoint.last_successful_pull = Some(pulled_at);
    }

    /// Handle cursor loss (`400 invalid_cursor` or `410 cursor_expired`) by
    /// triggering a new bootstrap without clearing local overlays (B and L).
    pub fn handle_cursor_loss(&mut self, _err: PullError) {
        self.checkpoint.cursor = None;
        self.checkpoint.pending_cursor = None;
        self.checkpoint.reconcile = true;
        self.checkpoint.revalidate = true;
    }

    /// Begin a subtree reconciliation: hide stale children under `roots`,
    /// persist `pending_cursor`, and keep `cursor` untouched until every root
    /// and pinned node is confirmed.
    pub fn begin_subtree_reconcile(
        &mut self,
        pending_cursor: impl Into<String>,
        roots: impl IntoIterator<Item = String>,
    ) {
        self.checkpoint.pending_cursor = Some(pending_cursor.into());
        self.checkpoint.reconcile = true;
        self.checkpoint.revalidate = true;
        self.pending_roots = roots.into_iter().collect();
        self.confirmed_roots.clear();
        self.confirmed_pinned.clear();

        let root_set = self.pending_roots.clone();
        for node in self.server_projection.values_mut() {
            if node
                .parent_id
                .as_deref()
                .is_some_and(|p| root_set.contains(p))
            {
                node.stale = true;
            }
        }
    }

    pub fn confirm_root(&mut self, root_id: &str, nodes: Vec<ServerNode>) {
        for mut node in nodes {
            node.stale = false;
            self.server_projection.insert(node.node_id.clone(), node);
        }
        self.confirmed_roots.insert(root_id.to_string());
    }

    pub fn confirm_pinned(&mut self, node_id: &str, still_accessible: bool) {
        if let Some(node) = self.server_projection.get_mut(node_id) {
            if still_accessible {
                node.stale = false;
                self.confirmed_pinned.insert(node_id.to_string());
            } else {
                self.server_projection.remove(node_id);
                self.confirmed_pinned.insert(node_id.to_string());
            }
        }
    }

    /// Advance `cursor` to `pending_cursor` in a single step only after all
    /// roots and pinned items have been individually confirmed.
    pub fn commit_subtree_reconcile(&mut self, pulled_at: u64) -> Result<(), PullError> {
        let missing_roots: Vec<String> = self
            .pending_roots
            .difference(&self.confirmed_roots)
            .cloned()
            .collect();
        if !missing_roots.is_empty() {
            return Err(PullError::SubtreeIncomplete(missing_roots));
        }

        let unverified_pinned: Vec<String> = self
            .server_projection
            .values()
            .filter(|n| n.pinned && n.stale)
            .map(|n| n.node_id.clone())
            .collect();
        if !unverified_pinned.is_empty() {
            return Err(PullError::PinnedUnverified(unverified_pinned));
        }

        if let Some(pending) = self.checkpoint.pending_cursor.take() {
            self.checkpoint.cursor = Some(pending);
        }
        self.checkpoint.reconcile = false;
        self.checkpoint.revalidate = false;
        self.checkpoint.last_successful_pull = Some(pulled_at);
        self.pending_roots.clear();
        self.confirmed_roots.clear();
        self.confirmed_pinned.clear();
        Ok(())
    }
}
