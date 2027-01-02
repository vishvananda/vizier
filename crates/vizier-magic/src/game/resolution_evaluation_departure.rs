//! Refresh a surviving player's typed request after departure cleanup.

use std::collections::{BTreeMap, BTreeSet};

use super::{Prefix, run, simultaneous_sacrifice, validate};
use crate::game::command::faulted;
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, CoordinatedLandSelectionPhase, EvaluationRequest, EvaluationValue, LastKnownId,
    MagicEventKind, ManaPaymentSettlement, ProgramEvaluation,
};
use vizier_core::ObjectId;
use vizier_rules::ScalarChoiceKind;

/// A player who tapped a creature left while Plains are still to be chosen.
fn concede_coordinated_plains(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    cursor: crate::game::in_flight::InFlightAction,
    mut plan: crate::game::command::BoundaryPlan,
    request: &crate::state::CoordinatedLandSelectionInstruction,
) -> MagicOutcome {
    let object = cursor.subject.object();
    let updated = (|| {
        let (_, players) = super::coordinated_prefix::rebuild(
            engine,
            object,
            cursor.decision_player,
            &cursor.object_group_selections,
        )?;
        let answers = players
            .into_iter()
            .zip(&cursor.object_group_selections)
            .filter(|(player, _)| *player != meta.player)
            .map(|(player, selection)| (player, selection.objects.clone()))
            .collect();
        plan.before.push(
            super::coordinated_land_selection::receipts::remove_departed(
                engine,
                object,
                meta.player,
                &request.tapped,
            )?,
        );
        plan.before.extend_from_slice(departure);
        let cause = CauseRef::Command(meta.command_id);
        let (state, _, _) =
            engine.query_staged_state_with_cursor(engine.state.clone(), None, |view| {
                super::stage(view, object, cause, plan.clone())
            })?;
        engine.query_staged_state(state, |view| {
            super::coordinated_prefix::rebuild_surviving_taps(view, object, answers)
        })
    })();
    let (evaluation, groups) = match updated {
        Ok(result) => result,
        Err(error) => return faulted(error),
    };
    let resumed = engine.in_flight.as_mut().expect("coordinated choice");
    resumed.object_group_selections = groups;
    resumed.refresh_hash();
    let outcome = run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::RefreshRequest(plan)),
    );
    if matches!(
        outcome,
        MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
    ) {
        engine.in_flight = Some(cursor);
    }
    outcome
}

