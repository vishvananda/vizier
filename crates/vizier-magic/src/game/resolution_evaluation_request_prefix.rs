//! Recover a typed linear request without replaying its committed prefix.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, ManaPaymentSettlement, ProgramEvaluation, ScryInstruction};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation, ProposalKind};

#[path = "resolution_evaluation_library_prefix.rs"]
mod library_prefix;
#[path = "resolution_evaluation_optional_search_prefix.rs"]
mod optional_search;
#[path = "resolution_evaluation_region_card_move_prefix.rs"]
mod region_card_move_prefix;
#[path = "resolution_evaluation_surveil_prefix.rs"]
mod surveil_prefix;
pub(in crate::game) fn equivalent(
    engine: &MagicEngine,
    left: &ProgramEvaluation,
    right: &ProgramEvaluation,
) -> bool {
    super::converge_discard_prefix::equivalent(engine, left, right)
        || super::chosen_movement::equivalent(engine, left, right)
        || region_card_move_prefix::equivalent(engine, left, right)
        || super::ordered_observation::equivalent(engine, left, right)
        || surveil_prefix::equivalent(engine, left, right)
        || super::coordinated_prefix::equivalent_after_departure(engine, left, right)
        || super::staged_prefix::equivalent(engine, left, right)
}

#[derive(Clone, Copy)]
enum Family {
    CloakSubset,
    Discard,
    LibraryChoice,
    CoordinatedGroup,
    Draw,
    RandomHandLife,
    Clash,
    PublicLibraryPiles,
    AdjustExistingCounters,
    CounterChoice,
    CounterDistribution,
    Bidding,
    BoundedPlayerDraws,
    Vote,
    ManaPayment,
    OutsideCard,
}

