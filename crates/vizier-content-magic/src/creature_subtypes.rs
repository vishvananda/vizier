//! The pinned CR 205.3m creature type vocabulary shared by compilation and play.

use crate::{DefinitionCatalog, KeywordAbilityId, TypeLine};

pub const CREATURE_SUBTYPES: &str = include_str!("creature_subtypes.txt");

/// Tests exact membership in the pinned CR 205.3m vocabulary.
#[must_use]
pub fn is_creature_subtype(value: &str) -> bool {
    static TYPES: std::sync::OnceLock<std::collections::BTreeSet<&'static str>> =
        std::sync::OnceLock::new();
    TYPES
        .get_or_init(|| CREATURE_SUBTYPES.lines().collect())
        .contains(value)
}

/// Changeling defines every creature subtype in every zone (CR 702.73a).
pub fn apply_changeling(
    catalog: &DefinitionCatalog,
    type_line: &mut TypeLine,
    keywords: &[KeywordAbilityId],
) {
    let Some(changeling) = catalog.registries.keywords.id_for("Changeling") else {
        return;
    };
    if !keywords.contains(&changeling) {
        return;
    }
    // Union once rather than scanning the growing type list for every type.
    // Conditional keyword grants repeatedly derive the source's earlier layers.
    type_line.subtypes.extend(
        CREATURE_SUBTYPES
            .lines()
            .filter_map(|subtype| catalog.registries.subtypes.id_for(subtype)),
    );
    type_line.subtypes.sort_unstable();
    type_line.subtypes.dedup();
}

#[cfg(test)]
#[path = "creature_subtypes_tests.rs"]
pub(crate) mod tests;
