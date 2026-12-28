//! "Has the creature types of the card exiled with it" (rules 205.1a and
//! 613.1d).
//!
//! The contribution's program selects the cards, which are outside the
//! battlefield, so no change that this one can affect reaches them. One
//! pass reads each card once.

use vizier_content_magic::StaticContributionValue;
use vizier_core::ObjectId;

use super::type_change::remove_creature_subtypes;
use super::{CharacteristicError, CharacteristicQuery, CurrentCharacteristics, derive_for_guard};
use crate::state::ObjectReference;

pub(super) fn apply(
    query: &CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    source: ObjectId,
    value: Option<StaticContributionValue>,
    add: bool,
) -> Result<bool, CharacteristicError> {
    let (state, catalog, rules) = (query.state, query.catalog, query.rules);
    let value = value.ok_or(CharacteristicError::UnknownEffectOperation)?;
    let donors = rules
        .rule_host()
        .ok_or(CharacteristicError::ConditionProgram)?
        .guard_objects(
            state,
            rules,
            source,
            value.program,
            value.register,
            // Deriving the source's types here would apply this change again.
            true,
        )?;
    let mut types = Vec::new();
    let mut donated = false;
    for donor in donors {
        let ObjectReference::Live(donor) = donor else {
            continue;
        };
        if donor == object {
            continue;
        }
        donated = true;
        let theirs = derive_for_guard(state, catalog, rules, donor)?;
        types.extend(theirs.type_line.subtypes.iter().copied().filter(|id| {
            catalog
                .registries
                .subtypes
                .get(*id)
                .is_some_and(|entry| vizier_content_magic::is_creature_subtype(&entry.external_id))
        }));
    }
    // Only a creature or a kindred object has creature types (rule 205.3d),
    // and with no card there is nothing to take.
    let holds = ["Creature", "Kindred"].into_iter().any(|name| {
        catalog
            .registries
            .card_types
            .id_for(name)
            .is_some_and(|id| current.type_line.card_types.contains(&id))
    });
    if !donated || !holds {
        return Ok(false);
    }
    let before = current.type_line.clone();
    if !add {
        remove_creature_subtypes(catalog, &mut current.type_line);
    }
    current.type_line.subtypes.extend(types);
    current.type_line.subtypes.sort_unstable();
    current.type_line.subtypes.dedup();
    Ok(current.type_line != before)
}
