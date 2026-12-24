//! Start the optional linked choice only after the mandatory sacrifice step.

use vizier_content_magic::crafted_attacker_program::COMMITTED_SACRIFICES;
use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, InitialPlan};
use super::evaluator::{CoreActionEffect, ProgramEffect};
use super::{EngineFault, MagicEngine, Target, attack_defenders, resolution_evaluation, zone_move};
use crate::state::{
    AttackingEntry, CommittedEvent, ConditionalZoneMoveFollowup, ConditionalZoneMovePlan,
    DefenderRef, EvaluationRequest, EvaluationValue, LastKnownId, MagicEventKind, ObjectReference,
    ObjectSelectionInstruction, ProgramEvaluation, ResolutionMutation, RulesSource, TargetRef,
    ZoneKind, ZoneMoveReason,
};

const INVALID: EngineFault = EngineFault::InvalidInFlightCursor;

pub(super) fn owns(engine: &MagicEngine, evaluation: &ProgramEvaluation) -> bool {
    engine
        .pack
        .verified_program(evaluation.program)
        .is_some_and(|(program, _)| {
            vizier_content_magic::crafted_attacker_program::matches(program)
        })
}

pub(super) fn open(
    engine: &MagicEngine,
    stack: ObjectId,
    controller: PlayerId,
    term: &mut ProgramEvaluation,
    effects: &[ProgramEffect],
) -> Result<bool, EngineFault> {
    let [ProgramEffect::CoreAction(CoreActionEffect::OfferCraftedCreatureAttacking { player })] =
        effects
    else {
        return Ok(false);
    };
    let invalid = EngineFault::InvalidInFlightCursor;
    if controller != *player
        || !owns(engine, term)
        || completed(term).is_none()
        || !term.requests.is_empty()
        || !engine.rules_query().is_resolving_object(stack)
    {
        return Err(invalid);
    }
    let candidates = candidates(engine, stack, *player)?;
    if candidates.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(invalid);
    }
    term.requests.push_back(EvaluationRequest::ObjectSelection(
        ObjectSelectionInstruction {
            player: *player,
            candidates,
            count: 1,
            library_owner: None,
            by_chance: false,
            test: None,
            search: false,
            policy: vizier_rules::LibrarySelectionPolicy {
                require_count: false,
                ordered: false,
            },
        },
    ));
    Ok(true)
}