/// The group and its candidates can appear in both recipients' graphs only
/// for a public reveal. Explore shares the scry request, but reveals its card
/// to everyone (rule 701.44a). A private look grants no such permission.
pub(in crate::game) fn public_library_reveal(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> bool {
    match evaluation.requests.front() {
        Some(EvaluationRequest::RegionCardMove(request)) => request.revealed_top.is_some(),
        Some(EvaluationRequest::Scry(request)) => {
            // A counted trigger has an exact waiting position in the public
            // progress record. No private inspection or mode choice is needed.
            request.count == 1
                && request.bottom.is_none()
                && evaluation.mode_ordinal.is_none()
                && super::explore::is_explore(engine, evaluation)
                && engine
                    .pack
                    .verified_program(evaluation.program)
                    .is_some_and(|(program, _)| {
                        program.kind == vizier_rules::ProgramKind::TriggerResolution
                            && matches!(
                                evaluation.continuation.next_instruction(program),
                                Ok(Operation::ApplyAction {
                                    kind: ActionKind::RepeatProcessCapped,
                                    ..
                                })
                            )
                    })
        }
        Some(
            EvaluationRequest::Discover(_)
            | EvaluationRequest::EntryDevour(_)
            | EvaluationRequest::EntryInteger(_)
            | EvaluationRequest::BasicLandSearch(_)
            | EvaluationRequest::Discard(_)
            | EvaluationRequest::LibraryTopChoice(_)
            | EvaluationRequest::Draw(_)
            | EvaluationRequest::Clash(_)
            | EvaluationRequest::Bidding(_)
            | EvaluationRequest::Vote(_)
            | EvaluationRequest::CalledCoinSeries(_)
            | EvaluationRequest::LibraryMillWalk(_)
            | EvaluationRequest::ObjectCoinFlips(_)
            | EvaluationRequest::RandomHandLife(_)
            | EvaluationRequest::CoordinatedLandSelection(_)
            | EvaluationRequest::PerformBlight(_)
            | EvaluationRequest::CloakSubset(_)
            | EvaluationRequest::Populate(_)
            | EvaluationRequest::Proliferate(_)
            | EvaluationRequest::OutsideCard(_)
            | EvaluationRequest::ManaPayment(_)
            | EvaluationRequest::CounterPayment(_)
            | EvaluationRequest::AdjustExistingCounters(_)
            | EvaluationRequest::CounterChoice(_)
            | EvaluationRequest::DrawCast(_)
            | EvaluationRequest::ResourcePayment(_)
            | EvaluationRequest::Venture(_)
            | EvaluationRequest::AttackingCopies(_)
            | EvaluationRequest::ValueChoice(_)
            | EvaluationRequest::ConniveDiscard(_)
            | EvaluationRequest::ConniveCounter(_)
            | EvaluationRequest::ObjectSelection(_)
            | EvaluationRequest::BoundedPlayerDraws(_)
            | EvaluationRequest::PublicLibraryPiles(_)
            | EvaluationRequest::CounterDistribution(_)
            | EvaluationRequest::StackCopy(_)
            | EvaluationRequest::Retarget(_)
            | EvaluationRequest::SimultaneousSacrifice(_)
            | EvaluationRequest::PlayersObjectSelection(_)
            | EvaluationRequest::PhaseOutSubset(_)
            | EvaluationRequest::MiracleReveal { .. }
            | EvaluationRequest::SourceChoice(_)
            | EvaluationRequest::Damage(_),
        )
        | None => false,
    }
}

/// Recover the request after its random reveal has already committed. This
/// runs only the typed evaluator; it never selects or reveals another card.
pub(in crate::game) fn rebuild_random_hand_life(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(engine, object, Some(player), Family::RandomHandLife)
}

pub(in crate::game) fn rebuild_vote(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = rebuild(engine, object, None, Family::Vote)?;
    // The step that asks for the ballots has committed no event, and it
    // records each total that the program reads as zero.
    super::performed_totals::observe(engine, &mut evaluation, None, &[])?;
    Ok(evaluation)
}

pub(in crate::game) fn rebuild_clash(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(engine, object, None, Family::Clash)
}

pub(super) fn rebuild_bidding(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = rebuild(engine, object, None, Family::Bidding)?;
    super::performed_totals::observe(engine, &mut evaluation, None, &[])?;
    Ok(evaluation)
}

pub(super) fn rebuild_bounded_draws(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(engine, object, None, Family::BoundedPlayerDraws)
}

pub(in crate::game) fn rebuild_public_library_piles(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(engine, object, None, Family::PublicLibraryPiles)
}

pub(in crate::game) fn rebuild_counter_adjustment(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(
        engine,
        object,
        Some(chooser),
        Family::AdjustExistingCounters,
    )
}

pub(in crate::game) fn rebuild_counter_choice(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(engine, object, Some(chooser), Family::CounterChoice)
}

pub(in crate::game) fn rebuild_counter_distribution(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(engine, object, Some(chooser), Family::CounterDistribution)
}

pub(in crate::game) fn rebuild_mana_payment(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(engine, object, Some(player), Family::ManaPayment)
}

pub(super) fn rebuild_outside_card(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild(engine, object, Some(player), Family::OutsideCard)
}

pub(in crate::game) fn rebuild_draw(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    if let Some(rebuilt) = super::shuffle_hands::rebuild_draw(engine, object, player) {
        return rebuilt;
    }
    rebuild(engine, object, Some(player), Family::Draw)
}

pub(in crate::game) fn rebuild_discard(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    if let Some(result) = super::converge_discard_prefix::try_rebuild(engine, object, Some(chooser))
    {
        return result;
    }
    if let Some(result) = super::kinship_prefix::try_rebuild(engine, object, Some(chooser)) {
        return result;
    }
    if let Some(result) = super::outside_card::try_rebuild_discard(engine, object, Some(chooser)) {
        return result;
    }
    if let Some(result) = super::teamwork_discard_prefix::try_rebuild(engine, object, Some(chooser))
    {
        return result;
    }
    if let Some(result) = super::discard_followup_prefix::try_rebuild(engine, object, Some(chooser))
    {
        return result;
    }
    if let Some(result) = super::cast_payment_prefix::try_rebuild(engine, object, Some(chooser)) {
        return result;
    }
    rebuild(engine, object, Some(chooser), Family::Discard)
}

/// A discard replacement belongs to the card's player, who may differ from
/// the chooser of the preceding discard. Derive that chooser from the program.
pub(super) fn rebuild_discard_request(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    if let Some(result) = super::converge_discard_prefix::try_rebuild(engine, object, None) {
        return result;
    }
    if let Some(result) = super::kinship_prefix::try_rebuild(engine, object, None) {
        return result;
    }
    if let Some(result) = super::outside_card::try_rebuild_discard(engine, object, None) {
        return result;
    }
    if let Some(result) = super::teamwork_discard_prefix::try_rebuild(engine, object, None) {
        return result;
    }
    if let Some(result) = super::discard_followup_prefix::try_rebuild(engine, object, None) {
        return result;
    }
    if let Some(result) = super::cast_payment_prefix::try_rebuild(engine, object, None) {
        return result;
    }
    rebuild(engine, object, None, Family::Discard)
}

/// Whether an earlier instruction of a held discard showed its cards, or
/// `None` for a placement that does not hold a generic discard.
pub(in crate::game) fn held_discard_revealed(
    engine: &MagicEngine,
    object: ObjectId,
    cards: &[ObjectId],
) -> Option<bool> {
    super::held_discard::rebuild(engine, object, cards).map(|held| held.revealed)
}

/// The hand contents were already revealed before placement was offered.
pub(in crate::game) fn rebuild_revealed_hand_request(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Option<crate::state::DiscardInstruction>, EngineFault> {
    // Whole-hand discard has no selection or reveal request. Placement
    // restoration proves the complete private hand against its own plan.
    if super::shuffle_hands::discard_restock(engine, object).is_some() {
        return Ok(None);
    }
    let evaluation = rebuild_discard_request(engine, object)?;
    Ok(match evaluation.requests.front() {
        Some(EvaluationRequest::Discard(request)) if request.revealed_spell_types.is_some() => {
            Some(*request)
        }
        _ => None,
    })
}

pub(in crate::game) fn rebuild_library_choice(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    prior: &[crate::game::in_flight::ObjectGroupSelection],
) -> Result<ProgramEvaluation, EngineFault> {
    let mode = super::modal_prefix::retained_position(engine, object);
    if engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject.object_opt() == Some(object)
            && cursor
                .evaluation
                .as_ref()
                .is_some_and(|evaluation| super::ordered_observation::pending(engine, evaluation))
    }) {
        if !prior.is_empty() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        return super::ordered_observation::rebuild(engine, object, chooser, mode);
    }
    rebuild_library_choice_at_mode(engine, object, chooser, prior, mode)
}

