use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::faulted;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingVariableDecision};
use crate::state::{
    CHOSEN_INTEGER_DESIGNATION, DesignationOccurrenceId, DesignationState, Duration, ObjectRole,
    RuleTag, RulesSource, TypedValue, VariableId,
};

const PAY_ENTRY_LIFE_RULE: RuleTag = RuleTag(54);

pub(super) fn choice(engine: &MagicEngine, stack_object: ObjectId) -> Option<(PlayerId, u16, i64)> {
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack_object)?.role else {
        return None;
    };
    let (slot, selector) = engine
        .pack
        .entry_life_payment(engine.card_definition(stack_object)?)?;
    let maximum = limit(engine, spell.controller, selector).ok()?;
    let life = engine.player(spell.controller)?.life.get().max(0);
    Some((spell.controller, slot, maximum.min(life)))
}

pub(super) fn limit(
    engine: &MagicEngine,
    controller: PlayerId,
    selector: Option<vizier_content_magic::CharacteristicCount>,
) -> Result<i64, EngineFault> {
    let Some(selector) = selector else {
        return Ok(engine
            .player(controller)
            .ok_or(EngineFault::ProgramEvaluation)?
            .life
            .get()
            .max(0));
    };
    if selector
        != vizier_content_magic::CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards
    {
        return Err(EngineFault::ProgramEvaluation);
    }
    crate::state::opponents_white_count(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        engine.state.active_game_id(),
        controller,
    )
    .map(vizier_core::CheckedI64::get)
    .map_err(|_| EngineFault::Characteristics)
}

pub(super) fn has_choice(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    choice(engine, stack_object).is_some()
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    controller: PlayerId,
) -> MagicOutcome {
    let Some((decision_player, _slot, maximum)) = choice(engine, stack_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if decision_player != controller {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let variables = vec![super::PendingVariable {
        allowed_values: Vec::new(),
        id: VariableId(0),
        minimum: CheckedI64::new(0),
        maximum: CheckedI64::new(maximum),
    }];
    let in_flight = match super::in_flight::InFlightAction::for_spell_resolution_variables(
        &engine.state,
        meta,
        stack_object,
        controller,
        variables.clone(),
    ) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let pending = PendingVariableDecision {
        id: in_flight.decision,
        player: controller,
        authority: engine
            .decision_authority(controller)
            .expect("validated decision subject"),
        spell: stack_object,
        expected_revision: in_flight.decision_revision,
        variables,
    };
    engine.in_flight = Some(in_flight);
    MagicOutcome::SuspendedVariables(pending)
}

pub(super) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    value: CheckedI64,
) -> MagicOutcome {
    let suspended = engine.in_flight.take();
    let Some((controller, slot, maximum)) = choice(engine, stack_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::ProgramEvaluation);
    };
    if value.get() < 0
        || value.get() > maximum
        || !super::life_paid_mana::can_pay_life(
            &*engine,
            controller,
            u64::try_from(value.get()).unwrap_or(u64::MAX),
        )
    {
        engine.in_flight = suspended;
        return faulted(EngineFault::InvalidInFlightVariables);
    }
    let designation = designation(engine, slot, value);
    let outcome = engine.finish_permanent_spell_with_entry_life_payment(
        meta,
        stack_object,
        controller,
        vec![designation],
        value.get(),
    );
    if !super::entry_values::retain_origin(engine, suspended.as_ref())
        && !outcome.accepted_boundary()
    {
        engine.in_flight = suspended;
    }
    outcome
}

pub(super) fn designation(engine: &MagicEngine, slot: u16, value: CheckedI64) -> DesignationState {
    DesignationState {
        id: DesignationOccurrenceId(engine.state.next_transaction.0),
        kind: CHOSEN_INTEGER_DESIGNATION,
        slot,
        value: TypedValue::Integer(value),
        source: RulesSource::Rule(PAY_ENTRY_LIFE_RULE),
        created_at: engine.state.next_timestamp,
        duration: Duration::Permanent,
    }
}

pub(super) fn paid(designation: &DesignationState) -> Option<CheckedI64> {
    if designation.kind == CHOSEN_INTEGER_DESIGNATION
        && designation.source == RulesSource::Rule(PAY_ENTRY_LIFE_RULE)
        && let TypedValue::Integer(amount) = designation.value
    {
        Some(amount)
    } else {
        None
    }
}
