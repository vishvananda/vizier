//! The restriction and rider IDs that each new unit of mana carries (CR
//! 106.6).
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{
    ManaSpendAtom, ManaSpendFact, ManaSpendQuality, ManaSpendRestrictionDefinition as Restriction,
    ManaSpendTerm, SubtypeId,
};

use super::query::RulesQuery;
use crate::state::{ManaRestrictionId, ManaRiderId, ObjectReference, TypedValue};

/// A restriction that names the chosen creature type is read here, once, from
/// the source of the mana. The unit then carries that subtype and keeps it
/// however the source changes. `None` when a definition has no ID.
pub(super) fn for_units(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    definitions: &[Restriction],
) -> Option<(Vec<ManaRestrictionId>, Vec<ManaRiderId>)> {
    let mut restrictions = Vec::new();
    let mut riders = Vec::new();
    for definition in definitions {
        if let Restriction::Rider(rider) = definition {
            riders.push(ManaRiderId::from_definition(*rider)?);
        } else {
            restrictions.push(ManaRestrictionId::from_definition(with_chosen_type(
                query,
                source,
                *definition,
            ))?);
        }
    }
    riders.sort_unstable();
    Some((restrictions, riders))
}

fn with_chosen_type(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    definition: Restriction,
) -> Restriction {
    if let Restriction::Term(term) = definition
        && term.atom
            == ManaSpendAtom::Quality(ManaSpendQuality::Fact(ManaSpendFact::ChosenCreatureType))
        && let Some(subtype) = chosen_creature_type(query, source)
    {
        return Restriction::Term(ManaSpendTerm {
            atom: ManaSpendAtom::Quality(ManaSpendQuality::Subtype(subtype)),
            ..term
        });
    }
    definition
}

fn chosen_creature_type(query: RulesQuery<'_>, source: &ObjectReference) -> Option<SubtypeId> {
    query
        .reference_object(source)?
        .designations
        .iter()
        .find_map(|designation| {
            if designation.kind == crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION
                && designation.slot == 0
                && let TypedValue::CreatureType(subtype) = designation.value
            {
                Some(subtype)
            } else {
                None
            }
        })
}
