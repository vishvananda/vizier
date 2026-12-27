//! A bound discover action suspends the interpreter during ordinary casting.
use super::Step;
use crate::game::command::{BoundaryPlan, InitialPlan, ResolutionAnswers, ResolutionDecision};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, DiscoverInstruction, EvaluationRequest, MagicEventKind, ProgramEvaluation, RuleTag,
    RulesSource,
};
use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Operation};

pub(in crate::game) fn instruction(engine: &MagicEngine) -> Option<DiscoverInstruction> {
    let evaluation = engine.in_flight.as_ref()?.evaluation.as_ref()?;
    match evaluation.requests.front()? {
        EvaluationRequest::Discover(request) => Some(*request),
        _ => None,
    }
}

pub(in crate::game) fn evaluation(engine: &MagicEngine) -> Option<ProgramEvaluation> {
    instruction(engine)?;
    engine.in_flight.as_ref()?.evaluation.clone()
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: DiscoverInstruction,
) -> Result<(), EngineFault> {
    let object = engine
        .active_flow()
        .stack
        .live_resolving()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if matches!(
        cursor.subject,
        crate::game::in_flight::InFlightSubject::Cast(_)
            | crate::game::in_flight::InFlightSubject::CastBack(_)
    ) {
        return crate::game::cascade::cast_context(engine, cursor.subject.object(), request.player)
            .map(|_| ())
            .ok_or(EngineFault::InvalidInFlightCursor);
    }
    if request.player != cursor.decision_player
        || request.limit < 0
        || !matches!(&cursor.stage, InFlightStage::ObjectChoice { candidates, chosen }
            if chosen.is_empty() && crate::game::cascade::current_candidates(engine, object).as_ref() == Some(candidates))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: DiscoverInstruction,
) -> Result<Step, EngineFault> {
    let mut staged = view.clone();
    let mut cursor = InFlightAction::for_resolution_object_choice(
        &view.state,
        MagicCommandMeta {
            match_id: view.match_id(),
            command_id: vizier_core::ClientCommandId(0),
            actor: vizier_core::ActorId(u64::from(request.player.0)),
            player: request.player,
            base_revision: view.state.revision,
            origin: crate::game::CommandOrigin::Player,
        },
        object,
        request.player,
        Vec::new(),
    )?;
    cursor.evaluation = Some(evaluation.clone());
    staged.in_flight = Some(cursor);
    let (mut staged, mut initial) = crate::game::cascade::exile_evaluated(&staged, cause, object)?;
    let candidates = crate::game::cascade::current_candidates(&staged, object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    if !candidates.is_empty() {
        return Ok(Step {
            state: staged.state,
            initial,
            events: Vec::new(),
            decision: Some((
                request.player,
                InFlightStage::ObjectChoice {
                    candidates,
                    chosen: Vec::new(),
                },
            )),
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    let cleanup = crate::game::cascade::cleanup_evaluated(&staged, object)?;
    let (state, events) = staged.preview_initial_mutations(
        &staged.state,
        crate::state::RulesSource::Object(crate::state::ObjectReference::Live(object)),
        cause,
        cleanup.mutations.clone(),
    )?;
    staged.state = state;
    initial.mutations.extend(cleanup.mutations);
    evaluation.requests.pop_front();
    Ok(Step {
        state: staged.state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    mut evaluation: ProgramEvaluation,
    initial: InitialPlan,
) -> MagicOutcome {
    if !matches!(
        evaluation.requests.pop_front(),
        Some(EvaluationRequest::Discover(_))
    ) {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    }
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishInitial(initial)),
    )
}

pub(in crate::game) fn resume_cast(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    evaluation: ProgramEvaluation,
    plan: BoundaryPlan,
) -> MagicOutcome {
    resume(
        engine,
        meta,
        object,
        evaluation,
        crate::game::command::initial_mutations(plan),
    )
}

/// Rebuild a direct procedure's cursor from its pinned, side-effect-free prefix.
pub(in crate::game) fn rebuild_direct(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = super::context::Context::load(engine.rules_query(), object)?;
    if let Some(evaluation) = rebuild_staged(engine, &context, object)? {
        return Ok(evaluation);
    }
    let (program, _) = engine
        .pack
        .verified_program(context.program())
        .ok_or(EngineFault::AbilityProgram)?;
    let energy = vizier_content_magic::energy_cast::is_procedure(program);
    if !energy
        && vizier_content_magic::discover_limit(program).is_none()
        && !vizier_content_magic::is_computed_discover_program(program)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    if energy {
        // Reconstruct the consumed, statically decoded counter instruction.
        // The interpreter yields effects here; reconstruction never commits them.
        let prefix = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
        if !matches!(prefix.effects.as_slice(), [crate::game::evaluator::ProgramEffect::CounterChange { counter_kind, amount, .. }]
            if *counter_kind == vizier_content_magic::CounterKind::Energy.runtime_tag()
                && u32::try_from(*amount).ok() == vizier_content_magic::energy_cast::amount(program))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    let chunk = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
    let [crate::game::evaluator::ProgramEffect::ResolveDiscover { player, limit }] =
        chunk.effects.as_slice()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    evaluation
        .requests
        .push_back(EvaluationRequest::Discover(DiscoverInstruction {
            player: *player,
            limit: *limit,
        }));
    Ok(evaluation)
}

/// Rebuild a discover that a staged sequence waits at. The record of the pause
/// gives the completed instructions (rule 608.2c), so none runs again. The
/// result is empty for a program that is not such a sequence.
fn rebuild_staged(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
) -> Result<Option<ProgramEvaluation>, EngineFault> {
    let discovers = |operation: &Operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::Discover,
                ..
            }
        )
    };
    let position = super::modal_prefix::position(engine, context, object, None, &discovers)?;
    let mut evaluation = super::modal_prefix::rebuild(engine, object, position)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !vizier_content_magic::is_staged_discover_program(program) {
        return Ok(None);
    }
    super::staged_prefix::reach(engine, context, object, &mut evaluation, &discovers)?;
    let chunk = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
    let [crate::game::evaluator::ProgramEffect::ResolveDiscover { player, limit }] =
        chunk.effects.as_slice()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    evaluation
        .requests
        .push_back(EvaluationRequest::Discover(DiscoverInstruction {
            player: *player,
            limit: *limit,
        }));
    Ok(Some(evaluation))
}

/// A player leaves while the discovered card of another player is offered.
/// The cards are exiled already, so the departure commits and the same card
/// is offered again. To run the instruction again would exile more cards and
/// lose the offer (rules 701.57a and 800.4a). Work: one staged departure.
pub(super) fn offer_stays(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Option<MagicOutcome> {
    instruction(engine)?;
    let cursor = engine.in_flight.as_ref()?;
    let object = engine.active_flow().stack.live_resolving()?;
    if cursor.decision_player == meta.player
        || engine.rules_query().controller(object) == Some(meta.player)
        || cursor.address != engine.state.active_flow_address()
        || !matches!(cursor.stage, InFlightStage::ObjectChoice { .. })
    {
        return None;
    }
    let cursor = cursor.clone();
    let mut plan = super::resolution_prefix(engine, object);
    plan.before.extend_from_slice(departure);
    let cause = CauseRef::Command(meta.command_id);
    let candidates =
        super::departure::preview_departure(engine, object, cause, &plan).and_then(|state| {
            engine.query_staged_state(state, |view| {
                crate::game::cascade::current_candidates(view, object)
                    .ok_or(EngineFault::ProgramEvaluation)
            })
        });
    let candidates = match candidates {
        Ok(candidates) => candidates,
        Err(error) => return Some(crate::game::command::faulted(error)),
    };
    let decision = ResolutionDecision {
        subject: cursor.subject,
        player: cursor.decision_player,
        stage: InFlightStage::ObjectChoice {
            candidates,
            chosen: Vec::new(),
        },
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        answers: ResolutionAnswers::from_cursor(&cursor),
        evaluation: cursor.evaluation,
    };
    Some(engine.commit_resolution_pause(meta, RulesSource::Rule(RuleTag(104)), plan, decision))
}