pub(in crate::game) fn concede(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Option<MagicOutcome> {
    if let Some(outcome) = copy_departure(engine, meta, departure)
        .or_else(|| concede_draw(engine, meta, departure))
        .or_else(|| super::kept_question::reask(engine, meta, departure))
        .or_else(|| super::commander::concede(engine, meta, departure))
    {
        return Some(outcome);
    }
    let cursor = engine.in_flight.as_ref()?;
    let evaluation = cursor.evaluation.as_ref()?;
    // The resolution owner removes the object and stops its flow.
    let own_group = cursor.decision_player == meta.player
        && matches!(cursor.stage, InFlightStage::ObjectGroupChoice { .. });
    let offer = offered_player(evaluation).is_some();
    if (own_group || offer)
        && crate::game::concession::leaving_resolution(engine, meta.player).is_some()
    {
        return None;
    }
    if let Some(answered) = loop_answer(engine, meta, cursor, evaluation)
        .or_else(|| declined_offer(engine, meta, cursor, evaluation))
        .or_else(|| declined_pick(engine, meta, cursor, evaluation))
    {
        return go_on(engine, meta, departure, answered);
    }
    if entry_waits(engine, cursor, evaluation) {
        let cursor = cursor.clone();
        return concede_entry(engine, meta, departure, cursor);
    }
    if let Some(request) = super::public_library_piles::request(evaluation)
        && cursor.address == engine.state.active_flow_address()
    {
        if let Err(error) = validate(engine, cursor) {
            return Some(faulted(error));
        }
        if request.controller == meta.player {
            let interrupted = engine.in_flight.take();
            let outcome = engine.commit(
                meta,
                crate::state::RulesSource::Rule(crate::state::RuleTag(104)),
                departure.to_vec(),
            );
            if outcome.refused() {
                engine.in_flight = interrupted;
            }
            return Some(outcome);
        }
        let object = cursor.subject.object();
        let mut evaluation = evaluation.clone();
        if let Err(error) =
            super::public_library_piles::refresh_opponent(&mut evaluation, meta.player)
        {
            return Some(faulted(error));
        }
        let mut plan = super::resolution_prefix(engine, object);
        plan.before.extend_from_slice(departure);
        return Some(run(
            engine,
            meta,
            object,
            evaluation,
            Some(Prefix::RefreshRequest(plan)),
        ));
    }
    if super::simultaneous_sacrifice::pending(engine)
        && cursor.address == engine.state.active_flow_address()
    {
        let cursor = cursor.clone();
        return Some(concede_simultaneous_sacrifice(
            engine, meta, departure, cursor,
        ));
    }
    if super::players_selection::pending(engine)
        && cursor.address == engine.state.active_flow_address()
    {
        let cursor = cursor.clone();
        return Some(super::players_selection::concede(
            engine, meta, departure, cursor,
        ));
    }
    let instruction_payment = matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::ManaPayment(request))
            if matches!(request.settlement, ManaPaymentSettlement::Answer(_))
    );
    // A payment instruction can wait on a player who does not control the
    // resolving object. Its controller's departure ends the resolution; its
    // payer's departure answers "not paid" when the request refreshes (CR
    // 800.4a and 800.4f).
    if (instruction_payment || ends_with_controller(evaluation))
        && cursor.address == engine.state.active_flow_address()
        && engine.rules_query().controller(cursor.subject.object()) == Some(meta.player)
    {
        return Some(match validate(engine, cursor) {
            Ok(()) => commit_departure(engine, meta, departure),
            Err(error) => faulted(error),
        });
    }
    if (evaluation.requests.is_empty()
        && !matches!(cursor.stage, InFlightStage::DiscardPlacementChoice { .. }))
        || cursor.address != engine.state.active_flow_address()
        || (!matches!(cursor.stage, InFlightStage::DamageOrder { .. })
            && !matches!(
                evaluation.requests.front(),
                Some(
                    EvaluationRequest::Vote(_)
                        | EvaluationRequest::Bidding(_)
                        | EvaluationRequest::ResourcePayment(_)
                )
            )
            && !instruction_payment
            && !nothing_left_to_choose(engine, meta.player, cursor, evaluation)
            && departure.iter().any(|event| {
                matches!(event, MagicEventKind::ParticipationChanged { player, .. }
                    if *player == cursor.decision_player)
            }))
    {
        // CR 800.4g requires a player-selection decision if this chooser left.
        // Do not answer for them or change the resolving effect's controller.
        return None;
    }
    if let Err(error) = validate(engine, cursor) {
        return Some(faulted(error));
    }
    let object = cursor.subject.object();
    let mut evaluation = evaluation.clone();
    drop_departed_candidates(engine, &mut evaluation, meta.player);
    let mut plan = super::resolution_prefix(engine, object);
    if let Some(EvaluationRequest::Bidding(bid)) = evaluation.requests.front_mut() {
        bid.turns.push(crate::state::BidTurn {
            player: meta.player,
            action: crate::state::BidAction::Leave,
        });
    }
    if let Some(EvaluationRequest::Vote(vote)) = evaluation.requests.front() {
        plan.before.extend_from_slice(departure);
        let cause = CauseRef::Command(meta.command_id);
        let refreshed = engine
            .query_staged_state_with_cursor(engine.state.clone(), None, |view| {
                super::stage(view, object, cause, plan.clone())
            })
            .and_then(|(state, _, _)| {
                engine.query_staged_state(state, |view| {
                    super::voting::refresh_after_departure(view, object, vote)
                })
            });
        return Some(match refreshed {
            Ok(evaluation) => run(
                engine,
                meta,
                object,
                evaluation,
                Some(Prefix::RefreshRequest(plan)),
            ),
            Err(error) => faulted(error),
        });
    }
    if let Some(EvaluationRequest::CounterDistribution(request)) = evaluation.requests.front() {
        plan.before.extend_from_slice(departure);
        let cause = CauseRef::Command(meta.command_id);
        let refreshed = engine
            .query_staged_state_with_cursor(engine.state.clone(), None, |view| {
                super::stage(view, object, cause, plan.clone())
            })
            .and_then(|(state, _, _)| {
                engine.query_staged_state(state, |view| {
                    super::counter_distribution::refresh_after_departure(view, object, request)
                })
            });
        return Some(match refreshed {
            Ok(evaluation) => run(
                engine,
                meta,
                object,
                evaluation,
                Some(Prefix::RefreshRequest(plan)),
            ),
            Err(error) => faulted(error),
        });
    }
    if let Some(EvaluationRequest::CoordinatedLandSelection(request)) = evaluation.requests.front()
        && matches!(
            request.phase,
            CoordinatedLandSelectionPhase::ChoosePlains { creature: 0, .. }
        )
        && request.tapped.iter().any(|tap| tap.player == meta.player)
    {
        let cursor = cursor.clone();
        return Some(concede_coordinated_plains(
            engine, meta, departure, cursor, plan, request,
        ));
    }
    plan.before.extend_from_slice(departure);
    let cause = CauseRef::Command(meta.command_id);
    rebuild_waiting_selection(engine, &mut evaluation, cause, &plan);
    Some(run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::RefreshRequest(plan)),
    ))
}

