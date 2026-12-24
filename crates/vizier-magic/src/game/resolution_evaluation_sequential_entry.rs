//! Resume entry choices before the next seat in an ordered permanent placement loop.

use crate::game::command::{
    InitialMutation, InitialPlan, ResolutionAnswers, ResolutionDecision, faulted,
};
use crate::game::each_player_put_permanent as loop_entry;
use crate::game::in_flight::InFlightSubject;
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{CauseRef, EvaluationRequest, ObjectReference, ProgramEvaluation, RulesSource};
use vizier_core::ObjectId;

pub(in crate::game) fn initial(
    engine: &MagicEngine,
    spell: ObjectId,
) -> Result<Option<ProgramEvaluation>, EngineFault> {
    let Some(request) = loop_entry::staged_request(engine, spell)? else {
        return Ok(None);
    };
    let initial = InitialPlan {
        lifelink: Vec::new(),
        mutations: vec![InitialMutation::ZoneChanges(vec![request])],
        mana_activations: Vec::new(),
    };
    let Err(request) = super::freeze_entry_plan(engine, initial, false, &[])? else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let context = super::context::Context::load(engine.rules_query(), spell)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    evaluation.requests.push_back(request);
    Ok(Some(evaluation))
}

pub(in crate::game) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell: ObjectId,
    initial_plan: InitialPlan,
) -> MagicOutcome {
    begin_checked(engine, meta, spell, initial_plan).unwrap_or_else(faulted)
}

fn begin_checked(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell: ObjectId,
    initial_plan: InitialPlan,
) -> Result<MagicOutcome, EngineFault> {
    let source = RulesSource::Object(ObjectReference::Live(spell));
    let cause = CauseRef::Command(meta.command_id);
    let (mut state, _) = engine.preview_initial_mutations(
        &engine.state,
        source.clone(),
        cause,
        initial_plan.mutations.clone(),
    )?;
    // The reveal and selection receipt commit before the entrant can move.
    // Plan the entry using the timestamp that both boundaries will then see.
    state.next_timestamp.0 = state
        .next_timestamp
        .0
        .checked_add(1)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let mut preview = engine.clone();
    preview.state = state;
    let mut evaluation = initial(&preview, spell)?.ok_or(EngineFault::InvalidInFlightCursor)?;
    let step = next(&preview, spell, &mut evaluation, cause)?;
    let (player, decision_stage) = step.decision.ok_or(EngineFault::InvalidInFlightCursor)?;
    if !step.initial.mutations.is_empty() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let outcome = engine.commit_resolution_pause_initial(
        meta,
        source,
        initial_plan,
        ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(spell),
            player,
            stage: decision_stage,
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: Some(evaluation),
            answers: ResolutionAnswers::default(),
        },
    );
    Ok(super::choice::committed_outcome(engine, outcome))
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell: ObjectId,
    mut evaluation: ProgramEvaluation,
) -> MagicOutcome {
    let step = match next(
        engine,
        spell,
        &mut evaluation,
        CauseRef::Command(meta.command_id),
    ) {
        Ok(step) => step,
        Err(error) => return faulted(error),
    };
    if let Some((player, stage)) = step.decision {
        return super::choice::continue_choice(engine, player, stage, evaluation, false);
    }
    loop_entry::complete_staged_visit(engine, meta, spell, step.initial, step.state, &step.events)
}

fn next(
    engine: &MagicEngine,
    spell: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<super::Step, EngineFault> {
    match evaluation.requests.front().cloned() {
        Some(EvaluationRequest::EntryInteger(request)) => {
            super::entry_integer::step(engine, spell, evaluation, cause, &request)
        }
        Some(EvaluationRequest::EntryDevour(request)) => {
            super::devour::step(engine, spell, evaluation, cause, &request)
        }
        _ => Err(EngineFault::InvalidInFlightCursor),
    }
}