/// The staged record can hold both the frozen X and the completed passes.
/// A restored wait must still be inside that count, and a cast X must agree
/// with the original incarnation even if it has left the battlefield.
fn validate_explore_progress(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Result<(), EngineFault> {
    use crate::game::evaluator::RuntimeQueries;
    use crate::state::EvaluationValue;
    use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, QueryKind, REPEAT_COUNT_CAPTURE};

    let invalid = EngineFault::InvalidInFlightCursor;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let continuation = &evaluation.continuation;
    let Ok(Operation::ApplyAction {
        kind: ActionKind::RepeatProcessCapped,
        inputs,
        ..
    }) = continuation.next_instruction(program)
    else {
        return Ok(());
    };
    let [runs] = inputs.as_slice() else {
        return Err(invalid);
    };
    let register = |index: u16| {
        continuation
            .registers
            .values
            .get(usize::from(index))
            .and_then(Option::as_ref)
    };
    let Some(EvaluationValue::Int(count)) = register(runs.index) else {
        return Err(invalid);
    };
    let mut done = 0;
    if let Some(value) = continuation.state.captures.get(&REPEAT_COUNT_CAPTURE) {
        let EvaluationValue::Int(previous) = value else {
            return Err(invalid);
        };
        if *previous < 1 {
            return Err(invalid);
        }
        done = *previous;
    }
    if done >= *count || done >= i64::from(MAXIMUM_BOUNDED_ITEMS) {
        return Err(invalid);
    }
    for operation in &program.operations {
        if let Operation::Query {
            kind: QueryKind::SpellAnnouncedX,
            out,
            inputs,
        } = operation
            && out == runs
            && let [source] = inputs.as_slice()
            && program.parameters.contains(source)
        {
            let Some(EvaluationValue::Object(object)) = register(source.index) else {
                return Err(invalid);
            };
            if engine.rules_query().spell_announced_x(object) != Some(*count) {
                return Err(invalid);
            }
        }
    }
    Ok(())
}

