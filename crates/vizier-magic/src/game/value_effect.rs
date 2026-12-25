//! Plan information and scalar-designation proposals through the normal reducer.
use super::evaluator::ProgramEffect;
use super::{EngineFault, MagicEngine};
use crate::state::{
    DecisionValue, DesignationOccurrenceId, DesignationState, Duration, MagicEventKind,
    ObjectReference, RulesSource, TargetRef, TypedValue,
};

pub(super) fn plan(
    engine: &MagicEngine,
    source: &RulesSource,
    effect: &ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<bool, EngineFault> {
    match effect {
        ProgramEffect::RevealObjects { objects, viewers } => {
            let live = objects
                .iter()
                .filter_map(|reference| match reference {
                    ObjectReference::Live(object) => Some(*object),
                    ObjectReference::LastKnown(_) => None,
                })
                .collect::<Vec<_>>();
            let query = engine.rules_query();
            let mut grants = super::knowledge::objects_mutations(query, source, viewers, &live)?;
            super::knowledge::record_public_zone_reveal(query, viewers, &live, &mut grants);
            mutations.extend(grants);
        }
        ProgramEffect::RecordChosenValue {
            target: TargetRef::Object(target),
            value,
        } => {
            let Some(object) = engine.state.objects().get(*target) else {
                return Ok(true);
            };
            let (kind, value) = match value {
                DecisionValue::Color(color) => (
                    crate::state::CHOSEN_COLOR_DESIGNATION,
                    TypedValue::Color(*color),
                ),
                DecisionValue::CardName(name) => (
                    crate::state::CHOSEN_CARD_NAME_DESIGNATION,
                    TypedValue::CardName(*name),
                ),
                DecisionValue::CreatureType(subtype) => (
                    crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION,
                    TypedValue::CreatureType(*subtype),
                ),
                DecisionValue::VoteOption(_)
                | DecisionValue::Bool(_)
                | DecisionValue::CounterKind(_)
                | DecisionValue::LandType(_)
                | DecisionValue::CardType(_)
                | DecisionValue::Player(_) => {
                    return Err(EngineFault::InvalidResolutionEffect);
                }
                DecisionValue::BasicLandType(land_type) => (
                    crate::state::CHOSEN_BASIC_LAND_TYPE_DESIGNATION,
                    TypedValue::BasicLandType(*land_type),
                ),
            };
            let before = object.designations.clone();
            let id = before
                .iter()
                .map(|designation| designation.id.0)
                .max()
                .unwrap_or(engine.state.next_transaction.0)
                .checked_add(1)
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            let mut after = before.clone();
            after.retain(|entry| entry.kind != kind || entry.slot != 0);
            after.push(DesignationState {
                id: DesignationOccurrenceId(id),
                kind,
                slot: 0,
                value,
                source: source.clone(),
                created_at: engine.state.next_timestamp,
                duration: Duration::Permanent,
            });
            mutations.push(MagicEventKind::ObjectDesignationsChanged {
                object: *target,
                before,
                after,
            });
        }
        ProgramEffect::RecordChosenValue { .. } => {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        _ => return Ok(false),
    }
    Ok(true)
}
