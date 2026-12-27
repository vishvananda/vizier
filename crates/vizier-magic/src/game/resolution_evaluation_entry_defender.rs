//! Effect-created attackers choose a defender independently of existing attackers.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicEngine, PendingTargetGroup, Target};
use crate::state::{
    AttackOrigin, AttackingEntry, ConditionalZoneMoveFollowup, ConditionalZoneMovePlan,
    DefenderRef, EntryIntegerInstruction, MagicEventKind, ObjectReference, ResolutionMutation,
    StackChoices, TargetRef,
};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn domain(view: &MagicEngine, player: PlayerId) -> Vec<Target> {
    view.legal_defenders(player)
        .into_iter()
        .flat_map(|defender| crate::game::attack_defenders::choices(view, player, defender))
        .filter_map(|defender| match defender {
            DefenderRef::Player(player) => Some(Target::Player(player)),
            DefenderRef::Planeswalker(ObjectReference::Live(object))
            | DefenderRef::Battle(ObjectReference::Live(object)) => Some(Target::Object(object)),
            DefenderRef::Planeswalker(ObjectReference::LastKnown(_))
            | DefenderRef::Battle(ObjectReference::LastKnown(_)) => None,
        })
        .collect()
}

/// The defenders that one entering attacker can be given: every legal one, or
/// those of the player that its effect states.
fn open(view: &MagicEngine, controller: PlayerId, side: Option<PlayerId>) -> Vec<Target> {
    let all = domain(view, controller);
    let Some(player) = side else {
        return all;
    };
    all.into_iter()
        .filter(|target| match target {
            Target::Player(found) => *found == player,
            Target::Object(object) => view.controller(*object) == Some(player),
        })
        .collect()
}

pub(super) fn next(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
    source: Option<ObjectId>,
) -> Option<(ObjectId, PlayerId, Option<PlayerId>)> {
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
                candidates.push((requests[0].object, *controller, None));
            }
            ResolutionMutation::ConditionalZoneMove(ConditionalZoneMovePlan::Single {
                request: movement,
                then,
            }) => {
                for followup in then {
                    if let ConditionalZoneMoveFollowup::EnterAttackingChosen(entry) = followup {
                        candidates.push((movement.object, entry.controller, None));
                    }
                    if let ConditionalZoneMoveFollowup::EnterAttacking(entry) = followup
                        && chooses_entry_defender(view, request, source)
                    {
                        candidates.push((movement.object, entry.controller, None));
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
                                .filter(|assignment| {
                                    assignment.origin == AttackOrigin::Reselecting
                                        || created.contains(&assignment.attacker)
                                            && assignment.origin != AttackOrigin::PutAttackingStated
                                })
                                .map(|assignment| {
                                    let side = (assignment.origin
                                        == AttackOrigin::PutAttackingSide)
                                        .then_some(assignment.defending_player);
                                    (assignment.attacker, assignment.controller, side)
                                }),
                        );
                    }
                }
            }
            ResolutionMutation::ConditionalZoneMove(_)
            | ResolutionMutation::EnterAttacking { .. }
            | ResolutionMutation::RevealKnowledge(_)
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
    candidates.into_iter().find(|(object, player, side)| {
        !request
            .defenders
            .iter()
            .any(|(answered, _)| answered == object)
            && open(view, *player, *side).len() > 1
    })
}

pub(super) fn group(legal_targets: Vec<Target>) -> PendingTargetGroup {
    PendingTargetGroup {
        id: 1,
        minimum: 1,
        maximum: 1,
        ordered: false,
        allow_repeated: false,
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
        legal_targets,
    }
}

