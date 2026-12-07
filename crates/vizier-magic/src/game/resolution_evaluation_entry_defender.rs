//! Effect-created attackers choose a defender independently of existing attackers.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicEngine, PendingTargetGroup, Target};
use crate::state::{
    AttackingEntry, ConditionalZoneMoveFollowup, ConditionalZoneMovePlan, DefenderRef,
    EntryIntegerInstruction, MagicEventKind, ObjectReference, ResolutionMutation, StackChoices,
    TargetRef,
};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn domain(view: &MagicEngine, player: PlayerId) -> Vec<Target> {
    view.legal_defenders(player)
        .into_iter()
        .flat_map(|defender| crate::game::attack_defenders::choices(view, player, defender))
        .filter_map(|defender| match defender {
            DefenderRef::Player(player) => Some(Target::Player(player)),
            DefenderRef::Planeswalker(ObjectReference::Live(object)) => {
                Some(Target::Object(object))
            }
            DefenderRef::Planeswalker(ObjectReference::LastKnown(_)) | DefenderRef::Battle(_) => {
                None
            }
        })
        .collect()
}

pub(super) fn next(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
    source: Option<ObjectId>,
) -> Option<(ObjectId, PlayerId)> {
    let mut created = std::collections::BTreeSet::new();
    for mutation in &request.mutations {
        if let ResolutionMutation::Events(events) = mutation {
            for event in events {
                if let MagicEventKind::ObjectCreated { object, .. } = event {
                    created.insert(object.id);
                }
            }
        }
    }
    let mut candidates = Vec::new();
    for mutation in &request.mutations {
        match mutation {
            ResolutionMutation::ConditionalZoneMove(
                plan @ ConditionalZoneMovePlan::Meld {
                    requests,
                    controller,
                    attacking: Some(_),
                    ..
                },
            ) if super::meld_operand::physical(view, plan) => {
                candidates.push((requests[0].object, *controller));
            }
            ResolutionMutation::ConditionalZoneMove(ConditionalZoneMovePlan::Single {
                request: movement,
                then,
            }) if chooses_entry_defender(view, request, source) => {
                for followup in then {
                    if let ConditionalZoneMoveFollowup::EnterAttacking(entry) = followup {
                        candidates.push((movement.object, entry.controller));
                    }
                }
            }
            ResolutionMutation::Events(events) => {
                for event in events {
                    if let MagicEventKind::CombatChanged {
                        after: Some(combat),
                        ..
                    } = event
                    {
                        candidates.extend(
                            combat
                                .attackers
                                .iter()
                                .filter(|assignment| created.contains(&assignment.attacker))
                                .map(|assignment| (assignment.attacker, assignment.controller)),
                        );
                    }
                }
            }
            ResolutionMutation::ConditionalZoneMove(_)
            | ResolutionMutation::EnterAttacking { .. }
            | ResolutionMutation::Library(_)
            | ResolutionMutation::MiracleReveal(_)
            | ResolutionMutation::Reveal(_)
            | ResolutionMutation::Draw(_)
            | ResolutionMutation::RandomDiscard(_)
            | ResolutionMutation::ZoneChanges(_)
            | ResolutionMutation::ReleaseLinkedExiles { .. }
            | ResolutionMutation::ApplyMovedObjectEffects { .. }
            | ResolutionMutation::CaptureTurnStart(_)
            | ResolutionMutation::ReturnTransformed { .. }
            | ResolutionMutation::CompleteOpeningRound => {}
        }
    }
    candidates.into_iter().find(|(object, player)| {
        !request
            .defenders
            .iter()
            .any(|(answered, _)| answered == object)
            && domain(view, *player).len() > 1
    })
}

pub(super) fn group(view: &MagicEngine, player: PlayerId) -> PendingTargetGroup {
    PendingTargetGroup {
        id: 1,
        minimum: 1,
        maximum: 1,
        ordered: false,
        allow_repeated: false,
        candidate_partitions: Vec::new(),
        legal_targets: domain(view, player),
    }
}

pub(super) fn stage(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
    source: ObjectId,
) -> Option<(PlayerId, InFlightStage)> {
    let (_, player) = next(view, request, Some(source))?;
    Some((
        player,
        InFlightStage::Targets {
            groups: vec![group(view, player)],
            choices: StackChoices::default(),
        },
    ))
}

