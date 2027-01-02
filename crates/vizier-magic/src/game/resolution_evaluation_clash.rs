//! CR 701.30: simultaneous reveal, APNAP answers, simultaneous placement.

use super::{Step, stage_prepared};
use crate::game::command::BoundaryPlan;
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::in_flight::{
    InFlightAction, InFlightStage, ObjectGroupChoiceSpec, PlayerChoicePurpose,
};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, ClashCard, ClashInstruction, EvaluationRequest, EvaluationValue, MagicEventKind,
    ObjectReference, PerformedKeywordAction, ProgramEvaluation, RegionReorderEvent, RulesSource,
    ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{CLASH_WIN_CAPTURE, wins_clash};

pub(super) fn evaluated_request(
    effects: &[crate::game::evaluator::ProgramEffect],
) -> Option<EvaluationRequest> {
    use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
    let [
        ProgramEffect::CoreAction(CoreActionEffect::Clash {
            player,
            repeat_process,
            opponent,
        }),
    ] = effects
    else {
        return None;
    };
    Some(EvaluationRequest::Clash(ClashInstruction {
        controller: *player,
        repeat_process: *repeat_process,
        opponent: *opponent,
        revealed: false,
        cards: Vec::new(),
    }))
}

fn instruction(evaluation: &ProgramEvaluation) -> Result<&ClashInstruction, EngineFault> {
    match evaluation.requests.front() {
        Some(EvaluationRequest::Clash(request)) => Ok(request),
        _ => Err(EngineFault::InvalidInFlightCursor),
    }
}

/// The result that the reveal fixed (rule 701.30d), when the opponent has left
/// the game since and their card is no longer there to compare.
pub(in crate::game) fn fixed_result(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Option<bool> {
    let request = instruction(evaluation).ok()?;
    let left = request
        .opponent
        .is_some_and(|other| !engine.rules_query().player_is_playing(other));
    let captured = evaluation
        .continuation
        .state
        .captures
        .get(&CLASH_WIN_CAPTURE);
    (left && request.revealed).then(|| captured == Some(&EvaluationValue::Bool(true)))
}

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|evaluation| instruction(evaluation).is_ok())
}

pub(in crate::game) fn opponents(engine: &MagicEngine, player: PlayerId) -> Vec<PlayerId> {
    engine
        .rules_query()
        .participating_players()
        .into_iter()
        .filter(|other| engine.rules_query().players_are_opponents(player, *other))
        .collect()
}

fn choice(
    object: ObjectId,
    request: &ClashInstruction,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let card = request.cards.iter().find(|card| card.bottom.is_none())?;
    Some((
        card.player,
        ObjectGroupChoiceSpec {
            source: Some(object),
            kind: ObjectGroupChoiceKind::LibrarySelection,
            minimum: 0,
            maximum: 1,
            ordered: false,
            candidates: vec![card.object],
        },
    ))
}

pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let cursor = engine.in_flight.as_ref()?;
    (cursor.subject.object_opt() == Some(object)).then_some(())?;
    choice(object, instruction(cursor.evaluation.as_ref()?).ok()?)
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: &ClashInstruction,
) -> Result<(), EngineFault> {
    let query = engine.rules_query();
    // An opponent can leave the game while the clash waits.
    if !query.participating_players().contains(&request.controller)
        || request.opponent.is_some_and(|other| {
            query.player_is_playing(other)
                && !opponents(engine, request.controller).contains(&other)
        })
        || (!request.revealed && !request.cards.is_empty())
        || (request.revealed && request.opponent.is_none())
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if request.revealed {
        let expected = query
            .players_in_apnap_order()
            .into_iter()
            .filter(|player| *player == request.controller || Some(*player) == request.opponent)
            .filter_map(|player| {
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(player)))
                    .last()
                    .copied()
                    .map(|object| (player, object))
            })
            .collect::<Vec<_>>();
        let cards = request
            .cards
            .iter()
            .filter(|card| query.player_is_playing(card.player))
            .collect::<Vec<_>>();
        if expected.len() != cards.len()
            || cards.iter().zip(expected).any(|(card, (player, object))| {
                card.player != player
                    || card.object != object
                    || query
                        .object_reference_mana_value(&ObjectReference::Live(object))
                        .is_none_or(|value| value.get() != card.mana_value)
            })
            || cards
                .windows(2)
                .any(|cards| cards[0].bottom.is_none() && cards[1].bottom.is_some())
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Ok(())
}

