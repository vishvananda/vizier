//! Prepare all sacrifice domains once, then collect one APNAP choice batch.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::simultaneous_sacrifice::SacrificeScope;
use vizier_core::{ObjectId, PlayerId};

use super::{Step, context::Context};
use crate::game::command::BoundaryPlan;
use crate::game::in_flight::{
    InFlightAction, InFlightStage, ObjectGroupChoiceSpec, ObjectGroupSelection,
};
use crate::game::query::RulesQuery;
use crate::game::{EngineFault, MagicEngine, ObjectGroupChoiceKind};
use crate::state::{
    CauseRef, EvaluationRequest, LastKnownId, ObjectReference, ObjectRole, ProgramEvaluation,
    SacrificeAnswer, SacrificeDomains, SacrificePreparation, SimultaneousSacrificeInstruction,
    TargetRef, ZoneKind,
};

/// Map an APNAP-ordered answer to its player and role, with no phantom roles.
/// Only one- and two-domain procedures are meaningful; all callers currently
/// use two until the single-domain wire and admission owners are ready.
fn slot_address(position: usize, players: usize, roles: usize) -> Option<(usize, usize)> {
    if !(1..=2).contains(&roles) || position >= players.checked_mul(roles)? {
        return None;
    }
    Some((position / roles, position % roles))
}

pub(in crate::game) fn pending(engine: &MagicEngine) -> bool {
    engine.in_flight.as_ref().and_then(request).is_some()
}

fn request(cursor: &InFlightAction) -> Option<&SimultaneousSacrificeInstruction> {
    let EvaluationRequest::SimultaneousSacrifice(request) =
        cursor.evaluation.as_ref()?.requests.front()?
    else {
        return None;
    };
    Some(request)
}

pub(in crate::game) fn supports(engine: &MagicEngine, object: ObjectId) -> bool {
    Context::load(engine.rules_query(), object)
        .ok()
        .and_then(|context| engine.pack.catalog().program(context.program()))
        .and_then(vizier_content_magic::simultaneous_sacrifice::decode)
        .is_some()
}

fn prepare(
    view: &MagicEngine,
    request: &SimultaneousSacrificeInstruction,
) -> Result<SacrificePreparation, EngineFault> {
    let query = view.rules_query();
    let players = match request.pair.scope {
        SacrificeScope::TargetPlayer => query
            .player_is_playing(request.player)
            .then_some(request.player)
            .into_iter()
            .collect::<Vec<_>>(),
        SacrificeScope::Opponents => query
            .players_in_apnap_order_iter()
            .filter(|player| query.players_are_opponents(request.player, *player))
            .collect(),
    };
    if players.len() > usize::from(request.maximum) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut participants = players
        .iter()
        .map(|&player| SacrificeDomains {
            player,
            candidates: [Vec::new(), Vec::new()],
        })
        .collect::<Vec<_>>();
    let positions = players
        .iter()
        .copied()
        .enumerate()
        .map(|(index, player)| (player, index))
        .collect::<BTreeMap<_, _>>();
    for (index, object) in query
        .rules_objects_in(query.location(ZoneKind::Battlefield, None))
        .enumerate()
    {
        if index >= usize::from(request.maximum) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let Some(position) = query
            .controller(object)
            .and_then(|player| positions.get(&player))
        else {
            continue;
        };
        let current = query
            .current_characteristics_shared(object)
            .map_err(|_| EngineFault::Characteristics)?;
        let has_type = |kind| {
            query
                .pack
                .permanent_type_id(kind)
                .is_some_and(|id| current.type_line.card_types.contains(&id))
        };
        for (domain, candidates) in request
            .pair
            .domains
            .iter()
            .zip(&mut participants[*position].candidates)
        {
            if domain.matches(has_type) {
                candidates.push(object);
            }
        }
    }
    for participant in &mut participants {
        for domain in &mut participant.candidates {
            domain.sort_unstable();
        }
    }
    Ok(SacrificePreparation {
        players: participants,
        completed: Vec::new(),
    })
}

