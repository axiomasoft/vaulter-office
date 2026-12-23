/// Stable identity key for a managed file resource, separated from mutable path, name, and size.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResourceIdentity {
    pub id: String,
    pub drive_id: Option<String>,
    pub existence_id: Option<String>,
}

impl ResourceIdentity {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            drive_id: None,
            existence_id: None,
        }
    }

    pub fn matches(&self, other: &Self) -> bool {
        self.id == other.id
            && self.drive_id == other.drive_id
            && self.existence_id == other.existence_id
    }
}

/// Checks whether a local replacement target was externally swapped between preview and commit.
pub fn is_replaced_identity(base: &ResourceIdentity, current: &ResourceIdentity) -> bool {
    !base.matches(current)
}
