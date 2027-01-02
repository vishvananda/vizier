//! A finite object choice; the resolving program owns the performed effects.
use super::Step;
use crate::game::command::BoundaryPlan;
use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::game::in_flight::{InFlightAction, InFlightStage, ObjectGroupChoiceSpec};
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, EvaluationRequest, EvaluationValue, MagicEventKind, ObjectReference,
    ObjectSelectionInstruction, ProgramEvaluation,
};
use vizier_core::ObjectId;
use vizier_engine::mode_selection::SelectionPolicy;

#[path = "resolution_evaluation_object_selection_chance.rs"]
mod chance;
#[path = "resolution_evaluation_object_selection_descriptions.rs"]
pub(in crate::game) mod descriptions;
#[path = "resolution_evaluation_object_selection_request.rs"]
mod request;
#[path = "resolution_evaluation_object_selection_set_test.rs"]
pub(in crate::game) mod set_test;
pub(in crate::game) use request::current;

pub(super) fn evaluated_request(effects: &[ProgramEffect]) -> Option<EvaluationRequest> {
    let [
        ProgramEffect::CoreAction(CoreActionEffect::ObjectSelection {
            player,
            objects,
            count,
            library_owner,
            policy,
            by_chance,
            test,
            search,
        }),
    ] = effects
    else {
        return None;
    };
    let mut candidates = objects
        .iter()
        .map(|object| match object {
            ObjectReference::Live(id) => Some(*id),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    if library_owner.is_some() {
        candidates.sort_unstable();
    }
    Some(EvaluationRequest::ObjectSelection(
        ObjectSelectionInstruction {
            player: *player,
            candidates,
            library_owner: *library_owner,
            policy: *policy,
            by_chance: *by_chance,
            test: test.clone(),
            search: *search,
            count: u16::try_from((*count).min(i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)))
                .ok()?,
        },
    ))
}
pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .is_some_and(|e| {
            matches!(
                e.requests.front(),
                Some(EvaluationRequest::ObjectSelection(request)) if !request.by_chance
            )
        })
}
pub(super) fn validate_instruction(
    engine: &MagicEngine,
    request: &ObjectSelectionInstruction,
) -> Result<(), EngineFault> {
    if (request.by_chance
        && (request.library_owner.is_some()
            || !request.policy.require_count
            || request.policy.ordered))
        || (request.library_owner.is_none() && request.policy.ordered)
        || !set_test::valid(request)
        || !engine.active_game().players.contains_key(&request.player)
        || request.count > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || request.candidates.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if let Some(owner) = request.library_owner {
        let library = engine.location(crate::state::ZoneKind::Library, Some(owner));
        // A search can also offer the graveyard, which all can see, and the
        // hand of that player, which the searcher sees while the search runs
        // (rules 400.2 and 701.23). `validate_sight` limits who can order
        // another player's cards.
        let graveyard = engine.location(crate::state::ZoneKind::Graveyard, Some(owner));
        let hand = engine.location(crate::state::ZoneKind::Hand, Some(owner));
        // The cards of a planar deck that the program revealed (rule 901.3).
        let deck = engine
            .rules_query()
            .optional_location(crate::state::ZoneKind::Command, Some(owner));
        if !engine.active_game().players.contains_key(&owner)
            || request.candidates.windows(2).any(|pair| pair[0] >= pair[1])
            || request.candidates.iter().any(|id| {
                engine.state.objects().get(*id).is_none_or(|card| {
                    card.location != library
                        && card.location != graveyard
                        && card.location != hand
                        && Some(card.location) != deck
                })
            })
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    } else if request.candidates.iter().enumerate().any(|(i, id)| {
        request.candidates[..i].contains(id) || engine.state.objects().get(*id).is_none()
    }) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}
/// The order of another player's library cards is a choice only of a player
/// whom this program showed those cards (rule 608.2c).
pub(super) fn validate_sight(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: &ObjectSelectionInstruction,
) -> Result<(), EngineFault> {
    let orders_other = request.policy.ordered
        && request
            .library_owner
            .is_some_and(|owner| owner != request.player);
    if orders_other
        && !engine
            .pack
            .catalog()
            .program(evaluation.program)
            .is_some_and(vizier_rules::library_sight::ordered_selections_are_seen)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}