fn candidates(
    engine: &MagicEngine,
    stack: ObjectId,
    controller: PlayerId,
) -> Result<Vec<ObjectId>, EngineFault> {
    let ability = engine
        .stack_ability(stack)
        .filter(|ability| ability.controller == controller)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let cards = crate::state::craft::creature_cards_for_reference(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        &ability.source,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    let query = engine.rules_query();
    let destination = query.location(ZoneKind::Battlefield, None);
    let mut eligible = Vec::new();
    for card in cards {
        if zone_move::can_move_to(query, card, destination, controller)? {
            eligible.push(card);
        }
    }
    Ok(eligible)
}

pub(super) fn validate(
    engine: &MagicEngine,
    stack: ObjectId,
    request: &ObjectSelectionInstruction,
) -> Result<(), EngineFault> {
    if request.count != 1
        || request.library_owner.is_some()
        || request.policy.ordered
        || request.policy.require_count
        || request.candidates != candidates(engine, stack, request.player)?
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn answer(
    engine: &MagicEngine,
    stack: ObjectId,
    evaluation: &mut ProgramEvaluation,
    chosen: Option<ObjectId>,
) -> Result<BoundaryPlan, EngineFault> {
    let Some(EvaluationRequest::ObjectSelection(request)) = evaluation.requests.front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    validate(engine, stack, request)?;
    let player = request.player;
    if chosen.is_some_and(|object| !request.candidates.contains(&object)) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    evaluation.requests.pop_front();
    let Some(object) = chosen else {
        return Ok(resolution_evaluation::resolution_prefix(engine, stack));
    };
    let query = engine.rules_query();
    let movement = zone_move::plan_with_tapped(
        query,
        &TargetRef::Object(object),
        query.location(ZoneKind::Battlefield, None),
        player,
        true,
    )?
    .ok_or(EngineFault::InvalidInFlightChoices)?;
    // Outside a combat in which the controller is an attacking player, the
    // creature still enters tapped, but cannot enter attacking.
    let entry = if engine.active_player() == Some(player) && query.active_flow().combat.is_some() {
        resolution_evaluation::entry_integer::attack_domain(engine, player)
            .into_iter()
            .find_map(|target| {
                let (target, defender) = match target {
                    Target::Player(player) => {
                        (TargetRef::Player(player), DefenderRef::Player(player))
                    }
                    Target::Object(id) => (
                        TargetRef::Object(id),
                        attack_defenders::permanent_defender(engine.rules_query(), id),
                    ),
                };
                Some(AttackingEntry {
                    controller: player,
                    defending_player: attack_defenders::defending_player(
                        engine, player, &defender,
                    )?,
                    defender: target,
                })
            })
    } else {
        None
    };
    let initial = InitialPlan {
        lifelink: Vec::new(),
        mutations: vec![ResolutionMutation::ConditionalZoneMove(
            ConditionalZoneMovePlan::Single {
                request: movement,
                then: entry
                    .into_iter()
                    .map(ConditionalZoneMoveFollowup::EnterAttacking)
                    .collect(),
            },
        )],
        mana_activations: Vec::new(),
    };
    let entry = resolution_evaluation::entry_integer::staged_request(engine, initial, false)?;
    evaluation
        .requests
        .push_front(EvaluationRequest::EntryInteger(entry));
    Ok(resolution_evaluation::resolution_prefix(engine, stack))
}

/// Record the actual last-known rows of this stack object's one committed
/// nonland sacrifice batch. Recorded choices and mere graveyard presence do
/// not constitute performed sacrifices.
pub(super) fn observe_sacrifices(
    evaluation: &mut ProgramEvaluation,
    stack: ObjectId,
    events: &[CommittedEvent],
) -> Result<(), EngineFault> {
    let taken = read_sacrifices(stack, events.iter())?;
    record(evaluation, &taken)
}

fn record(evaluation: &mut ProgramEvaluation, taken: &[LastKnownId]) -> Result<(), EngineFault> {
    let previous = evaluation.continuation.state.captures.insert(
        COMMITTED_SACRIFICES,
        EvaluationValue::ObjectSet(
            taken
                .iter()
                .copied()
                .map(ObjectReference::LastKnown)
                .collect(),
        ),
    );
    if previous.is_some() {
        return Err(INVALID);
    }
    Ok(())
}

fn completed(evaluation: &ProgramEvaluation) -> Option<Vec<LastKnownId>> {
    let EvaluationValue::ObjectSet(snapshots) = evaluation
        .continuation
        .state
        .captures
        .get(&COMMITTED_SACRIFICES)?
    else {
        return None;
    };
    snapshots
        .iter()
        .map(|value| match value {
            ObjectReference::Live(_) => None,
            ObjectReference::LastKnown(id) => Some(*id),
        })
        .collect()
}

fn read_sacrifices<'a>(
    stack: ObjectId,
    events: impl Iterator<Item = &'a CommittedEvent>,
) -> Result<Vec<LastKnownId>, EngineFault> {
    let source = RulesSource::Object(ObjectReference::Live(stack));
    let mut batch = None;
    for event in events.filter(|event| event.provenance.source == source) {
        let MagicEventKind::ZoneChanged(changes) = &event.kind else {
            continue;
        };
        let taken = changes
            .transitions
            .iter()
            .filter(|transition| transition.reason == ZoneMoveReason::Sacrifice)
            .map(|transition| transition.last_known.id)
            .collect::<Vec<_>>();
        if !taken.is_empty() {
            if batch.is_some() {
                return Err(INVALID);
            }
            batch = Some(taken);
        }
    }
    Ok(batch.unwrap_or_default())
}

pub(in crate::game) fn slots(
    engine: &MagicEngine,
    controller: PlayerId,
    evaluation: &ProgramEvaluation,
) -> Result<
    Vec<crate::game::resolution_evaluation::simultaneous_sacrifice::CompletedSlot>,
    EngineFault,
> {
    let snapshots = completed(evaluation).ok_or(INVALID)?;
    let query = engine.rules_query();
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let land = engine.pack.land_type().ok_or(INVALID)?;
    let mut sacrificed = std::collections::BTreeMap::new();
    for id in &snapshots {
        let snapshot = engine.state.last_known.get(*id).ok_or(INVALID)?;
        let player = snapshot.characteristics.controller.ok_or(INVALID)?;
        if snapshot.object.location != battlefield
            || snapshot
                .characteristics
                .type_line
                .card_types
                .contains(&land)
            || !matches!(&snapshot.object.role, crate::state::ObjectRole::Permanent(p) if !p.phased_out)
            || !query.players_are_opponents(controller, player)
            || sacrificed.insert(player, *id).is_some()
        {
            return Err(INVALID);
        }
    }
    let slots = query
        .players_in_apnap_order_iter()
        .filter(|player| query.players_are_opponents(controller, *player))
        .map(|player| {
            (
                player,
                0,
                crate::state::SacrificeAnswer {
                    selected: sacrificed.remove(&player).map(ObjectReference::LastKnown),
                    newly_eligible: Vec::new(),
                },
            )
        })
        .collect::<Vec<_>>();
    if !sacrificed.is_empty() || slots.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
        return Err(INVALID);
    }
    Ok(slots)
}

