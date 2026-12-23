use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExtractionKey {
    pub workspace: String,
    pub resource: String,
    pub revision: u64,
    pub extractor_version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractionLimits {
    pub max_bytes: u64,
    pub max_duration_ms: u64,
    pub max_fragments: usize,
    pub max_rss_bytes: u64,
    pub network_allowed: bool,
}

impl Default for ExtractionLimits {
    fn default() -> Self {
        Self {
            max_bytes: 16 * 1024 * 1024,
            max_duration_ms: 5_000,
            max_fragments: 256,
            max_rss_bytes: 128 * 1024 * 1024,
            network_allowed: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentCoordinate {
    pub kind: String,
    pub locator: String,
}

impl FragmentCoordinate {
    pub fn page(page: u32) -> Self {
        Self {
            kind: "page".into(),
            locator: page.to_string(),
        }
    }

    pub fn block(id: impl Into<String>) -> Self {
        Self {
            kind: "block".into(),
            locator: id.into(),
        }
    }

    pub fn range(range: impl Into<String>) -> Self {
        Self {
            kind: "range".into(),
            locator: range.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fragment {
    pub text: String,
    pub coordinate: FragmentCoordinate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentMeta {
    pub workspace: String,
    pub resource: String,
    pub root: String,
    pub title: String,
    pub path: String,
    pub kind: String,
    pub revision: u64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractionJob {
    pub key: ExtractionKey,
    pub meta: DocumentMeta,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkerError {
    Crashed(String),
    Timeout,
    LimitExceeded(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexError {
    UnknownScan(u64),
    StaleRevision { current: u64, attempted: u64 },
    FragmentLimitExceeded { limit: usize, actual: usize },
    NetworkForbidden,
}

#[derive(Debug, Clone)]
pub struct ScanSession {
    pub generation: u64,
    pub workspace: String,
    pub root: String,
    pub completed: bool,
    pub seen: BTreeSet<String>,
}

#[derive(Debug, Clone)]
struct IndexEntry {
    meta: DocumentMeta,
    name_only: bool,
    revoked: bool,
    fragments: Vec<Fragment>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHit {
    pub workspace: String,
    pub resource: String,
    pub title: String,
    pub path: String,
    pub kind: String,
    pub revision: u64,
    pub name_only: bool,
    pub snippet: Option<String>,
    pub coordinate: Option<FragmentCoordinate>,
}

/// Normalize text for local search: lowercase and fold Cyrillic `ё`/`Ё` to `е`.
pub fn normalize_query(input: &str) -> String {
    input
        .chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| if c == 'ё' { 'е' } else { c })
        .collect()
}

pub fn is_temporary_file(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.starts_with("~$")
        || name.ends_with(".tmp")
        || name.ends_with(".part")
        || name.ends_with(".swp")
}

#[derive(Debug, Default)]
pub struct SearchIndex {
    limits: ExtractionLimits,
    next_generation: u64,
    active_scans: BTreeMap<u64, ScanSession>,
    excluded_prefixes: BTreeMap<String, BTreeSet<String>>,
    queue: VecDeque<ExtractionJob>,
    queued_keys: BTreeSet<ExtractionKey>,
    entries: BTreeMap<(String, String), IndexEntry>,
    purge_queue: VecDeque<(String, String)>,
}

impl SearchIndex {
    pub fn new(limits: ExtractionLimits) -> Self {
        Self {
            limits,
            ..Self::default()
        }
    }

    pub fn limits(&self) -> &ExtractionLimits {
        &self.limits
    }

    pub fn add_exclusion(&mut self, workspace: &str, prefix: &str) {
        self.excluded_prefixes
            .entry(workspace.to_string())
            .or_default()
            .insert(prefix.to_string());
    }

    pub fn is_excluded(&self, workspace: &str, path: &str) -> bool {
        if is_temporary_file(path) {
            return true;
        }
        self.excluded_prefixes
            .get(workspace)
            .is_some_and(|set| set.iter().any(|prefix| path.starts_with(prefix)))
    }

    pub fn begin_scan(&mut self, workspace: &str, root: &str) -> u64 {
        self.next_generation += 1;
        let gen = self.next_generation;
        self.active_scans.insert(
            gen,
            ScanSession {
                generation: gen,
                workspace: workspace.to_string(),
                root: root.to_string(),
                completed: false,
                seen: BTreeSet::new(),
            },
        );
        gen
    }

    pub fn record_seen(&mut self, generation: u64, resource: &str) -> Result<(), IndexError> {
        let session = self
            .active_scans
            .get_mut(&generation)
            .ok_or(IndexError::UnknownScan(generation))?;
        session.seen.insert(resource.to_string());
        Ok(())
    }

    /// Finishes a scan generation. Only deletes unseen entries when `completed == true`.
    /// Truncated/aborted scans (`completed == false`) never delete existing entries.
    pub fn finish_scan(&mut self, generation: u64, completed: bool) -> Result<usize, IndexError> {
        let mut session = self
            .active_scans
            .remove(&generation)
            .ok_or(IndexError::UnknownScan(generation))?;
        session.completed = completed;
        if !completed {
            return Ok(0);
        }

        let to_remove: Vec<(String, String)> = self
            .entries
            .iter()
            .filter(|((ws, res), entry)| {
                ws == &session.workspace
                    && entry.meta.root == session.root
                    && !session.seen.contains(res)
            })
            .map(|(k, _)| k.clone())
            .collect();

        let removed = to_remove.len();
        for key in to_remove {
            self.entries.remove(&key);
        }
        Ok(removed)
    }

    pub fn enqueue(&mut self, key: ExtractionKey, meta: DocumentMeta) -> bool {
        if self.is_excluded(&key.workspace, &meta.path) {
            return false;
        }
        if !self.queued_keys.insert(key.clone()) {
            return false;
        }
        self.queue.push_back(ExtractionJob { key, meta });
        true
    }

    pub fn queue_len(&self) -> usize {
        self.queue.len()
    }

    /// Processes the next job in the queue. On worker crash/timeout/limit error,
    /// publishes a name-only entry so search by filename remains available and
    /// subsequent jobs continue unaffected.
    pub fn process_next<F>(&mut self, mut extractor: F) -> Result<Option<(String, bool)>, IndexError>
    where
        F: FnMut(&ExtractionJob, &ExtractionLimits) -> Result<Vec<Fragment>, WorkerError>,
    {
        if self.limits.network_allowed {
            return Err(IndexError::NetworkForbidden);
        }
        let Some(job) = self.queue.pop_front() else {
            return Ok(None);
        };
        self.queued_keys.remove(&job.key);

        let resource = job.key.resource.clone();
        match extractor(&job, &self.limits) {
            Ok(fragments) => {
                if fragments.len() > self.limits.max_fragments {
                    self.publish_name_only(job.meta);
                    return Ok(Some((resource, true)));
                }
                self.publish_prepared(job.meta, fragments)?;
                Ok(Some((resource, false)))
            }
            Err(_err) => {
                self.publish_name_only(job.meta);
                Ok(Some((resource, true)))
            }
        }
    }

    pub fn publish_prepared(
        &mut self,
        meta: DocumentMeta,
        fragments: Vec<Fragment>,
    ) -> Result<(), IndexError> {
        if fragments.len() > self.limits.max_fragments {
            return Err(IndexError::FragmentLimitExceeded {
                limit: self.limits.max_fragments,
                actual: fragments.len(),
            });
        }
        let key = (meta.workspace.clone(), meta.resource.clone());
        if let Some(existing) = self.entries.get(&key) {
            if meta.revision < existing.meta.revision {
                return Err(IndexError::StaleRevision {
                    current: existing.meta.revision,
                    attempted: meta.revision,
                });
            }
        }
        self.entries.insert(
            key,
            IndexEntry {
                meta,
                name_only: false,
                revoked: false,
                fragments,
            },
        );
        Ok(())
    }

    pub fn publish_name_only(&mut self, meta: DocumentMeta) {
        let key = (meta.workspace.clone(), meta.resource.clone());
        self.entries.insert(
            key,
            IndexEntry {
                meta,
                name_only: true,
                revoked: false,
                fragments: Vec::new(),
            },
        );
    }

    /// Immediately hides the entry from search results and schedules physical purge.
    pub fn revoke_access(&mut self, workspace: &str, resource: &str) {
        let key = (workspace.to_string(), resource.to_string());
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.revoked = true;
            self.purge_queue.push_back(key);
        }
    }

    /// Removes all indexed entries, pending jobs, and purge queue items for a workspace
    /// when access is lost or a device is revoked (SY05).
    pub fn purge_workspace(&mut self, workspace: &str) -> usize {
        let before = self.entries.len();
        self.entries.retain(|(ws, _), _| ws != workspace);
        self.queue.retain(|job| job.key.workspace != workspace);
        self.queued_keys.retain(|key| key.workspace != workspace);
        self.purge_queue.retain(|(ws, _)| ws != workspace);
        before - self.entries.len()
    }

    pub fn pending_purges(&self) -> usize {
        self.purge_queue.len()
    }

    pub fn run_purge(&mut self) -> usize {
        let mut purged = 0;
        while let Some(key) = self.purge_queue.pop_front() {
            if self.entries.remove(&key).is_some() {
                purged += 1;
            }
        }
        purged
    }

    /// Rollback: drop all derived content fragments in a workspace while keeping name-only navigation.
    pub fn rollback_content_index(&mut self, workspace: &str) -> usize {
        let mut count = 0;
        for ((ws, _), entry) in self.entries.iter_mut() {
            if ws == workspace && !entry.fragments.is_empty() {
                entry.fragments.clear();
                entry.name_only = true;
                count += 1;
            }
        }
        count
    }

    pub fn search(&self, workspace: &str, query: &str) -> Vec<SearchHit> {
        let needle = normalize_query(query.trim());
        if needle.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        for ((ws, _), entry) in &self.entries {
            if ws != workspace || entry.revoked {
                continue;
            }
            let title_match = normalize_query(&entry.meta.title).contains(&needle)
                || normalize_query(&entry.meta.path).contains(&needle);

            let frag_match = entry
                .fragments
                .iter()
                .find(|f| normalize_query(&f.text).contains(&needle));

            if title_match || frag_match.is_some() {
                hits.push(SearchHit {
                    workspace: entry.meta.workspace.clone(),
                    resource: entry.meta.resource.clone(),
                    title: entry.meta.title.clone(),
                    path: entry.meta.path.clone(),
                    kind: entry.meta.kind.clone(),
                    revision: entry.meta.revision,
                    name_only: entry.name_only,
                    snippet: frag_match.map(|f| f.text.clone()),
                    coordinate: frag_match.map(|f| f.coordinate.clone()),
                });
            }
        }
        hits
    }
}