pub(in crate::game) use super::attached_choice_prefix::optional_attachment;

pub(in crate::game) fn choice(
    engine: &MagicEngine,
    object: ObjectId,
    request: &ObjectSelectionInstruction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    validate_instruction(engine, request)?;
    let host = (request.library_owner.is_none())
        .then(|| super::optional_equipment::host(engine, object))
        .flatten();
    let mut candidates = request.candidates.clone();
    if request.search {
        let query = engine.rules_query();
        crate::game::library_search_act::restrict(query, request.player, &mut candidates);
    }
    if let Some(host) = host {
        let query = engine.rules_query();
        candidates.retain(|equipment| query.can_attach_equipment(*equipment, host));
    }
    let sacrifice = request.library_owner.is_none() && is_sacrifice_choice(engine, object, request);
    // A permanent that can't be sacrificed now is no choice (rule 101.2).
    if sacrifice {
        let query = engine.rules_query();
        candidates.retain(|object| super::super::forbidden_change::can_sacrifice(query, *object));
    }
    let count = u32::from(request.count)
        .min(u32::try_from(candidates.len()).map_err(|_| EngineFault::InvalidInFlightChoices)?);
    let count = set_test::most(engine.rules_query(), request, &candidates, count);
    let optional = !request.policy.require_count
        || (request.library_owner.is_none()
            && (host.is_some() || optional_attachment(engine, object)));
    let maximum = if (optional || request.library_owner.is_some())
        && !engine.rules_query().player_is_playing(request.player)
    {
        0
    } else {
        count
    };
    let (source, kind) = if sacrifice {
        candidates.sort_unstable();
        (None, ObjectGroupChoiceKind::SacrificePermanents)
    } else if optional
        && request.count == 1
        && request.library_owner.is_none()
        && !request.policy.ordered
        && engine
            .stack_ability(object)
            .and_then(|ability| engine.pack.catalog().program(ability.program))
            .is_some_and(|program| {
                program
                    .captures
                    .contains(&vizier_content_magic::public_object_selection::RECIPIENT_PLAYER)
            })
    {
        (Some(object), ObjectGroupChoiceKind::PlayerOrPlaneswalker)
    } else {
        (Some(object), ObjectGroupChoiceKind::LibrarySelection)
    };
    if let Some(owner) = request.library_owner {
        hide_library_order(engine, request.player, owner, &mut candidates);
    }
    Ok(ObjectGroupChoiceSpec {
        source,
        kind,
        minimum: if optional {
            0
        } else {
            set_test::least(request, maximum)
        },
        maximum,
        ordered: request.policy.ordered,
        candidates,
    })
}

/// The request lists library cards by identity, which follows the order in
/// which they came there. A chooser who does not know the position of each
/// offered card gets the order of a search, by definition (rule 401.2). One
/// who knows them keeps the listing. Work: one knowledge read for each card
/// and one sort of the bounded candidates.
pub(in crate::game) fn hide_library_order(
    engine: &MagicEngine,
    chooser: vizier_core::PlayerId,
    owner: vizier_core::PlayerId,
    candidates: &mut [ObjectId],
) {
    let library = engine.location(crate::state::ZoneKind::Library, Some(owner));
    let unplaced = candidates.iter().any(|card| {
        engine
            .state
            .objects()
            .get(*card)
            .is_some_and(|state| state.location == library)
            && !engine
                .rules_query()
                .object_knowledge(chooser, *card)
                .contains(crate::state::KnowledgeMask::POSITION)
    });
    if unplaced {
        crate::game::library_search::sort_inspected_candidates(engine.rules_query(), candidates);
    }
}