fn candidates<'a>(
    query: RulesQuery<'_>,
    prepared: &'a SacrificePreparation,
    roles: usize,
) -> Option<(PlayerId, &'a [ObjectId], Option<ObjectId>)> {
    let position = prepared.completed.len();
    let (participant_index, role) = slot_address(position, prepared.players.len(), roles)?;
    let participant = prepared.players.get(participant_index)?;
    let [first, second] = &participant.candidates;
    if role == 0 {
        // When a distinct two-object assignment is possible, do not allow
        // the first choice to consume the only object for the second role.
        let exclude = match second.as_slice() {
            [only] if roles == 2 && first.len() > 1 => Some(*only),
            _ => None,
        };
        Some((participant.player, first, exclude))
    } else {
        let exclude = prepared
            .completed
            .last()
            .and_then(|answer| answer.selected.as_ref())
            .and_then(|reference| query.reference_object(reference))
            .map(|object| object.id);
        Some((participant.player, second, exclude))
    }
}

fn choose(prepared: &mut SacrificePreparation, selected: Option<ObjectId>) {
    prepared.completed.push(SacrificeAnswer {
        selected: selected.map(ObjectReference::Live),
        ..Default::default()
    });
}

fn choice(
    query: RulesQuery<'_>,
    prepared: &SacrificePreparation,
    roles: usize,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let (player, candidates, exclude) = candidates(query, prepared, roles)?;
    let candidates = candidates
        .iter()
        .copied()
        .filter(|object| Some(*object) != exclude)
        .collect::<Vec<_>>();
    (candidates.len() > 1).then_some((
        player,
        ObjectGroupChoiceSpec {
            source: None,
            kind: ObjectGroupChoiceKind::SacrificePermanents,
            minimum: 1,
            maximum: 1,
            ordered: false,
            candidates,
        },
    ))
}

fn advance(
    query: RulesQuery<'_>,
    prepared: &mut SacrificePreparation,
    roles: usize,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    while let Some((_, objects, exclude)) = candidates(query, prepared, roles) {
        let mut available = objects
            .iter()
            .copied()
            .filter(|object| Some(*object) != exclude);
        let first = available.next();
        if available.next().is_some() {
            return choice(query, prepared, roles);
        }
        choose(prepared, first);
    }
    None
}

fn prepared_mut(
    evaluation: &mut ProgramEvaluation,
) -> Result<&mut SacrificePreparation, EngineFault> {
    let Some(EvaluationRequest::SimultaneousSacrifice(request)) = evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    request
        .preparation
        .as_mut()
        .ok_or(EngineFault::InvalidInFlightCursor)
}

pub(super) fn validate_instruction(
    request: &SimultaneousSacrificeInstruction,
) -> Result<(), EngineFault> {
    let maximum = usize::from(request.maximum);
    let roles = request
        .pair
        .role_count()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if maximum == 0
        || request.maximum > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || request.preparation.as_ref().is_some_and(|prepared| {
            prepared.players.len() > maximum
                || (roles == 1
                    && prepared
                        .players
                        .iter()
                        .any(|player| !player.candidates[1].is_empty()))
                || prepared.completed.len() > prepared.players.len() * roles
                || evidence_count(prepared.completed.iter()) > maximum * roles
        })
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

fn evidence_count<'a>(answers: impl Iterator<Item = &'a SacrificeAnswer>) -> usize {
    answers
        .map(|answer| answer.newly_eligible.len())
        .fold(0usize, usize::saturating_add)
}