/// A question that ends with the departure of the controller of the resolving
/// object: the number of an entry that the controller answers, the card from
/// outside the game, the counter numbers, and a clash, which has nothing left
/// for anyone without the spell or ability that ran it.
fn ends_with_controller(evaluation: &ProgramEvaluation) -> bool {
    matches!(
        evaluation.requests.front(),
        Some(
            EvaluationRequest::EntryInteger(_)
                | EvaluationRequest::Bidding(_)
                | EvaluationRequest::OutsideCard(_)
                | EvaluationRequest::CounterChoice(_)
                | EvaluationRequest::Clash(_)
        )
    )
}

/// Whether the question of the player who leaves is about their own things
/// only, in the resolution of another player. Those things leave with them
/// (rule 800.4a), so nothing is chosen and no other player is asked. Work: one
/// pass of the candidates.
fn nothing_left_to_choose(
    engine: &MagicEngine,
    leaving: vizier_core::PlayerId,
    cursor: &crate::game::in_flight::InFlightAction,
    evaluation: &ProgramEvaluation,
) -> bool {
    if cursor.decision_player != leaving
        || engine.rules_query().controller(cursor.subject.object()) == Some(leaving)
    {
        return false;
    }
    if let Some(EvaluationRequest::Discard(request)) = evaluation.requests.front() {
        request.player == leaving && request.chooser == leaving
    } else if let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front() {
        request.player == leaving
            && !request.by_chance
            && request
                .candidates
                .iter()
                .all(|object| engine.owner(*object) == Some(leaving))
    } else if let Some(EvaluationRequest::Clash(_)) = evaluation.requests.front() {
        // The revealed card of the asked player leaves with them.
        true
    } else {
        false
    }
}

/// A player who leaves while the reveal or the replacement of their draw is
/// asked draws no more (rule 800.4a). Another player's resolution goes on.
fn concede_draw(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let evaluation = cursor.evaluation.as_ref()?;
    let front = evaluation.requests.front();
    // A later request about the drawn card stays with its owner.
    let own_draw = matches!(front, Some(EvaluationRequest::MiracleReveal { .. }))
        || evaluation.requests.len() == 1
            && matches!(front, Some(EvaluationRequest::Draw(draw)) if draw.player == meta.player);
    if !own_draw
        || cursor.decision_player != meta.player
        || cursor.address != engine.state.active_flow_address()
    {
        return None;
    }
    if let Err(error) = validate(engine, cursor) {
        return Some(faulted(error));
    }
    let object = cursor.subject.object();
    if engine.rules_query().controller(object) == Some(meta.player) {
        return Some(commit_departure(engine, meta, departure));
    }
    let mut answered = evaluation.clone();
    answered.requests.pop_front();
    go_on(engine, meta, departure, answered)
}

