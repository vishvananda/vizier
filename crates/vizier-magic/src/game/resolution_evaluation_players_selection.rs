//! Players each choose objects of theirs for one later instruction of the
//! program (rules 101.4 and 608.2e). The request changes no state. It asks the
//! players one at a time in APNAP order, keeps the finished answers, and then
//! captures all chosen objects as one set.
//!
//! For an order in a library or graveyard (rules 401.4 and 404.3), each owner
//! arranges all of its candidates and the captured set keeps each order. An
//! order is not revealed, so it is concealed from the other players.
//!
//! When the objects stand for descriptions (rule 608.2d), a player chooses the
//! most objects that can each stand for a description of its own. That number
//! is the size of a largest matching. Work: one matching for each player.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

#[path = "resolution_evaluation_owner_edges.rs"]
mod owner_edges;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ChoosingPlayers, choice_prefix::waiting_positions};

use super::{Step, context::Context};
use crate::game::command::{BoundaryPlan, faulted};
use crate::game::in_flight::{
    InFlightAction, InFlightStage, ObjectGroupChoiceSpec, ObjectGroupSelection,
};
use crate::game::query::RulesQuery;
use crate::game::resolution_evaluation::object_selection::{descriptions, set_test};
use crate::game::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
};
use crate::state::{
    CauseRef, EvaluationRequest, EvaluationValue, MagicEventKind, ObjectReference,
    PlayerObjectAnswer, PlayersObjectSelectionInstruction, ProgramEvaluation, ZoneKind,
};

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.evaluation.as_ref().is_some_and(|evaluation| {
            matches!(
                evaluation.requests.front(),
                Some(EvaluationRequest::PlayersObjectSelection(_))
            )
        })
    })
}

/// Whether the resolution waits, or can wait, at a choice by several players.
/// A program can also hold an earlier wait of another kind, so the cursor or
/// the recorded progress of a root names the wait when there is one. The work
/// is linear in the programs of the selected modes.
pub(in crate::game) fn supports(engine: &MagicEngine, object: ObjectId) -> bool {
    let query = engine.rules_query();
    let Ok(context) = Context::load(query, object) else {
        return false;
    };
    let waiting = engine
        .in_flight
        .as_ref()
        .filter(|cursor| cursor.subject.object_opt() == Some(object))
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|evaluation| evaluation.requests.front());
    if let Some(request) = waiting {
        return matches!(request, EvaluationRequest::PlayersObjectSelection(_));
    }
    let holds = |program: &vizier_rules::Program| {
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::PlayersObjectSelection,
            ))
            && engine.resolution_progress.as_ref().is_none_or(|progress| {
                usize::try_from(progress.wait)
                    .ok()
                    .and_then(|wait| {
                        let position = waiting_positions(program)?.into_iter().nth(wait)?;
                        position
                            .blocks(program)
                            .and_then(|blocks| blocks.last()?.get(position.at))
                            .map(selects_by_players)
                    })
                    .unwrap_or(false)
            })
    };
    engine
        .pack
        .catalog()
        .program(context.program())
        .is_some_and(holds)
        || (1..=super::modal::occurrences(query, &context)).any(|ordinal| {
            super::modal::occurrence_program(query, &context, ordinal)
                .is_ok_and(|(program, _)| holds(program))
        })
        || super::splice::programs(query, &context).any(|(_, program, _)| holds(program))
}

fn selects_by_players(operation: &vizier_rules::Operation) -> bool {
    matches!(
        operation,
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::PlayersObjectSelection,
            ..
        }
    )
}

fn front(
    evaluation: &ProgramEvaluation,
) -> Result<&PlayersObjectSelectionInstruction, EngineFault> {
    let Some(EvaluationRequest::PlayersObjectSelection(request)) = evaluation.requests.front()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    Ok(request)
}

pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: &PlayersObjectSelectionInstruction,
) -> Result<(), EngineFault> {
    let bound = usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS);
    let candidates = request.candidates.iter().collect::<BTreeSet<_>>();
    if !engine.active_game().players.contains_key(&request.player)
        || request.minimum > request.maximum
        || request.maximum > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || request.candidates.len() > bound
        || candidates.len() != request.candidates.len()
        || request.answers.len() > bound
        || !request.valid_answer_sequence()
        || request.descriptions.len() > vizier_rules::MAXIMUM_DESCRIPTIONS
        || (!request.descriptions.is_empty() && (request.hands || request.choosers.arranges()))
        || request.test.as_ref().is_some_and(|test| {
            !set_test::bounded(test)
                || !request.descriptions.is_empty()
                || request.hands
                || request.choosers.arranges()
        })
        || request.answers.iter().any(|answer| {
            !engine.active_game().players.contains_key(&answer.player)
                || answer.objects.len() > usize::from(request.maximum)
                || answer
                    .objects
                    .iter()
                    .any(|object| !candidates.contains(object))
        })
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