pub(super) fn group(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<ObjectGroupChoiceSpec, EngineFault> {
    let current = request(cursor).ok_or(EngineFault::InvalidInFlightCursor)?;
    let prepared = current
        .preparation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let roles = current
        .pair
        .role_count()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let (player, group) =
        choice(engine.rules_query(), prepared, roles).ok_or(EngineFault::InvalidInFlightChoices)?;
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
    if cursor.decision_player != player
        || *source != group.source
        || *kind != group.kind
        || *minimum != group.minimum
        || *maximum != group.maximum
        || *ordered != group.ordered
        || !crate::game::object_choice::same_candidate_set(candidates, &group.candidates)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(group)
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: &SimultaneousSacrificeInstruction,
) -> Result<(), EngineFault> {
    validate_instruction(request)?;
    group(engine, cursor)?;
    let rebuilt = if let Some(completed) = retained_slots(cursor) {
        rebuild_completed(
            engine,
            cursor.subject.object(),
            cursor.decision_player,
            &completed,
        )?
    } else {
        rebuild(
            engine,
            cursor.subject.object(),
            cursor.decision_player,
            &cursor.object_group_selections,
        )?
        .0
    };
    if cursor.evaluation.as_ref() != Some(&rebuilt) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    mut request: SimultaneousSacrificeInstruction,
) -> Result<Step, EngineFault> {
    validate_instruction(&request)?;
    let mut prepared = match request.preparation.take() {
        Some(prepared) => prepared,
        None => prepare(view, &request)?,
    };
    let mut plan = super::resolution_prefix(view, object);
    let query = view.rules_query();
    let roles = request
        .pair
        .role_count()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let decision = if let Some((player, group)) = advance(query, &mut prepared, roles) {
        request.preparation = Some(prepared);
        evaluation.requests[0] = EvaluationRequest::SimultaneousSacrifice(request);
        Some((
            player,
            InFlightStage::ObjectGroupChoice {
                source: group.source,
                kind: group.kind,
                minimum: group.minimum,
                maximum: group.maximum,
                ordered: group.ordered,
                candidates: group.candidates,
            },
        ))
    } else {
        let mut requests = Vec::with_capacity(prepared.completed.len());
        for (position, selected) in prepared.completed.into_iter().enumerate() {
            let Some(object) = selected
                .selected
                .as_ref()
                .and_then(|reference| query.reference_object(reference))
                .map(|known| known.id)
            else {
                continue;
            };
            let (participant, _) = slot_address(position, prepared.players.len(), roles)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            if query.controller(object) != Some(prepared.players[participant].player) {
                continue;
            }
            if let Some(request) =
                crate::game::sacrifice::request(query, &TargetRef::Object(object))?
            {
                requests.push(request);
            }
        }
        if !requests.is_empty() {
            plan.zone_change_batches.push(requests);
        }
        evaluation.requests.pop_front();
        None
    };
    let (state, initial, events) = super::stage_prepared(view, object, cause, plan)?;
    if decision.is_none() && crate::game::crafted_attack_selection::owns(view, evaluation) {
        crate::game::crafted_attack_selection::observe_sacrifices(evaluation, object, &events)?;
    }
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
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    objects: &[ObjectId],
) -> Result<BoundaryPlan, EngineFault> {
    let [selected] = objects else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    choose(prepared_mut(evaluation)?, Some(*selected));
    Ok(super::resolution_prefix(engine, object))
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    prior: &[ObjectGroupSelection],
) -> Result<(ProgramEvaluation, Vec<PlayerId>), EngineFault> {
    let mut evaluation = initial(engine, object)?;
    let Some(EvaluationRequest::SimultaneousSacrifice(request)) = evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let mut prepared = prepare(engine, request)?;
    let roles = request
        .pair
        .role_count()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if prior.len() > prepared.players.len() * roles {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut players = Vec::with_capacity(prior.len());
    for answer in prior {
        let (player, group) = advance(engine.rules_query(), &mut prepared, roles)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let [selected] = answer.objects.as_slice() else {
            return Err(EngineFault::InvalidInFlightChoices);
        };
        if !group.same_selection_domain(&answer.choice) || !group.candidates.contains(selected) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        players.push(player);
        choose(&mut prepared, Some(*selected));
    }
    if advance(engine.rules_query(), &mut prepared, roles).map(|(player, _)| player)
        != Some(chooser)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    request.preparation = Some(prepared);
    Ok((evaluation, players))
}

pub(super) fn initial(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    if !supports(engine, object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let chunk = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
    if chunk.complete || chunk.fizzled {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    evaluation.requests = super::request::evaluated_requests(&chunk.effects, context.controller())
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    Ok(evaluation)
}

pub(in crate::game) type CompletedSlot = (PlayerId, u8, SacrificeAnswer);

fn slots(
    prepared: &SacrificePreparation,
    roles: usize,
) -> impl Iterator<Item = CompletedSlot> + '_ {
    prepared
        .completed
        .iter()
        .enumerate()
        .map(move |(position, selected)| {
            let (participant, role) = slot_address(position, prepared.players.len(), roles)
                .expect("bounded completed sacrifice slot");
            let player = prepared.players[participant].player;
            (
                player,
                u8::try_from(role).expect("two sacrifice roles"),
                selected.clone(),
            )
        })
}

fn has_retained(prepared: &SacrificePreparation) -> bool {
    prepared.completed.iter().any(|answer| {
        matches!(answer.selected, Some(ObjectReference::LastKnown(_)))
            || !answer.newly_eligible.is_empty()
    })
}

pub(in crate::game) fn retained_slots(cursor: &InFlightAction) -> Option<Vec<CompletedSlot>> {
    let current = request(cursor)?;
    let prepared = current.preparation.as_ref()?;
    let roles = current.pair.role_count()?;
    has_retained(prepared).then(|| slots(prepared, roles).collect())
}

pub(in crate::game) fn rebuild_completed(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    completed: &[CompletedSlot],
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = initial(engine, object)?;
    let Some(EvaluationRequest::SimultaneousSacrifice(request)) = evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let mut prepared = prepare(engine, request)?;
    let roles = request
        .pair
        .role_count()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if completed.len() > prepared.players.len() * roles
        || evidence_count(completed.iter().map(|(_, _, answer)| answer))
            > usize::from(request.maximum) * roles
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut selected_objects = BTreeSet::new();
    let query = engine.rules_query();
    for (position, (player, role, answer)) in completed.iter().enumerate() {
        let (expected, candidates, exclude) =
            candidates(query, &prepared, roles).ok_or(EngineFault::InvalidInFlightChoices)?;
        let (_, expected_role) = slot_address(position, prepared.players.len(), roles)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        if *player != expected || usize::from(*role) != expected_role {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut available = candidates
            .iter()
            .copied()
            .filter(|candidate| Some(*candidate) != exclude);
        let domain = request.pair.domains[usize::from(*role)];
        if answer.selected.is_some() && !answer.newly_eligible.is_empty() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        match &answer.selected {
            Some(ObjectReference::Live(object)) => {
                if Some(*object) == exclude
                    || !candidates.contains(object)
                    || !selected_objects.insert((*player, *object))
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
            Some(ObjectReference::LastKnown(snapshot)) => {
                let incarnation = historical_choice(engine, *snapshot, *player, domain)?;
                if !selected_objects.insert((*player, incarnation)) {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
            None => {
                let witnesses =
                    ineligible_incarnations(query, *player, domain, &answer.newly_eligible)?;
                if available.any(|candidate| !witnesses.contains(&candidate))
                    || witnesses.iter().any(|witness| {
                        Some(*witness) == exclude || candidates.binary_search(witness).is_err()
                    })
                {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
        }
        prepared.completed.push(answer.clone());
    }
    if !has_retained(&prepared)
        || choice(query, &prepared, roles).map(|(player, _)| player) != Some(chooser)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    request.preparation = Some(prepared);
    Ok(evaluation)
}

fn public_snapshot(
    query: RulesQuery<'_>,
    snapshot: LastKnownId,
) -> Result<&crate::state::LastKnownState, EngineFault> {
    let known = query
        .last_known(snapshot)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    if known.visibility != crate::state::VisibilityScope::Public
        || known.object.location != query.location(ZoneKind::Battlefield, None)
        || !matches!(&known.object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(known)
}

fn matched_role(
    query: RulesQuery<'_>,
    known: &crate::state::LastKnownState,
    chooser: PlayerId,
    domain: vizier_content_magic::simultaneous_sacrifice::SacrificeDomain,
) -> bool {
    known.characteristics.controller == Some(chooser)
        && domain.matches(|kind| {
            query
                .pack
                .permanent_type_id(kind)
                .is_some_and(|id| known.characteristics.type_line.card_types.contains(&id))
        })
}

fn historical_choice(
    engine: &MagicEngine,
    snapshot: LastKnownId,
    chooser: PlayerId,
    domain: vizier_content_magic::simultaneous_sacrifice::SacrificeDomain,
) -> Result<ObjectId, EngineFault> {
    let query = engine.rules_query();
    let known = public_snapshot(query, snapshot)?;
    ((query.object(known.object.id).is_some() || !query.player_is_playing(known.effective_owner))
        && matched_role(query, known, chooser, domain))
    .then_some(known.object.id)
    .ok_or(EngineFault::InvalidInFlightChoices)
}

fn ineligible_incarnations(
    query: RulesQuery<'_>,
    chooser: PlayerId,
    domain: vizier_content_magic::simultaneous_sacrifice::SacrificeDomain,
    snapshots: &[LastKnownId],
) -> Result<BTreeSet<ObjectId>, EngineFault> {
    let mut objects = BTreeSet::new();
    for snapshot in snapshots {
        let known = public_snapshot(query, *snapshot)?;
        if matched_role(query, known, chooser, domain) || !objects.insert(known.object.id) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    }
    Ok(objects)
}

pub(super) fn prepare_after_departure(
    view: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Result<(SacrificePreparation, BTreeSet<ObjectId>), EngineFault> {
    let Some(EvaluationRequest::SimultaneousSacrifice(request)) = evaluation.requests.front()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let previous = request
        .preparation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let query = view.rules_query();
    let mut updated = prepare(view, request)?;
    let roles = request
        .pair
        .role_count()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut remembered = surviving_slots(query, previous, roles);
    let mut captures = BTreeSet::new();
    while let Some((player, objects, excluded)) = candidates(query, &updated, roles) {
        let role = role(&updated, roles);
        let Some(answer) = remembered.remove(&(player, role)) else {
            break;
        };
        match answer.selected {
            Some(ObjectReference::Live(id)) if query.object(id).is_some() => {
                if Some(id) == excluded || objects.binary_search(&id).is_err() {
                    captures.insert(id);
                }
            }
            Some(ObjectReference::Live(_) | ObjectReference::LastKnown(_)) => {}
            None => {
                let known = ineligible_incarnations(
                    query,
                    player,
                    request.pair.domains[usize::from(role)],
                    &answer.newly_eligible,
                )?;
                captures.extend(
                    objects
                        .iter()
                        .copied()
                        .filter(|object| Some(*object) != excluded && !known.contains(object)),
                );
            }
        }
        updated.completed.push(answer);
    }
    if !remembered.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    updated.completed.clear();
    Ok((updated, captures))
}

fn surviving_slots(
    query: RulesQuery<'_>,
    previous: &SacrificePreparation,
    roles: usize,
) -> BTreeMap<(PlayerId, u8), SacrificeAnswer> {
    slots(previous, roles)
        .filter(|(player, _, _)| query.player_is_playing(*player))
        .map(|(player, role, selected)| ((player, role), selected))
        .collect()
}

fn role(prepared: &SacrificePreparation, roles: usize) -> u8 {
    let (_, role) = slot_address(prepared.completed.len(), prepared.players.len(), roles)
        .expect("pending sacrifice role");
    u8::try_from(role).expect("two sacrifice roles")
}

/// Normalize the completed prefix without re-opening any surviving player's choice.
pub(super) fn refresh_after_departure(
    view: &MagicEngine,
    mut evaluation: ProgramEvaluation,
    mut updated: SacrificePreparation,
    captures: &BTreeMap<ObjectId, crate::state::LastKnownId>,
) -> Result<(ProgramEvaluation, Vec<ObjectGroupSelection>), EngineFault> {
    let Some(EvaluationRequest::SimultaneousSacrifice(request)) = evaluation.requests.front_mut()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let previous = request
        .preparation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let query = view.rules_query();
    let roles = request
        .pair
        .role_count()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut remembered = surviving_slots(query, previous, roles);
    let mut prior = Vec::new();
    while let Some((player, objects, excluded)) = candidates(query, &updated, roles) {
        let role = role(&updated, roles);
        let Some(mut answer) = remembered.remove(&(player, role)) else {
            break;
        };
        if let Some(reference) = &mut answer.selected {
            if let ObjectReference::Live(object) = reference
                && let Some(snapshot) = captures.get(object)
            {
                *reference = ObjectReference::LastKnown(*snapshot);
            }
            query
                .resume_information_reference(reference)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
        } else {
            let previous = answer
                .newly_eligible
                .iter()
                .map(|snapshot| Ok((public_snapshot(query, *snapshot)?.object.id, *snapshot)))
                .collect::<Result<BTreeMap<_, _>, EngineFault>>()?;
            answer.newly_eligible = objects
                .iter()
                .copied()
                .filter(|object| Some(*object) != excluded)
                .map(|object| {
                    previous
                        .get(&object)
                        .or_else(|| captures.get(&object))
                        .copied()
                        .ok_or(EngineFault::InvalidInFlightChoices)
                })
                .collect::<Result<_, _>>()?;
        }
        if let Some(ObjectReference::Live(object)) = answer.selected
            && let Some((_, group)) = choice(query, &updated, roles)
        {
            if !group.candidates.contains(&object) {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            prior.push(ObjectGroupSelection {
                choice: group,
                objects: vec![object],
            });
        }
        updated.completed.push(answer);
    }
    if !remembered.is_empty() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if has_retained(&updated) {
        prior.clear();
    }
    request.preparation = Some(updated);
    Ok((evaluation, prior))
}

#[cfg(test)]
mod slot_address_tests {
    use super::slot_address;

    #[test]
    fn one_or_two_roles_follow_player_order_without_phantom_choices() {
        assert_eq!(
            (0..3)
                .map(|slot| slot_address(slot, 3, 1))
                .collect::<Vec<_>>(),
            [Some((0, 0)), Some((1, 0)), Some((2, 0))]
        );
        assert_eq!(
            (0..6)
                .map(|slot| slot_address(slot, 3, 2))
                .collect::<Vec<_>>(),
            [
                Some((0, 0)),
                Some((0, 1)),
                Some((1, 0)),
                Some((1, 1)),
                Some((2, 0)),
                Some((2, 1))
            ]
        );
        assert_eq!(slot_address(3, 3, 1), None);
        assert_eq!(slot_address(6, 3, 2), None);
        assert_eq!(slot_address(0, 0, 1), None);
        assert_eq!(slot_address(0, 3, 0), None);
        assert_eq!(slot_address(0, 3, 3), None);
        assert_eq!(slot_address(0, usize::MAX, 2), None);
    }
    #[test]
    fn nonland_domain_uses_opponent_controller_and_excludes_lands() {
        use crate::state::{SacrificePreparation, ZoneKind};
        use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
        use vizier_content_magic::simultaneous_sacrifice::{
            SacrificeDomain, SacrificePair, SacrificeScope,
        };
        use vizier_core::{MatchId, PlayerId};
        let pack = CardPack::from_artifact(include_bytes!(
            "../../../../fixtures/cardpacks/vertical-slice.vzc"
        ))
        .unwrap();
        let a = PlayerId(1);
        let b = PlayerId(2);
        let bear = pack
            .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
            .unwrap();
        let warden = pack
            .id_for_oracle("f3fad295-1af2-4ecc-8546-b121ad6be27b")
            .unwrap();
        let forest = pack
            .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
            .unwrap();
        let cards = [(bear, a), (bear, b), (warden, b), (forest, b)]
            .into_iter()
            .map(|(definition, owner)| PuzzleCard {
                definition,
                owner,
                zone: ZoneKind::Battlefield,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let engine = MagicEngine::new_puzzle(
            MatchId([92; 16]),
            [92; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let request = crate::state::SimultaneousSacrificeInstruction {
            player: a,
            pair: SacrificePair {
                scope: SacrificeScope::Opponents,
                domains: [SacrificeDomain::Nonland, SacrificeDomain::Absent],
            },
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            preparation: None,
        };
        let SacrificePreparation { players, completed } =
            super::prepare(&engine, &request).unwrap();
        assert!(completed.is_empty());
        assert_eq!(players.len(), 1);
        assert_eq!(players[0].player, b);
        assert_eq!(players[0].candidates[0].len(), 2);
        assert!(players[0].candidates[1].is_empty());
        for candidate in &players[0].candidates[0] {
            let query = engine.rules_query();
            assert_eq!(query.controller(*candidate), Some(b));
            let current = query.current_characteristics_shared(*candidate).unwrap();
            assert!(
                !current.type_line.card_types.contains(
                    &query
                        .pack
                        .permanent_type_id(vizier_content_magic::PermanentType::Land)
                        .unwrap()
                )
            );
        }
    }
}
