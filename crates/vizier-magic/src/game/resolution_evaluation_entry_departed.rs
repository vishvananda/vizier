//! A player leaves while a group that enters waits for an entry question
//! (rules 800.4a to 800.4d). Their cards leave the game, and a card that would
//! enter under their control stays where it is, so their questions go with
//! them and the resolution goes on with the other permanents.
//!
//! Work: a constant number of passes over the entrants of the waiting entry.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use super::inspect;
use crate::game::in_flight::InFlightSubject;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    AttackingEntry, ConditionalZoneMoveFollowup, ConditionalZoneMovePlan, DefenderRef,
    EntryIntegerInstruction, EvaluationRequest, MagicEventKind, ProgramEvaluation,
    ResolutionMutation, TargetRef,
};
use vizier_core::{ObjectId, PlayerId};

/// Take what left with the player out of the waiting entry. `None` when the
/// copy answers cannot be matched to the entrants that stay; else whether an
/// object was taken out.
pub(in crate::game::resolution_evaluation) fn prune(
    view: &MagicEngine,
    evaluation: &mut ProgramEvaluation,
    leaving: PlayerId,
) -> Result<Option<bool>, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front_mut() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let gone = departed(view, &request.mutations, leaving)?;
    let Some(answers) = super::super::entry_copy::surviving_answers(
        view,
        request,
        &evaluation.entry_copy_answers,
        &gone,
    )?
    else {
        return Ok(None);
    };
    remove(view, request, &gone, leaving);
    evaluation.entry_copy_answers = answers;
    Ok(Some(!gone.is_empty()))
}

/// A recipient rebuilds a waiting entry from the program, on the state without
/// the player. Where a question stays, hold that rebuilt evaluation with the
/// answers that stay, so that both agree.
pub(in crate::game::resolution_evaluation) fn replayed(
    view: &MagicEngine,
    subject: InFlightSubject,
    evaluation: ProgramEvaluation,
) -> Result<ProgramEvaluation, EngineFault> {
    let Some(EvaluationRequest::EntryInteger(request)) = evaluation.requests.front() else {
        return Ok(evaluation);
    };
    let asks = super::question(view, request, &evaluation.entry_copy_answers)?.is_some()
        || super::defender::stage(view, request, subject.object()).is_some();
    if request.recorded.is_some() {
        return Ok(evaluation);
    }
    let unanswered = !asks && creates(&request.mutations);
    if !asks && !unanswered {
        return Ok(evaluation);
    }
    let answered = super::public::answered_in(view, request)?;
    // No question is left, such as the one about the player whom a new
    // attacker attacks when one defender stays (rule 508.4). A plan that
    // creates objects names identities that the departure changes, so the
    // instruction runs again. Where the entry asked nothing else, it has no
    // waiting point to rebuild.
    if unanswered
        && answered.integers.is_empty()
        && answered.values.iter().all(Option::is_none)
        && evaluation.entry_copy_answers.is_empty()
    {
        return super::public::restart(view, subject.object());
    }
    let defenders = if asks {
        answered.defenders.as_slice()
    } else {
        &[]
    };
    if asks {
        super::public::rebuild_values(
            view,
            subject,
            &answered.integers,
            &answered.values,
            defenders,
            &evaluation.entry_copy_answers,
        )
    } else {
        super::public::answered_again(
            view,
            subject,
            &answered.integers,
            &answered.values,
            defenders,
            &evaluation.entry_copy_answers,
            None,
        )
    }
}

fn creates(mutations: &[ResolutionMutation]) -> bool {
    mutations.iter().any(|mutation| {
        matches!(mutation, ResolutionMutation::Events(events)
            if events.iter().any(|event| matches!(event, MagicEventKind::ObjectCreated { .. })))
    })
}

/// The objects of the plan that do not move any more.
pub(in crate::game::resolution_evaluation) fn departed(
    view: &MagicEngine,
    mutations: &[ResolutionMutation],
    leaving: PlayerId,
) -> Result<BTreeSet<ObjectId>, EngineFault> {
    let mut gone = BTreeSet::new();
    inspect(mutations, &mut |operand| {
        let object = operand.object();
        if view.owner(object) == Some(leaving)
            || operand
                .entry(view)
                .is_some_and(|(controller, _)| controller == leaving)
        {
            gone.insert(object);
        }
        Ok(())
    })?;
    Ok(gone)
}

/// Take the objects out of the waiting entry, with what was answered for them
/// and every defender that left.
fn remove(
    view: &MagicEngine,
    request: &mut EntryIntegerInstruction,
    gone: &BTreeSet<ObjectId>,
    leaving: PlayerId,
) {
    retain(&mut request.mutations, gone);
    redirect_attacks(view, &mut request.mutations, leaving);
    let chooses = super::defender::chooses_entry_defender(view, request, None);
    redirect_entries(view, &mut request.mutations, leaving, chooses);
    request.values.retain(|(object, _)| !gone.contains(object));
    request.answered.retain(|object| !gone.contains(object));
    request.defenders.retain(|(object, defender)| {
        !gone.contains(object)
            && match defender {
                TargetRef::Player(player) => *player != leaving,
                TargetRef::Object(defender) => view.owner(*defender) != Some(leaving),
                TargetRef::Team(_) => true,
            }
    });
    if let Some(recorded) = &mut request.recorded {
        recorded.retain(|object| !gone.contains(object));
    }
}