/// A player who leaves while the resolution of another player asks them does
/// nothing more (rules 800.4a and 800.4f): they decline what they may do and
/// pay no amount, and the resolution goes on. A visit of a loop also ends
/// without a choice of objects. `None` is another wait.
fn loop_answer(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    cursor: &crate::game::in_flight::InFlightAction,
    evaluation: &ProgramEvaluation,
) -> Option<ProgramEvaluation> {
    let visited = visited(evaluation);
    if cursor.decision_player != meta.player
        || cursor.address != engine.state.active_flow_address()
        || engine.rules_query().controller(cursor.subject.object()) == Some(meta.player)
    {
        return None;
    }
    // The asked player chooses no object. A search has a shuffle of its
    // own to end it.
    if let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front() {
        // Only a loop visits a player, so `own` is false outside one.
        // A loop over objects asks its payer to name the object that they
        // pay for, which is the only candidate.
        let paid_for = matches!(
            (visited, request.candidates.as_slice()),
            (Some(EvaluationValue::Object(crate::state::ObjectReference::Live(object))), [only])
                if object == only
        );
        // A search in the player's own visit ends with the player too.
        let own = (visited == Some(&EvaluationValue::Player(meta.player))
            || paid_for && !request.search)
            && request.player == meta.player
            && !request.by_chance;
        return own.then(|| {
            let mut answered = evaluation.clone();
            super::object_selection::store_selection(&mut answered, &[]);
            answered
        });
    }
    let Some(EvaluationRequest::ValueChoice(request)) = evaluation.requests.front() else {
        return None;
    };
    if request.player != meta.player {
        return None;
    }
    let answer = departed_answer(
        request.domain,
        visited == Some(&EvaluationValue::Player(meta.player)),
    )?;
    let mut answered = evaluation.clone();
    *answered
        .continuation
        .registers
        .values
        .get_mut(usize::from(request.result))? = Some(answer);
    answered.requests.pop_front();
    Some(answered)
}

/// What stands for the answer of a player who left (rules 800.4a and
/// 800.4f). `None` is a choice that another player makes.
pub(super) fn departed_answer(
    domain: ScalarChoiceKind,
    own_visit: bool,
) -> Option<EvaluationValue> {
    Some(match domain {
        ScalarChoiceKind::Boolean => EvaluationValue::Bool(false),
        ScalarChoiceKind::LifeAmount | ScalarChoiceKind::EnergyAmount => EvaluationValue::Int(0),
        // The visited player names no option of their own: a number past the
        // last one runs no option.
        ScalarChoiceKind::Branch(count) if own_visit => EvaluationValue::Int(i64::from(count)),
        // Another player makes these choices (rule 800.4f); none is made here.
        ScalarChoiceKind::CounterKind
        | ScalarChoiceKind::VoteOption
        | ScalarChoiceKind::Player
        | ScalarChoiceKind::RandomPlayer
        | ScalarChoiceKind::Opponent
        | ScalarChoiceKind::OtherPlayer
        | ScalarChoiceKind::PlayerSubset(_)
        | ScalarChoiceKind::RandomOpponent
        | ScalarChoiceKind::Branch(_)
        | ScalarChoiceKind::BranchSubset(_)
        | ScalarChoiceKind::Color
        | ScalarChoiceKind::ColorSubset(_)
        | ScalarChoiceKind::CreatureType
        | ScalarChoiceKind::BasicLandType
        | ScalarChoiceKind::LandType
        | ScalarChoiceKind::CardTypeSubset(_)
        | ScalarChoiceKind::NumberRange { .. }
        | ScalarChoiceKind::NumberPair { .. }
        | ScalarChoiceKind::CardName
        | ScalarChoiceKind::CardNameWithin(_)
        | ScalarChoiceKind::CreatureTypeExceptWall => return None,
    })
}

/// A wait for the targets of a copy or for new targets: the resolution ends
/// with its own controller, and a chooser who leaves makes no choice while the
/// rest of the sequence goes on (rules 800.4a and 800.4d). `None` is another
/// departure.
fn copy_departure(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let evaluation = cursor.evaluation.as_ref()?;
    let front = evaluation.requests.front();
    let chooser = if let Some(EvaluationRequest::StackCopy(request)) = front {
        request.controller
    } else if let Some(EvaluationRequest::Retarget(request)) = front {
        request.chooser.unwrap_or(request.controller)
    } else {
        return None;
    };
    let object = cursor.subject.object();
    let resolver_leaves = engine.rules_query().controller(object) == Some(meta.player);
    if cursor.address != engine.state.active_flow_address()
        || !(resolver_leaves || chooser == meta.player)
    {
        return None;
    }
    if let Err(error) = validate(engine, cursor) {
        return Some(faulted(error));
    }
    if resolver_leaves {
        return Some(commit_departure(engine, meta, departure));
    }
    let mut evaluation = evaluation.clone();
    evaluation.requests.pop_front();
    let mut plan = super::resolution_prefix(engine, object);
    plan.before.extend_from_slice(departure);
    Some(run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::RefreshRequest(plan)),
    ))
}