pub(in crate::game) fn rebuild_library_choice_at_mode(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    prior: &[crate::game::in_flight::ObjectGroupSelection],
    mode_position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = rebuild_at_mode(
        engine,
        object,
        Some(chooser),
        Family::LibraryChoice,
        mode_position,
    )?;
    if super::explore::is_explore(engine, &evaluation) {
        if !prior.is_empty() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        validate_explore_progress(engine, &evaluation)?;
    }
    if matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::Scry(_))
    ) {
        super::scry::retain_first_answer(engine, object, &mut evaluation, prior)?;
    } else if !prior.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(evaluation)
}

pub(super) fn rebuild_coordinated_group(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    // The normalized typed group planner proves its current chooser after
    // replaying retained answers, including automatic empty-stage skips.
    rebuild(engine, object, None, Family::CoordinatedGroup)
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
    family: Family,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_at_mode(
        engine,
        object,
        chooser,
        family,
        super::modal_prefix::retained_position(engine, object),
    )
}

/// The library procedures that rebuild their own choices.
fn library_procedure(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
    program: &vizier_rules::Program,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    optional_search::try_rebuild(engine, object, chooser)
        .or_else(|| surveil_prefix::try_rebuild(engine, object, chooser))
        .or_else(|| {
            vizier_content_magic::decode_entry_mill(program)
                .is_ok_and(|(_, recovery)| recovery)
                .then(|| region_card_move_prefix::rebuild(engine, object, chooser))
        })
}