pub(super) fn stage(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
    source: ObjectId,
) -> Option<(PlayerId, InFlightStage)> {
    let (object, player, side) = next(view, request, Some(source))?;
    // The controller of the ability chooses anew for the creature of any
    // player (CR 508.7).
    let chooser = if awaiting(&request.mutations, |found| found == object) {
        view.controller(source)?
    } else {
        player
    };
    Some((
        chooser,
        InFlightStage::Targets {
            groups: vec![group(open(view, player, side))],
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
    let (object, controller, side) =
        next(view, request, Some(source)).ok_or(EngineFault::InvalidInFlightCursor)?;
    let (public, defender) = match &target {
        TargetRef::Player(player) => (Target::Player(*player), DefenderRef::Player(*player)),
        TargetRef::Object(object) => (
            Target::Object(*object),
            crate::game::attack_defenders::permanent_defender(view.rules_query(), *object),
        ),
        TargetRef::Team(_) => return Err(EngineFault::InvalidInFlightTargets),
    };
    if !open(view, controller, side).contains(&public) {
        return Err(EngineFault::InvalidInFlightTargets);
    }
    let defending_player =
        crate::game::attack_defenders::defending_player(view, controller, &defender)
            .ok_or(EngineFault::InvalidInFlightTargets)?;
    if awaiting(&request.mutations, |found| found == object) {
        redirect(request, object, &defender, defending_player);
        request.defenders.push((object, target));
        return Ok(());
    }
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
                    if let ConditionalZoneMoveFollowup::EnterAttacking(attacking)
                    | ConditionalZoneMoveFollowup::EnterAttackingChosen(attacking) = followup
                    {
                        *attacking = entry.clone();
                    }
                }
            }
            ResolutionMutation::Events(events) => {
                for event in events {
                    if let MagicEventKind::CombatChanged { before, after, .. } = event {
                        // A later creation starts from the record that an
                        // earlier one left, with the same attacker.
                        for assignment in before.iter_mut().flat_map(|combat| &mut combat.attackers)
                        {
                            if assignment.attacker == object {
                                assignment.declared_defender = defender.clone();
                                assignment.current_defender = Some(defender.clone());
                                assignment.defending_player = defending_player;
                                if assignment.origin == AttackOrigin::PutAttackingSide {
                                    assignment.origin = AttackOrigin::PutAttacking;
                                }
                            }
                        }
                        if let Some(combat) = before
                            && combat
                                .attackers
                                .iter()
                                .any(|entry| entry.attacker == object)
                        {
                            crate::game::ninjutsu::add_defending_player(combat, defending_player);
                        }
                        let Some(combat) = after else {
                            continue;
                        };
                        let mut entered = false;
                        for assignment in &mut combat.attackers {
                            if assignment.attacker == object {
                                assignment.declared_defender = defender.clone();
                                assignment.current_defender = Some(defender.clone());
                                assignment.defending_player = defending_player;
                                if assignment.origin == AttackOrigin::PutAttackingSide {
                                    assignment.origin = AttackOrigin::PutAttacking;
                                }
                                entered = true;
                            }
                        }
                        if entered {
                            crate::game::ninjutsu::add_defending_player(combat, defending_player);
                        }
                    }
                }
            }
            ResolutionMutation::ConditionalZoneMove(_)
            | ResolutionMutation::EnterAttacking { .. }
            | ResolutionMutation::RevealKnowledge(_)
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

/// Whether an effect of this plan states a new defender for a creature.
pub(super) fn reselecting(mutations: &[ResolutionMutation]) -> bool {
    awaiting(mutations, |_| true)
}

fn awaiting(mutations: &[ResolutionMutation], named: impl Fn(ObjectId) -> bool) -> bool {
    mutations.iter().any(|mutation| {
        let ResolutionMutation::Events(events) = mutation else {
            return false;
        };
        events.iter().any(|event| {
            matches!(event, MagicEventKind::CombatChanged { after: Some(after), .. }
            if after.attackers.iter().any(|assignment| {
                assignment.origin == AttackOrigin::Reselecting && named(assignment.attacker)
            }))
        })
    })
}

/// The creature is attacking the new defender and was declared as attacking
/// the old one (CR 508.7a).
fn redirect(
    request: &mut EntryIntegerInstruction,
    object: ObjectId,
    defender: &DefenderRef,
    defending_player: PlayerId,
) {
    for mutation in &mut request.mutations {
        let ResolutionMutation::Events(events) = mutation else {
            continue;
        };
        for event in events {
            let MagicEventKind::CombatChanged {
                before: Some(before),
                after: Some(after),
                ..
            } = event
            else {
                continue;
            };
            let Some(origin) = before
                .attackers
                .iter()
                .find(|assignment| assignment.attacker == object)
                .map(|assignment| assignment.origin)
            else {
                continue;
            };
            for assignment in &mut after.attackers {
                if assignment.attacker == object {
                    assignment.current_defender = Some(defender.clone());
                    assignment.defending_player = defending_player;
                    assignment.origin = origin;
                }
            }
            crate::game::ninjutsu::add_defending_player(after, defending_player);
        }
    }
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
    if let Err(error) = super::answer_entry_target(view, request, cursor.subject.object(), target) {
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

pub(super) fn chooses_entry_defender(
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