/// A recipient rebuilds a waiting selection from the program, on the state
/// without the player. The cursor holds that evaluation, so that both agree.
fn rebuild_waiting_selection(
    engine: &mut MagicEngine,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    departure: &crate::game::command::BoundaryPlan,
) {
    let Some(EvaluationRequest::ObjectSelection(_)) = evaluation.requests.front() else {
        return;
    };
    let Some(cursor) = engine.in_flight.as_ref() else {
        return;
    };
    let object = cursor.subject.object();
    let chooser = cursor.decision_player;
    let rebuilt = preview_departure(engine, object, cause, departure).and_then(|state| {
        engine.query_staged_state(state, |view| {
            super::selection_prefix::rebuild(view, object, chooser)
        })
    });
    if let Ok(rebuilt) = rebuilt {
        *evaluation = rebuilt;
    }
}

/// The cards of a player who leaves are no longer offered by a waiting
/// choice of objects, and their revealed card of a clash is not placed (rule
/// 800.4a). Work: one pass of the candidates.
fn drop_departed_candidates(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    leaving: vizier_core::PlayerId,
) {
    super::bounded_draws::remove_departed(evaluation, leaving);
    if let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front_mut() {
        request
            .candidates
            .retain(|object| engine.owner(*object) != Some(leaving));
    } else if let Some(EvaluationRequest::Clash(request)) = evaluation.requests.front_mut() {
        for card in &mut request.cards {
            if card.player == leaving {
                card.bottom = Some(false);
            }
        }
    }
}

/// Whether the player whom the loop visits now has left the game. Nobody
/// chooses for that visit, also not the controller. Work: one pass of the
/// frames of the program.
pub(super) fn departed_visit(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> bool {
    matches!(visited(evaluation), Some(EvaluationValue::Player(player))
        if !engine.rules_query().player_is_playing(*player))
}

/// What the innermost loop visits now.
fn visited(evaluation: &ProgramEvaluation) -> Option<&EvaluationValue> {
    let loop_ = evaluation
        .continuation
        .cursor
        .frames
        .iter()
        .rev()
        .find_map(|frame| frame.iteration.as_ref())?;
    let next = usize::try_from(loop_.next).ok()?.checked_sub(1)?;
    loop_.values.get(next)
}

/// The resolution goes on with an answer in the place of the leaving player.
fn go_on(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    answered: ProgramEvaluation,
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    // The cursor of a cast that an offer began names the card.
    let object = engine
        .active_flow()
        .stack
        .live_resolving()
        .unwrap_or_else(|| cursor.subject.object());
    if let Err(error) = validate(engine, cursor) {
        return Some(faulted(error));
    }
    let mut plan = super::resolution_prefix(engine, object);
    plan.before.extend_from_slice(departure);
    Some(run(
        engine,
        meta,
        object,
        answered,
        Some(Prefix::RefreshRequest(plan)),
    ))
}

/// The player whom an offer to cast or play asks.
fn offered_player(evaluation: &ProgramEvaluation) -> Option<vizier_core::PlayerId> {
    let front = evaluation.requests.front();
    if let Some(EvaluationRequest::DrawCast(request)) = front {
        Some(request.player)
    } else if let Some(EvaluationRequest::Discover(request)) = front {
        Some(request.player)
    } else {
        None
    }
}

/// A player who leaves while an offer to cast or play asks them takes no
/// card (rules 800.4a and 800.4f), and the resolution of another player goes
/// on. `None` is another wait, or a resolution that leaves with its player.
fn declined_offer(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    cursor: &crate::game::in_flight::InFlightAction,
    evaluation: &ProgramEvaluation,
) -> Option<ProgramEvaluation> {
    let asked = offered_player(evaluation)?;
    let resolving = engine.active_flow().stack.live_resolving()?;
    if asked != meta.player
        || cursor.address != engine.state.active_flow_address()
        || engine.rules_query().controller(resolving) == Some(meta.player)
    {
        return None;
    }
    let mut declined = evaluation.clone();
    declined.requests.pop_front();
    Some(declined)
}

/// Whether the resolution waits for a question of permanents that enter.
fn entry_waits(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
    evaluation: &ProgramEvaluation,
) -> bool {
    matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::EntryInteger(_) | EvaluationRequest::EntryDevour(_))
    ) && matches!(
        cursor.subject,
        InFlightSubject::ResolutionSpell(_) | InFlightSubject::ResolutionAbility(_)
    ) && cursor.address == engine.state.active_flow_address()
}

