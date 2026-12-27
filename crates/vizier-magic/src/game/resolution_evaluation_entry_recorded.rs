//! Entry questions for a permanent that the program replay does not stage: a
//! commit froze its entry, or the resolution selected the card (CR 614.12a).
//! The request records those cards, and a recipient root reads the record to
//! rebuild the same question.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{basic_land_search, choice, context, entry_integer, region_card_move};
use crate::game::command::{
    BoundaryPlan, BoundaryPreparation, InitialPlan, ManaActivationObservation, ResolutionAnswers,
    ResolutionDecision, faulted, initial_mutations,
};
use crate::game::in_flight::InFlightSubject;
use crate::game::{CommandOrigin, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, EntryIntegerInstruction, EvaluationRequest, EvaluationValue, ObjectReference,
    ProgramEvaluation, ResolutionMutation, RulesSource, ZoneKind,
};
use std::collections::BTreeSet;
use vizier_core::{ActorId, ClientCommandId, ObjectId, PlayerId};

fn unanswered(
    view: &MagicEngine,
    mutations: Vec<ResolutionMutation>,
    complete: bool,
) -> EntryIntegerInstruction {
    EntryIntegerInstruction {
        match_id: view.state.header.match_id,
        complete,
        mutations,
        answered: Vec::new(),
        defenders: Vec::new(),
        values: Vec::new(),
        recorded: None,
        copies_settled: false,
    }
}

/// Record the cards that the frozen plan moves onto the battlefield.
fn record(
    view: &MagicEngine,
    mut request: EntryIntegerInstruction,
    mana_activations: &[ManaActivationObservation],
) -> Result<EntryIntegerInstruction, EngineFault> {
    let mut cards = Vec::new();
    entry_integer::inspect(&request.mutations, &mut |operand| {
        if matches!(operand, entry_integer::operand::Operand::Move(_))
            && operand.entry(view).is_some()
        {
            cards.push(operand.object());
        }
        Ok(())
    })?;
    request.recorded = Some(cards);
    entry_integer::without_prefix(request, mana_activations)
}

/// Commit a finished plan. When an entrant has a question, nothing of the plan
/// commits: it waits as the remainder of the resolution, and the last answer
/// commits it.
pub(in crate::game) fn commit_asking_entries(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    source: RulesSource,
    initial: InitialPlan,
    priority_holder: Option<PlayerId>,
) -> MagicOutcome {
    let InitialPlan {
        mutations,
        lifelink,
        mana_activations,
    } = initial;
    let request = unanswered(engine, mutations, true);
    match entry_integer::has_open_choice(engine, &request) {
        Ok(true) => suspend(
            engine,
            meta,
            source,
            request,
            &mana_activations,
            priority_holder,
        )
        .unwrap_or_else(faulted),
        Ok(false) => {
            let mut mutations = request.mutations;
            if let Err(error) = entry_integer::settle_offers(engine, &mut mutations) {
                return faulted(error);
            }
            engine.commit_prepared_initial(
                meta,
                source,
                InitialPlan {
                    mutations,
                    lifelink,
                    mana_activations,
                },
                priority_holder,
            )
        }
        Err(error) => faulted(error),
    }
}

fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    source: RulesSource,
    request: EntryIntegerInstruction,
    mana_activations: &[ManaActivationObservation],
    priority_holder: Option<PlayerId>,
) -> Result<MagicOutcome, EngineFault> {
    // The answers commit the plan as the remainder of the resolving object, so
    // only a resolution that ends in priority can wait for them.
    let RulesSource::Object(ObjectReference::Live(object)) = &source else {
        return Err(EngineFault::UnsupportedSpellProgram);
    };
    let object = *object;
    if priority_holder != Some(engine.priority_starter())
        || engine.rules_query().resolution_reference(object) != Some(ObjectReference::Live(object))
    {
        return Err(EngineFault::UnsupportedSpellProgram);
    }
    let request = record(engine, request, mana_activations)?;
    let query = engine.rules_query();
    let mut evaluation = context::Context::load(query, object)?.new_evaluation(query)?;
    evaluation
        .requests
        .push_back(EvaluationRequest::EntryInteger(request.clone()));
    // The step only asks here: it commits no more than the resolving marker.
    let step = entry_integer::step(
        engine,
        object,
        &mut evaluation,
        CauseRef::Command(meta.command_id),
        &request,
    )?;
    let Some((player, stage)) = step.decision else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let decision = ResolutionDecision {
        subject: InFlightSubject::ResolutionAbility(object),
        player,
        stage,
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: Some(evaluation),
        answers: ResolutionAnswers::default(),
    };
    if step.initial.mutations.is_empty() {
        engine.in_flight = Some(decision.into_cursor(&engine.state, meta)?);
    } else {
        let outcome = engine.commit_resolution_pause_initial(meta, source, step.initial, decision);
        if !matches!(outcome, MagicOutcome::Committed(_)) {
            return Ok(outcome);
        }
    }
    let cursor = engine
        .in_flight
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    Ok(choice::pending_outcome(engine, cursor))
}

