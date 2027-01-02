//! Retain evaluated discard counts while selecting cards and replacing their moves.

use vizier_core::{ObjectId, PlayerId};

use super::{Step, choice, run, stage_prepared};
use crate::game::command::{BoundaryPlan, BoundaryPreparation, faulted};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, DiscardInstruction, EvaluationRequest, ObjectReference, ProgramEvaluation, ZoneKind,
};

pub(super) fn candidates(
    engine: &MagicEngine,
    request: DiscardInstruction,
    chosen: &[ObjectId],
) -> Result<(Vec<ObjectId>, usize), EngineFault> {
    if request.count <= 0
        || !engine.active_game().players.contains_key(&request.player)
        || !engine.active_game().players.contains_key(&request.chooser)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut hand = if let Some(filter) = request.revealed_spell_types {
        if request.count != 1 || request.only_if_drawn || request.player == request.chooser {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        crate::game::hand_discard_filter::candidates(
            engine,
            request.player,
            crate::game::evaluator::HandDiscardFilter::SpellTypes(filter),
        )?
    } else {
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(request.player)))
            .to_vec()
    };
    hand.retain(|card| {
        crate::game::discard_replacement::card_in_hand(engine.rules_query(), request.player, *card)
    });
    if request.only_if_drawn {
        let floor = engine
            .active_flow()
            .stack
            .resolving_draw_floor
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        // The floor excludes a prior instruction's receipt. A draw made
        // by a replacement can also be above the floor, but has no receipt
        // from this instruction (rule 121.6).
        let query = engine.rules_query();
        let drawn = crate::game::turn_history::drawn_this_turn(query, request.player)
            .filter(|(ordinal, _)| *ordinal > floor)
            .map(|(_, card)| card)
            .collect::<std::collections::BTreeSet<_>>();
        let retained = crate::game::turn_history::this_turn(query)
            .filter_map(|fact| {
                if let crate::state::HistoryFactKind::Happened {
                    object: ObjectReference::Live(card),
                    happening: crate::state::Happening::RetainedDraw,
                } = fact
                {
                    Some(*card)
                } else {
                    None
                }
            })
            .collect::<std::collections::BTreeSet<_>>();
        hand.retain(|card| drawn.contains(card) && retained.contains(card));
    }
    // A player whom the ability can't make discard chooses no card (rule
    // 101.2).
    if !crate::game::forbidden_change::can_discard(engine.rules_query(), request.player) {
        hand.clear();
    }
    hand.sort_unstable();
    let required = usize::try_from(request.count)
        .unwrap_or(usize::MAX)
        .min(hand.len());
    let unique = chosen
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if unique.len() != chosen.len()
        || chosen.len() > required
        || chosen.iter().any(|object| !hand.contains(object))
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    hand.retain(|object| !unique.contains(object));
    Ok((hand, required))
}