/// What the finished answers settle, and the next player to ask.
#[derive(Default)]
struct Walk {
    chosen: Vec<ObjectId>,
    unchosen: Vec<ObjectId>,
    next: Option<(PlayerId, ObjectGroupChoiceSpec)>,
}

fn region_kind(query: RulesQuery<'_>, object: ObjectId) -> Option<ZoneKind> {
    let state = query.object(object)?;
    query
        .active_game()
        .regions
        .get(state.location.region)
        .map(|region| region.kind)
}

/// Each candidate belongs to its controller on the battlefield and to its
/// owner in a hand or a graveyard. One pass over the candidates.
fn domains(
    query: RulesQuery<'_>,
    request: &PlayersObjectSelectionInstruction,
) -> BTreeMap<PlayerId, BTreeSet<ObjectId>> {
    let mut domains = BTreeMap::<PlayerId, BTreeSet<ObjectId>>::new();
    for &object in &request.candidates {
        let Some(kind) = region_kind(query, object) else {
            continue;
        };
        let player = if kind == ZoneKind::Battlefield {
            query.controller(object)
        } else if kind == ZoneKind::Hand || kind == ZoneKind::Graveyard {
            query.owner(object)
        } else {
            None
        };
        if let Some(player) = player {
            domains.entry(player).or_default().insert(object);
        }
    }
    domains
}

/// Whether the player is asked although it may have no object to choose. A
/// hand is hidden (rule 400.2), so a player who may choose none is asked
/// whenever the hand has a card: a skip would show that the hand has no card
/// that fits (rule 101.4a). The empty answer declines. An empty hand is public
/// (rule 402.3).
///
/// A player who must choose is not asked without a candidate. The later
/// instruction moves or reveals every chosen card, so the public result shows
/// that this player had none.
fn asked_about_a_hand(
    query: RulesQuery<'_>,
    request: &PlayersObjectSelectionInstruction,
    player: PlayerId,
) -> bool {
    request.hands
        && request.minimum == 0
        // A printed or computed number of none is public: there is no answer.
        && request.maximum > 0
        && !query
            .objects_in(query.location(ZoneKind::Hand, Some(player)))
            .is_empty()
}

/// The players who left the game are not in this order (rule 800.4a).
fn choosers(query: RulesQuery<'_>, request: &PlayersObjectSelectionInstruction) -> Vec<PlayerId> {
    query
        .players_in_apnap_order_iter()
        .filter(|player| match request.choosers {
            ChoosingPlayers::All | ChoosingPlayers::Owners | ChoosingPlayers::OwnerLibraryEdges => {
                true
            }
            ChoosingPlayers::Opponents => query.players_are_opponents(request.player, *player),
            ChoosingPlayers::Others => *player != request.player,
            ChoosingPlayers::Arranger | ChoosingPlayers::Named => *player == request.player,
        })
        .collect()
}

