use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::faulted;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingVariableDecision};
use crate::state::{
    CHOSEN_INTEGER_DESIGNATION, DesignationOccurrenceId, DesignationState, Duration, ObjectRole,
    RegionPlacement, RuleTag, RulesSource, TypedValue, VariableId, ZoneChangeRequest, ZoneKind,
};

const CHOOSE_ENTRY_INTEGER_RULE: RuleTag = RuleTag(53);

pub(super) fn choice(
    engine: &MagicEngine,
    stack_object: ObjectId,
) -> Result<Option<(PlayerId, vizier_content_magic::StoredIntegerChoice)>, EngineFault> {
    let Some(ObjectRole::Spell(spell)) = engine
        .state
        .objects()
        .get(stack_object)
        .map(|object| &object.role)
    else {
        return Ok(None);
    };
    let Some(definition) = engine.card_definition(stack_object) else {
        return Ok(None);
    };
    // A face-down spell has no printed entry abilities, but continuous effects
    // can still grant abilities to its prospective 2/2 creature permanent.
    let abilities = if super::face_down_cast::is_face_down(engine, stack_object) {
        Vec::new()
    } else {
        super::modal_dfc_entry::abilities_for_entry(engine, stack_object, definition)
    };
    let movement = ZoneChangeRequest::move_to(
        stack_object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        super::actions::permanent(spell.controller, engine.state.next_timestamp, false),
    );
    let riot_instances = engine
        .rules_query()
        .riot_instances_for_entry_move(&movement, &abilities)?;
    Ok(engine
        .pack
        .entry_integer_with_riot(&abilities, riot_instances)
        .map(|choice| (spell.controller, choice)))
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    controller: PlayerId,
) -> MagicOutcome {
    let (decision_player, choice) = match choice(engine, stack_object) {
        Ok(Some(value)) => value,
        Ok(None) => return faulted(EngineFault::ProgramEvaluation),
        Err(error) => return faulted(error),
    };
    if decision_player != controller {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let variables = vec![super::PendingVariable {
        allowed_values: Vec::new(),
        id: VariableId(0),
        minimum: CheckedI64::new(choice.minimum),
        maximum: CheckedI64::new(choice.maximum),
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
    let (controller, choice) = match choice(engine, stack_object) {
        Ok(Some(value)) => value,
        result => {
            engine.in_flight = suspended;
            return faulted(result.err().unwrap_or(EngineFault::ProgramEvaluation));
        }
    };
    if value.get() < choice.minimum || value.get() > choice.maximum {
        engine.in_flight = suspended;
        return faulted(EngineFault::InvalidInFlightVariables);
    }
    let designation = designation(engine, choice.slot, value);
    let outcome = engine.finish_permanent_spell(meta, stack_object, controller, vec![designation]);
    if !super::entry_values::retain_origin(engine, suspended.as_ref())
        && !outcome.accepted_boundary()
    {
        engine.in_flight = suspended;
    }
    outcome
}

/// Shared designation for the existing typed integer entry rule.
pub(super) fn designation(engine: &MagicEngine, slot: u16, value: CheckedI64) -> DesignationState {
    DesignationState {
        id: DesignationOccurrenceId(engine.state.next_transaction.0),
        kind: CHOSEN_INTEGER_DESIGNATION,
        slot,
        value: TypedValue::Integer(value),
        source: RulesSource::Rule(CHOOSE_ENTRY_INTEGER_RULE),
        created_at: engine.state.next_timestamp,
        duration: Duration::Permanent,
    }
}
