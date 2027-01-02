//! "When you do" (CR 603.12). A resolving ability creates a triggered ability
//! whose event has already happened, so it is queued at once instead of
//! being armed. Its controller and source are those of the creator
//! (CR 603.7d and 603.7e); its targets are chosen when it is put on the stack.
//!
//! Work: one catalog link, a bounded number of captured values, one queue
//! entry and one pass over the waiting triggers for each creation.

use vizier_content_magic::{AbilityDefId, DefinitionCatalog, REFLEXIVE_LINK_ROLE};
use vizier_core::PlayerId;

use super::evaluator::{ProgramCapture, ProgramCaptureValue, ProgramEffect};
use super::{EngineFault, MagicEngine};
use crate::state::{
    EffectId, GameInt, MagicEventKind, ObjectReference, StackAbilityState, TargetRef, TriggerId,
    TypedValue,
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
        return queue(
            engine,
            child,
            (ability.source.clone(), ability.controller),
            captures,
            mutations,
        );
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

/// Queue `child`. A creation follows the other mutations of its plan, and a
/// program can create one for each object that its event names.
pub(super) fn queue(
    engine: &MagicEngine,
    child: AbilityDefId,
    (source, controller): (ObjectReference, PlayerId),
    captures: &[ProgramCapture],
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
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
    for event in super::triggers::enqueue_triggers(&engine.state, vec![observed])? {
        join(mutations, event)?;
    }
    Ok(())
}

/// Each event of `enqueue_triggers` starts from the queue before the plan.
/// The plan states that queue once, so a later trigger joins the first.
fn join(mutations: &mut Vec<MagicEventKind>, event: MagicEventKind) -> Result<(), EngineFault> {
    let MagicEventKind::PendingTriggersChanged {
        game,
        flow,
        before,
        after,
    } = &event
    else {
        return Err(EngineFault::EventApply);
    };
    let waiting = mutations.iter_mut().find_map(|mutation| {
        if let MagicEventKind::PendingTriggersChanged {
            game: of,
            flow: within,
            after,
            ..
        } = mutation
            && *of == *game
            && *within == *flow
        {
            Some(after)
        } else {
            None
        }
    });
    let Some(waiting) = waiting else {
        mutations.push(event);
        return Ok(());
    };
    for trigger in after.iter().skip(before.len()) {
        if waiting.len() >= super::MAXIMUM_LIVE_ARENA_ENTRIES {
            return Err(EngineFault::Arena);
        }
        // The identities rise along the queue, except where an owner put a
        // trigger before those that waited.
        let last = waiting.iter().map(|other| other.id.0).max();
        let next = last.map_or(Some(0), |id| id.checked_add(1));
        let mut trigger = trigger.clone();
        trigger.id = TriggerId(next.ok_or(EngineFault::Arena)?.max(trigger.id.0));
        waiting.push_back(trigger);
    }
    Ok(())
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