pub(super) fn validate_committed(engine: &MagicEngine) -> Result<(), EngineFault> {
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(());
    };
    let Some(evaluation) = cursor
        .evaluation
        .as_ref()
        .filter(|evaluation| owns(engine, evaluation))
    else {
        return Ok(());
    };
    let Some(retained) = completed(evaluation) else {
        return if matches!(
            evaluation.requests.front(),
            Some(EvaluationRequest::SimultaneousSacrifice(_))
        ) {
            Ok(())
        } else {
            Err(INVALID)
        };
    };
    let stack = cursor.subject.object();
    let actual = read_sacrifices(
        stack,
        engine
            .batches()
            .iter()
            .filter(|batch| {
                batch.command == cursor.meta.command_id && batch.actor == cursor.meta.actor
            })
            .flat_map(|batch| &batch.events),
    )?;
    (actual == retained).then_some(()).ok_or(INVALID)
}

pub(in crate::game) fn rebuild_from_public(
    engine: &MagicEngine,
    stack: ObjectId,
    controller: PlayerId,
    reported: &[crate::game::resolution_evaluation::simultaneous_sacrifice::CompletedSlot],
) -> Result<ProgramEvaluation, EngineFault> {
    let mut evaluation = resolution_evaluation::rebuild_crafted_attack(engine, stack, controller)?;
    let taken = reported
        .iter()
        .filter_map(|(_, _, answer)| match answer.selected {
            Some(ObjectReference::LastKnown(id)) => Some(id),
            Some(ObjectReference::Live(_)) | None => None,
        })
        .collect::<Vec<_>>();
    record(&mut evaluation, &taken)?;
    if slots(engine, controller, &evaluation)? != reported {
        return Err(INVALID);
    }
    let effects =
        resolution_evaluation::rebuild_crafted_attack_offer(engine, stack, &mut evaluation)?;
    if !open(engine, stack, controller, &mut evaluation, &effects)? {
        return Err(INVALID);
    }
    Ok(evaluation)
}
