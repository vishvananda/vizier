//! Typed observations of combat pairs distinguish blocking from entry already blocking.

use super::{EngineFault, MagicEngine};
use crate::state::{BlockOrigin, ObjectReference, TypedValue};
use vizier_content_magic::{TriggerControllerScope, TriggerEventKind, TriggerSubject};
use vizier_core::{EventSeq, ObjectId};

#[path = "battlefield_block_pairs.rs"]
mod battlefield;
pub(super) use battlefield::observe_pairs;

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
    let source_controller = engine
        .current_characteristics(source)
        .map_err(|_| EngineFault::Characteristics)?
        .controller
        .ok_or(EngineFault::SpellController)?;
    let subject_controller = engine
        .current_characteristics(subject)
        .map_err(|_| EngineFault::Characteristics)?
        .controller;
    // A creature put onto the battlefield blocking did not block (rules
    // 509.3a and 509.3b). The attacker does become blocked by it (509.3d).
    let blocked = observation.role != TriggerSubject::CombatBlocker
        || observation.origin != BlockOrigin::PutBlocking;
    for ability in block_definitions(engine, source)?
        .into_iter()
        .filter(|_| blocked)
    {
        let trigger = ability
            .trigger
            .as_ref()
            .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
        // The attacker's side of "blocks" is "becomes blocked by", so it
        // observes an entry already blocking too.
        let observes = trigger.observes(TriggerEventKind::CombatBlock)
            || trigger.observes(TriggerEventKind::CreatureBlocks);
        if !observes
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
            captured: pair_values(trigger, source, subject, observation.role),
        });
    }
    // The Ring emblem watches from the command zone, once for each pair.
    if observation.role == TriggerSubject::CombatAttacker {
        super::ring::observe_blocked(engine, source, subject, caused_by, output)?;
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

/// What a block observer keeps: the other creature and, for an ability that
/// names the attacker or the blocker, both creatures of the pair as of the
/// event. `role` is the role of `combatant`.
pub(super) fn pair_values(
    trigger: &vizier_content_magic::TriggerDefinition,
    combatant: ObjectId,
    other: ObjectId,
    role: TriggerSubject,
) -> Vec<TypedValue> {
    let object = |id| TypedValue::Object(ObjectReference::Live(id));
    let mut values = vec![object(other)];
    if trigger.captures == [vizier_content_magic::TriggerCapture::BlockPairMembers] {
        let (attacker, blocker) = if role == TriggerSubject::CombatAttacker {
            (combatant, other)
        } else {
            (other, combatant)
        };
        values.extend([object(attacker), object(blocker)]);
    }
    values
}

/// The block triggers the permanent has now, printed or granted, one for
/// each instance (rules 113.3 and 702.25b). A token has no card definition.
fn block_definitions(
    engine: &MagicEngine,
    source: ObjectId,
) -> Result<Vec<&vizier_content_magic::AbilityDefinition>, EngineFault> {
    let mut definitions = super::combat_trigger_definitions::definitions(
        engine,
        source,
        TriggerEventKind::CombatBlock,
    )?;
    definitions.extend(
        super::combat_trigger_definitions::definitions(
            engine,
            source,
            TriggerEventKind::CreatureBlocks,
        )?
        .into_iter()
        .filter(|ability| {
            ability
                .trigger
                .as_ref()
                .is_some_and(|trigger| !trigger.observes(TriggerEventKind::CombatBlock))
        }),
    );
    Ok(definitions)
}