/// Rules 401.4 and 404.3. Each owner of two or more of the cards arranges them, in APNAP
/// order (rule 101.4). A token is not a card and ceases to exist in a library
/// (rule 111.7), so its place is not asked. An arranger answers once for the
/// cards of all owners. One pass over the candidates.
fn walk_orders(
    query: RulesQuery<'_>,
    source: ObjectId,
    request: &PlayersObjectSelectionInstruction,
) -> Result<Walk, EngineFault> {
    let mut walk = Walk::default();
    let mut owned = BTreeMap::<PlayerId, BTreeSet<ObjectId>>::new();
    let mut owners = BTreeSet::new();
    let mut cards = 0_usize;
    for &object in &request.candidates {
        let Some(state) = query.object(object) else {
            continue;
        };
        if state.is_token() {
            walk.chosen.push(object);
        } else if let Some(owner) = query.owner(object) {
            owners.insert(owner);
            cards += 1;
            let arranger = if request.choosers == ChoosingPlayers::Arranger {
                request.player
            } else {
                owner
            };
            owned.entry(arranger).or_default().insert(object);
        }
    }
    let mut answers = request
        .answers
        .iter()
        .map(|answer| (answer.player, &answer.objects))
        .collect::<BTreeMap<_, _>>();
    for player in choosers(query, request) {
        let domain = owned.remove(&player).unwrap_or_default();
        // One card of each owner has one order in its library.
        let settled = domain.len() < 2
            || request.choosers == ChoosingPlayers::Arranger && owners.len() == cards;
        if settled {
            walk.chosen.extend(domain);
            continue;
        }
        let Some(answer) = answers.remove(&player) else {
            let count =
                u32::try_from(domain.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?;
            walk.next = Some((
                player,
                ObjectGroupChoiceSpec {
                    source: Some(source),
                    kind: ObjectGroupChoiceKind::LibrarySelection,
                    minimum: count,
                    maximum: count,
                    ordered: true,
                    candidates: domain.into_iter().collect(),
                },
            ));
            return Ok(walk);
        };
        let arranged = answer.iter().copied().collect::<BTreeSet<_>>();
        if arranged.len() != answer.len() || arranged != domain {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        walk.chosen.extend(answer.iter().copied());
    }
    if !answers.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    // An arranger who left the game is not asked (rule 800.4a).
    walk.chosen.extend(owned.into_values().flatten());
    Ok(walk)
}

fn walk(
    query: RulesQuery<'_>,
    source: ObjectId,
    request: &PlayersObjectSelectionInstruction,
) -> Result<Walk, EngineFault> {
    match request.choosers {
        ChoosingPlayers::OwnerLibraryEdges => return owner_edges::walk(query, source, request),
        ChoosingPlayers::Owners | ChoosingPlayers::Arranger => {
            return walk_orders(query, source, request);
        }
        ChoosingPlayers::All
        | ChoosingPlayers::Opponents
        | ChoosingPlayers::Others
        | ChoosingPlayers::Named => {}
    }
    let mut domains = domains(query, request);
    let mut answers = request
        .answers
        .iter()
        .map(|answer| (answer.player, &answer.objects))
        .collect::<BTreeMap<_, _>>();
    let mut walk = Walk::default();
    for player in choosers(query, request) {
        let domain = domains.remove(&player).unwrap_or_default();
        let available = domain.len();
        let (minimum, maximum) = if request.test.is_some() {
            (0, available)
        } else if request.descriptions.is_empty() {
            (
                usize::from(request.minimum).min(available),
                usize::from(request.maximum).min(available),
            )
        } else {
            let most = descriptions::most(&request.descriptions, &domain);
            (most, most)
        };
        // A player with nothing to choose from is not asked.
        if maximum == 0 && !asked_about_a_hand(query, request, player) {
            walk.unchosen.extend(domain);
            continue;
        }
        // A player with too few public objects takes all of them (rule 609.3).
        if !request.hands && minimum == available {
            walk.chosen.extend(domain);
            continue;
        }
        let Some(answer) = answers.remove(&player) else {
            let number = |value: usize| {
                u32::try_from(value).map_err(|_| EngineFault::InvalidInFlightChoices)
            };
            walk.next = Some((
                player,
                ObjectGroupChoiceSpec {
                    source: Some(source),
                    kind: ObjectGroupChoiceKind::LibrarySelection,
                    minimum: number(minimum)?,
                    maximum: number(maximum)?,
                    ordered: false,
                    candidates: domain.into_iter().collect(),
                },
            ));
            return Ok(walk);
        };
        let picked = answer.iter().copied().collect::<BTreeSet<_>>();
        if picked.len() != answer.len()
            || picked.len() < minimum
            || picked.len() > maximum
            || !picked.is_subset(&domain)
            || !described(request, answer)
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        walk.unchosen.extend(domain.difference(&picked).copied());
        walk.chosen.extend(picked);
    }
    if !answers.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(walk)
}

/// The next player to ask and what that player is offered.
pub(in crate::game) fn next_choice(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
) -> Result<Option<(PlayerId, ObjectGroupChoiceSpec)>, EngineFault> {
    Ok(walk(engine.rules_query(), object, front(evaluation)?)?.next)
}

/// Whether an answer meets what is asked of the whole set of one player (rule
/// 608.2d). The caller checks count and candidates. A condition on the state of
/// the objects is tested here, when the answer is given, and never for a kept
/// answer: a later change does not undo a legal choice.
pub(super) fn answer_meets_condition(
    engine: &MagicEngine,
    request: &PlayersObjectSelectionInstruction,
    objects: &[ObjectId],
) -> bool {
    described(request, objects)
        && request.test.as_ref().is_none_or(|test| {
            let offered = request.candidates.len();
            set_test::meets(engine.rules_query(), test, false, offered, objects)
        })
}

/// Whether each object stands for a description of its own.
fn described(request: &PlayersObjectSelectionInstruction, objects: &[ObjectId]) -> bool {
    request.descriptions.is_empty() || descriptions::stand_apart(&request.descriptions, objects)
}

fn accepts(
    request: &PlayersObjectSelectionInstruction,
    choice: &ObjectGroupChoiceSpec,
    objects: &[ObjectId],
) -> bool {
    let distinct = objects.iter().collect::<BTreeSet<_>>();
    let offered = choice.candidates.iter().collect::<BTreeSet<_>>();
    distinct.len() == objects.len()
        && u32::try_from(objects.len())
            .is_ok_and(|count| count >= choice.minimum && count <= choice.maximum)
        && distinct.is_subset(&offered)
        && described(request, objects)
}

/// Keep the answer of the player that `next_choice` named.
pub(in crate::game) fn record(
    evaluation: &mut ProgramEvaluation,
    player: PlayerId,
    choice: &ObjectGroupChoiceSpec,
    objects: &[ObjectId],
) -> Result<(), EngineFault> {
    let Some(EvaluationRequest::PlayersObjectSelection(request)) = evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if !accepts(request, choice, objects) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    request.answers.push(PlayerObjectAnswer {
        player,
        objects: objects.to_vec(),
    });
    Ok(())
}

/// The answers that the legal-action generator offers for a choice of
/// described objects. `None` leaves the plain subsets.
pub(in crate::game) fn tested_answers(engine: &MagicEngine) -> Option<Vec<Vec<ObjectId>>> {
    let cursor = engine.in_flight.as_ref()?;
    let evaluation = cursor.evaluation.as_ref()?;
    let request = front(evaluation).ok()?;
    if request.descriptions.is_empty() && request.test.is_none() {
        return None;
    }
    let (_, choice) = next_choice(engine, cursor.subject.object(), evaluation).ok()??;
    if let Some(test) = &request.test {
        return Some(set_test::answers(
            engine.rules_query(),
            test,
            false,
            &choice.candidates,
            (0, choice.candidates.len()),
        ));
    }
    Some(descriptions::answers(
        &request.descriptions,
        &choice.candidates,
    ))
}

/// Hand selections and the relative orders of cards in a library are
/// concealed from other decision makers (rules 101.4a and 401.4).
pub(in crate::game) fn concealed(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    viewer: PlayerId,
    player: PlayerId,
    ordered: bool,
) -> bool {
    // The chosen end of each card is public. Its relative order is private.
    front(evaluation).is_ok_and(|request| {
        request.hands
            || request.choosers.arranges()
                && !graveyard_order(engine, evaluation)
                && (request.choosers != ChoosingPlayers::OwnerLibraryEdges || ordered)
    }) && engine.decision_authority(player) != Some(viewer)
}

/// The owner first names the cards for the top, then orders either end.
pub(in crate::game) fn edge_prompt(engine: &MagicEngine) -> Option<&'static str> {
    let cursor = engine.in_flight.as_ref()?;
    let request = front(cursor.evaluation.as_ref()?).ok()?;
    if request.choosers != ChoosingPlayers::OwnerLibraryEdges {
        return None;
    }
    let InFlightStage::ObjectGroupChoice {
        ordered,
        candidates,
        ..
    } = &cursor.stage
    else {
        return None;
    };
    if !*ordered {
        return Some(
            "Choose which objects to put on top of your library. Put the rest on the bottom.",
        );
    }
    let top = request
        .answers
        .iter()
        .find(|answer| answer.player == cursor.decision_player)?;
    Some(if top.objects.contains(candidates.first()?) {
        "Order your cards from the top of your library downward"
    } else {
        "Order your cards from the bottom of your library upward"
    })
}

/// A shared order decision uses the same handles for either ordered zone.
/// Read its subsequent move from the current block, never from card identity.
pub(in crate::game) fn orders_graveyard(engine: &MagicEngine) -> bool {
    let Some(evaluation) = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
    else {
        return false;
    };
    graveyard_order(engine, evaluation)
}

pub(in crate::game) fn graveyard_order(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> bool {
    use vizier_rules::{ActionKind, ObjectSetZoneChangeMode, Operation};
    if !front(evaluation)
        .is_ok_and(|request| request.choosers == ChoosingPlayers::Owners && !request.hands)
    {
        return false;
    }
    let Some((program, _)) = engine.pack.verified_program(evaluation.program) else {
        return false;
    };
    let Some(position) = super::staged_prefix::waiting_position(&evaluation.continuation.cursor)
    else {
        return false;
    };
    let Some(blocks) = position.blocks(program) else {
        return false;
    };
    let Some(block) = blocks.last() else {
        return false;
    };
    let mut selected = None;
    let mut mode = None;
    for operation in block.iter().skip(position.at + 1) {
        if let Operation::LoadCapture {
            out,
            capture_tag: vizier_rules::SELECTED_OBJECTS_CAPTURE,
        } = operation
        {
            selected = Some(*out);
        }
        if let Operation::ConstInt { out, value } = operation
            && ObjectSetZoneChangeMode::from_operand(*value)
                == Some(ObjectSetZoneChangeMode::IntoOwnersGraveyards)
        {
            mode = Some(*out);
        }
        if let Operation::ApplyAction { kind, inputs, .. } = operation {
            return *kind == ActionKind::ObjectSetZoneChange
                && matches!(inputs.as_slice(), [objects, action]
                    if Some(*objects) == selected && Some(*action) == mode);
        }
    }
    false
}

/// Whether the waiting players arrange their cards for an ordered zone.
pub(in crate::game) fn orders(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|evaluation| front(evaluation).ok())
        .is_some_and(|request| request.choosers.arranges())
}

pub(super) fn group(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let (player, choice) = next_choice(engine, cursor.subject.object(), evaluation)?
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    if cursor.decision_player != player
        || !super::object_group::matches_stage(&cursor.stage, &choice)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(choice)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &PlayersObjectSelectionInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(engine, request)?;
    group(engine, cursor)?;
    let mut rebuilt = rebuild(
        engine,
        cursor.subject.object(),
        cursor.decision_player,
        &cursor.object_group_selections,
    )?
    .0;
    let Some(waiting) = cursor.evaluation.as_ref() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    // A replaced draw asks from a body, and the answers do not change what
    // called the body.
    rebuilt.caller.clone_from(&waiting.caller);
    if !super::same_pending(engine, &rebuilt, waiting) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &PlayersObjectSelectionInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(view, request)?;
    let settled = walk(view.rules_query(), object, request)?;
    let decision = if let Some((player, choice)) = settled.next {
        Some((
            player,
            InFlightStage::ObjectGroupChoice {
                source: choice.source,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: choice.ordered,
                candidates: choice.candidates,
            },
        ))
    } else {
        store(
            evaluation,
            vizier_rules::SELECTED_OBJECTS_CAPTURE,
            settled.chosen,
        );
        store(
            evaluation,
            vizier_rules::UNSELECTED_OBJECTS_CAPTURE,
            settled.unchosen,
        );
        evaluation.requests.pop_front();
        None
    };
    let (state, initial, events) =
        super::stage_prepared(view, object, cause, super::resolution_prefix(view, object))?;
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

fn store(evaluation: &mut ProgramEvaluation, tag: u16, objects: Vec<ObjectId>) {
    evaluation.continuation.state.captures.insert(
        tag,
        EvaluationValue::ObjectSet(objects.into_iter().map(ObjectReference::Live).collect()),
    );
}

pub(super) fn apply_answer(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    objects: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let (player, choice) =
        next_choice(engine, object, evaluation)?.ok_or(EngineFault::InvalidInFlightChoices)?;
    record(evaluation, player, &choice, objects)?;
    Ok(super::resolution_prefix(engine, object))
}

/// The evaluation that waits at the choice, before any answer. `mode` is the
/// position of the mode that waits, when a modal root knows it.
pub(in crate::game) fn initial(
    engine: &MagicEngine,
    object: ObjectId,
    mode: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = Context::load(engine.rules_query(), object)?;
    if !supports(engine, object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let spliced = super::splice::waiting(engine, &context, object, &selects_by_players)?;
    let mut evaluation = if let Some(evaluation) = spliced {
        evaluation
    } else {
        let mode =
            super::modal_prefix::position(engine, &context, object, mode, &selects_by_players)?;
        super::modal_prefix::rebuild(engine, object, mode)?
    };
    super::staged_prefix::reach(
        engine,
        &context,
        object,
        &mut evaluation,
        &selects_by_players,
    )?;
    let chunk = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
    if chunk.complete || chunk.fizzled {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    evaluation.requests = super::request::evaluated_requests(&chunk.effects, context.controller())
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    Ok(evaluation)
}

/// Replay the finished answers. The players come from the pinned request.
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    prior: &[ObjectGroupSelection],
) -> Result<(ProgramEvaluation, Vec<PlayerId>), EngineFault> {
    let mut evaluation = initial(engine, object, None)?;
    let mut players = Vec::with_capacity(prior.len());
    for answer in prior {
        let (player, choice) =
            next_choice(engine, object, &evaluation)?.ok_or(EngineFault::InvalidInFlightChoices)?;
        if !choice.same_selection_domain(&answer.choice) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        record(&mut evaluation, player, &choice, &answer.objects)?;
        players.push(player);
    }
    if next_choice(engine, object, &evaluation)?.map(|(player, _)| player) != Some(chooser) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok((evaluation, players))
}

/// The answers of the players who remain, over the objects that remain.
fn surviving(
    view: &MagicEngine,
    object: ObjectId,
    waiting: &ProgramEvaluation,
    departed: PlayerId,
) -> Result<(ProgramEvaluation, Vec<ObjectGroupSelection>), EngineFault> {
    let mut remembered = BTreeMap::new();
    for answer in &front(waiting)?.answers {
        if answer.player != departed {
            remembered
                .entry(answer.player)
                .or_insert_with(std::collections::VecDeque::new)
                .push_back(answer.objects.clone());
        }
    }
    let mut evaluation = initial(view, object, waiting.mode_ordinal)?;
    evaluation.caller.clone_from(&waiting.caller);
    // The permanents and cards of the player who left are no candidates (rule
    // 800.4a).
    if let Some(EvaluationRequest::PlayersObjectSelection(request)) =
        evaluation.requests.front_mut()
    {
        request.candidates.retain(|candidate| {
            view.owner(*candidate)
                .is_some_and(|owner| owner != departed)
        });
    }
    let mut prior = Vec::with_capacity(remembered.len());
    while let Some((player, choice)) = next_choice(view, object, &evaluation)? {
        let request = front(&evaluation)?;
        let Some(objects) = remembered
            .get_mut(&player)
            .and_then(std::collections::VecDeque::pop_front)
            .filter(|objects| accepts(request, &choice, objects))
        else {
            break;
        };
        record(&mut evaluation, player, &choice, &objects)?;
        prior.push(ObjectGroupSelection { choice, objects });
    }
    Ok((evaluation, prior))
}

/// A player who left is not asked and its answer is gone (rule 800.4a).
pub(super) fn concede(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    departure: &[MagicEventKind],
    cursor: InFlightAction,
) -> MagicOutcome {
    if let Err(error) = super::validate(engine, &cursor) {
        return faulted(error);
    }
    let object = cursor.subject.object();
    if engine.rules_query().controller(object) == Some(meta.player) {
        let interrupted = engine.in_flight.take();
        let outcome = engine.commit(
            meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(104)),
            departure.to_vec(),
        );
        if outcome.refused() {
            engine.in_flight = interrupted;
        }
        return outcome;
    }
    let Some(waiting) = cursor.evaluation.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let mut plan = super::resolution_prefix(engine, object);
    plan.before.extend_from_slice(departure);
    let cause = CauseRef::Command(meta.command_id);
    let refreshed =
        super::departure::preview_departure(engine, object, cause, &plan).and_then(|state| {
            engine.query_staged_state(state, |view| surviving(view, object, &waiting, meta.player))
        });
    let (evaluation, prior) = match refreshed {
        Ok(result) => result,
        Err(error) => return faulted(error),
    };
    let Some(resumed) = engine.in_flight.as_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    resumed.object_group_selections = prior;
    resumed.refresh_hash();
    let outcome = super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::RefreshRequest(plan)),
    );
    if outcome.refused() {
        engine.in_flight = Some(cursor);
    }
    outcome
}