/// The answers that the legal-action generator offers for a pending selection
/// with a condition on the whole answer. `None` leaves the plain subsets.
pub(in crate::game) fn tested_answers<K: Ord>(
    engine: &MagicEngine,
    key: impl Fn(&ObjectId) -> K,
) -> Option<Vec<Vec<ObjectId>>> {
    let cursor = engine.in_flight.as_ref()?;
    let request = current(cursor.evaluation.as_ref()?.requests.front()).ok()?;
    let test = request.test.as_ref()?;
    let mut selection = choice(engine, cursor.subject.object_opt()?, request).ok()?;
    // The sampler breaks ties between equal powers and offers only a bounded
    // set of answers. Use the recipient's bindings before it picks any prefix.
    let by_handle = !selection.ordered
        && matches!(
            test,
            crate::state::SelectionTest::EmptyOrTotalAtLeast { .. }
        );
    if by_handle {
        selection.candidates.sort_by_key(&key);
    }
    let mut answers = set_test::answers(
        engine.rules_query(),
        test,
        request.policy.require_count,
        &selection.candidates,
        (
            usize::try_from(selection.minimum).ok()?,
            usize::try_from(selection.maximum).ok()?,
        ),
    );
    if by_handle {
        // The sampler uses object identities to deduplicate sets. Those
        // identities and their ordering belong to a single engine instance.
        for answer in &mut answers {
            answer.sort_by_key(&key);
        }
        answers.sort_by(|a, b| a.iter().map(&key).cmp(b.iter().map(&key)));
    }
    Some(answers)
}

pub(in crate::game) fn current_library_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(vizier_core::PlayerId, Vec<ObjectId>)> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject.object_opt() != Some(object) {
        return None;
    }
    let request = current(cursor.evaluation.as_ref()?.requests.front()).ok()?;
    let selection = choice(engine, object, request).ok()?;
    // The cards of a planar deck that a choice offers are revealed to every
    // player: they are no library cards of the view.
    if request.library_owner.is_some_and(|owner| {
        let deck = engine
            .rules_query()
            .optional_location(crate::state::ZoneKind::Command, Some(owner));
        selection
            .candidates
            .iter()
            .all(|card| engine.state.objects().get(*card).map(|card| card.location) == deck)
    }) {
        return None;
    }
    let owner = match request.library_owner {
        Some(owner) => owner,
        None => found_set_owner(engine, request.player, &selection.candidates)?,
    };
    (request.player == cursor.decision_player
        && super::object_group::matches_stage(&cursor.stage, &selection))
    .then_some((owner, selection.candidates))
}

/// A choice among the cards that a player found in their own library and that
/// still wait there is a choice in that library. The player knows them, so the
/// view shows them.
fn found_set_owner(
    engine: &MagicEngine,
    player: vizier_core::PlayerId,
    candidates: &[ObjectId],
) -> Option<vizier_core::PlayerId> {
    let library = engine.location(crate::state::ZoneKind::Library, Some(player));
    let record = super::resolution_progress(engine)?;
    let found: std::collections::BTreeSet<ObjectId> = record
        .selections
        .iter()
        .flatten()
        .filter_map(|reference| match reference {
            ObjectReference::Live(card) => Some(*card),
            ObjectReference::LastKnown(_) => None,
        })
        .collect();
    let found_and_there = candidates.iter().all(|card| {
        found.contains(card)
            && engine
                .rules_query()
                .object(*card)
                .is_some_and(|state| state.location.region == library.region)
    });
    // A card that was revealed to the player is in the view already.
    let shown_to_the_player = candidates.iter().all(|card| {
        engine
            .rules_query()
            .object_knowledge(player, *card)
            .contains(crate::state::KnowledgeMask::DEFINITION)
    });
    (found_and_there && !shown_to_the_player).then_some(player)
}

