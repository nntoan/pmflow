use serde_json::Value;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChangeKind {
    Added(String),
    Updated(String),
    Removed(String),
}

pub trait ChangeDetector {
    type Key: Clone + Eq + std::hash::Hash;
    type Snapshot: PartialEq + Clone;

    fn current(&self) -> Self::Snapshot;

    fn changed_since(prev: &Self::Snapshot, now: &Self::Snapshot) -> Vec<ChangeKind>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonSnapshot {
    pub entries: std::collections::HashMap<String, u64>,
}

pub struct JsonHash {
    rows: Vec<(String, Value)>,
}

impl JsonHash {
    pub fn new(rows: Vec<(String, Value)>) -> Self {
        Self { rows }
    }

    fn hash_value(value: &Value) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.to_string().hash(&mut hasher);
        hasher.finish()
    }
}

impl ChangeDetector for JsonHash {
    type Key = String;
    type Snapshot = JsonSnapshot;

    fn current(&self) -> JsonSnapshot {
        let entries = self
            .rows
            .iter()
            .map(|(key, val)| (key.clone(), Self::hash_value(val)))
            .collect();
        JsonSnapshot { entries }
    }

    fn changed_since(prev: &JsonSnapshot, now: &JsonSnapshot) -> Vec<ChangeKind> {
        let mut changes = Vec::new();

        for (key, now_hash) in &now.entries {
            match prev.entries.get(key) {
                None => changes.push(ChangeKind::Added(key.clone())),
                Some(prev_hash) if prev_hash != now_hash => {
                    changes.push(ChangeKind::Updated(key.clone()))
                }
                _ => {}
            }
        }

        for key in prev.entries.keys() {
            if !now.entries.contains_key(key) {
                changes.push(ChangeKind::Removed(key.clone()));
            }
        }

        changes
    }
}