pub(super) fn validate(
    view: &MagicEngine,
    cursor: &InFlightAction,
    request: &EntryIntegerInstruction,
) -> Result<(), EngineFault> {
    let (player, stage) =
        stage(view, request, cursor.subject.object()).ok_or(EngineFault::InvalidInFlightCursor)?;
    if cursor.stage != stage || cursor.decision_player != player {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn answer(
    view: &MagicEngine,
    request: &mut EntryIntegerInstruction,
    source: ObjectId,
    target: TargetRef,
) -> Result<(), EngineFault> {
    let (object, controller) =
        next(view, request, Some(source)).ok_or(EngineFault::InvalidInFlightCursor)?;
    let (public, defender) = match &target {
        TargetRef::Player(player) => (Target::Player(*player), DefenderRef::Player(*player)),
        TargetRef::Object(object) => (
            Target::Object(*object),
            DefenderRef::Planeswalker(ObjectReference::Live(*object)),
        ),
        TargetRef::Team(_) => return Err(EngineFault::InvalidInFlightTargets),
    };
    if !domain(view, controller).contains(&public) {
        return Err(EngineFault::InvalidInFlightTargets);
    }
    let defending_player =
        crate::game::attack_defenders::defending_player(view, controller, &defender)
            .ok_or(EngineFault::InvalidInFlightTargets)?;
    let entry = AttackingEntry {
        controller,
        defender: target.clone(),
        defending_player,
    };
    for mutation in &mut request.mutations {
        match mutation {
            ResolutionMutation::ConditionalZoneMove(ConditionalZoneMovePlan::Meld {
                requests,
                attacking,
                ..
            }) if requests[0].object == object => *attacking = Some(entry.clone()),
            ResolutionMutation::ConditionalZoneMove(ConditionalZoneMovePlan::Single {
                request: movement,
                then,
            }) if movement.object == object => {
                for followup in then {
                    if let ConditionalZoneMoveFollowup::EnterAttacking(attacking) = followup {
                        *attacking = entry.clone();
                    }
                }
            }
            ResolutionMutation::Events(events) => {
                for event in events {
                    if let MagicEventKind::CombatChanged {
                        after: Some(combat),
                        ..
                    } = event
                    {
                        for assignment in &mut combat.attackers {
                            if assignment.attacker == object {
                                assignment.declared_defender = defender.clone();
                                assignment.current_defender = Some(defender.clone());
                                assignment.defending_player = defending_player;
                            }
                        }
                    }
                }
            }
            ResolutionMutation::ConditionalZoneMove(_)
            | ResolutionMutation::EnterAttacking { .. }
            | ResolutionMutation::Library(_)
            | ResolutionMutation::MiracleReveal(_)
            | ResolutionMutation::Reveal(_)
            | ResolutionMutation::Draw(_)
            | ResolutionMutation::RandomDiscard(_)
            | ResolutionMutation::ZoneChanges(_)
            | ResolutionMutation::ReleaseLinkedExiles { .. }
            | ResolutionMutation::ApplyMovedObjectEffects { .. }
            | ResolutionMutation::CaptureTurnStart(_)
            | ResolutionMutation::ReturnTransformed { .. }
            | ResolutionMutation::CompleteOpeningRound => {}
        }
    }
    request.defenders.push((object, target));
    Ok(())
}

pub(in crate::game) fn resume(
    view: &mut MagicEngine,
    cursor: &InFlightAction,
    target: TargetRef,
) -> crate::game::MagicOutcome {
    let Some(mut evaluation) = cursor.evaluation.clone() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(crate::state::EvaluationRequest::EntryInteger(request)) =
        evaluation.requests.front_mut()
    else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    if let Err(error) = answer(view, request, cursor.subject.object(), target) {
        return crate::game::command::faulted(error);
    }
    view.in_flight = Some(cursor.clone());
    super::super::run(view, cursor.meta, cursor.subject.object(), evaluation, None)
}

pub(in crate::game) fn resume_selection(
    view: &mut MagicEngine,
    cursor: &InFlightAction,
    selections: Option<&[crate::game::TargetSelection]>,
) -> crate::game::MagicOutcome {
    let rejected =
        || crate::game::command::rejected(crate::game::CommandRejection::IllegalTargetDecision);
    let Some(selections) = selections else {
        return rejected();
    };
    let InFlightStage::Targets { groups, .. } = &cursor.stage else {
        return rejected();
    };
    if view.validate_in_flight().is_err()
        || selections
            .iter()
            .any(|selection| !selection.divisions.is_empty())
    {
        return rejected();
    }
    let Some(chosen) = crate::game::target_selection::validate(groups, selections) else {
        return rejected();
    };
    resume(view, cursor, chosen.target_groups[0].targets[0].clone())
}

fn chooses_entry_defender(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
    source: Option<ObjectId>,
) -> bool {
    let resolving = source.or_else(|| {
        request
            .mutations
            .iter()
            .find_map(|mutation| {
                let ResolutionMutation::Events(events) = mutation else {
                    return None;
                };
                events.iter().find_map(|event| {
                    if let MagicEventKind::StackResolvingChanged {
                        after: Some(object),
                        ..
                    } = event
                    {
                        Some(*object)
                    } else {
                        None
                    }
                })
            })
            .or_else(|| view.active_flow().stack.live_resolving())
    });
    resolving
        .and_then(|object| view.stack_ability(object))
        .and_then(|ability| view.pack.catalog().program(ability.program))
        .is_some_and(|program| {
            *program == vizier_content_magic::chosen_attacking_program::program()
                || vizier_content_magic::crafted_attacker_program::matches(program)
        })
}