/// The cards that the chooser looked at for the current choice. A card that
/// does not match the description is in no candidate list, but the chooser
/// still sees it (rule 701.16a).
pub(in crate::game) fn looked_at_window(
    engine: &MagicEngine,
    viewer: vizier_core::PlayerId,
) -> Option<(vizier_core::PlayerId, Vec<ObjectId>)> {
    let cursor = engine.in_flight.as_ref()?;
    if engine.decision_authority(cursor.decision_player) != Some(viewer) {
        return None;
    }
    let (owner, candidates) = current_library_choice(engine, cursor.subject.object_opt()?)?;
    let evaluation = cursor.evaluation.as_ref()?;
    let program = engine.pack.catalog().program(evaluation.program)?;
    let library = engine.location(crate::state::ZoneKind::Library, Some(owner));
    let mut window = Vec::new();
    for operation in &program.operations {
        let vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::InspectLibraryTop,
            inputs,
            ..
        } = operation
        else {
            continue;
        };
        let value = |index: usize| {
            let register = inputs.get(index)?;
            evaluation
                .continuation
                .registers
                .values
                .get(usize::from(register.index))?
                .as_ref()
        };
        if !matches!(value(0), Some(EvaluationValue::Player(player)) if *player == cursor.decision_player)
        {
            continue;
        }
        let Some(EvaluationValue::ObjectSet(cards)) = value(2) else {
            continue;
        };
        window.extend(cards.iter().filter_map(|reference| match reference {
            ObjectReference::Live(card) => Some(*card),
            ObjectReference::LastKnown(_) => None,
        }));
    }
    // Only a choice among the looked-at cards is a choice after a look. A
    // search that found no card has no candidate and no such window.
    if window.is_empty() || !candidates.iter().all(|card| window.contains(card)) {
        return None;
    }
    window.retain(|card| {
        engine
            .state
            .objects()
            .get(*card)
            .is_some_and(|card| card.location == library)
    });
    Some((owner, window))
}

