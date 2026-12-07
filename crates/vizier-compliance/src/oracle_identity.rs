//! Portable identity membership; presence does not imply engine support.
use std::sync::OnceLock;

use crate::ComplianceError;

const INDEX: &str = include_str!("../../../compliance/catalog/oracle-ids.txt");
const SUPPLEMENT: &str = include_str!("../../../compliance/catalog/oracle-ids-supplement.txt");

fn indexed_ids(index: &'static str) -> Vec<&'static str> {
    index
        .lines()
        .filter(|line| !line.starts_with('#'))
        .collect()
}

/// Whether this UUID names a card in the primary or supplemental Oracle pin.
/// This does not imply that the adapter or engine supports the card.
#[must_use]
pub fn is_published_oracle_id(id: &str) -> bool {
    static IDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    static SUPPLEMENT_IDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    IDS.get_or_init(|| indexed_ids(INDEX))
        .binary_search(&id)
        .is_ok()
        || SUPPLEMENT_IDS
            .get_or_init(|| indexed_ids(SUPPLEMENT))
            .binary_search(&id)
            .is_ok()
}

pub(crate) fn validate(id: &str) -> Result<(), ComplianceError> {
    if is_published_oracle_id(id) {
        Ok(())
    } else {
        Err(ComplianceError::invalid(format!(
            "unknown Oracle ID {id:?} in pinned release"
        )))
    }
}
