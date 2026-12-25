//! The linked ability of a mana ability that waits for a spell which that
//! mana pays for (CR 603.2). The payment record of the spell names the source
//! of each unit of mana that carries the rider.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::EventSeq;

use super::{ObservedTrigger, observation};
use crate::game::EngineFault;
use crate::game::query::RulesQuery;
use crate::state::{ManaRiderId, ObjectReference, ObjectRole, RulesSource, ZoneChangeBatch};
use vizier_core::ObjectId;

/// Whether a spell in this change was paid with mana whose ability waits for
/// it, which needs the observation of the cast although no source watches.
pub(super) fn awaits(batch: &ZoneChangeBatch) -> bool {
    batch
        .transitions
        .iter()
        .flat_map(|transition| &transition.successors)
        .any(|successor| {
            matches!(&successor.object.role, ObjectRole::Spell(spell)
            if spell.payment.payments.iter().any(|payment| {
                payment.riders.contains(&ManaRiderId::TRIGGERS_ABILITY)
            }))
        })
}

/// One ability triggers once for each production of mana that the spell was
/// paid with. The work is linear in the payments and in the abilities of
/// their sources.
pub(super) fn collect(
    query: RulesQuery<'_>,
    observed: &observation::ObservedZoneChange,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Some(ObjectRole::Spell(spell)) = query
        .reference_object(&observed.reference)
        .map(|object| &object.role)
    else {
        return Ok(());
    };
    let Some(caster) = observed.controller else {
        return Ok(());
    };
    let mut productions: BTreeSet<(ObjectId, EventSeq)> = BTreeSet::new();
    for payment in &spell.payment.payments {
        if !payment.riders.contains(&ManaRiderId::TRIGGERS_ABILITY) {
            continue;
        }
        let RulesSource::Object(source) = &payment.source else {
            return Err(EngineFault::UnsupportedTriggerEffect);
        };
        let (id, abilities) = match source {
            ObjectReference::Live(id) => (
                *id,
                query
                    .current_characteristics_shared(*id)
                    .map_err(|_| EngineFault::Characteristics)?
                    .abilities
                    .to_vec(),
            ),
            ObjectReference::LastKnown(known) => {
                let state = query
                    .last_known(*known)
                    .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
                (state.object.id, state.characteristics.abilities.to_vec())
            }
        };
        if !productions.insert((id, payment.produced_by)) {
            continue;
        }
        let catalog = query.pack.catalog();
        for ability in abilities.into_iter().filter_map(|mana_ability| {
            catalog
                .linked_ability_with_role(mana_ability, vizier_content_magic::MANA_SPENT_LINK_ROLE)
                .and_then(|id| catalog.ability(id))
        }) {
            if !observation::spell_cast_matches(query, ability, observed, caster, source)? {
                continue;
            }
            let captured = crate::game::storm::cast_captures(
                query,
                ability,
                &observed.reference,
                observed.controller,
            )?;
            output.push(ObservedTrigger {
                address: query.address(),
                ability: ability.clone(),
                source: source.clone(),
                controller: caster,
                caused_by,
                captured,
            });
        }
    }
    Ok(())
}
