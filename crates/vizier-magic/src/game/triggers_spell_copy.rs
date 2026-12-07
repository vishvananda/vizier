//! Observe copies from the committed `ObjectCreated` event, never as a cast.
use super::super::{EngineFault, ObservedTrigger, observation};
use crate::game::query::RulesQuery;
use crate::state::{
    CastMethod, ObjectReference, ObjectRole, TypedValue, VirtualObjectKind, ZoneChangeBatch,
    ZoneMoveReason,
};
use vizier_content_magic::{AbilityZone, TriggerEventKind};
use vizier_core::{EventSeq, ObjectId};

#[cfg(test)]
#[path = "magecraft_tests.rs"]
pub(super) mod tests;

pub(super) fn collect(
    query: RulesQuery<'_>,
    created: ObjectId,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Some(object) = query.object(created) else {
        return Ok(());
    };
    if object.game != query.address().game
        || !matches!(&object.role, ObjectRole::Spell(spell) if spell.cast_via == CastMethod::Copy)
        || !matches!(
            object
                .representation
                .card_like()
                .map(|card| &card.substrate),
            Some(crate::state::CardSubstrate::Virtual {
                kind: VirtualObjectKind::SpellCopy,
                ..
            })
        )
        || query.optional_location(crate::state::ZoneKind::Stack, None) != Some(object.location)
    {
        return Ok(());
    }
    let characteristics = query
        .current_characteristics(created)
        .map_err(|_| EngineFault::Characteristics)?;
    let observed = observation::ObservedZoneChange {
        battlefield_actor: None,
        hand_caster: None,
        gift: crate::state::GiftPromise::Unannounced,
        offspring: crate::state::OffspringCost::Unpaid,
        kicker_payment: observation::KickerPayment::Unpaid,
        mana_spent: crate::game::mana_spent::CastingMana::default(),
        repeated_cost_payments: std::collections::BTreeMap::new(),
        bargained: false.into(),
        cast_method: Some(CastMethod::Copy),
        old_object: created,
        old_lki: None,
        successor: Some(created),
        from: None,
        from_location: None,
        to: Some(AbilityZone::Stack),
        reason: ZoneMoveReason::Ordinary,
        reference: ObjectReference::Live(created),
        card_types: characteristics.type_line.card_types.to_vec(),
        subtypes: characteristics.type_line.subtypes.to_vec(),
        controller: characteristics.controller,
        colors: characteristics.colors,
        historic: super::super::super::query_historic_target::status(
            query.pack.catalog(),
            &characteristics.type_line.card_types,
            &characteristics.type_line.supertypes,
            &characteristics.type_line.subtypes,
        ),
        creature: characteristics
            .type_line
            .card_types
            .iter()
            .any(|kind| query.pack.creature_type() == Some(*kind)),
        permanent: false,
        spell: true,
        permanent_death: observation::PermanentDeath::NotFirst,
    };
    let empty = ZoneChangeBatch {
        game: query.address().game,
        simultaneous: false,
        transitions: Vec::new(),
        relations: Vec::new(),
        records: Vec::new(),
        entry_attachment: None,
    };
    for source in observation::trigger_sources(query, &empty)? {
        if source.stack_source || source.last_known {
            continue;
        }
        for ability in source
            .abilities
            .iter()
            .filter_map(|id| query.pack.catalog().ability(*id))
        {
            if !ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| trigger.observes(TriggerEventKind::SpellCopied))
            {
                continue;
            }
            if observation::spell_cast_matches(
                query,
                ability,
                &observed,
                source.controller,
                &source.reference,
            )? {
                output.push(ObservedTrigger {
                    address: source.address,
                    ability: ability.clone(),
                    source: source.reference.clone(),
                    controller: source.controller,
                    caused_by,
                    captured: vec![TypedValue::Object(observed.reference.clone())],
                });
            }
        }
    }
    Ok(())
}
