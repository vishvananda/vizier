use super::{EngineFault, MagicEngine, PlayerId, ProgramEffect, SpellResolutionPlan, TargetRef};
use crate::state::{ObjectReference, SpellState, ZoneChangeRequest};

pub(super) fn plan_created_replacement_effect(
    engine: &MagicEngine,
    spell_object: vizier_core::ObjectId,
    spell: &SpellState,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<(), EngineFault> {
    let ProgramEffect::CreateReplacementEffect {
        ability,
        duration,
        captures,
        drawer,
        target,
    } = effect
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let source = ObjectReference::Live(spell_object);
    super::super::effect_creation::push_replacement_effect(
        engine,
        &mut plan.effect_ids,
        &super::super::effect_creation::ReplacementEffectRequest {
            source: &source,
            controller: spell.controller,
            program: spell.program,
            definition: *ability,
            duration,
            captures,
            drawer: *drawer,
            target: target.as_ref(),
        },
        &mut plan.mutations,
    )
}

pub(super) fn plan_object_untap_restriction(
    engine: &MagicEngine,
    spell_object: vizier_core::ObjectId,
    spell: &SpellState,
    target: &TargetRef,
    duration: &vizier_rules::DurationKind,
    plan: &mut SpellResolutionPlan,
) -> Result<(), EngineFault> {
    let TargetRef::Object(target) = target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let effect_id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    plan.mutations
        .push(super::super::untap_step_restriction::effect_event(
            engine,
            effect_id,
            &ObjectReference::Live(spell_object),
            spell.controller,
            spell.program,
            *target,
            super::super::untap_step_restriction::UntapDeadline::for_target(duration.clone()),
        ));
    Ok(())
}

pub(super) fn plan_created_effect(
    engine: &MagicEngine,
    spell_object: vizier_core::ObjectId,
    spell: &SpellState,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    match effect {
        ProgramEffect::ReplaceNextGameLoss { ability, duration } => {
            let id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
            plan.mutations.push(super::super::loss_replacement::create(
                engine.rules_query(),
                id,
                ObjectReference::Live(spell_object),
                spell.controller,
                spell.program,
                *ability,
                duration,
            )?);
        }
        ProgramEffect::CreateReplacementEffect { .. } => {
            plan_created_replacement_effect(engine, spell_object, spell, effect, plan)?;
        }
        ProgramEffect::RestrictObjectUntap { target, duration } => {
            plan_object_untap_restriction(engine, spell_object, spell, target, duration, plan)?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

pub(super) fn push_draw_observation(
    plan: &mut SpellResolutionPlan,
    player: PlayerId,
    allowed_type_mask: u8,
) {
    plan.draws.push(super::super::draw::DrawInstruction {
        player,
        count: 1,
        observation: Some(
            super::super::draw::DrawObservation::RevealAndDiscardUnlessCardTypes {
                allowed_type_mask,
                discard_nonmatching: true,
            },
        ),
    });
}

pub(super) fn plan_life(
    engine: &MagicEngine,
    player: PlayerId,
    amount: i64,
    plan: &mut SpellResolutionPlan,
) -> Result<(), EngineFault> {
    if engine.rules_query().player(player).is_none() {
        return Ok(());
    }
    if let Some(mutation) = super::super::trigger_life::change_after(
        engine.rules_query(),
        plan.mutations.iter().chain(plan.middle_mutations.iter()),
        player,
        amount,
    )? {
        if plan.before_requests.is_empty() {
            plan.mutations.push(mutation);
        } else {
            plan.middle_mutations.push(mutation);
        }
    }
    Ok(())
}

pub(super) fn plan_life_exchange(
    engine: &MagicEngine,
    players: [PlayerId; 2],
    maximum_difference: Option<u64>,
    plan: &mut SpellResolutionPlan,
) -> Result<(), EngineFault> {
    if let Some(events) = super::super::trigger_life::exchange_after(
        engine.rules_query(),
        plan.mutations.iter().chain(plan.middle_mutations.iter()),
        players,
        maximum_difference,
    )? {
        if plan.before_requests.is_empty() {
            plan.mutations.extend(events);
        } else {
            plan.middle_mutations.extend(events);
        }
    }
    Ok(())
}

/// Each effect is planned on the state before the first. An earlier one may
/// already move this object, which is then a new object that the later
/// instruction does not know (rule 400.7). Work: one pass over the moves
/// planned so far, within the bound of one resolution's objects.
fn not_yet_moved(plan: &SpellResolutionPlan, request: &ZoneChangeRequest) -> bool {
    !plan
        .before_requests
        .iter()
        .flatten()
        .any(|earlier| earlier.object == request.object)
}

pub(super) fn plan_zone_move(
    engine: &MagicEngine,
    movement: &crate::state::EvaluatedZoneMove,
    plan: &mut SpellResolutionPlan,
) -> Result<(), EngineFault> {
    let request =
        super::super::entry_effects::plan_move(engine.rules_query(), &plan.arrivals, movement)?;
    if let Some(mut request) = request
        && not_yet_moved(plan, &request)
    {
        super::super::zone_move::mark_mills(engine, None, std::slice::from_mut(&mut request))?;
        super::super::face_down_cast::push_exiled_card_hand_knowledge(
            engine.rules_query(),
            &request,
            &mut plan.after,
        )?;
        plan.before_requests.push(vec![request]);
    }
    Ok(())
}

pub(super) fn plan_zone_move_batch(
    engine: &MagicEngine,
    moves: Vec<crate::state::EvaluatedZoneMove>,
    plan: &mut SpellResolutionPlan,
) -> Result<(), EngineFault> {
    let mut requests =
        super::super::entry_effects::plan_batch(engine.rules_query(), &plan.arrivals, moves)?;
    requests.retain(|request| not_yet_moved(plan, request));
    super::super::zone_move::mark_mills(engine, None, &mut requests)?;
    for request in &requests {
        super::super::face_down_cast::push_exiled_card_hand_knowledge(
            engine.rules_query(),
            request,
            &mut plan.after,
        )?;
    }
    if !requests.is_empty() {
        plan.before_requests.push(requests);
    }
    Ok(())
}

pub(super) fn plan_damage_batch(
    engine: &MagicEngine,
    recipients: Vec<(TargetRef, i64)>,
    plan: &mut SpellResolutionPlan,
) -> Result<(), EngineFault> {
    for (target, amount) in recipients {
        super::super::damage_order::plan_damage(engine, &target, amount, plan)?;
    }
    Ok(())
}

pub(super) fn plan_conditional_zone_move(
    engine: &MagicEngine,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    if !matches!(effect, ProgramEffect::ZoneMoveThen { .. }) {
        return Ok(false);
    }
    if let Some(conditional) =
        super::super::conditional_zone_move::plan_effect(engine, &plan.arrivals, effect)?
    {
        plan.conditional_zone_moves.push(conditional);
    }
    Ok(true)
}

pub(super) fn plan_counter_change(
    engine: &MagicEngine,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    super::super::source_counter::plan_effect(engine.rules_query(), effect, &mut plan.mutations)
}

pub(super) fn plan_stored_integer(
    engine: &MagicEngine,
    spell_object: vizier_core::ObjectId,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    if let ProgramEffect::RoomDoorChange {
        target,
        selection,
        unlock,
        player,
    } = effect
    {
        plan.mutations.extend(super::super::room::mutations(
            engine.rules_query(),
            target,
            *selection,
            *unlock,
            *player,
        ));
        return Ok(true);
    }
    if let ProgramEffect::AdvanceClassLevel { target, level } = effect {
        plan.mutations
            .extend(super::super::class_level::mutation(engine, target, *level));
        return Ok(true);
    }
    let ProgramEffect::SetStoredInteger {
        target,
        slot,
        value,
    } = effect
    else {
        return Ok(false);
    };
    plan.mutations
        .extend(super::super::stored_integer::spell_mutation(
            engine,
            target,
            *slot,
            *value,
            spell_object,
        )?);
    Ok(true)
}

pub(super) fn plan_object_value(
    engine: &MagicEngine,
    object: vizier_core::ObjectId,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    let start = plan.mutations.len();
    let handled = crate::game::value_effect::plan(
        engine,
        &crate::state::RulesSource::Object(crate::state::ObjectReference::Live(object)),
        effect,
        &mut plan.mutations,
    )?;
    if handled
        && matches!(effect, ProgramEffect::RevealObjects { .. })
        && start < plan.mutations.len()
    {
        plan.reveal_grants.push(plan.mutations[start..].to_vec());
    }
    Ok(handled)
}
