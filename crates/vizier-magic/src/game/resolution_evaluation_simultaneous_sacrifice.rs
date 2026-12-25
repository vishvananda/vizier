//! Prepare all sacrifice domains once, then collect one APNAP choice batch.
//! A player owes one slot for each of two domains, or one slot for each counted
//! permanent of a sole domain. One decision settles all the counted slots.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::simultaneous_sacrifice::{SacrificePair, SacrificeScope};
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

/// Map an APNAP-ordered answer to its player and slot, with no phantom slots.
/// Each participant has the same number of slots.
fn slot_address(position: usize, players: usize, slots: usize) -> Option<(usize, usize)> {
    if !(1..=usize::from(u8::MAX)).contains(&slots) || position >= players.checked_mul(slots)? {
        return None;
    }
    Some((position / slots, position % slots))
}

/// The slot layout of one instruction.
#[derive(Clone, Copy)]
struct Shape {
    /// The number of domains.
    roles: usize,
    /// The number of slots that each player owes.
    slots: usize,
}

impl Shape {
    fn new(pair: SacrificePair) -> Option<Self> {
        Some(Self {
            roles: pair.role_count()?,
            slots: pair.slot_count()?,
        })
    }

    /// The number of permanents that one decision names.
    fn choice_size(self) -> usize {
        if self.roles == 1 { self.slots } else { 1 }
    }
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
    // The program of a modal ability is that of its first printed mode, so
    // read the selected mode that sacrifices.
    Context::load(engine.rules_query(), object)
        .ok()
        .and_then(|context| {
            let query = engine.rules_query();
            let modes = super::modal::occurrences(query, &context);
            (1..=modes)
                .filter_map(|ordinal| {
                    super::modal::occurrence_program(query, &context, ordinal).ok()
                })
                .map(|(program, _)| program)
                .find(|program| {
                    program
                        .required_capabilities
                        .contains(&vizier_rules::Capability::CoreAction(
                            vizier_rules::ActionKind::SimultaneousSacrifice,
                        ))
                })
                .or_else(|| engine.pack.catalog().program(context.program()))
        })
        .is_some_and(|program| {
            // The node frame validates an announced player. The choice can
            // be reconstructed from a single isolated action with no prior
            // decision. Compound programs retain their own prefix proof.
            use vizier_rules::{ActionKind, Capability};
            let kind = ActionKind::SimultaneousSacrifice;
            if !program
                .required_capabilities
                .contains(&Capability::CoreAction(kind))
            {
                return false;
            }
            let contract = kind.contract();
            if program.required_capabilities.iter().all(|cap| {
                *cap == Capability::TargetValidation
                    || *cap == Capability::CoreAction(kind)
                    || contract.required_capabilities.contains(cap)
                    || vizier_rules::is_resolving_spell_exit_capability(cap)
            }) {
                let calls = vizier_rules::inspect_invocations(program);
                if calls.actions_are_isolated
                    && !calls.chooses
                    && matches!(calls.actions.as_slice(), [call] if call.kind == kind)
                {
                    return true;
                }
            }
            // A sacrifice that leads its program replays from the start,
            // whatever the program does next. A staged sequence also reaches
            // a sacrifice that follows effects.
            vizier_content_magic::simultaneous_sacrifice::decode(program).is_some()
                || vizier_content_magic::simultaneous_sacrifice::leads(program)
                || vizier_rules::choice_prefix::staged_sequence(program)
        })
}

