//! "When you do" (CR 603.12). A resolving ability creates a triggered ability
//! whose event has already happened, so it is queued at once instead of
//! being armed. Its controller and source are those of the creator
//! (CR 603.7d and 603.7e); its targets are chosen when it is put on the stack.
//!
//! Work: one catalog link, a bounded number of captured values and one queue
//! entry for each creation.

use vizier_content_magic::{AbilityDefId, DefinitionCatalog, REFLEXIVE_LINK_ROLE};
use vizier_core::PlayerId;

use super::evaluator::{ProgramCapture, ProgramCaptureValue, ProgramEffect};
use super::{EngineFault, MagicEngine};
use crate::state::{
    EffectId, GameInt, MagicEventKind, ObjectReference, StackAbilityState, TargetRef, TypedValue,
};

/// What a resolving ability creates: its reflexive trigger is queued, and
/// every other effect is created by its own owner.
pub(super) fn push_created_effect(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    object: &ObjectReference,
    ability: &StackAbilityState,
    effect: ProgramEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if let ProgramEffect::CreateDelayedTriggeredAbility {
        ability: creator,
        ref captures,
        ..
    } = effect
        && let Some(child) = companion(engine.pack.catalog(), creator)
    {
        mutations.extend(queue(
            engine,
            child,
            ability.source.clone(),
            ability.controller,
            captures,
        )?);
        return Ok(());
    }
    // The replacement reads the current characteristics of its target.
    if let ProgramEffect::CreateDyingCreatureExileReplacement {
        ref target,
        duration,
    } = effect
    {
        mutations.extend(super::damage_death_replacement::ability_replacement(
            engine, effect_ids, ability, target, duration,
        )?);
        return Ok(());
    }
    super::effect_creation::push_created_effect(
        engine, effect_ids, object, ability, effect, mutations,
    )
}

/// The reflexive ability that `creator` creates, if that is what it creates.
pub(super) fn companion(
    catalog: &DefinitionCatalog,
    creator: AbilityDefId,
) -> Option<AbilityDefId> {
    catalog.linked_ability_with_role(creator, REFLEXIVE_LINK_ROLE)
}

/// The event that queues `child`. A creation follows the other mutations of
/// its plan, and a program creates at most one of these.
pub(super) fn queue(
    engine: &MagicEngine,
    child: AbilityDefId,
    source: ObjectReference,
    controller: PlayerId,
    captures: &[ProgramCapture],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let ability = engine
        .pack
        .catalog()
        .ability(child)
        .ok_or(EngineFault::AbilityDefinition)?
        .clone();
    let observed = super::triggers::ObservedTrigger {
        address: engine.rules_query().address(),
        source,
        ability,
        controller,
        caused_by: engine.state.next_event,
        captured: values(captures)?,
    };
    super::triggers::enqueue_triggers(&engine.state, vec![observed])
}

/// The player and the object of the creator's event that the reflexive
/// ability reads, then the numbers it reads, in the order of its parameters
/// (CR 608.2h). The creator's other captures stay with it.
fn values(captures: &[ProgramCapture]) -> Result<Vec<TypedValue>, EngineFault> {
    let tagged = |tag| captures.iter().find(|capture| capture.tag == tag);
    let player = tagged(vizier_rules::REFLEXIVE_PLAYER_CAPTURE).map(|capture| {
        if let ProgramCaptureValue::Target(TargetRef::Player(player)) = capture.value {
            Ok(TypedValue::Player(player))
        } else {
            Err(EngineFault::ProgramEvaluation)
        }
    });
    let object = tagged(vizier_rules::REFLEXIVE_OBJECT_CAPTURE).map(|capture| {
        if let ProgramCaptureValue::Object(reference) = &capture.value {
            Ok(TypedValue::Object(reference.clone()))
        } else {
            Err(EngineFault::ProgramEvaluation)
        }
    });
    let numbers = (vizier_rules::REFLEXIVE_VALUE_CAPTURE_BASE..)
        .take(usize::from(vizier_rules::REFLEXIVE_VALUE_CAPTURES))
        .filter_map(tagged)
        .map(|capture| {
            if let ProgramCaptureValue::Int(value) = capture.value {
                Ok(TypedValue::Integer(GameInt::new(value)))
            } else {
                Err(EngineFault::ProgramEvaluation)
            }
        });
    player.into_iter().chain(object).chain(numbers).collect()
}