fn rebuild_at_mode(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
    family: Family,
    mode_position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = super::context::Context::load(engine.rules_query(), object)?;
    if matches!(family, Family::LibraryChoice)
        && let Some(result) = super::attached_choice_prefix::try_rebuild(engine, object, chooser)
            .or_else(|| super::chosen_movement::try_rebuild(engine, object, chooser))
    {
        return result;
    }
    let revealed_mode = if matches!(family, Family::Discard) {
        super::modal::revealed_discard_position(engine.rules_query(), &context)?
    } else {
        None
    };
    let mut evaluation = if let Some(position) = revealed_mode {
        if mode_position.is_some_and(|retained| retained != position) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        super::modal_prefix::rebuild(engine, object, Some(position))?
    } else if let Some(spliced) = super::splice::waiting(engine, &context, object, &|operation| {
        terminal_operation(family, operation)
    })? {
        spliced
    } else {
        let position =
            super::modal_prefix::position(engine, &context, object, mode_position, &|operation| {
                terminal_operation(family, operation)
            })?;
        super::modal_prefix::rebuild(engine, object, position)?
    };
    let (program, report) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if matches!(family, Family::LibraryChoice)
        && let Some(result) = library_procedure(engine, object, chooser, program)
    {
        return result;
    }
    let staged =
        super::staged_prefix::start(engine, &context, object, &mut evaluation, &|operation| {
            terminal_operation(family, operation)
        })?;
    if !staged
        && matches!(family, Family::LibraryChoice)
        && program.operations.iter().any(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::RelocateObject | ActionKind::DestroyObject,
                    ..
                }
            )
        })
    {
        return super::relocation_prefix::rebuild(engine, object, chooser);
    }
    // A draw request stays in this mode through the pending replacement.
    let draw_branch = matches!(family, Family::Draw) && library_prefix::stable_draw_branch(program);
    // The verified bound of the program: a search of two zones for two
    // descriptions reads more than any fixed small number.
    let mut available = report.worst_case_work;
    for _ in 0..1024 {
        let (program, _) = engine
            .pack
            .verified_program(evaluation.program)
            .ok_or(EngineFault::AbilityProgram)?;
        let before = evaluation.continuation.cursor.clone();
        let operation = if staged {
            evaluation
                .continuation
                .next_instruction(program)
                .map_err(|_| EngineFault::InvalidInFlightCursor)?
        } else {
            library_prefix::instruction(
                program,
                &evaluation,
                matches!(family, Family::LibraryChoice),
                draw_branch,
            )?
        };
        // This exact typed program makes a public battlefield selection; its
        // selected-set action is the same resumable decision owner as library
        // selection, but does not grant library inspection.
        let public_battlefield = matches!(family, Family::LibraryChoice)
            && *program == vizier_content_magic::selected_owned_nonland_exile_return_program();
        let terminal = terminal_operation(family, operation)
            || (public_battlefield
                && matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ObjectSelection,
                        ..
                    }
                ));
        // Plain draw and damage proposals have no output register. Their
        // committed mutations already belong to the graph. Discard these dry
        // proposals instead of applying them again. DamageWithResult stays
        // excluded: its resolved output needs separate historical evidence.
        if !(terminal
            || (draw_branch && matches!(operation, Operation::If { .. }))
            || super::read_only_operation(operation)
            || super::reading_loop::is(operation)
            || super::committed_prefix_operation(operation)
            || matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            )
            || (matches!(family, Family::LibraryChoice)
                && (library_prefix::committed(operation)
                    || matches!(operation, Operation::If { .. }))))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let work = crate::game::evaluator::operation_work(engine.pack.ruleset(), operation)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, work)?;
        let cursor = &evaluation.continuation.cursor;
        if chunk.fizzled || chunk.complete || cursor.complete || *cursor == before {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if super::reading_loop::is(operation) {
            super::reading_loop::finish(engine, &context, object, &mut evaluation, &mut available)?;
        }
        if matches!(family, Family::LibraryChoice)
            && matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::InspectLibraryTop,
                    ..
                }
            )
        {
            validate_inspection(engine.rules_query(), &chunk.effects, context.controller())?;
        }
        if terminal {
            let mut requests = if let [
                crate::game::evaluator::ProgramEffect::CoreAction(
                    crate::game::evaluator::CoreActionEffect::Explore { explorer },
                ),
            ] = chunk.effects.as_slice()
            {
                [EvaluationRequest::Scry(ScryInstruction {
                    player: super::explore::explorer_controller(engine, explorer)?,
                    count: 1,
                    bottom: None,
                })]
                .into()
            } else {
                super::counter_distribution::copied_requests(engine, object, &chunk.effects)?
                    .or_else(|| {
                        super::request::evaluated_requests(&chunk.effects, context.controller())
                    })
                    .ok_or(EngineFault::InvalidInFlightCursor)?
            };
            if !matches!(family, Family::Draw)
                && matches!(requests.front(), Some(EvaluationRequest::Draw(_)))
            {
                requests.pop_front();
            }
            if matches!(family, Family::Discard)
                && let Some(EvaluationRequest::ManaPayment(request)) = requests.front().cloned()
            {
                requests.pop_front();
                let discard_count = match request.settlement {
                    ManaPaymentSettlement::WaterbendOrDiscard(count) => count,
                    ManaPaymentSettlement::Answer(_) => 0,
                };
                if discard_count == 0 {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
                requests.push_front(EvaluationRequest::Discard(
                    crate::state::DiscardInstruction {
                        player: request.player,
                        chooser: request.player,
                        count: i64::from(discard_count),
                        only_if_drawn: false,
                        revealed_spell_types: None,
                    },
                ));
            }
            let request_chooser = match requests.front() {
                Some(EvaluationRequest::ObjectSelection(request))
                    if public_battlefield && request.library_owner.is_none() =>
                {
                    Some(request.player)
                }
                request => request_chooser(family, request)?,
            };
            if (request_chooser != chooser
                && !matches!(
                    (family, chooser),
                    (Family::Discard | Family::Clash | Family::Vote, None)
                ))
                || (!matches!(family, Family::Draw)
                    && requests.len() != 1
                    && !matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: ActionKind::DistributeCopiedCounterKinds,
                            ..
                        }
                    ))
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            evaluation.requests = requests;
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