fn prepare(
    view: &MagicEngine,
    request: &SimultaneousSacrificeInstruction,
) -> Result<SacrificePreparation, EngineFault> {
    let query = view.rules_query();
    let players = match request.pair.scope {
        SacrificeScope::Player => query
            .player_is_playing(request.player)
            .then_some(request.player)
            .into_iter()
            .collect::<Vec<_>>(),
        SacrificeScope::Opponents => query
            .players_in_apnap_order_iter()
            .filter(|player| query.players_are_opponents(request.player, *player))
            .collect(),
        SacrificeScope::Players => query.players_in_apnap_order_iter().collect(),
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
        if !crate::game::forbidden_change::can_sacrifice(query, object) {
            continue;
        }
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
    shape: Shape,
) -> Option<(PlayerId, &'a [ObjectId], Option<ObjectId>)> {
    let position = prepared.completed.len();
    let (participant_index, slot) = slot_address(position, prepared.players.len(), shape.slots)?;
    let participant = prepared.players.get(participant_index)?;
    let [first, second] = &participant.candidates;
    if shape.roles == 1 {
        // The slots of a sole domain draw from one set.
        Some((participant.player, first, None))
    } else if slot == 0 {
        // When a distinct two-object assignment is possible, do not allow
        // the first choice to consume the only object for the second role.
        let exclude = match second.as_slice() {
            [only] if first.len() > 1 => Some(*only),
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

/// The decision at the next slot, if the player has more permanents than the
/// slots that the decision fills.
fn choice(
    query: RulesQuery<'_>,
    prepared: &SacrificePreparation,
    shape: Shape,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    // One decision covers all the slots of a sole domain, so it opens only at
    // the first of them.
    if shape.roles == 1 && !prepared.completed.len().is_multiple_of(shape.slots) {
        return None;
    }
    let (player, candidates, exclude) = candidates(query, prepared, shape)?;
    let candidates = candidates
        .iter()
        .copied()
        .filter(|object| Some(*object) != exclude)
        .collect::<Vec<_>>();
    let size = shape.choice_size();
    let count = u32::try_from(size).ok()?;
    (candidates.len() > size).then_some((
        player,
        ObjectGroupChoiceSpec {
            source: None,
            kind: ObjectGroupChoiceKind::SacrificePermanents,
            minimum: count,
            maximum: count,
            ordered: false,
            candidates,
        },
    ))
}

/// Settle each forced slot, up to the next decision.
fn advance(
    query: RulesQuery<'_>,
    prepared: &mut SacrificePreparation,
    shape: Shape,
) -> Option<(PlayerId, ObjectGroupChoiceSpec)> {
    let size = shape.choice_size();
    while let Some((_, objects, exclude)) = candidates(query, prepared, shape) {
        let mut available = objects
            .iter()
            .copied()
            .filter(|object| Some(*object) != exclude);
        let forced = available.by_ref().take(size).collect::<Vec<_>>();
        if available.next().is_some() {
            return choice(query, prepared, shape);
        }
        // A player with too few permanents sacrifices all of them and leaves
        // the other slots empty (rule 609.3).
        for index in 0..size {
            choose(prepared, forced.get(index).copied());
        }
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
    let Shape { roles, slots } =
        Shape::new(request.pair).ok_or(EngineFault::InvalidInFlightCursor)?;
    if maximum == 0
        || request.maximum > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || request.preparation.as_ref().is_some_and(|prepared| {
            prepared.players.len() > maximum
                || (roles == 1
                    && prepared
                        .players
                        .iter()
                        .any(|player| !player.candidates[1].is_empty()))
                || prepared.completed.len() > prepared.players.len() * slots
                // The slots of a sole domain are settled together.
                || (roles == 1 && !prepared.completed.len().is_multiple_of(slots))
                || evidence_count(prepared.completed.iter()) > maximum * slots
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
    let shape = Shape::new(current.pair).ok_or(EngineFault::InvalidInFlightCursor)?;
    let (player, group) =
        choice(engine.rules_query(), prepared, shape).ok_or(EngineFault::InvalidInFlightChoices)?;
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
    // A rebuild does not repeat the values of completed effects.
    if !cursor
        .evaluation
        .as_ref()
        .is_some_and(|waiting| super::same_pending(engine, &rebuilt, waiting))
    {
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
    let mut sacrificed = BTreeSet::new();
    let query = view.rules_query();
    let shape = Shape::new(request.pair).ok_or(EngineFault::InvalidInFlightCursor)?;
    let decision = if let Some((player, group)) = advance(query, &mut prepared, shape) {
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
            let (participant, _) = slot_address(position, prepared.players.len(), shape.slots)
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
            sacrificed.extend(requests.iter().map(|request| request.object));
            plan.zone_change_batches.push(requests);
        }
        evaluation.requests.pop_front();
        None
    };
    let (state, initial, events) = super::stage_prepared(view, object, cause, plan)?;
    if decision.is_none() {
        super::sacrifice_receipt::record(view, evaluation, &sacrificed, &events)?;
    }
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
    let Some(EvaluationRequest::SimultaneousSacrifice(request)) = evaluation.requests.front()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let shape = Shape::new(request.pair).ok_or(EngineFault::InvalidInFlightCursor)?;
    if objects.len() != shape.choice_size() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let prepared = prepared_mut(evaluation)?;
    for selected in objects {
        choose(prepared, Some(*selected));
    }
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
    let shape = Shape::new(request.pair).ok_or(EngineFault::InvalidInFlightCursor)?;
    if prior.len() > prepared.players.len() * shape.slots {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut players = Vec::with_capacity(prior.len());
    for answer in prior {
        let (player, group) = advance(engine.rules_query(), &mut prepared, shape)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        let distinct = answer.objects.iter().copied().collect::<BTreeSet<_>>();
        if !group.same_selection_domain(&answer.choice)
            || answer.objects.len() != shape.choice_size()
            || distinct.len() != answer.objects.len()
            || answer
                .objects
                .iter()
                .any(|selected| group.candidates.binary_search(selected).is_err())
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        players.push(player);
        for selected in &answer.objects {
            choose(&mut prepared, Some(*selected));
        }
    }
    if advance(engine.rules_query(), &mut prepared, shape).map(|(player, _)| player)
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
    if !supports(engine, object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let sacrifices = |operation: &vizier_rules::Operation| {
        matches!(
            operation,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::SimultaneousSacrifice,
                ..
            }
        )
    };
    // A later mode waits without the earlier ones (rule 608.2c).
    let mode = super::modal_prefix::position(engine, &context, object, None, &sacrifices)?;
    let mut evaluation = super::modal_prefix::rebuild(engine, object, mode)?;
    super::staged_prefix::reach(engine, &context, object, &mut evaluation, &sacrifices)?;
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
    per_player: usize,
) -> impl Iterator<Item = CompletedSlot> + '_ {
    prepared
        .completed
        .iter()
        .enumerate()
        .map(move |(position, selected)| {
            let (participant, slot) = slot_address(position, prepared.players.len(), per_player)
                .expect("bounded completed sacrifice slot");
            let player = prepared.players[participant].player;
            (
                player,
                u8::try_from(slot).expect("bounded sacrifice slot"),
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
    let per_player = current.pair.slot_count()?;
    has_retained(prepared).then(|| slots(prepared, per_player).collect())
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
    let shape = Shape::new(request.pair).ok_or(EngineFault::InvalidInFlightCursor)?;
    if completed.len() > prepared.players.len() * shape.slots
        || shape.roles == 1 && !completed.len().is_multiple_of(shape.slots)
        || evidence_count(completed.iter().map(|(_, _, answer)| answer))
            > usize::from(request.maximum) * shape.slots
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut selected_objects = BTreeSet::new();
    let query = engine.rules_query();
    for (position, (player, role, answer)) in completed.iter().enumerate() {
        let (expected, candidates, exclude) =
            candidates(query, &prepared, shape).ok_or(EngineFault::InvalidInFlightChoices)?;
        let (_, expected_role) = slot_address(position, prepared.players.len(), shape.slots)
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        if *player != expected || usize::from(*role) != expected_role {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let mut available = candidates.iter().copied().filter(|candidate| {
            Some(*candidate) != exclude && !selected_objects.contains(&(*player, *candidate))
        });
        let domain = request
            .pair
            .slot_domain(usize::from(*role))
            .ok_or(EngineFault::InvalidInFlightChoices)?;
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
        || choice(query, &prepared, shape).map(|(player, _)| player) != Some(chooser)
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

/// The permanents that the earlier slots of the next slot's player already
/// name. Only the slots of a sole domain share their candidates.
fn taken_by_player(
    query: RulesQuery<'_>,
    prepared: &SacrificePreparation,
    shape: Shape,
    taken: &mut BTreeSet<ObjectId>,
) {
    if shape.roles != 1 {
        return;
    }
    if prepared.completed.len().is_multiple_of(shape.slots) {
        taken.clear();
    } else if let Some(reference) = prepared
        .completed
        .last()
        .and_then(|answer| answer.selected.as_ref())
    {
        taken.extend(match reference {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(snapshot) => {
                query.last_known(*snapshot).map(|known| known.object.id)
            }
        });
    }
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
    let shape = Shape::new(request.pair).ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut remembered = surviving_slots(query, previous, shape.slots);
    let mut captures = BTreeSet::new();
    let mut taken = BTreeSet::new();
    while let Some((player, objects, excluded)) = candidates(query, &updated, shape) {
        let slot = next_slot(&updated, shape);
        let Some(answer) = remembered.remove(&(player, slot)) else {
            break;
        };
        taken_by_player(query, &updated, shape, &mut taken);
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
                    request
                        .pair
                        .slot_domain(usize::from(slot))
                        .ok_or(EngineFault::InvalidInFlightChoices)?,
                    &answer.newly_eligible,
                )?;
                captures.extend(objects.iter().copied().filter(|object| {
                    Some(*object) != excluded && !taken.contains(object) && !known.contains(object)
                }));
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
    per_player: usize,
) -> BTreeMap<(PlayerId, u8), SacrificeAnswer> {
    slots(previous, per_player)
        .filter(|(player, _, _)| query.player_is_playing(*player))
        .map(|(player, slot, selected)| ((player, slot), selected))
        .collect()
}

fn next_slot(prepared: &SacrificePreparation, shape: Shape) -> u8 {
    let (_, slot) = slot_address(
        prepared.completed.len(),
        prepared.players.len(),
        shape.slots,
    )
    .expect("pending sacrifice slot");
    u8::try_from(slot).expect("bounded sacrifice slot")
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
    let shape = Shape::new(request.pair).ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut remembered = surviving_slots(query, previous, shape.slots);
    let mut prior: Vec<ObjectGroupSelection> = Vec::new();
    let mut taken = BTreeSet::new();
    // The decision that the slots of the current player answer, if any.
    let mut open = None;
    while let Some((player, objects, excluded)) = candidates(query, &updated, shape) {
        let slot = next_slot(&updated, shape);
        let Some(mut answer) = remembered.remove(&(player, slot)) else {
            break;
        };
        taken_by_player(query, &updated, shape, &mut taken);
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
                .filter(|object| Some(*object) != excluded && !taken.contains(object))
                .map(|object| {
                    previous
                        .get(&object)
                        .or_else(|| captures.get(&object))
                        .copied()
                        .ok_or(EngineFault::InvalidInFlightChoices)
                })
                .collect::<Result<_, _>>()?;
        }
        if shape.roles != 1 || updated.completed.len().is_multiple_of(shape.slots) {
            open = choice(query, &updated, shape).map(|(_, group)| (group, Vec::new()));
        }
        if let Some(ObjectReference::Live(object)) = answer.selected
            && let Some((group, selected)) = &mut open
        {
            if !group.candidates.contains(&object) {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            selected.push(object);
        }
        updated.completed.push(answer);
        if (shape.roles != 1 || updated.completed.len().is_multiple_of(shape.slots))
            && let Some((group, selected)) = open.take()
            && selected.len() == shape.choice_size()
        {
            prior.push(ObjectGroupSelection {
                choice: group,
                objects: selected,
            });
        }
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
    fn slots_follow_player_order_without_phantom_choices() {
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
        assert_eq!(slot_address(5, 2, 3), Some((1, 2)));
        assert_eq!(slot_address(6, 2, 3), None);
        assert_eq!(slot_address(0, 3, 256), None);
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
                count: 1,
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
