//! The restriction and rider IDs that each new unit of mana carries (CR
//! 106.6).
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{
    CardTypeId, ManaProducer, ManaSpendAtom, ManaSpendFact, ManaSpendQuality,
    ManaSpendRestrictionDefinition as Restriction, ManaSpendTerm, SubtypeId, TypeLine,
};

use super::query::RulesQuery;
use crate::state::{ManaRestrictionId, ManaRiderId, ObjectReference, ObjectRole, TypedValue};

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
    if query.pack.marks_mana_producers() {
        for producer in producers(query, source) {
            restrictions.push(ManaRestrictionId::from_definition(
                Restriction::ProducedBy(producer),
            )?);
        }
    }
    riders.sort_unstable();
    Some((restrictions, riders))
}

/// Intersect each alternative of an existing spending condition with a
/// permission's payment mask. An empty intersection is still restricted
/// mana, represented by a negated Any.
pub(super) fn restrict_payments(unit: &mut crate::state::ManaUnit, payments: u8) -> Option<()> {
    // Terms in each group must all hold. A disjoint term rules out
    // that entire group, including its otherwise compatible members.
    let mut blocked = 0_u16;
    for id in &unit.restrictions {
        if let Restriction::Term(term) = id.definition()?
            && term.payments & payments == 0
        {
            blocked |= 1_u16 << term.group;
        }
    }
    let mut retained = false;
    let mut restrictions = Vec::with_capacity(unit.restrictions.len() + 1);
    for &id in &unit.restrictions {
        if let Restriction::Term(mut term) = id.definition()? {
            if blocked & (1_u16 << term.group) == 0 {
                term.payments &= payments;
                retained = true;
                restrictions.push(ManaRestrictionId::from_definition(Restriction::Term(term))?);
            }
        } else {
            restrictions.push(id);
        }
    }
    if !retained {
        let term = ManaSpendTerm {
            atom: ManaSpendAtom::Quality(ManaSpendQuality::Any),
            group: 0,
            payments,
            negated: blocked != 0,
        };
        restrictions.push(ManaRestrictionId::from_definition(Restriction::Term(term))?);
    }
    unit.restrictions = restrictions;
    Some(())
}

/// Producer-kind restrictions for a simple permanent mana source whose printed
/// basic-land and creature flags are unchanged on an observer-free board.
pub(super) fn simple_producer_restrictions(
    is_basic_land: bool,
    is_creature: bool,
) -> Option<Vec<ManaRestrictionId>> {
    static BASIC_LAND: std::sync::OnceLock<Option<ManaRestrictionId>> = std::sync::OnceLock::new();
    static CREATURE: std::sync::OnceLock<Option<ManaRestrictionId>> = std::sync::OnceLock::new();
    let cap = usize::from(is_basic_land) + usize::from(is_creature);
    let mut restrictions = Vec::with_capacity(cap);
    if is_basic_land {
        restrictions.push(
            (*BASIC_LAND.get_or_init(|| {
                ManaRestrictionId::from_definition(Restriction::ProducedBy(ManaProducer::BasicLand))
            }))?,
        );
    }
    if is_creature {
        restrictions.push(
            (*CREATURE.get_or_init(|| {
                ManaRestrictionId::from_definition(Restriction::ProducedBy(ManaProducer::Creature))
            }))?,
        );
    }
    Some(restrictions)
}

/// What the producing permanent is. One that is gone, such as a creature that
/// sacrificed itself for the mana, is read as it last was on the battlefield
/// (rules 113.7a and 608.2h). A card elsewhere is no permanent, so its mana
/// is of no such kind.
fn producers(query: RulesQuery<'_>, source: &ObjectReference) -> Vec<ManaProducer> {
    let known = match source {
        ObjectReference::Live(object) if query.object(*object).is_some() => {
            let Some(current) = query
                .object(*object)
                .filter(|value| matches!(value.role, ObjectRole::Permanent(_)))
                .and_then(|_| query.current_characteristics_shared(*object).ok())
            else {
                return Vec::new();
            };
            return producer_kinds(query, &current.type_line);
        }
        ObjectReference::Live(object) => query.latest_last_known(*object),
        ObjectReference::LastKnown(known) => Some(*known),
    };
    known
        .and_then(|known| query.last_known(known))
        .filter(|known| matches!(known.object.role, ObjectRole::Permanent(_)))
        .map_or_else(Vec::new, |known| {
            producer_kinds(query, &known.characteristics.type_line)
        })
}

fn producer_kinds(query: RulesQuery<'_>, types: &TypeLine) -> Vec<ManaProducer> {
    let is = |kind: Option<CardTypeId>| kind.is_some_and(|kind| types.card_types.contains(&kind));
    let basic = query
        .pack
        .catalog()
        .registries
        .supertypes
        .id_for("Basic")
        .is_some_and(|basic| types.supertypes.contains(&basic));
    [
        (basic && is(query.pack.land_type())).then_some(ManaProducer::BasicLand),
        is(query.pack.creature_type()).then_some(ManaProducer::Creature),
    ]
    .into_iter()
    .flatten()
    .collect()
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