fn instruction(cursor: &InFlightAction) -> Option<DiscardInstruction> {
    match cursor.evaluation.as_ref()?.requests.front()? {
        EvaluationRequest::Discard(request) => Some(*request),
        EvaluationRequest::ConniveDiscard(request) => Some(DiscardInstruction {
            player: request.player,
            chooser: request.player,
            count: request.count,
            only_if_drawn: false,
            revealed_spell_types: None,
        }),
        EvaluationRequest::Draw(_)
        | EvaluationRequest::ConniveCounter(_)
        | EvaluationRequest::SourceChoice(_)
        | EvaluationRequest::OutsideCard(_)
        | EvaluationRequest::ManaPayment(_)
        | EvaluationRequest::CounterPayment(_)
        | EvaluationRequest::AttackingCopies(_)
        | EvaluationRequest::ValueChoice(_)
        | EvaluationRequest::AdjustExistingCounters(_)
        | EvaluationRequest::Damage(_)
        | EvaluationRequest::Discover(_)
        | EvaluationRequest::EntryDevour(_)
        | EvaluationRequest::EntryInteger(_)
        | EvaluationRequest::BasicLandSearch(_)
        | EvaluationRequest::RegionCardMove(_)
        | EvaluationRequest::LibraryTopChoice(_)
        | EvaluationRequest::Scry(_)
        | EvaluationRequest::Clash(_)
        | EvaluationRequest::Vote(_)
        | EvaluationRequest::CalledCoinSeries(_)
        | EvaluationRequest::LibraryMillWalk(_)
        | EvaluationRequest::ObjectCoinFlips(_)
        | EvaluationRequest::RandomHandLife(_)
        | EvaluationRequest::CoordinatedLandSelection(_)
        | EvaluationRequest::ObjectSelection(_)
        | EvaluationRequest::Bidding(_)
        | EvaluationRequest::BoundedPlayerDraws(_)
        | EvaluationRequest::PublicLibraryPiles(_)
        | EvaluationRequest::CounterDistribution(_)
        | EvaluationRequest::StackCopy(_)
        | EvaluationRequest::Retarget(_)
        | EvaluationRequest::CounterChoice(_)
        | EvaluationRequest::SimultaneousSacrifice(_)
        | EvaluationRequest::PlayersObjectSelection(_)
        | EvaluationRequest::PhaseOutSubset(_)
        | EvaluationRequest::MiracleReveal { .. }
        | EvaluationRequest::PerformBlight(_)
        | EvaluationRequest::CloakSubset(_)
        | EvaluationRequest::Populate(_)
        | EvaluationRequest::Proliferate(_)
        | EvaluationRequest::DrawCast(_)
        | EvaluationRequest::ResourcePayment(_)
        | EvaluationRequest::Venture(_) => None,
    }
}

/// Choosing another player's discard permits the current hand inspection.
/// The right belongs to this decision, outside durable knowledge grants.
pub(in crate::game) fn visible_hand_objects(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let cursor = engine.in_flight.as_ref()?;
    let request = instruction(cursor)?;
    if !matches!(cursor.stage, InFlightStage::ObjectChoice { .. })
        || engine.decision_authority(request.chooser) != Some(viewer)
        || engine.validate_in_flight().is_err()
    {
        return None;
    }
    Some((
        request.player,
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(request.player)))
            .to_vec(),
    ))
}

/// The reveal boundary committed before asking its mandatory single-card
/// question. Preserve that question as the command outcome.
pub(super) fn revealed_choice_pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        matches!(cursor.stage, InFlightStage::ObjectChoice { .. })
            && instruction(cursor).is_some_and(|request| request.revealed_spell_types.is_some())
    })
}