/// The resolution selected cards to put onto the battlefield, and one has a
/// question: hold the frozen entry in front of the requests that follow.
pub(super) fn hold_selected(
    view: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    plan: &BoundaryPlan,
) -> Result<bool, EngineFault> {
    let BoundaryPreparation::Ready(plan) = view.prepare_boundary_plan(plan.clone())? else {
        return Ok(false);
    };
    let initial = initial_mutations(*plan);
    let request = unanswered(view, initial.mutations, false);
    if !entry_integer::has_open_choice(view, &request)? {
        return Ok(false);
    }
    let request = record(view, request, &initial.mana_activations)?;
    evaluation
        .requests
        .push_front(EvaluationRequest::EntryInteger(request));
    Ok(true)
}

/// The program replay cannot answer a choice of objects. A question that
/// follows one records the answer.
pub(super) fn record_answer(
    view: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: &mut EvaluationRequest,
) -> Result<(), EngineFault> {
    let EvaluationRequest::EntryInteger(request) = request else {
        return Ok(());
    };
    let Some(EvaluationValue::ObjectSet(selected)) = evaluation
        .continuation
        .state
        .captures
        .get(&vizier_rules::SELECTED_OBJECTS_CAPTURE)
    else {
        return Ok(());
    };
    let cards = selected.iter().map(|reference| match reference {
        ObjectReference::Live(card) => Ok(*card),
        ObjectReference::LastKnown(_) => Err(EngineFault::InvalidInFlightCursor),
    });
    let mut cards = cards.collect::<Result<Vec<_>, EngineFault>>()?;
    // A loop of choices captures the last one only. The entry moves what the
    // earlier players chose too, and the replay answers each choice from it.
    // Only a card of a graveyard is added, which every player already sees.
    let in_graveyard = |card| {
        view.owner(card)
            .is_some_and(|owner| view.object_in_player_region(card, ZoneKind::Graveyard, owner))
    };
    let chosen = cards.iter().copied().collect::<BTreeSet<_>>();
    let mut earlier = Vec::new();
    entry_integer::inspect(&request.mutations, &mut |operand| {
        if matches!(operand, entry_integer::operand::Operand::Move(_))
            && !chosen.contains(&operand.object())
            && in_graveyard(operand.object())
        {
            earlier.push(operand.object());
        }
        Ok(())
    })?;
    if !earlier.is_empty() {
        earlier.append(&mut cards);
        cards = earlier;
    }
    request.recorded = Some(cards);
    Ok(())
}

/// Rebuild a choice of objects, answer it from the record and evaluate to the
/// entry. The result is `None` if the program makes no such choice.
fn replay_answer(
    view: &MagicEngine,
    object: ObjectId,
    cards: &[ObjectId],
) -> Result<Option<ProgramEvaluation>, EngineFault> {
    let Ok(mut evaluation) = super::selection_prefix::rebuild_for(view, object, None, None) else {
        return Ok(None);
    };
    let context = context::Context::load(view.rules_query(), object)?;
    // Each player of a loop has a choice of their own, and the record holds
    // the cards of all of them. Each choice takes its own cards.
    for _ in 0..view.rules_query().players_in_apnap_order_iter().count() {
        let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front() else {
            break;
        };
        let chosen = cards
            .iter()
            .copied()
            .filter(|card| request.candidates.contains(card))
            .collect::<Vec<_>>();
        super::object_selection::replay_answer(view, object, &mut evaluation, &chosen)?;
        entry_integer::continue_to_entry(view, object, &context, &mut evaluation)?;
    }
    Ok(Some(evaluation))
}

/// The recorded cards of the waiting question, for its decision authority.
/// No other player learns them before the permanents enter.
pub(in crate::game) fn recorded_for(engine: &MagicEngine, viewer: PlayerId) -> Option<&[ObjectId]> {
    let cursor = engine.in_flight.as_ref()?;
    let cards = recorded(engine)?;
    (engine.decision_authority(cursor.decision_player) == Some(viewer)).then_some(cards)
}

fn recorded(engine: &MagicEngine) -> Option<&[ObjectId]> {
    let evaluation = engine.in_flight.as_ref()?.evaluation.as_ref()?;
    if let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front() {
        request.recorded.as_deref()
    } else {
        None
    }
}