pub(super) fn validate_evaluation(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Result<(), EngineFault> {
    let request = instruction(evaluation)?;
    validate_instruction(engine, request)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    // "You may clash" runs the clash in a block of its own.
    let Some(vizier_rules::Operation::ApplyAction {
        kind: vizier_rules::ActionKind::Clash,
        inputs,
        ..
    }) = evaluation.continuation.previous_instruction(program)
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let (player, repeat, opponent) = match inputs.as_slice() {
        [player, repeat] => (player, repeat, None),
        [player, repeat, opponent] => (player, repeat, Some(opponent)),
        _ => return Err(EngineFault::InvalidInFlightCursor),
    };
    let values = &evaluation.continuation.registers.values;
    if opponent.is_some_and(|opponent| {
        let value = values
            .get(usize::from(opponent.index))
            .and_then(Option::as_ref);
        !matches!(value, Some(EvaluationValue::Player(player)) if Some(*player) == request.opponent)
    }) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if values
        .get(usize::from(player.index))
        .and_then(Option::as_ref)
        != Some(&EvaluationValue::Player(request.controller))
        || values
            .get(usize::from(repeat.index))
            .and_then(Option::as_ref)
            != Some(&EvaluationValue::Bool(request.repeat_process))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let expected = request.revealed.then(|| {
        let mana = |player| {
            request
                .cards
                .iter()
                .find(|card| Some(card.player) == player)
                .map(|card| card.mana_value)
        };
        EvaluationValue::Bool(wins_clash(
            mana(Some(request.controller)),
            mana(request.opponent),
        ))
    });
    // The result stays as the reveal fixed it when the opponent has left.
    let expected = fixed_result(engine, evaluation)
        .map(EvaluationValue::Bool)
        .or(expected);
    if evaluation
        .continuation
        .state
        .captures
        .get(&CLASH_WIN_CAPTURE)
        != expected.as_ref()
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let request = instruction(
        cursor
            .evaluation
            .as_ref()
            .ok_or(EngineFault::InvalidInFlightCursor)?,
    )?;
    validate_evaluation(
        engine,
        cursor
            .evaluation
            .as_ref()
            .ok_or(EngineFault::InvalidInFlightCursor)?,
    )?;
    if request.opponent.is_none() {
        let expected = opponents(engine, request.controller);
        if cursor.decision_player != request.controller
            || !matches!(&cursor.stage,
            InFlightStage::PlayerChoice { candidates, purpose: PlayerChoicePurpose::Clash }
                if *candidates == expected)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    } else {
        let (player, expected) =
            choice(cursor.subject.object(), request).ok_or(EngineFault::InvalidInFlightChoices)?;
        if cursor.decision_player != player
            || !super::object_group::matches_stage(&cursor.stage, &expected)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    let mut request = instruction(evaluation)?.clone();
    validate_instruction(view, &request)?;
    let mut plan = super::resolution_prefix(view, object);
    let mut decision = None;
    if request.opponent.is_none() {
        let candidates = opponents(view, request.controller);
        match candidates.as_slice() {
            [] => {
                evaluation
                    .continuation
                    .state
                    .captures
                    .insert(CLASH_WIN_CAPTURE, EvaluationValue::Bool(false));
                evaluation.requests.pop_front();
            }
            [opponent] => {
                request.opponent = Some(*opponent);
            }
            _ => {
                decision = Some((
                    request.controller,
                    InFlightStage::PlayerChoice {
                        candidates,
                        purpose: PlayerChoicePurpose::Clash,
                    },
                ));
            }
        }
    }
    if request.opponent.is_some() && !request.revealed {
        reveal(view, object, &mut request, evaluation, &mut plan)?;
    }
    if request.revealed {
        if let Some((player, spec)) = choice(object, &request) {
            decision = Some((
                player,
                InFlightStage::ObjectGroupChoice {
                    source: spec.source,
                    kind: spec.kind,
                    minimum: spec.minimum,
                    maximum: spec.maximum,
                    ordered: spec.ordered,
                    candidates: spec.candidates,
                },
            ));
        } else {
            place(view, &request, &mut plan)?;
            performed(view, &request, fixed_result(view, evaluation), &mut plan)?;
            evaluation.requests.pop_front();
            if request.repeat_process
                && evaluation
                    .continuation
                    .state
                    .captures
                    .get(&CLASH_WIN_CAPTURE)
                    == Some(&EvaluationValue::Bool(true))
            {
                let mut next = super::context::Context::load(view.rules_query(), object)?
                    .new_evaluation(view.rules_query())?;
                next.completed_mode_credit = evaluation
                    .completed_mode_credit
                    .checked_add(evaluation.continuation.state.remaining_work)
                    .ok_or(EngineFault::ProgramEvaluation)?;
                next.clash_replenished_work = evaluation
                    .clash_replenished_work
                    .checked_add(next.continuation.state.remaining_work)
                    .ok_or(EngineFault::ProgramEvaluation)?;
                *evaluation = next;
            }
        }
    }
    if let Some(EvaluationRequest::Clash(retained)) = evaluation.requests.front_mut() {
        *retained = request;
    }
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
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

fn reveal(
    view: &MagicEngine,
    object: ObjectId,
    request: &mut ClashInstruction,
    evaluation: &mut ProgramEvaluation,
    plan: &mut BoundaryPlan,
) -> Result<(), EngineFault> {
    retain_reveal(view, request, evaluation)?;
    let cards = request
        .cards
        .iter()
        .map(|card| card.object)
        .collect::<Vec<_>>();
    plan.before
        .extend(crate::game::knowledge::objects_mutations(
            view.rules_query(),
            &RulesSource::Object(ObjectReference::Live(object)),
            &view.participating_players(),
            &cards,
        )?);
    Ok(())
}

/// Recover publicly revealed top cards without issuing knowledge or reorder events.
pub(in crate::game) fn retain_reveal(
    view: &MagicEngine,
    request: &mut ClashInstruction,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    if request.revealed || !request.cards.is_empty() || request.opponent.is_none() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    for player in view
        .rules_query()
        .players_in_apnap_order()
        .into_iter()
        .filter(|player| *player == request.controller || Some(*player) == request.opponent)
    {
        if let Some(card) = view
            .objects_in(view.location(ZoneKind::Library, Some(player)))
            .last()
        {
            let mana_value = view
                .rules_query()
                .object_reference_mana_value(&ObjectReference::Live(*card))
                .ok_or(EngineFault::AbilityDefinition)?;
            request.cards.push(ClashCard {
                player,
                object: *card,
                mana_value: mana_value.get(),
                bottom: None,
            });
        }
    }
    let mana = |player| {
        request
            .cards
            .iter()
            .find(|card| Some(card.player) == player)
            .map(|card| card.mana_value)
    };
    let won = wins_clash(mana(Some(request.controller)), mana(request.opponent));
    evaluation
        .continuation
        .state
        .captures
        .insert(CLASH_WIN_CAPTURE, EvaluationValue::Bool(won));
    request.revealed = true;
    Ok(())
}

fn place(
    view: &MagicEngine,
    request: &ClashInstruction,
    plan: &mut BoundaryPlan,
) -> Result<(), EngineFault> {
    for card in request
        .cards
        .iter()
        .filter(|card| view.rules_query().player_is_playing(card.player))
    {
        let region_id = view.location(ZoneKind::Library, Some(card.player)).region;
        let region = view
            .active_game()
            .regions
            .get(region_id)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let before = region.loose_objects.to_vec();
        if before.last() != Some(&card.object) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let mut after = before.clone();
        match card.bottom {
            Some(true) => {
                after.pop();
                after.insert(0, card.object);
            }
            Some(false) => {}
            None => return Err(EngineFault::InvalidInFlightChoices),
        }
        plan.before
            .push(MagicEventKind::RegionReordered(RegionReorderEvent {
                game: view.state.active_game_id(),
                region: region_id,
                before,
                after,
                affected: vec![card.object],
                before_identity_epoch: region.identity_epoch,
                after_identity_epoch: region
                    .identity_epoch
                    .checked_add(1)
                    .ok_or(EngineFault::ProgramEvaluation)?,
            }));
    }
    Ok(())
}

/// Both players of a clash have clashed when the revealed cards are placed,
/// and at most one of them won it (rules 701.30a, 701.30d).
fn performed(
    view: &MagicEngine,
    request: &ClashInstruction,
    fixed: Option<bool>,
    plan: &mut BoundaryPlan,
) -> Result<(), EngineFault> {
    let opponent = request.opponent.ok_or(EngineFault::InvalidInFlightCursor)?;
    let mana = |player| {
        request
            .cards
            .iter()
            .find(|card| card.player == player)
            .map(|card| card.mana_value)
    };
    for (player, other) in [
        (request.controller, opponent),
        (opponent, request.controller),
    ]
    .into_iter()
    .filter(|(player, _)| view.rules_query().player_is_playing(*player))
    {
        let won = fixed.unwrap_or_else(|| wins_clash(mana(player), mana(other)));
        for (action, amount) in clash_actions(won) {
            plan.after.push(MagicEventKind::KeywordActionPerformed {
                game: view.state.active_game_id(),
                player,
                action,
                amount,
                object: None,
                other: None,
            });
        }
    }
    Ok(())
}

// The Clash event carries this player's result; WinClash remains a separate
// event with its existing amount. A tie or loss has no WinClash event.
fn clash_actions(won: bool) -> impl Iterator<Item = (PerformedKeywordAction, u64)> {
    std::iter::once((PerformedKeywordAction::Clash, u64::from(won)))
        .chain(won.then_some((PerformedKeywordAction::WinClash, 0)))
}

pub(in crate::game) fn apply_answer(
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<(), EngineFault> {
    let Some(EvaluationRequest::Clash(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let card = request
        .cards
        .iter_mut()
        .find(|card| card.bottom.is_none())
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    if selected.len() > 1 || selected.iter().any(|object| *object != card.object) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    card.bottom = Some(!selected.is_empty());
    Ok(())
}

pub(in crate::game) fn resume_opponent(
    engine: &mut MagicEngine,
    cursor: &InFlightAction,
    opponent: PlayerId,
) -> crate::game::MagicOutcome {
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if validate(engine, cursor).is_err() {
        return crate::game::command::faulted(EngineFault::InvalidInFlightChoices);
    }
    let Some(EvaluationRequest::Clash(request)) = evaluation.requests.front_mut() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if !opponents(engine, request.controller).contains(&opponent) {
        return crate::game::command::faulted(EngineFault::InvalidInFlightChoices);
    }
    request.opponent = Some(opponent);
    engine.in_flight = Some(cursor.clone());
    super::run(
        engine,
        cursor.meta,
        cursor.subject.object(),
        evaluation,
        None,
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::state::EvaluationContinuation;
    #[test]
    fn clash_events_carry_each_players_result_and_preserve_win_events() {
        use PerformedKeywordAction::{Clash, WinClash};
        for (first, second, first_expected, second_expected) in [
            (
                Some(5),
                Some(2),
                vec![(Clash, 1), (WinClash, 0)],
                vec![(Clash, 0)],
            ),
            (
                Some(2),
                Some(5),
                vec![(Clash, 0)],
                vec![(Clash, 1), (WinClash, 0)],
            ),
            (Some(2), Some(2), vec![(Clash, 0)], vec![(Clash, 0)]),
            (
                None,
                Some(0),
                vec![(Clash, 0)],
                vec![(Clash, 1), (WinClash, 0)],
            ),
            (None, None, vec![(Clash, 0)], vec![(Clash, 0)]),
        ] {
            assert_eq!(
                clash_actions(wins_clash(first, second)).collect::<Vec<_>>(),
                first_expected
            );
            assert_eq!(
                clash_actions(wins_clash(second, first)).collect::<Vec<_>>(),
                second_expected
            );
        }
    }

    pub(crate) fn placement_answers_preserve_both_revealed_facts_until_the_last_answer() {
        let program = vizier_rules::Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: vizier_rules::ProgramKind::Resolution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::new(),
            operations: vec![vizier_rules::Operation::Return],
        };
        let cards = vec![
            ClashCard {
                player: PlayerId(2),
                object: ObjectId::from_parts(2, 1),
                mana_value: 2,
                bottom: None,
            },
            ClashCard {
                player: PlayerId(1),
                object: ObjectId::from_parts(1, 1),
                mana_value: 7,
                bottom: None,
            },
        ];
        let mut evaluation = ProgramEvaluation {
            caller: None,
            splice_ordinal: None,
            program: vizier_content_magic::ProgramId::from_index(0),
            mode_ordinal: None,
            completed_mode_credit: 0,
            clash_replenished_work: 0,
            completed_vote: None,
            entry_copy_answers: Vec::new(),
            awaits_discard_placement: false,
            continuation: EvaluationContinuation::new(&program, Vec::new(), 0, 1).unwrap(),
            requests: [EvaluationRequest::Clash(ClashInstruction {
                controller: PlayerId(1),
                repeat_process: false,
                opponent: Some(PlayerId(2)),
                revealed: true,
                cards: cards.clone(),
            })]
            .into(),
        };
        let unchanged = evaluation.clone();
        assert!(apply_answer(&mut evaluation, &[cards[1].object]).is_err());
        assert_eq!(evaluation, unchanged);
        apply_answer(&mut evaluation, &[cards[0].object]).unwrap();
        assert_eq!(
            choice(cards[0].object, instruction(&evaluation).unwrap())
                .unwrap()
                .0,
            PlayerId(1)
        );
        assert_eq!(instruction(&evaluation).unwrap().cards[1], cards[1]);
        apply_answer(&mut evaluation, &[]).unwrap();
        let retained = &instruction(&evaluation).unwrap().cards;
        assert_eq!(retained[0].bottom, Some(true));
        assert_eq!(retained[1].bottom, Some(false));
        assert_eq!(retained[0].mana_value, 2);
        assert_eq!(retained[1].mana_value, 7);
        assert!(apply_answer(&mut evaluation, &[]).is_err());
    }
}