/// A player leaves while an entry waits. Their objects no longer enter, and
/// the other players go on to answer (rules 800.4a and 800.4b). `None` is for
/// the general concession: the controller leaves, so the resolution is theirs
/// to end, or the player is asked about a permanent that stays.
fn concede_entry(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    cursor: crate::game::in_flight::InFlightAction,
) -> Option<MagicOutcome> {
    if let Err(error) = validate(engine, &cursor) {
        return Some(faulted(error));
    }
    let object = cursor.subject.object();
    if engine.rules_query().controller(object) == Some(meta.player) {
        return None;
    }
    let mut evaluation = cursor.evaluation.clone()?;
    let asked = value_entrant(engine, &evaluation);
    let removed =
        if let Some(EvaluationRequest::EntryDevour(request)) = evaluation.requests.front_mut() {
            super::devour::remove_departed(engine, request, meta.player).map(Some)
        } else {
            super::entry_integer::departed::prune(engine, &mut evaluation, meta.player)
        };
    let removed = match removed {
        Ok(removed) => removed?,
        Err(error) => return Some(faulted(error)),
    };
    if !removed && cursor.decision_player == meta.player {
        return None;
    }
    // Nothing of the entry is left, so the program goes on past it.
    let empty = matches!(evaluation.requests.front(),
        Some(EvaluationRequest::EntryInteger(request))
            if request.mutations.iter().all(super::entry_integer::departed::is_empty));
    if empty {
        evaluation.requests.pop_front();
    }
    let mut plan = super::resolution_prefix(engine, object);
    plan.before.extend_from_slice(departure);
    let cause = CauseRef::Command(meta.command_id);
    let replayed = preview_departure(engine, object, cause, &plan).and_then(|mut state| {
        // The departure commits a command boundary before the question is
        // asked again, so the entry is planned after that boundary.
        state.next_timestamp.0 = state
            .next_timestamp
            .0
            .checked_add(1)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        state.next_transaction.0 = state
            .next_transaction
            .0
            .checked_add(1)
            .ok_or(EngineFault::InvalidResolutionEffect)?;
        engine.query_staged_state(state, |view| {
            super::entry_integer::departed::replayed(view, cursor.subject, evaluation)
        })
    });
    let evaluation = match replayed {
        Ok(evaluation) => evaluation,
        Err(error) => return Some(faulted(error)),
    };
    let outcome = run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::RefreshRequest(plan)),
    );
    if outcome.refused() {
        engine.in_flight = Some(cursor);
        return Some(outcome);
    }
    Some(keep_entry_answers(engine, meta, &cursor, asked).unwrap_or(outcome))
}

