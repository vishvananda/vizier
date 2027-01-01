//! Suspend a scalar instruction and install its typed answer in the retained register.

use super::Step;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, Color, CounterHolder, DecisionValue, EvaluationRequest, EvaluationValue,
    ProgramEvaluation, TargetRef, ValueChoiceInstruction,
};
use vizier_rules::{Operation, ScalarChoiceKind};

pub(super) fn program_chooses(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        Operation::Choose { .. } => true,
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => program_chooses(then_operations) || program_chooses(else_operations),
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => program_chooses(operations),
        _ => false,
    })
}

/// Every number from zero to `held`, within the bound of one choice.
fn amounts(held: i64) -> Vec<DecisionValue> {
    let most = u16::try_from(held.max(0))
        .unwrap_or(u16::MAX)
        .min(vizier_rules::MAXIMUM_BOUNDED_ITEMS - 1);
    (0..=most).map(DecisionValue::VoteOption).collect()
}

/// The kinds of counters on a permanent or a player (rule 122.1).
fn counter_kinds(engine: &MagicEngine, source: Option<CounterHolder>) -> Vec<DecisionValue> {
    let counters = source.and_then(|source| match source {
        CounterHolder::Object(object) => engine
            .rules_query()
            .object(object)
            .filter(|object| {
                matches!(&object.role, crate::state::ObjectRole::Permanent(permanent)
                    if !permanent.phased_out)
            })
            .map(|object| &object.counters),
        CounterHolder::Player(player) => engine
            .rules_query()
            .player_is_playing(player)
            .then(|| engine.player(player))
            .flatten()
            .map(|player| &player.counters),
    });
    counters
        .filter(|counters| counters.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
        .map_or_else(Vec::new, |counters| {
            counters
                .keys()
                .copied()
                .map(DecisionValue::CounterKind)
                .collect()
        })
}

pub(super) fn candidates(
    engine: &MagicEngine,
    request: ValueChoiceInstruction,
) -> Vec<DecisionValue> {
    match request.domain {
        ScalarChoiceKind::CounterKind => counter_kinds(engine, request.counter_source),
        ScalarChoiceKind::VoteOption => Vec::new(),
        // A payer can pay only what they have (rules 118.3 and 119.4).
        ScalarChoiceKind::EnergyAmount => {
            engine
                .player(request.player)
                .map_or_else(Vec::new, |state| {
                    amounts(
                        state
                            .counters
                            .get(&crate::game::counter_kind::ENERGY_COUNTER)
                            .map_or(0, |count| count.get()),
                    )
                })
        }
        ScalarChoiceKind::LifeAmount => engine
            .player(request.player)
            .map_or_else(Vec::new, |state| amounts(state.life.get())),
        ScalarChoiceKind::Player | ScalarChoiceKind::RandomPlayer => engine
            .rules_query()
            .participating_players()
            .into_iter()
            .map(DecisionValue::Player)
            .collect(),
        ScalarChoiceKind::OtherPlayer => engine
            .rules_query()
            .participating_players()
            .into_iter()
            .filter(|player| *player != request.player)
            .map(DecisionValue::Player)
            .collect(),
        ScalarChoiceKind::Opponent | ScalarChoiceKind::RandomOpponent => engine
            .rules_query()
            .resolution_opponents(request.player)
            .into_iter()
            .map(DecisionValue::Player)
            .collect(),
        ScalarChoiceKind::PlayerSubset(mask) => engine
            .rules_query()
            .participating_players()
            .into_iter()
            .filter(|player| {
                player.0 < vizier_rules::PLAYER_SUBSET_BITS
                    && u32::from(mask) & (1 << player.0) != 0
            })
            .map(DecisionValue::Player)
            .collect(),
        ScalarChoiceKind::Branch(count) => (0..u16::from(count))
            .map(DecisionValue::VoteOption)
            .collect(),
        ScalarChoiceKind::BranchSubset(mask) => (0..8_u16)
            .filter(|place| u16::from(mask) & (1 << place) != 0)
            .map(DecisionValue::VoteOption)
            .collect(),
        ScalarChoiceKind::Color => Color::ALL.into_iter().map(DecisionValue::Color).collect(),
        ScalarChoiceKind::ColorSubset(mask) => Color::ALL
            .into_iter()
            .enumerate()
            .filter(|(place, _)| mask & (1 << place) != 0)
            .map(|(_, color)| DecisionValue::Color(color))
            .collect(),
        ScalarChoiceKind::Boolean => [false, true].into_iter().map(DecisionValue::Bool).collect(),
        ScalarChoiceKind::CreatureType => engine
            .pack
            .creature_types
            .iter()
            .copied()
            .map(DecisionValue::CreatureType)
            .collect(),
        ScalarChoiceKind::BasicLandType => vizier_content_magic::BasicLandType::ALL
            .into_iter()
            .map(DecisionValue::BasicLandType)
            .collect(),
        ScalarChoiceKind::LandType => vizier_content_magic::LandType::ALL
            .into_iter()
            .map(DecisionValue::LandType)
            .collect(),
        ScalarChoiceKind::CardTypeSubset(mask) => vizier_content_magic::DeckCardType::ALL
            .into_iter()
            .filter(|kind| mask & kind.bit() != 0)
            .map(DecisionValue::CardType)
            .collect(),
        ScalarChoiceKind::NumberRange { min, max } => (u16::from(min)..=u16::from(max))
            .map(DecisionValue::VoteOption)
            .collect(),
        ScalarChoiceKind::NumberPair { first, second } => {
            std::collections::BTreeSet::from([u16::from(first), u16::from(second)])
                .into_iter()
                .map(DecisionValue::VoteOption)
                .collect()
        }
        ScalarChoiceKind::CreatureTypeExceptWall => {
            let wall = engine.pack.catalog().registries.subtypes.id_for("Wall");
            engine
                .pack
                .creature_types
                .iter()
                .copied()
                .filter(|kind| Some(*kind) != wall)
                .map(DecisionValue::CreatureType)
                .collect()
        }
        ScalarChoiceKind::CardNameWithin(restriction) => {
            crate::game::entry_values::name_choice::names_within(engine, restriction)
                .into_iter()
                .map(DecisionValue::CardName)
                .collect()
        }
        ScalarChoiceKind::CardName => engine
            .pack
            .catalog()
            .registries
            .card_names
            .entries()
            .iter()
            .enumerate()
            .map(|(index, _)| {
                DecisionValue::CardName(vizier_content_magic::CardNameId::from_index(
                    u32::try_from(index).expect("card name count"),
                ))
            })
            .collect(),
    }
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: ValueChoiceInstruction,
) -> Result<(), EngineFault> {
    if !engine.active_game().players.contains_key(&request.player)
        || (request.domain == ScalarChoiceKind::CounterKind) != request.counter_source.is_some()
        || evaluation
            .continuation
            .registers
            .values
            .get(usize::from(request.result))
            != Some(&Some(EvaluationValue::PendingChoice(request.domain)))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if matches!(
        request.domain,
        ScalarChoiceKind::CreatureType | ScalarChoiceKind::Color
    ) {
        super::creature_types::validate_visit(engine, evaluation, request.player, request.domain)?;
    }
    if request.domain == ScalarChoiceKind::Boolean {
        super::guess::question(engine, evaluation)?;
    }
    if let Some(source) = request.counter_source {
        validate_counter_source(engine, evaluation, request, source)?;
    }
    Ok(())
}

fn validate_counter_source(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: ValueChoiceInstruction,
    source: CounterHolder,
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightCursor;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(invalid)?;
    let cursor = &evaluation.continuation.cursor;
    let registers = &evaluation.continuation.registers.values;
    // A dynamic domain is admitted at its verified choice point, outside any
    // loop. Bind both the persisted domain and the donor register before
    // offering answers.
    let position = super::staged_prefix::waiting_position(cursor)
        .filter(|position| !position.in_loop())
        .ok_or(invalid)?;
    let blocks = position.blocks(program).ok_or(invalid)?;
    let selection_and_choice = position
        .at
        .checked_sub(1)
        .and_then(|start| blocks.last()?.get(start..=position.at));
    let Some(
        [
            Operation::Select {
                out: selected_options,
                selector,
                inputs,
                ..
            },
            Operation::Choose {
                out,
                options,
                kind: vizier_rules::DecisionKind::CounterKind,
                ..
            },
        ],
    ) = selection_and_choice
    else {
        return Err(invalid);
    };
    let donor = match inputs.as_slice() {
        [donor, _] if *selector == vizier_rules::SelectorKind::CounterKindsForTransfer => donor,
        [donor, _, _] if *selector == vizier_rules::SelectorKind::CounterKindsToRemove => donor,
        _ => return Err(invalid),
    };
    if out.index != request.result
        || options != selected_options
        || registers.get(usize::from(options.index))
            != Some(&Some(EvaluationValue::CounterKindOptions(Some(source))))
        || registers.get(usize::from(donor.index))
            != Some(&Some(EvaluationValue::Target(match source {
                CounterHolder::Object(object) => TargetRef::Object(object),
                CounterHolder::Player(player) => TargetRef::Player(player),
            })))
    {
        return Err(invalid);
    }
    Ok(())
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: ValueChoiceInstruction,
) -> Result<(), EngineFault> {
    let InFlightStage::ValueChoice {
        candidates: retained,
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if cursor.decision_player != request.player
        || retained.is_empty()
        || *retained != candidates(engine, request)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: vizier_core::ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: ValueChoiceInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, evaluation, request)?;
    if super::departure::departed_visit(view, evaluation, request.player)
        && let Some(answer) = super::departure::departed_answer(request.domain, true)
    {
        evaluation.continuation.registers.values[usize::from(request.result)] = Some(answer);
        evaluation.requests.pop_front();
        let (state, initial, events) =
            super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
        return Ok(Step {
            state,
            initial,
            events,
            decision: None,
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    let candidates = candidates(view, request);
    if candidates.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if request.domain.by_chance() {
        return draw(view, object, evaluation, cause, request, &candidates);
    }
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision: Some((request.player, InFlightStage::ValueChoice { candidates })),
        pending: None,
        complete: false,
        work_required: None,
    })
}

/// Install an answer that chance gives: one recorded outcome of the match's
/// random source picks among the candidates, and no player is asked.
fn draw(
    view: &MagicEngine,
    object: vizier_core::ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: ValueChoiceInstruction,
    candidates: &[DecisionValue],
) -> Result<Step, EngineFault> {
    let mut plan = super::resolution_prefix(view, object);
    let domain = u64::try_from(candidates.len()).map_err(|_| EngineFault::ProgramEvaluation)?;
    let (index, _, event) = crate::game::random_outcome::index(
        view.rules_query().address().game,
        view.rules_query().rng_snapshot(),
        domain,
    )?;
    let drawn = usize::try_from(index)
        .ok()
        .and_then(|index| candidates.get(index))
        .ok_or(EngineFault::ProgramEvaluation)?;
    plan.before.push(event);
    evaluation.continuation.registers.values[usize::from(request.result)] =
        Some(drawn.evaluation_value());
    evaluation.requests.pop_front();
    let (state, initial, events) = super::stage_prepared(view, object, cause, plan)?;
    Ok(Step {
        state,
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
    _meta: MagicCommandMeta,
    cursor: &InFlightAction,
    selected: DecisionValue,
) -> MagicOutcome {
    if matches!(
        cursor.evaluation.as_ref().and_then(|e| e.requests.front()),
        Some(EvaluationRequest::Vote(_))
    ) {
        return super::voting::resume_value(engine, cursor, selected);
    }
    if super::called_coins::current(cursor).is_some() {
        return super::called_coins::resume(engine, cursor, selected);
    }
    if super::public_library_piles::current(engine).is_some() {
        return super::public_library_piles::resume_value(engine, cursor, selected);
    }
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::AdjustExistingCounters(_))
    ) {
        return super::counter_adjustment::resume(engine, cursor, evaluation, selected);
    }
    if matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::CounterChoice(_))
    ) {
        return super::counter_choice::resume(engine, cursor, evaluation, selected);
    }
    let Some(EvaluationRequest::ValueChoice(request)) = evaluation.requests.front().cloned() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if validate_instruction(engine, &evaluation, request).is_err()
        || !selected.is_in(request.domain)
        || !candidates(engine, request).contains(&selected)
    {
        return crate::game::command::faulted(EngineFault::InvalidInFlightChoices);
    }
    evaluation.continuation.registers.values[usize::from(request.result)] =
        Some(selected.evaluation_value());
    evaluation.requests.pop_front();
    engine.in_flight = Some(cursor.clone());
    let object = cursor.subject.object();
    let prefix = super::resolution_prefix(engine, object);
    // Each scalar answer resumes the command that opened the retained
    // resolution. The answerer can change between requests, so using its
    // metadata here would orphan the original idempotency record.
    super::run(
        engine,
        cursor.meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(prefix)),
    )
}
