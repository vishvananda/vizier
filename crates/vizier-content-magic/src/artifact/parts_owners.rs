//! Which card brings each face and ability of a release. A client that has
//! only some cards uses this to name the card that it lacks.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeSet;

use crate::catalog_closure::{ClosureError, DefinitionClosurePlanner, DefinitionRow};
use crate::{CardDefId, DefinitionCatalog};

/// For each row ID, the first card in ID order that brings the row. A row that
/// every match holds has no owner, and neither has an ID without a row.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RowOwners {
    pub faces: Vec<Option<CardDefId>>,
    pub abilities: Vec<Option<CardDefId>>,
}

/// # Errors
/// Refuses a catalog with a missing dependency.
pub fn row_owners(catalog: &DefinitionCatalog) -> Result<RowOwners, ClosureError> {
    let planner = DefinitionClosurePlanner::new(catalog);
    let shared = planner.closure(&BTreeSet::new())?;
    let mut owners = RowOwners {
        faces: vec![None; catalog.faces.index_extent()],
        abilities: vec![None; catalog.abilities.index_extent()],
    };
    for card in &catalog.cards {
        for row in planner.added_by(card.id, &shared)? {
            let slot = match row {
                DefinitionRow::Face(id) => owners.faces.get_mut(id.index() as usize),
                DefinitionRow::Ability(id) => owners.abilities.get_mut(id.index() as usize),
                DefinitionRow::Card(_)
                | DefinitionRow::Token(_)
                | DefinitionRow::Cost(_)
                | DefinitionRow::Program(_)
                | DefinitionRow::Component(_)
                | DefinitionRow::Printing(_) => None,
            };
            if let Some(slot) = slot {
                slot.get_or_insert(card.id);
            }
        }
    }
    Ok(owners)
}
