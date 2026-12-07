//! Logical card identity, independent of printing, finish and pack-local IDs.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LocalCardId {
    pub namespace: String,
    pub card: String,
    pub revision: u32,
}

impl LocalCardId {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.revision > 0 && is_uuid(&self.namespace) && is_uuid(&self.card)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardIdentity<'a> {
    Oracle(&'a str),
    Local(&'a LocalCardId),
}

/// Legacy official fields and the explicit local reference are mutually exclusive.
#[must_use]
pub fn card_identity<'a>(
    oracle_id: &'a str,
    local_id: Option<&'a LocalCardId>,
) -> Option<CardIdentity<'a>> {
    match local_id {
        Some(local) if oracle_id.is_empty() && local.is_valid() => Some(CardIdentity::Local(local)),
        None if is_uuid(oracle_id) => Some(CardIdentity::Oracle(oracle_id)),
        Some(_) | None => None,
    }
}

fn is_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
}
