//! Typed observations of combat pairs distinguish blocking from entry already blocking.

use super::{EngineFault, MagicEngine};
use crate::state::{BlockOrigin, ObjectReference, TypedValue};
use vizier_content_magic::{TriggerControllerScope, TriggerEventKind, TriggerSubject};
use vizier_core::{EventSeq, ObjectId};

#[derive(Clone, Copy)]
pub(super) struct CombatPairObservation {
    pub role: TriggerSubject,
    pub origin: BlockOrigin,
}

pub(super) fn observe_pair(
    engine: &MagicEngine,
    source: ObjectId,
    subject: ObjectId,
    observation: CombatPairObservation,
    caused_by: EventSeq,
    output: &mut Vec<super::triggers::ObservedTrigger>,
) -> Result<(), EngineFault> {
    let Some(definition) = engine.card_definition(source) else {
        return Ok(());
    };
    let source_controller = engine
        .current_characteristics(source)
        .map_err(|_| EngineFault::Characteristics)?
        .controller
        .ok_or(EngineFault::SpellController)?;
    let subject_controller = engine
        .current_characteristics(subject)
        .map_err(|_| EngineFault::Characteristics)?
        .controller;
    for ability in engine.pack.combat_block_trigger_definitions(definition) {
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        let observes = trigger.observes(TriggerEventKind::CombatBlock)
            || (observation.origin != BlockOrigin::PutBlocking
                && trigger.observes(TriggerEventKind::CreatureBlocks));
        if !observes
            || trigger.condition_program.is_some()
            || (trigger.subject != TriggerSubject::Any && trigger.subject != observation.role)
            || !trigger.object_filter.as_ref().is_none_or(|predicate| {
                super::query::predicate_matches(
                    engine,
                    predicate,
                    source_controller,
                    None,
                    &crate::state::TargetRef::Object(subject),
                )
            })
            || (trigger.exclude_source && source == subject)
            || (trigger.controller_scope == TriggerControllerScope::SourceController
                && Some(source_controller) != subject_controller)
        {
            continue;
        }
        output.push(super::triggers::ObservedTrigger {
            address: engine.state.active_flow_address(),
            ability: ability.clone(),
            source: ObjectReference::Live(source),
            controller: source_controller,
            caused_by,
            captured: vec![TypedValue::Object(ObjectReference::Live(subject))],
        });
    }
    super::combat_attached_triggers::observe_pair(
        engine,
        source,
        subject,
        observation,
        caused_by,
        output,
    )?;
    Ok(())
}
