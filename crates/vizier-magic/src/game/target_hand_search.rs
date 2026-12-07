use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS};

use super::command::{BoundaryPlan, ResolutionAnswers, ResolutionDecision, faulted, rejected};
use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::query::RulesQuery;
use super::resolve::start_resolving;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ObjectGroupChoiceKind, PendingObjectChoiceDecision,
};
use crate::state::{
    CommittedEvent, MagicEventKind, ObjectLocation, ObjectReference, RulesSource, TargetRef,
    VariableId, ZoneKind,
};

#[cfg(test)]
#[path = "target_hand_search_tests.rs"]
mod tests;

/// The retained public quantity of cards that reached the searched library.
const LIBRARY_ARRIVALS: VariableId = VariableId(u32::MAX - 20_480);

/// The searched player owns the exchanged hand and library; the resolution's
/// controller makes the search decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Exchange {
    searched: PlayerId,
    controller: PlayerId,
}

/// No Oracle clause puts this exchange on a spell, so the only resolution that
/// owns one is an activated or triggered ability on the stack.
fn exchange(engine: RulesQuery<'_>, stack_object: ObjectId) -> Option<Exchange> {
    let ability = engine.resolution_ability(stack_object)?;
    let program = engine.pack.catalog().program(ability.program)?;
    if !super::program_action::contains(&program.operations, ActionKind::SearchRegion) {
        return None;
    }
    let definition = engine.pack.catalog().ability(ability.definition)?;
    let effects = super::triggers::conditional_stack_effects(
        engine,
        &ability,
        definition,
        true,
        None,
        &crate::state::StackChoices::default(),
    )
    .ok()?;
    Some(Exchange {
        searched: searched_player(engine, &effects)?,
        controller: ability.controller,
    })
}

/// A lone hand-to-library search identifies this exchange; the shared
/// library-search owner keeps every search that shuffles its own library.
fn searched_player(engine: RulesQuery<'_>, effects: &[ProgramEffect]) -> Option<PlayerId> {
    match effects {
        [
            ProgramEffect::CoreAction(CoreActionEffect::SearchRegion {
                library_owner,
                decision_player: _,
                source,
                destination,
                count,
            }),
        ] if *count == MAXIMUM_BOUNDED_ITEMS
            && *source == engine.location(ZoneKind::Hand, Some(*library_owner))
            && *destination == engine.location(ZoneKind::Library, Some(*library_owner)) =>
        {
            Some(*library_owner)
        }
        _ => None,
    }
}

fn hand_objects(engine: RulesQuery<'_>, player: PlayerId) -> Vec<ObjectId> {
    let mut objects = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .to_vec();
    objects.sort_unstable();
    objects
}

fn remaining(objects: &[ObjectId], chosen: &[ObjectId]) -> Option<Vec<ObjectId>> {
    let unique = chosen.iter().copied().collect::<BTreeSet<_>>();
    if unique.len() != chosen.len() || chosen.iter().any(|object| !objects.contains(object)) {
        return None;
    }
    Some(
        objects
            .iter()
            .copied()
            .filter(|object| !chosen.contains(object))
            .collect(),
    )
}

pub(super) fn handles<'a>(engine: impl Into<RulesQuery<'a>>, effects: &[ProgramEffect]) -> bool {
    searched_player(engine.into(), effects).is_some()
}

pub(super) fn current_candidates<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    current_hand_choice(engine, stack_object, chosen).map(|(_, candidates)| candidates)
}

pub(super) fn current_hand_choice<'a>(
    engine: impl Into<RulesQuery<'a>>,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let engine = engine.into();
    let player = exchange(engine, stack_object)?.searched;
    let objects = hand_objects(engine, player);
    let remaining = remaining(&objects, chosen)?;
    (!remaining.is_empty()).then_some((player, remaining))
}

pub(super) fn resolve_ability(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    ability_object: ObjectId,
    effects: &[ProgramEffect],
) -> MagicOutcome {
    let Some(player) = searched_player(engine.rules_query(), effects) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let candidates = hand_objects(engine.rules_query(), player);
    if candidates.is_empty() {
        return finish_empty(engine, meta, ability_object, player);
    }
    engine.suspend_resolution_for_object_choice(meta, ability_object, player, candidates)
}