/// Whether this viewer sees only that a player has to answer.
pub(in crate::game) fn hidden_from(engine: &MagicEngine, viewer: PlayerId) -> bool {
    recorded(engine).is_some() && recorded_for(engine, viewer).is_none()
}

/// The recorded cards that are still in one library, which their decision
/// authority continues to see.
pub(super) fn visible_library_objects(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let cards = recorded_for(engine, viewer)?;
    let library = |card: &ObjectId| {
        engine
            .owner(*card)
            .filter(|owner| engine.object_in_player_region(*card, ZoneKind::Library, *owner))
    };
    let owner = cards.iter().find_map(library)?;
    if engine.validate_in_flight().is_err() {
        return None;
    }
    Some((
        owner,
        cards
            .iter()
            .copied()
            .filter(|card| library(card) == Some(owner))
            .collect(),
    ))
}

/// Rebuild a recorded request on a recipient root. A library search runs its
/// own finish on a copy, which asks the same question. A card selection
/// rebuilds the selection and takes the recorded cards.
pub(in crate::game) fn rebuild(
    view: &MagicEngine,
    object: ObjectId,
    cards: &[ObjectId],
) -> Result<ProgramEvaluation, EngineFault> {
    let player = context::Context::load(view.rules_query(), object)?.controller();
    let meta = MagicCommandMeta {
        match_id: view.match_id(),
        command_id: ClientCommandId(0),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: view.state.revision,
        origin: CommandOrigin::System,
    };
    let mut copy = view.clone();
    copy.in_flight = None;
    let outcome = if crate::game::library_search::completes(view.rules_query(), object) {
        Some(crate::game::library_search::finish_declined(
            &mut copy, meta, object, cards,
        ))
    } else {
        crate::game::resolution_object_set_choice::replay_library(
            view, &mut copy, meta, object, cards,
        )
        .or_else(|| {
            crate::game::resolution_object_choice::replay_library(
                view, &mut copy, meta, object, cards,
            )
        })
    };
    match outcome {
        Some(outcome) => asked_again(copy, &outcome),
        None => match replay_answer(view, object, cards)? {
            Some(evaluation) => Ok(evaluation),
            None => match replay_resolution(copy, meta, object, cards) {
                Ok(evaluation) => Ok(evaluation),
                Err(_) => replay_selection(view, object, cards),
            },
        },
    }
}

/// Resolve the ability or spell again on a copy. When it made no earlier
/// decision, its final commit asks the same question about the same cards.
fn replay_resolution(
    mut copy: MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    cards: &[ObjectId],
) -> Result<ProgramEvaluation, EngineFault> {
    let ability = copy
        .rules_query()
        .resolution_ability(object)
        .map(std::borrow::Cow::into_owned);
    let outcome = match ability {
        Some(ability) => copy.resolve_stack_ability(meta, object, &ability),
        None => copy.resolve_top(meta, object),
    };
    if recorded(&copy) != Some(cards) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    asked_again(copy, &outcome)
}

/// The recorded question that the finish of a search asked on a copy.
fn asked_again(
    copy: MagicEngine,
    outcome: &MagicOutcome,
) -> Result<ProgramEvaluation, EngineFault> {
    if let MagicOutcome::Faulted(error) = outcome {
        return Err(*error);
    }
    let evaluation = copy
        .in_flight
        .and_then(|cursor| cursor.evaluation)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if !matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::EntryInteger(request)) if request.recorded.is_some()
    ) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(evaluation)
}

fn replay_selection(
    view: &MagicEngine,
    object: ObjectId,
    cards: &[ObjectId],
) -> Result<ProgramEvaluation, EngineFault> {
    // The selection waited at the boundary that its own root rebuilds. Its
    // chooser put their own cards.
    let chooser = cards
        .first()
        .and_then(|card| view.owner(*card))
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut evaluation = super::request_prefix::rebuild_library_choice(view, object, chooser, &[])?;
    // A choice among looked-at cards, or a search that binds its cards: the
    // program goes on to the entry.
    if matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::ObjectSelection(_))
    ) {
        super::object_selection::replay_answer(view, object, &mut evaluation, cards)?;
        let context = context::Context::load(view.rules_query(), object)?;
        entry_integer::continue_to_entry(view, object, &context, &mut evaluation)?;
        return Ok(evaluation);
    }
    let plan = if matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::RegionCardMove(_))
    ) {
        region_card_move::apply_answer(view, &mut evaluation, cards)?
    } else if matches!(
        evaluation.requests.front(),
        Some(EvaluationRequest::BasicLandSearch(_))
    ) {
        basic_land_search::apply_answer(view, &mut evaluation, cards)?
    } else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if hold_selected(view, &mut evaluation, &plan)? {
        Ok(evaluation)
    } else {
        Err(EngineFault::InvalidInFlightCursor)
    }
}