/// The entry plan holds a defending player for each new attacker until its
/// controller chooses. Where that player leaves, it holds the first one who
/// stays; the controller is asked when more than one does (rule 508.4). A
/// creature that its effect put attacking the player who leaves does not
/// attack (rule 508.4a). Work: one pass over the attackers of the plan.
fn redirect_attacks(view: &MagicEngine, mutations: &mut [ResolutionMutation], leaving: PlayerId) {
    for mutation in mutations {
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
            let entered = |attacker| !before.attackers.iter().any(|old| old.attacker == attacker);
            let mut given = Vec::new();
            after.attackers.retain_mut(|assignment| {
                if assignment.defending_player != leaving || !entered(assignment.attacker) {
                    return true;
                }
                let stays = view
                    .legal_defenders(assignment.controller)
                    .into_iter()
                    .find(|player| *player != leaving);
                let Some(player) =
                    stays.filter(|_| assignment.origin == crate::state::AttackOrigin::PutAttacking)
                else {
                    return false;
                };
                assignment.defending_player = player;
                assignment.declared_defender = DefenderRef::Player(player);
                assignment.current_defender = Some(DefenderRef::Player(player));
                given.push(player);
                true
            });
            after.defending_players.retain(|player| *player != leaving);
            for player in given {
                crate::game::ninjutsu::add_defending_player(after, player);
            }
        }
    }
}

/// The same for a card that moves before it attacks: an entry whose
/// controller chooses the defender holds the first one who stays.
fn redirect_entries(
    view: &MagicEngine,
    mutations: &mut [ResolutionMutation],
    leaving: PlayerId,
    chooses: bool,
) {
    let redirect = |entry: &mut AttackingEntry| {
        if entry.defending_player != leaving {
            return;
        }
        if let Some(player) = view
            .legal_defenders(entry.controller)
            .into_iter()
            .find(|player| *player != leaving)
        {
            entry.defender = TargetRef::Player(player);
            entry.defending_player = player;
        }
    };
    for mutation in mutations {
        let ResolutionMutation::ConditionalZoneMove(plan) = mutation else {
            continue;
        };
        if let ConditionalZoneMovePlan::Single { then, .. } = plan {
            for followup in then {
                if let ConditionalZoneMoveFollowup::EnterAttackingChosen(entry) = followup {
                    redirect(entry);
                } else if let ConditionalZoneMoveFollowup::EnterAttacking(entry) = followup
                    && chooses
                {
                    redirect(entry);
                }
            }
        } else if let ConditionalZoneMovePlan::Meld {
            attacking: Some(entry),
            ..
        } = plan
        {
            redirect(entry);
        }
    }
}

/// Whether the mutation changes nothing once the objects are out of it.
pub(in crate::game::resolution_evaluation) fn is_empty(mutation: &ResolutionMutation) -> bool {
    matches!(mutation, ResolutionMutation::Events(events) if events.is_empty())
        || matches!(mutation, ResolutionMutation::ZoneChanges(requests) if requests.is_empty())
}

pub(in crate::game::resolution_evaluation) fn retain(
    mutations: &mut Vec<ResolutionMutation>,
    gone: &BTreeSet<ObjectId>,
) {
    mutations.retain_mut(|mutation| match mutation {
        ResolutionMutation::ZoneChanges(requests) => {
            requests.retain(|request| !gone.contains(&request.object));
            true
        }
        ResolutionMutation::Events(events) => {
            events.retain(|event| {
                if let MagicEventKind::ObjectCreated { object, .. } = event {
                    !gone.contains(&object.id)
                } else {
                    true
                }
            });
            true
        }
        ResolutionMutation::ConditionalZoneMove(plan) => retain_plan(plan, gone),
        ResolutionMutation::EnterAttacking { target, .. }
        | ResolutionMutation::ReturnTransformed { target, .. }
        | ResolutionMutation::ApplyMovedObjectEffects { target, .. } => !gone.contains(target),
        ResolutionMutation::RevealKnowledge(_)
        | ResolutionMutation::Library(_)
        | ResolutionMutation::Reveal(_)
        | ResolutionMutation::MiracleReveal(_)
        | ResolutionMutation::Draw(_)
        | ResolutionMutation::RandomDiscard(_)
        | ResolutionMutation::ReleaseLinkedExiles { .. }
        | ResolutionMutation::CaptureTurnStart(_)
        | ResolutionMutation::CompleteOpeningRound => true,
    });
}

/// Whether the plan stays once the objects are out of it.
fn retain_plan(plan: &mut ConditionalZoneMovePlan, gone: &BTreeSet<ObjectId>) -> bool {
    match plan {
        ConditionalZoneMovePlan::Meld { requests, .. } => requests
            .iter()
            .all(|request| !gone.contains(&request.object)),
        ConditionalZoneMovePlan::Single { request, then } => {
            for followup in then {
                if let ConditionalZoneMoveFollowup::ZoneChanges(requests) = followup {
                    requests.retain(|request| !gone.contains(&request.object));
                }
            }
            !gone.contains(&request.object)
        }
        ConditionalZoneMovePlan::BatchWithDraws { requests } => {
            requests.retain(|(request, _)| !gone.contains(&request.object));
            true
        }
        ConditionalZoneMovePlan::BatchWithControlLoss { requests, .. } => {
            requests.retain(|request| !gone.contains(&request.object));
            true
        }
        ConditionalZoneMovePlan::AuraReanimation { request, .. } => request
            .as_ref()
            .is_none_or(|request| !gone.contains(&request.object)),
        ConditionalZoneMovePlan::AttachOnEntry { request, .. } => !gone.contains(&request.object),
        ConditionalZoneMovePlan::NoteLinkedExilePayment { exile, .. } => exile
            .as_ref()
            .is_none_or(|(request, _)| !gone.contains(&request.object)),
        ConditionalZoneMovePlan::ConsultLibrary { .. } => true,
    }
}