// Every request variant is named so a new engine request requires an explicit
// admission or rejection here instead of disappearing behind a wildcard.
fn request_chooser(
    family: Family,
    request: Option<&EvaluationRequest>,
) -> Result<Option<PlayerId>, EngineFault> {
    let player = match request {
        Some(EvaluationRequest::CloakSubset(player)) if matches!(family, Family::CloakSubset) => {
            *player
        }
        Some(EvaluationRequest::Bidding(_)) if matches!(family, Family::Bidding) => {
            return Ok(None);
        }
        Some(EvaluationRequest::BoundedPlayerDraws(_))
            if matches!(family, Family::BoundedPlayerDraws) =>
        {
            return Ok(None);
        }
        Some(EvaluationRequest::Vote(_)) if matches!(family, Family::Vote) => return Ok(None),
        Some(EvaluationRequest::Clash(_)) if matches!(family, Family::Clash) => return Ok(None),
        Some(EvaluationRequest::PublicLibraryPiles(_))
            if matches!(family, Family::PublicLibraryPiles) =>
        {
            return Ok(None);
        }
        Some(EvaluationRequest::AdjustExistingCounters(request))
            if matches!(family, Family::AdjustExistingCounters) =>
        {
            request.player
        }
        Some(EvaluationRequest::CounterChoice(request))
            if matches!(family, Family::CounterChoice) =>
        {
            request.player
        }
        Some(EvaluationRequest::CounterDistribution(request))
            if matches!(family, Family::CounterDistribution) =>
        {
            request.chooser
        }
        Some(EvaluationRequest::Discard(request)) if matches!(family, Family::Discard) => {
            request.chooser
        }
        Some(EvaluationRequest::ConniveDiscard(request)) if matches!(family, Family::Discard) => {
            request.player
        }
        Some(EvaluationRequest::RegionCardMove(request))
            if matches!(family, Family::LibraryChoice) =>
        {
            request.player
        }
        Some(EvaluationRequest::ObjectSelection(request))
            if request.library_owner.is_some() && matches!(family, Family::LibraryChoice) =>
        {
            request.player
        }
        Some(EvaluationRequest::BasicLandSearch(request))
            if matches!(family, Family::LibraryChoice) =>
        {
            request.player
        }
        Some(EvaluationRequest::LibraryTopChoice(request))
            if matches!(family, Family::LibraryChoice) =>
        {
            request.player
        }
        Some(EvaluationRequest::Scry(request)) if matches!(family, Family::LibraryChoice) => {
            request.player
        }
        Some(EvaluationRequest::Draw(request)) if matches!(family, Family::Draw) => request.player,
        Some(EvaluationRequest::OutsideCard(request)) if matches!(family, Family::OutsideCard) => {
            request.player
        }
        Some(EvaluationRequest::ManaPayment(request)) if matches!(family, Family::ManaPayment) => {
            request.player
        }
        Some(EvaluationRequest::RandomHandLife(request))
            if matches!(family, Family::RandomHandLife) =>
        {
            request.player
        }
        Some(EvaluationRequest::CoordinatedLandSelection(_))
            if matches!(family, Family::CoordinatedGroup) =>
        {
            return Ok(None);
        }
        Some(
            EvaluationRequest::Discover(_)
            | EvaluationRequest::EntryDevour(_)
            | EvaluationRequest::EntryInteger(_)
            | EvaluationRequest::BasicLandSearch(_)
            | EvaluationRequest::RegionCardMove(_)
            | EvaluationRequest::Discard(_)
            | EvaluationRequest::LibraryTopChoice(_)
            | EvaluationRequest::Scry(_)
            | EvaluationRequest::Draw(_)
            | EvaluationRequest::Clash(_)
            | EvaluationRequest::Vote(_)
            | EvaluationRequest::CalledCoinSeries(_)
            | EvaluationRequest::LibraryMillWalk(_)
            | EvaluationRequest::ObjectCoinFlips(_)
            | EvaluationRequest::RandomHandLife(_)
            | EvaluationRequest::CoordinatedLandSelection(_)
            | EvaluationRequest::PerformBlight(_)
            | EvaluationRequest::CloakSubset(_)
            | EvaluationRequest::Populate(_)
            | EvaluationRequest::Proliferate(_)
            | EvaluationRequest::OutsideCard(_)
            | EvaluationRequest::ManaPayment(_)
            | EvaluationRequest::CounterPayment(_)
            | EvaluationRequest::AdjustExistingCounters(_)
            | EvaluationRequest::CounterChoice(_)
            | EvaluationRequest::DrawCast(_)
            | EvaluationRequest::ResourcePayment(_)
            | EvaluationRequest::Venture(_)
            | EvaluationRequest::AttackingCopies(_)
            | EvaluationRequest::ValueChoice(_)
            | EvaluationRequest::ConniveDiscard(_)
            | EvaluationRequest::ConniveCounter(_)
            | EvaluationRequest::ObjectSelection(_)
            | EvaluationRequest::Bidding(_)
            | EvaluationRequest::BoundedPlayerDraws(_)
            | EvaluationRequest::PublicLibraryPiles(_)
            | EvaluationRequest::CounterDistribution(_)
            | EvaluationRequest::StackCopy(_)
            | EvaluationRequest::Retarget(_)
            | EvaluationRequest::SimultaneousSacrifice(_)
            | EvaluationRequest::PlayersObjectSelection(_)
            | EvaluationRequest::PhaseOutSubset(_)
            | EvaluationRequest::MiracleReveal { .. }
            | EvaluationRequest::SourceChoice(_)
            | EvaluationRequest::Damage(_),
        )
        | None => return Err(EngineFault::InvalidInFlightCursor),
    };
    Ok(Some(player))
}

