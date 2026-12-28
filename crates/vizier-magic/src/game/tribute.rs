//! Tribute settles its opponent's decision before entry and retains that history.
use super::in_flight::InFlightAction;
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::state::{
    DesignationState, EntryIntegerInstruction, EvaluationRequest, GameInt, ObjectRole,
    ProgramEvaluation, RegionPlacement, ResolutionMutation, TargetRef, TypedValue,
    ZoneChangeRequest, ZoneKind,
};
use std::collections::{BTreeMap, VecDeque};
use vizier_content_magic::{AbilityDefId, StaticOperation};
use vizier_core::{ObjectId, PlayerId};

pub(crate) fn amount(pack: &crate::CardPack, abilities: &[AbilityDefId]) -> Option<u32> {
    abilities.iter().find_map(|id| {
        let ability = pack.catalog().ability(*id)?;
        let program = pack.catalog().program(ability.programs.replacement?)?;
        match vizier_content_magic::tribute::decode(program)? {
            StaticOperation::Tribute { amount } => Some(amount),
            _ => None,
        }
    })
}

fn abilities(engine: &MagicEngine, object: ObjectId) -> Option<Vec<AbilityDefId>> {
    let state = engine.state.objects().get(object)?;
    if !matches!(state.role, ObjectRole::Spell(_))
        || super::face_down_cast::is_face_down(engine, object)
    {
        return None;
    }
    Some(
        engine
            .pack
            .abilities(engine.card_definition(object)?)
            .iter()
            .map(|a| a.id)
            .collect(),
    )
}

pub(super) fn applicable(engine: &MagicEngine, object: ObjectId) -> bool {
    abilities(engine, object).is_some_and(|abilities| amount(&engine.pack, &abilities).is_some())
}

pub(super) fn apply_entry(
    pack: &crate::CardPack,
    abilities: &[AbilityDefId],
    designations: &[DesignationState],
    counters: &mut BTreeMap<crate::state::CounterKindId, GameInt>,
) -> Result<(), EngineFault> {
    let Some(amount) = amount(pack, abilities) else {
        return Ok(());
    };
    let value = designations
        .iter()
        .find(|d| {
            d.kind == crate::state::CHOSEN_INTEGER_DESIGNATION
                && d.slot == vizier_content_magic::tribute::PAID_SLOT
        })
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    let TypedValue::Integer(paid) = value.value else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if !(0..=1).contains(&paid.get()) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if paid.get() == 1 && amount != 0 {
        let total = counters
            .entry(super::PLUS_ONE_PLUS_ONE_COUNTER)
            .or_insert(GameInt::ZERO);
        *total = total
            .checked_add(GameInt::new(i64::from(amount)))
            .map_err(|_| EngineFault::ProgramEvaluation)?;
    }
    Ok(())
}

pub(in crate::game) fn initial(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let abilities = abilities(engine, object).ok_or(EngineFault::SpellDefinition)?;
    let ObjectRole::Spell(spell) = &engine
        .state
        .objects()
        .get(object)
        .ok_or(EngineFault::StackObject)?
        .role
    else {
        return Err(EngineFault::StackObject);
    };
    let program_id = abilities
        .iter()
        .find_map(|id| {
            let ability = engine.pack.catalog().ability(*id)?;
            let id = ability.programs.replacement?;
            vizier_content_magic::tribute::decode(engine.pack.catalog().program(id)?).map(|_| id)
        })
        .ok_or(EngineFault::AbilityProgram)?;
    let (program, report) = engine
        .pack
        .verified_program(program_id)
        .ok_or(EngineFault::AbilityProgram)?;
    let request = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        super::actions::permanent(spell.controller, engine.state.next_timestamp, false),
    );
    Ok(ProgramEvaluation {
        caller: None,
        program: program_id,
        splice_ordinal: None,
        mode_ordinal: None,
        completed_mode_credit: 0,
        clash_replenished_work: 0,
        completed_vote: None,
        entry_copy_answers: Vec::new(),
        awaits_discard_placement: false,
        continuation: crate::state::EvaluationContinuation::new(
            program,
            vec![crate::state::EvaluationValue::Target(TargetRef::Object(
                object,
            ))],
            report.register_count,
            report.worst_case_work,
        )
        .map_err(|_| EngineFault::ProgramEvaluation)?,
        requests: VecDeque::from([EvaluationRequest::EntryInteger(EntryIntegerInstruction {
            recorded: None,
            copies_settled: false,
            complete: true,
            match_id: engine.state.header.match_id,
            mutations: vec![ResolutionMutation::ZoneChanges(vec![request])],
            answered: Vec::new(),
            defenders: Vec::new(),
            values: Vec::new(),
        })]),
    })
}

pub(in crate::game) fn is_spell_request(
    engine: &MagicEngine,
    object: ObjectId,
    request: &EntryIntegerInstruction,
) -> bool {
    applicable(engine, object)
        && matches!(request.mutations.as_slice(), [ResolutionMutation::ZoneChanges(requests)] if requests.len() == 1 && requests[0].object == object)
}

pub(super) fn begin_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    controller: PlayerId,
) -> MagicOutcome {
    let evaluation = match initial(engine, object) {
        Ok(e) => e,
        Err(e) => return super::command::faulted(e),
    };
    let mut cursor = match InFlightAction::for_entry_values(
        &engine.state,
        meta,
        object,
        controller,
        super::in_flight::EntryValueProgress {
            chosen: Vec::new(),
            copy: None,
            designations: Vec::new(),
            copy_sources: Vec::new(),
        },
    ) {
        Ok(c) => c,
        Err(e) => return super::command::faulted(e),
    };
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .pending_entry_value_decision()
        .unwrap_or_else(|| super::command::faulted(EngineFault::InvalidInFlightCursor))
}

pub(in crate::game) fn advance_spell(
    engine: &mut MagicEngine,
    prior: &InFlightAction,
    evaluation: ProgramEvaluation,
) -> MagicOutcome {
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front() else {
        return super::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if let Ok(Some(choice)) = super::resolution_evaluation::entry_integer::next(engine, request) {
        let variables = vec![super::PendingVariable {
            allowed_values: Vec::new(),
            id: crate::state::VariableId(0),
            minimum: 0.into(),
            maximum: 1.into(),
        }];
        let mut cursor = match InFlightAction::for_subject_variables_with_player(
            &engine.state,
            prior.meta,
            prior.subject,
            choice.player,
            variables,
            crate::state::StackChoices::default(),
        ) {
            Ok(c) => c,
            Err(e) => return super::command::faulted(e),
        };
        cursor.evaluation = Some(evaluation);
        cursor.refresh_hash();
        engine.in_flight = Some(cursor);
        return MagicOutcome::SuspendedVariables(
            engine
                .pending_variable_decision()
                .expect("tribute variables"),
        );
    }
    let [ResolutionMutation::ZoneChanges(requests)] = request.mutations.as_slice() else {
        return super::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let designations = requests[0].entering_designations.clone();
    let object = prior.subject.object();
    let Some(ObjectRole::Spell(spell)) = engine.state.objects().get(object).map(|s| &s.role) else {
        return super::command::faulted(EngineFault::StackObject);
    };
    let controller = spell.controller;
    engine.in_flight = None;
    engine.finish_permanent_spell(prior.meta, object, controller, designations)
}

#[cfg(test)]
#[path = "tribute_tests.rs"]
pub(crate) mod tests;
