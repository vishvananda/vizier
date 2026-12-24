//! Permission to announce the hit during cascade, using ordinary casting.
use super::super::{EngineFault, MagicEngine};
use crate::state::ObjectReference;
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn cast_context(
    engine: &MagicEngine,
    card: ObjectId,
    player: PlayerId,
) -> Option<ObjectId> {
    let object = engine.active_flow().stack.live_resolving()?;
    let ability = super::ability(engine, object)?;
    (ability.controller == player
        && ability.choices.ordered_objects.last() == Some(&ObjectReference::Live(card))
        && engine.state.active_object(card).is_some_and(|state| {
            state.location == engine.location(crate::state::ZoneKind::Exile, None)
        })
        && engine
            .card_definition(card)
            .is_some_and(|id| !engine.pack.is_land(id))
        && engine
            .rules_query()
            .object_reference_mana_value(&ObjectReference::Live(card))
            .is_some_and(|value| super::value_allowed(engine, &ability, value.get())))
    .then_some(object)
}

pub(in crate::game) fn selected_face_allowed(
    engine: &MagicEngine,
    card: ObjectId,
    back: bool,
    player: PlayerId,
) -> bool {
    let Some(object) = cast_context(engine, card, player) else {
        return true;
    };
    let Some(ability) = super::ability(engine, object) else {
        return false;
    };
    let face = if back {
        engine
            .card_definition(card)
            .and_then(|id| engine.pack.modal_back_face(id))
    } else if engine.chose_adventure_face(card) {
        engine
            .card_definition(card)
            .and_then(|id| super::super::adventure_layout::spell_face(&engine.pack, id))
    } else {
        engine.selected_spell_face(card)
    };
    face.and_then(|face| {
        engine
            .pack
            .mana_value(face, &std::collections::BTreeMap::new())
    })
    .is_some_and(|value| {
        super::value_allowed(engine, &ability, value.get())
            && (!super::super::energy_cast::is_procedure(engine, ability.program)
                || super::super::energy_cast::affordable(engine, player, value.get()))
    })
}

pub(in crate::game) fn finish_cast_plan(
    engine: &MagicEngine,
    card: ObjectId,
    player: PlayerId,
    prepared: &mut super::super::controlled_play::PreparedCast,
) -> Result<(), EngineFault> {
    let Some(object) = cast_context(engine, card, player) else {
        if let Some(object) = super::super::delayed_free_cast::cast_context(engine, card, player) {
            super::super::delayed_free_cast::finish_cast_plan(engine, object, prepared);
        }
        return Ok(());
    };
    prepared.resume_discover = super::super::resolution_evaluation::discover_evaluation(engine)
        .map(|evaluation| (object, evaluation));
    if let Some(context) = super::ability(engine, object)
        && super::super::energy_cast::is_procedure(engine, context.program)
    {
        prepared
            .plan
            .before
            .extend(super::super::energy_cast::payment(engine, card, player)?);
    }
    // Casting costs and the spell's move precede returning the uncast exile set.
    let cleanup = super::plan::cleanup(engine, object, Some(card))?;
    let mut random = Vec::new();
    let mut batches = Vec::new();
    for mutation in cleanup.mutations {
        match mutation {
            super::super::command::InitialMutation::Events(events) => random.extend(events),
            super::super::command::InitialMutation::ZoneChanges(requests) => batches.push(requests),
            super::super::command::InitialMutation::RevealKnowledge(_)
            | super::super::command::InitialMutation::Library(_)
            | super::super::command::InitialMutation::Reveal(_)
            | super::super::command::InitialMutation::MiracleReveal(_)
            | super::super::command::InitialMutation::Draw(_)
            | super::super::command::InitialMutation::RandomDiscard(_)
            | super::super::command::InitialMutation::ConditionalZoneMove(_)
            | super::super::command::InitialMutation::ReturnTransformed { .. }
            | super::super::command::InitialMutation::EnterAttacking { .. }
            | super::super::command::InitialMutation::ReleaseLinkedExiles { .. }
            | super::super::command::InitialMutation::ApplyMovedObjectEffects { .. }
            | super::super::command::InitialMutation::CaptureTurnStart(_)
            | super::super::command::InitialMutation::CompleteOpeningRound => {
                return Err(EngineFault::ProgramEvaluation);
            }
        }
    }
    prepared.plan.zone_change_batches.extend(batches);
    if prepared.resume_discover.is_some() {
        // Consume the exile references before casting or cleanup rebinds them.
        prepared.plan.before.extend(random);
    } else {
        prepared.plan.after.extend(random);
    }
    prepared.source = crate::state::RulesSource::Rule(super::CASCADE_CAST);
    prepared.priority_holder = engine.priority_starter();
    prepared.state_based = true;
    Ok(())
}

pub(in crate::game) fn is_free_cast(engine: &MagicEngine, card: ObjectId) -> bool {
    engine
        .active_flow()
        .stack
        .live_resolving()
        .and_then(|object| super::ability(engine, object))
        .is_some_and(|ability| cast_context(engine, card, ability.controller).is_some())
}

pub(in crate::game) fn controller(engine: &MagicEngine, card: ObjectId) -> Option<PlayerId> {
    let object = engine.active_flow().stack.live_resolving()?;
    let player = super::ability(engine, object)?.controller;
    cast_context(engine, card, player).map(|_| player)
}
