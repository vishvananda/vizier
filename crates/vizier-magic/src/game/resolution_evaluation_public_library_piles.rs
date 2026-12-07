//! Public library partition and placement through staged resolution.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_core::{ObjectId, PlayerId};

use crate::game::command::BoundaryPlan;
use crate::game::in_flight::{
    InFlightAction, InFlightStage, ObjectGroupChoiceSpec, PlayerChoicePurpose,
};
use crate::game::{EngineFault, MagicEngine, MagicOutcome, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, DecisionValue, EvaluationRequest, EvaluationValue, ObjectReference,
    ProgramEvaluation, PublicLibraryPilePhase as Phase, PublicLibraryPileRequest, RulesSource,
    TargetRef, ZoneKind,
};

use super::Step;

pub(in crate::game) fn request(
    evaluation: &ProgramEvaluation,
) -> Option<&PublicLibraryPileRequest> {
    let EvaluationRequest::PublicLibraryPiles(request) = evaluation.requests.front()? else {
        return None;
    };
    Some(request)
}

pub(in crate::game) fn current(engine: &MagicEngine) -> Option<&PublicLibraryPileRequest> {
    request(engine.in_flight.as_ref()?.evaluation.as_ref()?)
}

pub(in crate::game) fn label(engine: &MagicEngine, second: bool) -> Option<String> {
    let request = current(engine)?;
    let Phase::Choose { first, .. } = request.phase else {
        return None;
    };
    let cards = pile(&request.window, first, second);
    let title = if second { "Second pile" } else { "First pile" };
    if cards.is_empty() {
        return Some(format!("{title} (empty)"));
    }
    let catalog = engine.pack.catalog();
    let names = cards
        .iter()
        .map(|&card| {
            let definition = catalog.card(engine.card_definition(card)?)?;
            Some(
                catalog
                    .registries
                    .card_names
                    .get(definition.name)?
                    .external_id
                    .as_str(),
            )
        })
        .collect::<Option<Vec<_>>>()?;
    Some(format!("{title} ({})", names.join(", ")))
}

pub(in crate::game) fn group_prompt(engine: &MagicEngine) -> Option<&'static str> {
    match current(engine)?.phase {
        Phase::Partition { .. } => Some("Choose cards for the first pile"),
        Phase::OrderGraveyard { .. } => Some("Order the unchosen cards into your graveyard"),
        Phase::Reveal | Phase::Nominate { .. } | Phase::Choose { .. } => None,
    }
}

fn request_mut(
    evaluation: &mut ProgramEvaluation,
) -> Result<&mut PublicLibraryPileRequest, EngineFault> {
    let Some(EvaluationRequest::PublicLibraryPiles(request)) = evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    Ok(request)
}

fn top<'a>(
    engine: &'a MagicEngine,
    request: &PublicLibraryPileRequest,
) -> impl Iterator<Item = ObjectId> + 'a {
    engine
        .objects_in(engine.location(ZoneKind::Library, Some(request.controller)))
        .iter()
        .rev()
        .take(usize::from(request.count))
        .copied()
}

fn opponents(engine: &MagicEngine, controller: PlayerId) -> Vec<PlayerId> {
    engine.rules_query().resolution_opponents(controller)
}

fn pile(window: &[ObjectId], first: u8, second: bool) -> Vec<ObjectId> {
    window
        .iter()
        .enumerate()
        .filter_map(|(index, object)| (((first & (1 << index)) != 0) != second).then_some(*object))
        .collect()
}