/// The permanent that the waiting value question is about.
fn value_entrant(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> Option<ObjectId> {
    if let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front() {
        super::entry_integer::value_entrant(engine, request)
    } else {
        None
    }
}

/// The same permanent asks the same player again after a departure. The
/// answers that the player gave for it before stay, such as the opponent
/// whose hand the player looked at (rule 614.12a). `None` keeps the question
/// as it is: nothing was answered, or an answer is about the player who left.
fn keep_entry_answers(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    before: &crate::game::in_flight::InFlightAction,
    asked: Option<ObjectId>,
) -> Option<MagicOutcome> {
    let InFlightStage::EntryValues(progress) = &before.stage else {
        return None;
    };
    let fresh = engine.in_flight.clone()?;
    let same = asked.is_some()
        && fresh.decision_player == before.decision_player
        && value_entrant(engine, fresh.evaluation.as_ref()?) == asked;
    let mut kept = fresh.clone();
    if !same || kept.advance_entry_values(progress.chosen.clone()).is_err() {
        return None;
    }
    engine.in_flight = Some(kept);
    let pending = engine
        .validate_in_flight()
        .ok()
        .and_then(|()| engine.pending_entry_value_decision());
    let Some(pending) = pending else {
        engine.in_flight = Some(fresh);
        return None;
    };
    if let Some(stored) = engine.idempotency.get_mut(&(meta.actor, meta.command_id)) {
        stored.outcome = pending.clone();
    }
    Some(pending)
}

/// A visit of a loop asked the departed player to pick its one object or
/// nothing, as the payment of that object. They pick nothing, and the loop
/// continues (rules 800.4a and 800.4f).
fn declined_pick(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    cursor: &crate::game::in_flight::InFlightAction,
    evaluation: &ProgramEvaluation,
) -> Option<ProgramEvaluation> {
    let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front() else {
        return None;
    };
    let in_loop = evaluation
        .continuation
        .cursor
        .frames
        .iter()
        .any(|frame| frame.iteration.is_some());
    let one_or_none = request.candidates.len() == 1
        && !request.search
        && super::object_selection::is_optional(engine, cursor.subject.object(), request);
    if !in_loop
        || !one_or_none
        || request.player != meta.player
        || cursor.decision_player != meta.player
        || cursor.address != engine.state.active_flow_address()
        || engine.rules_query().controller(cursor.subject.object()) == Some(meta.player)
    {
        return None;
    }
    let mut answered = evaluation.clone();
    super::object_selection::store_selection(&mut answered, &[]);
    Some(answered)
}

/// The departure removes the resolving object, so no instruction continues.
pub(super) fn commit_departure(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
) -> MagicOutcome {
    let interrupted = engine.in_flight.take();
    let outcome = engine.commit(
        meta,
        crate::state::RulesSource::Rule(crate::state::RuleTag(104)),
        departure.to_vec(),
    );
    if outcome.refused() {
        engine.in_flight = interrupted;
    }
    outcome
}

fn concede_simultaneous_sacrifice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    cursor: crate::game::in_flight::InFlightAction,
) -> MagicOutcome {
    if let Err(error) = validate(engine, &cursor) {
        return faulted(error);
    }
    let object = cursor.subject.object();
    if engine.rules_query().controller(object) == Some(meta.player) {
        return commit_departure(engine, meta, departure);
    }
    let mut plan = super::resolution_prefix(engine, object);
    plan.before.extend_from_slice(departure);
    let cause = CauseRef::Command(meta.command_id);
    let evaluation = cursor
        .evaluation
        .clone()
        .expect("simultaneous sacrifice cursor");
    let refreshed = (|| {
        let state = preview_departure(engine, object, cause, &plan)?;
        let (prepared, changed) = engine.query_staged_state(state.clone(), |view| {
            simultaneous_sacrifice::prepare_after_departure(view, &evaluation)
        })?;
        let (state, captures) = if changed.is_empty() {
            (state, BTreeMap::new())
        } else {
            let (captures, information) = capture_choices(engine, changed)?;
            plan.before.splice(..0, information);
            (preview_departure(engine, object, cause, &plan)?, captures)
        };
        engine.query_staged_state(state, |view| {
            simultaneous_sacrifice::refresh_after_departure(view, evaluation, prepared, &captures)
        })
    })();
    let (evaluation, prior) = match refreshed {
        Ok(result) => result,
        Err(error) => return faulted(error),
    };
    let resumed = engine
        .in_flight
        .as_mut()
        .expect("simultaneous sacrifice cursor");
    resumed.object_group_selections = prior;
    resumed.refresh_hash();
    let outcome = run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::RefreshRequest(plan)),
    );
    if outcome.refused() {
        engine.in_flight = Some(cursor);
    }
    outcome
}

pub(super) fn preview_departure(
    engine: &mut MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    plan: &crate::game::command::BoundaryPlan,
) -> Result<crate::state::MagicState, EngineFault> {
    let (state, _, _) =
        engine.query_staged_state_with_cursor(engine.state.clone(), None, |view| {
            super::stage(view, object, cause, plan.clone())
        })?;
    Ok(state)
}

fn capture_choices(
    engine: &MagicEngine,
    changed: BTreeSet<ObjectId>,
) -> Result<(BTreeMap<ObjectId, LastKnownId>, Vec<MagicEventKind>), EngineFault> {
    let mut captures = BTreeMap::new();
    let mut events = Vec::with_capacity(changed.len());
    let query = engine.rules_query();
    for (index, id) in changed.into_iter().enumerate() {
        let object = query
            .object(id)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let snapshot = engine
            .state
            .last_known
            .len()
            .checked_add(index)
            .and_then(|index| u32::try_from(index).ok())
            .map(LastKnownId::from_index)
            .ok_or(EngineFault::EffectIdentity)?;
        let information = crate::state::capture_object_information(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            object,
            engine.state.next_event,
            snapshot,
        )
        .map_err(|_| EngineFault::Characteristics)?;
        captures.insert(id, snapshot);
        events.push(MagicEventKind::ObjectInformationCaptured(Box::new(
            information,
        )));
    }
    Ok((captures, events))
}