pub(in crate::game) fn current_candidates(
    engine: &MagicEngine,
    object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    let cursor = engine.in_flight.as_ref()?;
    if !matches!(cursor.subject,
        InFlightSubject::ResolutionAbility(actual) if actual == object
    ) && !matches!(cursor.subject,
        InFlightSubject::ResolutionSpell(actual) if actual == object
            && instruction(cursor)?.revealed_spell_types.is_some()
    ) {
        return None;
    }
    if !engine.rules_query().is_resolving_object(object) {
        return None;
    }
    let (candidates, required) = candidates(engine, instruction(cursor)?, chosen).ok()?;
    (chosen.len() < required).then_some(candidates)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: DiscardInstruction,
) -> Result<(), EngineFault> {
    let InFlightStage::ObjectChoice {
        candidates: actual,
        chosen,
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let (expected, required) = candidates(engine, request, chosen)?;
    if cursor.decision_player != request.chooser || chosen.len() >= required || expected != *actual
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    _context: &super::context::Context<'_>,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: DiscardInstruction,
) -> Result<Step, EngineFault> {
    let chosen = view
        .in_flight
        .as_ref()
        .filter(|cursor| instruction(cursor) == Some(request))
        .and_then(|cursor| match &cursor.stage {
            InFlightStage::ObjectChoice { chosen, .. } => Some(chosen.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|card| {
            crate::game::discard_replacement::card_in_hand(
                view.rules_query(),
                request.player,
                *card,
            )
        })
        .collect::<Vec<_>>();
    let (candidates, required) = candidates(view, request, &chosen)?;
    if required > 0 && chosen.len() == required {
        super::connive::schedule_counter(view, evaluation, &chosen);
        evaluation.requests.pop_front();
        return refresh_placement(view, object, cause, &chosen, evaluation);
    }
    let mut plan = super::resolution_prefix(view, object);
    if request.revealed_spell_types.is_some() && chosen.is_empty() {
        // Revealing is mandatory even when the hand has no eligible card.
        plan.before.extend(crate::game::hand_discard_filter::reveal(
            view,
            object,
            request.player,
        )?);
    }
    let decision = if required == 0 {
        super::connive::schedule_counter(view, evaluation, &[]);
        evaluation.requests.pop_front();
        None
    } else {
        if request.revealed_spell_types.is_none()
            && request.chooser != request.player
            && chosen.is_empty()
        {
            // This owner explicitly inspects the hand when another player
            // chooses the discard. Self-discard needs no new disclosure.
            let source = crate::state::RulesSource::Object(ObjectReference::Live(object));
            plan.before
                .extend(crate::game::knowledge::inspected_hand_mutation(
                    view,
                    &source,
                    request.chooser,
                    request.player,
                )?);
        }
        Some((
            request.chooser,
            InFlightStage::ObjectChoice { candidates, chosen },
        ))
    };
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

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    selected: ObjectId,
    chosen: &[ObjectId],
    cursor: &mut InFlightAction,
) -> MagicOutcome {
    let Some(request) = instruction(cursor) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let (remaining, required) = match candidates(engine, request, chosen) {
        Ok(value) if value.0.contains(&selected) => value,
        _ => return faulted(EngineFault::InvalidInFlightChoices),
    };
    let mut chosen = chosen.to_vec();
    chosen.push(selected);
    if chosen.len() < required {
        if let Err(error) = cursor.continue_ability_object_choice(
            object,
            request.chooser,
            remaining
                .into_iter()
                .filter(|candidate| *candidate != selected)
                .collect(),
            chosen,
        ) {
            return faulted(error);
        }
        engine.in_flight = Some(cursor.clone());
        return choice::pending_outcome(engine, cursor);
    }
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    evaluation.requests.pop_front();
    super::connive::schedule_counter_after_pop(engine, &mut evaluation, &chosen, cursor);
    engine.in_flight = Some(cursor.clone());
    finish(engine, meta, object, evaluation, &chosen)
}

fn discard_plan(engine: &MagicEngine, cards: &[ObjectId]) -> Result<BoundaryPlan, EngineFault> {
    if cards.is_empty() {
        return Ok(BoundaryPlan::default());
    }
    let requests = cards
        .iter()
        .map(|card| {
            crate::game::discard_replacement::request(
                engine.rules_query(),
                &ObjectReference::Live(*card),
            )?
            .ok_or(EngineFault::InvalidInFlightChoices)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(BoundaryPlan {
        zone_change_batches: vec![requests],
        ..BoundaryPlan::default()
    })
}

pub(super) fn refresh_placement(
    view: &MagicEngine,
    object: ObjectId,
    cause: CauseRef,
    cards: &[ObjectId],
    evaluation: &ProgramEvaluation,
) -> Result<Step, EngineFault> {
    let cards = cards
        .iter()
        .copied()
        .filter(|card| view.rules_query().object(*card).is_some())
        .collect::<Vec<_>>();
    let (plan, decision) = match view.prepare_boundary_plan(super::recruit::reward_plan(
        view,
        object,
        evaluation,
        &cards,
        discard_plan(view, &cards)?,
    )?)? {
        BoundaryPreparation::Ready(plan) => (*plan, None),
        BoundaryPreparation::Discard {
            player,
            source,
            cards,
            ..
        } => (
            super::resolution_prefix(view, object),
            Some((
                player,
                InFlightStage::DiscardPlacementChoice {
                    source: Some(source),
                    cards,
                },
            )),
        ),
        _ => return Err(EngineFault::InvalidResolutionEffect),
    };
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

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    evaluation: ProgramEvaluation,
    cards: &[ObjectId],
) -> MagicOutcome {
    let plan = match discard_plan(engine, cards)
        .and_then(|plan| super::recruit::reward_plan(engine, object, &evaluation, cards, plan))
    {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    if let [card] = cards
        && let Some(outcome) = super::token_order::pause(engine, meta, &plan, Some(*card), &[])
    {
        return outcome;
    }
    match engine.prepare_boundary_plan(plan.clone()) {
        Ok(BoundaryPreparation::Ready(_)) => run(
            engine,
            meta,
            object,
            evaluation,
            Some(super::Prefix::FinishRequest(plan)),
        ),
        Ok(BoundaryPreparation::Discard {
            player,
            source,
            cards,
            ..
        }) => choice::continue_choice(
            engine,
            player,
            InFlightStage::DiscardPlacementChoice {
                source: Some(source),
                cards,
            },
            evaluation,
            false,
        ),
        Ok(_) => faulted(EngineFault::InvalidResolutionEffect),
        Err(error) => faulted(error),
    }
}

pub(in crate::game) fn resume_placement(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let evaluation = cursor.evaluation.clone()?;
    let object = match cursor.subject {
        InFlightSubject::ResolutionAbility(object) => object,
        InFlightSubject::ResolutionSpell(object) if valid_spell_placement(engine, object) => object,
        _ => return Some(faulted(EngineFault::InvalidInFlightCursor)),
    };
    let InFlightStage::DiscardPlacementChoice { source, cards } = &cursor.stage else {
        return Some(faulted(EngineFault::InvalidInFlightChoices));
    };
    if cards.is_empty()
        || cursor
            .discard_placement_selections
            .last()
            .is_none_or(|selection| selection.source != *source || selection.cards != *cards)
    {
        return Some(faulted(EngineFault::InvalidInFlightChoices));
    }
    if evaluation.awaits_discard_placement {
        return Some(run(engine, meta, object, evaluation, None));
    }
    if super::shuffle_hands::discard_bonus(engine, &evaluation).is_some() {
        return Some(run(
            engine,
            meta,
            object,
            evaluation,
            Some(super::Prefix::ResumeHandRestock),
        ));
    }
    let plan = match discard_plan(engine, cards)
        .and_then(|plan| super::recruit::reward_plan(engine, object, &evaluation, cards, plan))
    {
        Ok(value) => value,
        Err(error) => return Some(faulted(error)),
    };
    Some(run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishRequest(plan)),
    ))
}

/// Authenticate the reconstructed modal program, occurrence, bound targets
/// and positive revealed-hand request before accepting a spell cursor.
pub(super) fn valid_revealed_spell_choice(
    engine: &MagicEngine,
    object: ObjectId,
    cursor: &InFlightAction,
) -> bool {
    if cursor.subject != InFlightSubject::ResolutionSpell(object)
        || !engine.rules_query().is_resolving_object(object)
        || !matches!(cursor.stage, InFlightStage::ObjectChoice { .. })
    {
        return false;
    }
    super::rebuild_discard_prefix(engine, object, cursor.decision_player).is_ok_and(|expected| {
        matches!(
            expected.requests.front(),
            Some(EvaluationRequest::Discard(request)) if request.revealed_spell_types.is_some()
        ) && cursor.evaluation.as_ref() == Some(&expected)
    })
}

/// A resolving spell may resume only when its retained selected cards and
/// pending evaluation exactly reconstruct the production discard prefix.
/// This intentionally refuses ambiguous or unsupported modal histories.
pub(in crate::game) fn valid_spell_placement(engine: &MagicEngine, object: ObjectId) -> bool {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return false;
    };
    valid_spell_placement_cursor(engine, object, cursor)
}

pub(super) fn valid_spell_placement_cursor(
    engine: &MagicEngine,
    object: ObjectId,
    cursor: &InFlightAction,
) -> bool {
    let InFlightStage::DiscardPlacementChoice { cards, .. } = &cursor.stage else {
        return false;
    };
    if cursor.subject != InFlightSubject::ResolutionSpell(object)
        || !engine.rules_query().is_resolving_object(object)
    {
        return false;
    }
    super::rebuild_discard_placement_prefix(
        engine,
        object,
        cursor.decision_player,
        cards,
        crate::SemanticDiscardPlacementOrigin::EvaluatedDiscard,
    )
    .is_ok_and(|expected| {
        cursor.evaluation.as_ref().is_some_and(|evaluation| {
            super::same_held_discard_point(engine, object, &expected, evaluation)
        })
    })
}