/// Authenticate an already committed inspection without issuing another reveal.
fn validate_inspection(
    engine: crate::game::query::RulesQuery<'_>,
    effects: &[crate::game::evaluator::ProgramEffect],
    controller: PlayerId,
) -> Result<(), EngineFault> {
    use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
    match effects {
        [
            ProgramEffect::CoreAction(CoreActionEffect::InspectLibraryTop {
                player,
                viewer,
                count,
            }),
        ] if *player == controller && *viewer == *player && *count > 0 => Ok(()),
        // A look at another player's library is authentic if the controller
        // still knows each card of that window.
        [
            ProgramEffect::CoreAction(CoreActionEffect::InspectLibraryTop {
                player,
                viewer,
                count,
            }),
        ] if *viewer == controller && *count > 0 => {
            let library = engine.location(crate::state::ZoneKind::Library, Some(*player));
            let facts = crate::game::knowledge::ObjectKnowledgeSpec::SELECTED_POSITION.facts;
            if engine
                .objects_in(library)
                .iter()
                .rev()
                .take(usize::from(*count))
                .all(|object| engine.object_knowledge(*viewer, *object).contains(facts))
            {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightCursor)
            }
        }
        [
            ProgramEffect::CoreAction(CoreActionEffect::InspectLibraryObjects {
                player,
                viewer,
                objects,
            }),
        ] if *viewer == controller => {
            let objects = crate::game::library_inspection::exact_top(engine, *player, objects)
                .map_err(|_| EngineFault::InvalidInFlightCursor)?;
            let facts = crate::game::knowledge::ObjectKnowledgeSpec::SELECTED_POSITION.facts;
            if objects
                .into_iter()
                .all(|object| engine.object_knowledge(*viewer, object).contains(facts))
            {
                Ok(())
            } else {
                Err(EngineFault::InvalidInFlightCursor)
            }
        }
        _ => Err(EngineFault::InvalidInFlightCursor),
    }
}