fn mask(window: &[ObjectId], selected: &[ObjectId]) -> Result<u8, EngineFault> {
    let mut bits = 0_u8;
    for object in selected {
        let index = window
            .iter()
            .position(|card| card == object)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let bit = 1 << index;
        if bits & bit != 0 {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        bits |= bit;
    }
    Ok(bits)
}

pub(super) fn validate_evaluation(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: &PublicLibraryPileRequest,
) -> Result<(), EngineFault> {
    let invalid = EngineFault::InvalidInFlightCursor;
    let program = engine
        .pack
        .catalog()
        .program(evaluation.program)
        .ok_or(invalid)?;
    let cursor = &evaluation.continuation.cursor;
    if vizier_content_magic::public_library_piles::decode(program)
        != Some((request.count, request.opponent_separates))
        || evaluation.requests.len() != 1
        || !cursor.frames.is_empty()
        || usize::try_from(cursor.root_next) != Ok(program.operations.len() - 1)
        || evaluation.continuation.registers.values.first()
            != Some(&Some(EvaluationValue::Player(request.controller)))
        || !engine.rules_query().player_is_playing(request.controller)
    {
        return Err(invalid);
    }
    if request.phase == Phase::Reveal {
        return if request.window.is_empty() {
            Ok(())
        } else {
            Err(invalid)
        };
    }
    if request.window.is_empty() || !request.window.iter().copied().eq(top(engine, request)) {
        return Err(invalid);
    }
    let query = engine.rules_query();
    let known_opponent = |opponent| {
        engine.active_game().players.contains_key(&opponent)
            && query.players_are_opponents(request.controller, opponent)
    };
    let first = match request.phase {
        Phase::Nominate { first } if first.is_none() == request.opponent_separates => first,
        Phase::Reveal | Phase::Nominate { .. } => return Err(invalid),
        Phase::Partition { opponent }
            if opponent.is_some() == request.opponent_separates
                && opponent.is_none_or(known_opponent) =>
        {
            None
        }
        Phase::Choose { opponent, first }
        | Phase::OrderGraveyard {
            opponent, first, ..
        } if known_opponent(opponent) => Some(first),
        Phase::Partition { .. } | Phase::Choose { .. } | Phase::OrderGraveyard { .. } => {
            return Err(invalid);
        }
    };
    if first.is_some_and(|first| first >= (1 << request.window.len())) {
        return Err(invalid);
    }
    Ok(())
}

pub(in crate::game) fn offer(
    engine: &MagicEngine,
    object: ObjectId,
    request: &PublicLibraryPileRequest,
) -> Option<(PlayerId, InFlightStage)> {
    let group = |candidates: Vec<ObjectId>, ordered| {
        let maximum = u32::try_from(candidates.len()).ok()?;
        Some(InFlightStage::ObjectGroupChoice {
            source: Some(object),
            kind: ObjectGroupChoiceKind::LibrarySelection,
            minimum: if ordered { maximum } else { 0 },
            maximum,
            ordered,
            candidates,
        })
    };
    Some(match request.phase {
        Phase::Reveal => return None,
        Phase::Nominate { .. } => {
            let candidates = opponents(engine, request.controller);
            if candidates.len() < 2 {
                return None;
            }
            (
                request.controller,
                InFlightStage::PlayerChoice {
                    candidates,
                    purpose: PlayerChoicePurpose::ResolutionOpponent,
                },
            )
        }
        Phase::Partition { opponent } => (
            opponent.unwrap_or(request.controller),
            group(request.window.clone(), false)?,
        ),
        Phase::Choose { opponent, .. } => (
            if request.opponent_separates {
                request.controller
            } else {
                opponent
            },
            InFlightStage::ValueChoice {
                candidates: vec![DecisionValue::Bool(false), DecisionValue::Bool(true)],
            },
        ),
        Phase::OrderGraveyard {
            first,
            choose_second,
            ..
        } => {
            let unchosen = pile(&request.window, first, !choose_second);
            if unchosen.len() < 2 {
                return None;
            }
            (request.controller, group(unchosen, true)?)
        }
    })
    .filter(|(player, _)| engine.rules_query().player_is_playing(*player))
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let request = request(evaluation).ok_or(EngineFault::InvalidInFlightCursor)?;
    validate_evaluation(engine, evaluation, request)?;
    let Some((player, stage)) = offer(engine, cursor.subject.object(), request) else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if player != cursor.decision_player || stage != cursor.stage {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn group(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    validate(engine, cursor)?;
    let InFlightStage::ObjectGroupChoice {
        source,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    Ok(ObjectGroupChoiceSpec {
        source: *source,
        kind: *kind,
        minimum: *minimum,
        maximum: *maximum,
        ordered: *ordered,
        candidates: candidates.clone(),
    })
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    let request = request_mut(evaluation)?;
    let mut plan = super::resolution_prefix(view, object);
    if request.phase == Phase::Reveal {
        request.window = top(view, request).collect();
        let query = view.rules_query();
        let viewers = view.participating_players();
        let mut revealed = crate::game::knowledge::objects_mutations(
            query,
            &RulesSource::Object(ObjectReference::Live(object)),
            &viewers,
            &request.window,
        )?;
        crate::game::knowledge::record_public_zone_reveal(
            query,
            &viewers,
            &request.window,
            &mut revealed,
        );
        plan.before.extend(revealed);
        request.phase = if request.opponent_separates {
            Phase::Nominate { first: None }
        } else {
            Phase::Partition { opponent: None }
        };
    }
    let decision = if request.window.is_empty() {
        evaluation.requests.pop_front();
        None
    } else {
        if let Phase::Nominate { first } = request.phase {
            match opponents(view, request.controller).as_slice() {
                [] => return Err(EngineFault::InvalidInFlightChoices),
                [opponent] => request.phase = nominated(*opponent, first),
                _ => {}
            }
        }
        offer(view, object, request)
    };
    let (state, initial, events) = super::stage_prepared(view, object, cause, plan)?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

fn nominated(opponent: PlayerId, first: Option<u8>) -> Phase {
    match first {
        None => Phase::Partition {
            opponent: Some(opponent),
        },
        Some(first) => Phase::Choose { opponent, first },
    }
}

/// Re-nominate a departed opponent only while that opponent still owes a choice.
pub(super) fn refresh_opponent(
    evaluation: &mut ProgramEvaluation,
    departed: PlayerId,
) -> Result<(), EngineFault> {
    let request = request_mut(evaluation)?;
    request.phase = match request.phase {
        Phase::Partition {
            opponent: Some(opponent),
        } if opponent == departed => Phase::Nominate { first: None },
        Phase::Choose { opponent, first }
            if opponent == departed && !request.opponent_separates =>
        {
            Phase::Nominate { first: Some(first) }
        }
        phase @ (Phase::Reveal
        | Phase::Nominate { .. }
        | Phase::Partition { .. }
        | Phase::Choose { .. }
        | Phase::OrderGraveyard { .. }) => phase,
    };
    Ok(())
}

fn nominate(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    opponent: PlayerId,
) -> Result<(), EngineFault> {
    let request = request_mut(evaluation)?;
    let Phase::Nominate { first } = request.phase else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if !opponents(engine, request.controller).contains(&opponent) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    request.phase = nominated(opponent, first);
    Ok(())
}

pub(super) fn apply_group(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let request = request_mut(evaluation)?;
    match request.phase {
        Phase::Partition { opponent } => {
            let first = mask(&request.window, selected)?;
            request.phase = match opponent {
                Some(opponent) => Phase::Choose { opponent, first },
                None => Phase::Nominate { first: Some(first) },
            };
            Ok(BoundaryPlan::default())
        }
        Phase::OrderGraveyard {
            first,
            choose_second,
            ..
        } => {
            let expected = pile(&request.window, first, !choose_second);
            if expected.len() != selected.len() || mask(&expected, selected).is_err() {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            let plan = placement(engine, request, first, choose_second, selected)?;
            evaluation.requests.pop_front();
            Ok(plan)
        }
        Phase::Reveal | Phase::Nominate { .. } | Phase::Choose { .. } => {
            Err(EngineFault::InvalidInFlightChoices)
        }
    }
}

fn apply_value(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    choose_second: bool,
) -> Result<BoundaryPlan, EngineFault> {
    let request = request_mut(evaluation)?;
    let Phase::Choose { opponent, first } = request.phase else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let unchosen = pile(&request.window, first, !choose_second);
    if unchosen.len() > 1 {
        request.phase = Phase::OrderGraveyard {
            opponent,
            first,
            choose_second,
        };
        return Ok(BoundaryPlan::default());
    }
    let plan = placement(engine, request, first, choose_second, &unchosen)?;
    evaluation.requests.pop_front();
    Ok(plan)
}

pub(in crate::game) fn resume_opponent(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    opponent: PlayerId,
) -> MagicOutcome {
    resume(engine, cursor, |engine, evaluation| {
        nominate(engine, evaluation, opponent)?;
        Ok(BoundaryPlan::default())
    })
}

pub(super) fn resume_value(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    value: DecisionValue,
) -> MagicOutcome {
    let DecisionValue::Bool(choose_second) = value else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightChoices);
    };
    resume(engine, cursor, |engine, evaluation| {
        apply_value(engine, evaluation, choose_second)
    })
}

fn resume(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    apply: impl FnOnce(&MagicEngine, &mut ProgramEvaluation) -> Result<BoundaryPlan, EngineFault>,
) -> MagicOutcome {
    let faulted = crate::game::command::faulted;
    if let Err(error) = validate(engine, cursor) {
        return faulted(error);
    }
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let plan = match apply(engine, &mut evaluation) {
        Ok(plan) => plan,
        Err(error) => return faulted(error),
    };
    let prefix = if request(&evaluation).is_some() {
        super::Prefix::RefreshRequest(plan)
    } else {
        super::Prefix::FinishRequest(plan)
    };
    super::run(
        engine,
        cursor.meta,
        cursor.subject.object(),
        evaluation,
        Some(prefix),
    )
}

fn placement(
    engine: &MagicEngine,
    request: &PublicLibraryPileRequest,
    first: u8,
    choose_second: bool,
    ordered_graveyard: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let query = engine.rules_query();
    let mut plan = BoundaryPlan::default();
    let selected = pile(&request.window, first, choose_second);
    for (objects, zone) in [
        (selected.as_slice(), ZoneKind::Hand),
        (ordered_graveyard, ZoneKind::Graveyard),
    ] {
        let mut batch = Vec::with_capacity(objects.len());
        for object in objects {
            let owner = query
                .owner(*object)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            let destination = query.location(zone, Some(owner));
            if let Some(movement) = crate::game::zone_move::plan(
                query,
                &TargetRef::Object(*object),
                destination,
                owner,
            )? {
                batch.push(movement);
            }
        }
        if !batch.is_empty() {
            plan.zone_change_batches.push(batch);
        }
    }
    Ok(plan)
}