/// The library cards that the searcher chose earlier in this resolution and
/// that still wait in that library, besides the current candidates. The
/// searcher knows them, so the view still shows them. A program whose
/// selections have different choosers shows none.
pub(in crate::game) fn earlier_library_picks(
    engine: &MagicEngine,
    object: ObjectId,
) -> Vec<ObjectId> {
    let Some((owner, candidates)) = current_library_choice(engine, object) else {
        return Vec::new();
    };
    let one_chooser = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|evaluation| engine.pack.catalog().program(evaluation.program))
        .is_some_and(vizier_rules::library_sight::one_selection_chooser);
    let Some(record) = one_chooser
        .then(|| super::resolution_progress(engine))
        .flatten()
    else {
        return Vec::new();
    };
    let library = engine.location(crate::state::ZoneKind::Library, Some(owner));
    record
        .selections
        .iter()
        .flatten()
        .filter_map(|reference| match reference {
            ObjectReference::Live(card) => Some(*card),
            ObjectReference::LastKnown(_) => None,
        })
        .filter(|card| {
            !candidates.contains(card)
                && engine
                    .state
                    .objects()
                    .get(*card)
                    .is_some_and(|card| card.location == library)
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn is_sacrifice_choice(
    engine: &MagicEngine,
    object: ObjectId,
    request: &ObjectSelectionInstruction,
) -> bool {
    use vizier_content_magic::selected_sacrifice;
    engine
        .stack_ability(object)
        .and_then(|ability| engine.pack.catalog().program(ability.program))
        .is_some_and(|program| {
            selected_sacrifice::observes_batch(program)
                || (matches!(
                    request.test,
                    Some(crate::state::SelectionTest::EmptyOrTotalAtLeast { .. })
                ) && selected_sacrifice::pays_with_selection(program))
        })
}
pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &ObjectSelectionInstruction,
) -> Result<(), EngineFault> {
    if cursor
        .evaluation
        .as_ref()
        .is_some_and(|evaluation| crate::game::crafted_attack_selection::owns(engine, evaluation))
    {
        crate::game::crafted_attack_selection::validate(engine, cursor.subject.object(), request)?;
    }
    let expected = choice(engine, cursor.subject.object(), request)?;
    if cursor.decision_player != request.player
        || !super::object_group::matches_stage(&cursor.stage, &expected)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}
pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: &ObjectSelectionInstruction,
) -> Result<Step, EngineFault> {
    if request.by_chance {
        return chance::step(view, object, evaluation, cause, request);
    }
    let mut choice = choice(view, object, request)?;
    // A player who left the game before their visit of a loop chooses nothing
    // (rule 800.4a).
    if super::departure::departed_visit(view, evaluation, request.player) {
        choice.minimum = 0;
        choice.maximum = 0;
    }
    let all_required = choice.kind == ObjectGroupChoiceKind::SacrificePermanents
        && usize::try_from(choice.minimum) == Ok(choice.candidates.len());
    let sole_order = choice.maximum == 1
        && choice.candidates.len() == 1
        && super::ordered_observation::pending(view, evaluation);
    let mut searched = Vec::new();
    let decision = if choice.maximum == 0 || all_required || sole_order {
        let selected = if all_required || sole_order {
            choice.candidates.as_slice()
        } else {
            &[]
        };
        store_selection(evaluation, selected);
        searched.extend(searched_event(view, request));
        None
    } else {
        Some((
            request.player,
            InFlightStage::ObjectGroupChoice {
                source: choice.source,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: choice.ordered,
                candidates: choice.candidates,
            },
        ))
    };
    let mut plan = super::resolution_prefix(view, object);
    plan.after.extend(searched);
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
pub(super) fn apply_answer(
    engine: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let object = engine
        .in_flight
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?
        .subject
        .object();
    check_answer(engine, object, request, selected)?;
    if crate::game::crafted_attack_selection::owns(engine, evaluation) {
        return crate::game::crafted_attack_selection::answer(
            engine,
            object,
            evaluation,
            selected.first().copied(),
        );
    }
    if crate::game::milled_card_selection::owns(engine, evaluation) {
        let [chosen] = selected else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        let plan = crate::game::milled_card_selection::enter_selected(
            engine.rules_query(),
            request.player,
            &request.candidates,
            Some(*chosen),
        )?;
        evaluation.requests.pop_front();
        return Ok(plan);
    }
    let searched = searched_event(engine, request);
    store_selection(evaluation, selected);
    let mut plan = super::resolution_prefix(engine, object);
    plan.after.extend(searched);
    Ok(plan)
}

/// A player who searches their own library has searched it when the search is
/// answered, whether or not a card was found (rule 701.23).
fn searched_event(
    engine: &MagicEngine,
    request: &ObjectSelectionInstruction,
) -> Option<MagicEventKind> {
    (request.search
        && request.library_owner == Some(request.player)
        && engine.rules_query().player_is_playing(request.player))
    .then(|| crate::game::library_search_act::performed(engine.rules_query(), request.player))
    .flatten()
}

/// Whether an answer meets the condition that the selection puts on the
/// whole set (rule 608.2d). The caller checks count and candidates.
pub(super) fn answer_meets_condition(
    engine: &MagicEngine,
    request: &ObjectSelectionInstruction,
    selected: &[ObjectId],
) -> bool {
    set_test::accepts(engine.rules_query(), request, selected)
}

fn check_answer(
    engine: &MagicEngine,
    object: ObjectId,
    request: &ObjectSelectionInstruction,
    selected: &[ObjectId],
) -> Result<(), EngineFault> {
    let choice = choice(engine, object, request)?;
    let policy = SelectionPolicy {
        minimum: choice.minimum,
        maximum: choice.maximum,
        allow_repetition: false,
    };
    (policy.accepts(&choice.candidates, selected)
        && set_test::accepts(engine.rules_query(), request, selected))
    .then_some(())
    .ok_or(EngineFault::InvalidInFlightChoices)
}

/// Whether the player may answer with no object.
pub(super) fn is_optional(
    engine: &MagicEngine,
    object: ObjectId,
    request: &ObjectSelectionInstruction,
) -> bool {
    choice(engine, object, request).is_ok_and(|choice| choice.minimum == 0 && choice.maximum == 1)
}

/// Give a rebuilt selection its recorded answer.
pub(super) fn replay_answer(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    selected: &[ObjectId],
) -> Result<(), EngineFault> {
    let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    check_answer(engine, object, request, selected)?;
    store_selection(evaluation, selected);
    Ok(())
}

pub(super) fn store_selection(evaluation: &mut ProgramEvaluation, selected: &[ObjectId]) {
    evaluation.continuation.state.captures.insert(
        vizier_rules::SELECTED_OBJECTS_CAPTURE,
        EvaluationValue::ObjectSet(
            selected
                .iter()
                .copied()
                .map(ObjectReference::Live)
                .collect(),
        ),
    );
    evaluation.requests.pop_front();
}
