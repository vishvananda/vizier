//! Haunt observes resolving spells and the printed abilities of exiled cards.
use super::{
    AbilityZone, EngineFault, ObjectReference, RulesQuery, TriggerObservationCondition,
    TriggerSource, ZoneKind, keyword,
};
use crate::state::ZoneChangeBatch;
use vizier_content_magic::{AbilityDefId, TriggerEventKind};

pub(in crate::game) fn sources(
    query: RulesQuery<'_>,
    batch: &ZoneChangeBatch,
) -> Result<Vec<TriggerSource>, EngineFault> {
    let mut sources = Vec::new();
    if batch.game != query.address().game {
        return Ok(sources);
    }
    for object in query.objects_in(query.location(ZoneKind::Exile, None)) {
        let state = query.object(*object).ok_or(EngineFault::StackObject)?;
        let abilities = abilities(query, state);
        if !abilities.is_empty() {
            sources.push(TriggerSource {
                address: query.address(),
                reference: ObjectReference::Live(*object),
                old_object: *object,
                abilities,
                controller: query.owner(*object).ok_or(EngineFault::CreatureOwner)?,
                last_known: false,
                stack_source: false,
            });
        }
    }
    for transition in &batch.transitions {
        let row = &transition.last_known;
        let stack = matches!(row.object.role, super::ObjectRole::Spell(_))
            && row.object.location == query.location(ZoneKind::Stack, None)
            && query
                .pack
                .instant_type()
                .into_iter()
                .chain(query.pack.sorcery_type())
                .any(|kind| row.characteristics.type_line.card_types.contains(&kind));
        let exile = row.object.location == query.location(ZoneKind::Exile, None);
        if !stack && !exile {
            continue;
        }
        let abilities = if stack {
            row.characteristics
                .abilities
                .iter()
                .copied()
                .filter(|id| {
                    query
                        .pack
                        .catalog()
                        .ability(*id)
                        .is_some_and(|ability| keyword(query, ability))
                })
                .collect()
        } else {
            abilities(query, &row.object)
        };
        if abilities.is_empty() {
            continue;
        }
        sources.push(TriggerSource {
            address: query.address(),
            reference: ObjectReference::LastKnown(row.id),
            old_object: transition.old_object,
            abilities,
            controller: if stack {
                row.characteristics
                    .controller
                    .unwrap_or(row.effective_owner)
            } else {
                row.effective_owner
            },
            last_known: true,
            stack_source: stack,
        });
    }
    Ok(sources)
}

fn abilities(query: RulesQuery<'_>, object: &crate::state::ObjectState) -> Vec<AbilityDefId> {
    let Some(definition) = crate::game::trigger_reference::card_definition(object) else {
        return vec![];
    };
    query
        .pack
        .trigger_definitions_for_face(
            definition,
            object.representation.card_like().map(|card| card.face.face),
            TriggerEventKind::ZoneChange,
        )
        .iter()
        .filter(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.event == TriggerEventKind::ZoneChange
                    && trigger.observation_condition
                        == Some(TriggerObservationCondition::HauntedCreatureDies)
            }) && ability.active_zones.zones.contains(&AbilityZone::Exile)
        })
        .map(|ability| ability.id)
        .collect()
}