pub(super) fn finish_hand_order(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    ability_object: ObjectId,
    selected: ObjectId,
    chosen: &[ObjectId],
    in_flight: &mut InFlightAction,
) -> MagicOutcome {
    if in_flight.address != engine.state.active_flow_address() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let Some(exchange) = exchange(engine.rules_query(), ability_object) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let player = exchange.searched;
    let objects = hand_objects(engine.rules_query(), player);
    let Some(candidates) = remaining(&objects, chosen) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !candidates.contains(&selected) {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let mut ordered = chosen.to_vec();
    ordered.push(selected);
    let Some(remaining) = remaining(&objects, &ordered) else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if !remaining.is_empty() {
        let continuation = if matches!(in_flight.subject, InFlightSubject::ResolutionAbility(_)) {
            in_flight.continue_ability_object_choice(
                ability_object,
                player,
                remaining.clone(),
                ordered,
            )
        } else {
            Err(EngineFault::InvalidInFlightCursor)
        };
        if let Err(error) = continuation {
            return faulted(error);
        }
        return MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
            id: in_flight.decision,
            player,
            authority: engine
                .decision_authority(player)
                .expect("validated target-hand-search decision player"),
            source: ability_object,
            expected_revision: in_flight.decision_revision,
            candidates: remaining,
        });
    }

    let library = engine.location(ZoneKind::Library, Some(player));
    if objects.len() > usize::from(MAXIMUM_BOUNDED_ITEMS) {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let requests = ordered
        .iter()
        .rev()
        .map(|object| {
            super::zone_move::plan(
                engine.rules_query(),
                &TargetRef::Object(*object),
                library,
                player,
            )
        })
        .collect::<Result<Vec<_>, _>>();
    let requests = match requests {
        Ok(requests) => requests.into_iter().flatten().collect::<Vec<_>>(),
        Err(error) => return faulted(error),
    };
    if requests.len() != objects.len() {
        return faulted(EngineFault::InvalidInFlightCursor);
    }
    let source = RulesSource::Object(ObjectReference::Live(ability_object));
    let mut plan = BoundaryPlan {
        before: vec![start_resolving(engine, ability_object)],
        before_zone_change_batches: vec![requests],
        ..BoundaryPlan::default()
    };
    let (state, events) =
        match engine.preview_boundary_prefix_events(meta, source.clone(), plan.clone()) {
            Ok(preview) => preview,
            Err(error) => return faulted(error),
        };
    let query = engine.query_environment().query(&state);
    let hand = query.location(ZoneKind::Hand, Some(player));
    let count = count_library_arrivals(&events, &objects, hand, library);
    if count == 0 {
        return super::triggers::finish_ability_object_choice(
            engine,
            meta,
            ability_object,
            plan.before_zone_change_batches
                .pop()
                .expect("hand movement"),
            vec![crate::state::LibraryEdit::shuffle(player)],
        );
    }
    let Some(ability) = query.resolution_ability(ability_object) else {
        return faulted(EngineFault::StackObject);
    };
    let before = ability.choices.clone();
    let mut after = before.clone();
    if after
        .variables
        .insert(LIBRARY_ARRIVALS, i64::from(count).into())
        .is_some()
    {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    plan.middle.push(MagicEventKind::StackChoicesChanged {
        object: ability_object,
        before,
        after: Box::new(after),
    });

    // The offer exposes library membership independently of its hidden order.
    let mut candidates = query.objects_in(library).to_vec();
    candidates.sort_unstable_by_key(|object| (query.card_definition(*object), *object));
    engine.commit_resolution_pause(
        meta,
        source,
        plan,
        ResolutionDecision {
            subject: in_flight.subject,
            // The searched player arranged their own hand; the resolution's
            // controller searches the resulting library.
            player: exchange.controller,
            stage: InFlightStage::ObjectGroupChoice {
                source: None,
                kind: ObjectGroupChoiceKind::LibrarySelection,
                minimum: count,
                maximum: count,
                ordered: false,
                candidates,
            },
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    )
}

fn count_library_arrivals(
    events: &[CommittedEvent],
    requested: &[ObjectId],
    hand: ObjectLocation,
    library: ObjectLocation,
) -> u32 {
    let mut pending = requested.iter().copied().collect::<BTreeSet<_>>();
    let mut count = 0;
    for transition in events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
    {
        if transition.from.location == hand
            && pending.remove(&transition.old_object)
            && transition
                .successors
                .iter()
                .any(|successor| successor.to.location == library)
        {
            count += 1;
        }
    }
    count
}

/// An empty hand still moves no cards, finds none and shuffles the library.
fn finish_empty(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    ability_object: ObjectId,
    player: PlayerId,
) -> MagicOutcome {
    super::triggers::finish_ability_object_choice(
        engine,
        meta,
        ability_object,
        Vec::new(),
        vec![crate::state::LibraryEdit::shuffle(player)],
    )
}

/// One pending library-selection stage as its owner must have published it.
pub(super) struct GroupStage<'a> {
    pub(super) decision_player: PlayerId,
    pub(super) source: Option<ObjectId>,
    pub(super) minimum: u32,
    pub(super) maximum: u32,
    pub(super) ordered: bool,
    pub(super) candidates: &'a [ObjectId],
}

pub(super) fn group_choice_matches(
    engine: &MagicEngine,
    ability_object: ObjectId,
    stage: &GroupStage<'_>,
) -> bool {
    let Some(exchange) = exchange(engine.rules_query(), ability_object) else {
        return false;
    };
    let query = engine.rules_query();
    let count = query
        .resolution_ability(ability_object)
        .and_then(|ability| ability.choices.variables.get(&LIBRARY_ARRIVALS).copied())
        .and_then(|value| u32::try_from(value.get()).ok());
    if exchange.controller != stage.decision_player
        || stage.source.is_some()
        || stage.ordered
        || stage.minimum == 0
        || stage.minimum > u32::from(MAXIMUM_BOUNDED_ITEMS)
        || stage.minimum != stage.maximum
        || count != Some(stage.minimum)
        || !query.is_resolving_object(ability_object)
    {
        return false;
    }
    let current = engine
        .objects_in(engine.location(ZoneKind::Library, Some(exchange.searched)))
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    let expected = stage.candidates.iter().copied().collect::<BTreeSet<_>>();
    current == expected
        && expected.len() == stage.candidates.len()
        && usize::try_from(stage.maximum).is_ok_and(|maximum| maximum <= stage.candidates.len())
}

/// One pending exchange search anywhere on this engine, so the command router
/// does not need to reach into the cursor to recognize this owner's decision.
pub(super) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().is_some_and(|in_flight| {
        matches!(
            in_flight.subject,
            InFlightSubject::ResolutionAbility(object) if group_choice_pending(engine, object)
        )
    })
}