fn terminal_operation(family: Family, operation: &Operation) -> bool {
    match family {
        Family::CloakSubset => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::Cloak,
                ..
            }
        ),
        Family::ManaPayment => matches!(
            operation,
            Operation::PayCost { .. }
                | Operation::ApplyAction {
                    kind: ActionKind::WaterbendOrDiscard,
                    ..
                }
        ),
        Family::Vote => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ConductVote,
                ..
            }
        ),
        Family::CounterChoice => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::RemoveChosenCounters
                    | ActionKind::MoveChosenCounters
                    | ActionKind::RemoveChosenCountersOfKind
                    | ActionKind::DistributeMovedCounters
                    | ActionKind::MoveChosenCountersOfKind,
                ..
            }
        ),
        Family::CounterDistribution => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::DistributeCountersAtResolution
                    | ActionKind::DistributeCopiedCounterKinds,
                ..
            }
        ),
        Family::Bidding => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ConductBidding,
                ..
            }
        ),
        Family::BoundedPlayerDraws => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::BoundedPlayerDraws,
                ..
            }
        ),
        Family::PublicLibraryPiles => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::PublicLibraryPileChoice,
                ..
            }
        ),
        Family::AdjustExistingCounters => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::AdjustExistingCounters,
                ..
            }
        ),
        Family::Clash => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::Clash,
                ..
            }
        ),
        Family::Discard => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::TargetHandDiscardByChooser
                    | ActionKind::RevealHandSpellDiscardByChooser
                    | ActionKind::DiscardChosen
                    | ActionKind::Recruit
                    | ActionKind::DrawThenDiscardChosen
                    | ActionKind::Connive
                    | ActionKind::WaterbendOrDiscard,
                ..
            }
        ),
        Family::LibraryChoice => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::SearchBasicLandToBattlefield
                    | ActionKind::BindLibrarySelection
                    | ActionKind::RegionCardSelection
                    | ActionKind::RevealCreatureWithCountersAndHexproof
                    | ActionKind::LibraryTopChoiceAfterDraw
                    | ActionKind::ReorderRegionTop
                    | ActionKind::Explore,
                ..
            }
        ),
        Family::CoordinatedGroup => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::EachPlayerResourceSequence,
                ..
            }
        ),
        Family::Draw => matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                ..
            } | Operation::ApplyAction {
                kind: ActionKind::DrawRevealDiscardUnlessCardTypes
                    | ActionKind::Recruit
                    | ActionKind::Connive
                    | ActionKind::DrawThenDiscardChosen
                    | ActionKind::LibraryTopChoiceAfterDraw
                    | ActionKind::RevealedDraw,
                ..
            }
        ),
        Family::RandomHandLife => matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::RandomHandProcedure,
                ..
            }
        ),
        Family::OutsideCard => matches!(operation, Operation::ChooseOutsideCard { .. }),
    }
}

pub(in crate::game) fn rebuild_cloak_subset(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_at_mode(engine, object, Some(player), Family::CloakSubset, position)
}