pub(super) fn group_choice_pending(engine: &MagicEngine, ability_object: ObjectId) -> bool {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return false;
    };
    if cursor.subject != InFlightSubject::ResolutionAbility(ability_object) {
        return false;
    }
    valid_search_cursor(engine, ability_object, cursor)
}

pub(super) fn valid_direct_cursor(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    let InFlightSubject::ResolutionAbility(object) = cursor.subject else {
        return false;
    };
    if let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage {
        return current_hand_choice(engine, object, chosen).is_some_and(|(player, expected)| {
            player == cursor.decision_player && expected == *candidates
        });
    }
    valid_search_cursor(engine, object, cursor)
}

fn valid_search_cursor(
    engine: &MagicEngine,
    ability_object: ObjectId,
    cursor: &InFlightAction,
) -> bool {
    let InFlightStage::ObjectGroupChoice {
        source,
        kind,
        minimum,
        maximum,
        ordered,
        candidates,
    } = &cursor.stage
    else {
        return false;
    };
    *kind == ObjectGroupChoiceKind::LibrarySelection
        && group_choice_matches(
            engine,
            ability_object,
            &GroupStage {
                decision_player: cursor.decision_player,
                source: *source,
                minimum: *minimum,
                maximum: *maximum,
                ordered: *ordered,
                candidates,
            },
        )
}

/// The library currently exposed to the exchange controller, with no
/// physical candidate identity exported beyond this in-flight decision.
pub(super) fn current_group_choice(
    engine: &MagicEngine,
    ability_object: ObjectId,
) -> Option<(PlayerId, &[ObjectId])> {
    if !group_choice_pending(engine, ability_object) {
        return None;
    }
    let searched = exchange(engine.rules_query(), ability_object)?.searched;
    let InFlightStage::ObjectGroupChoice { candidates, .. } = &engine.in_flight.as_ref()?.stage
    else {
        return None;
    };
    Some((searched, candidates))
}

pub(super) fn resume_search(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::ChooseObjectGroup {
        decision_id,
        decision_revision,
        ref objects,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let key = engine.resume_key(meta, &command);
    let Some(stored) = engine.idempotency.get(&key).cloned() else {
        return rejected(CommandRejection::NoPendingCommand);
    };
    if stored.has_resume(meta, &command) {
        return stored.outcome;
    }
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.as_ref() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let Some(ability_object) = cursor.subject.object_opt() else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if !group_choice_pending(engine, ability_object)
        || !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.validate_fence_in(engine).is_err()
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let mut cursor = engine
        .in_flight
        .take()
        .expect("validated target-hand-search group choice");
    if let Err(error) = cursor.select_object_group(objects.clone()) {
        engine.in_flight = Some(cursor);
        return faulted(error);
    }
    let Some(searched) = exchange(engine.rules_query(), ability_object).map(|value| value.searched)
    else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let outcome = finish_search(engine, stored.meta, ability_object, searched, objects);
    if !outcome.accepted_boundary() && engine.in_flight.is_none() {
        engine.in_flight = Some(cursor);
    }
    if let Some(stored) = engine.idempotency.get_mut(&key) {
        stored.record_resume(meta, command);
        stored.outcome = outcome.clone();
    }
    outcome
}

fn finish_search(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    ability_object: ObjectId,
    player: PlayerId,
    objects: &[ObjectId],
) -> MagicOutcome {
    let hand = engine.location(ZoneKind::Hand, Some(player));
    let requests = objects
        .iter()
        .rev()
        .map(|object| {
            super::zone_move::plan(
                engine.rules_query(),
                &TargetRef::Object(*object),
                hand,
                player,
            )
        })
        .collect::<Result<Vec<_>, _>>();
    let requests = match requests {
        Ok(requests) => requests.into_iter().flatten().collect::<Vec<_>>(),
        Err(error) => return faulted(error),
    };
    if requests.len() != objects.len() {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    super::triggers::finish_ability_object_choice(
        engine,
        meta,
        ability_object,
        requests,
        vec![crate::state::LibraryEdit::shuffle(player)],
    )
}
