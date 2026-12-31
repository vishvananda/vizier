//! The host of an Aura that enters without being cast (CR 303.4f, 303.4g).
//! Every host is chosen before the batch moves, so an Aura cannot choose
//! something that enters with it. An answer is stored where a defender answer
//! is: both name the player or object that one entrant is given as it enters.
//! An effect can also describe the hosts for an Aura or Equipment card
//! ("attached to a creature you control").
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_content_magic::{AbilityDefId, AbilityTrait};
use vizier_core::{ObjectId, PlayerId};

use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicEngine, PendingTargetGroup, Target};
use crate::state::{
    CardSubstrate, ConditionalZoneMoveFollowup, ConditionalZoneMovePlan, EntryIntegerInstruction,
    MagicEventKind, ObjectRole, ObjectState, RelationEndpoint, RelationKind, ResolutionMutation,
    StackChoices, TargetRef, ZoneChangeRequest, ZoneDestination, ZoneKind,
};

/// One entrant that may need a host.
enum Entrant<'a> {
    Move(&'a ZoneChangeRequest, Option<&'a crate::state::EffectState>),
    /// The events up to and with the creation.
    Created(Vec<&'a MagicEventKind>),
}

/// The player who chooses, and what that player can choose.
struct Domain {
    object: ObjectId,
    player: PlayerId,
    hosts: Vec<Target>,
}

/// The move requests of one mutation. A plan that states its host is left out.
fn requests(mutation: &ResolutionMutation) -> Vec<&ZoneChangeRequest> {
    match mutation {
        ResolutionMutation::ZoneChanges(requests) => requests.iter().collect(),
        ResolutionMutation::ConditionalZoneMove(plan) => match plan {
            ConditionalZoneMovePlan::Single { request, then } => {
                let mut result = vec![request];
                for followup in then {
                    match followup {
                        ConditionalZoneMoveFollowup::ZoneChanges(requests) => {
                            result.extend(requests);
                        }
                        ConditionalZoneMoveFollowup::ReturnTransformed { .. }
                        | ConditionalZoneMoveFollowup::EnterAttacking(_)
                        | ConditionalZoneMoveFollowup::EnterAttackingChosen(_)
                        | ConditionalZoneMoveFollowup::Draw(_)
                        | ConditionalZoneMoveFollowup::ReleaseLinkedExiles { .. }
                        | ConditionalZoneMoveFollowup::ApplyMovedObjectEffects { .. } => {}
                    }
                }
                result
            }
            ConditionalZoneMovePlan::BatchWithDraws { requests } => {
                requests.iter().map(|(request, _)| request).collect()
            }
            ConditionalZoneMovePlan::BatchWithControlLoss { requests, .. } => {
                requests.iter().collect()
            }
            // These state the host, or move nothing onto the battlefield.
            ConditionalZoneMovePlan::AttachOnEntry { .. }
            | ConditionalZoneMovePlan::AuraReanimation { .. }
            | ConditionalZoneMovePlan::Meld { .. }
            | ConditionalZoneMovePlan::NoteLinkedExilePayment { .. }
            | ConditionalZoneMovePlan::ConsultLibrary { .. } => Vec::new(),
        },
        ResolutionMutation::Events(_)
        | ResolutionMutation::EnterAttacking { .. }
        | ResolutionMutation::RevealKnowledge(_)
        | ResolutionMutation::Library(_)
        | ResolutionMutation::Reveal(_)
        | ResolutionMutation::MiracleReveal(_)
        | ResolutionMutation::Draw(_)
        | ResolutionMutation::RandomDiscard(_)
        | ResolutionMutation::ReleaseLinkedExiles { .. }
        | ResolutionMutation::ApplyMovedObjectEffects { .. }
        | ResolutionMutation::CaptureTurnStart(_)
        | ResolutionMutation::ReturnTransformed { .. }
        | ResolutionMutation::CompleteOpeningRound => Vec::new(),
    }
}

fn is_aura_ability(view: &MagicEngine, ability: AbilityDefId) -> bool {
    view.pack
        .catalog()
        .ability(ability)
        .is_some_and(|ability| ability.traits.contains(&AbilityTrait::AuraSpell))
}

/// A test on printed facts, before the preview that decides.
fn may_be_aura(view: &MagicEngine, object: &ObjectState) -> bool {
    let Some(card) = object.representation.card_like() else {
        return false;
    };
    if let Some(copy) = &card.copy {
        return copy
            .copiable
            .abilities
            .iter()
            .any(|&ability| is_aura_ability(view, ability));
    }
    match &card.substrate {
        CardSubstrate::Opaque { .. } => false,
        CardSubstrate::Components { definition, .. }
        | CardSubstrate::Virtual { definition, .. } => {
            view.pack.is_aura(*definition) || view.pack.is_aura_face(card.face.face)
        }
        CardSubstrate::Token { definition, .. } => {
            view.pack.catalog().token(*definition).is_some_and(|token| {
                token
                    .abilities
                    .iter()
                    .any(|&ability| is_aura_ability(view, ability))
            })
        }
    }
}

/// The controller of a move that can put an unhosted Aura onto the battlefield.
fn moved_controller(
    view: &MagicEngine,
    request: &ZoneChangeRequest,
    gains_enchant: bool,
) -> Option<PlayerId> {
    if request.entry_host.is_some() || matches!(request.face_down, Some(Some(_))) {
        return None;
    }
    let ZoneDestination::Move {
        location,
        role,
        copy,
        face,
        ..
    } = &request.destination
    else {
        return None;
    };
    let ObjectRole::Permanent(permanent) = role.as_ref() else {
        return None;
    };
    if *location != view.location(ZoneKind::Battlefield, None) {
        return None;
    }
    let object = view.state.objects().get(request.object)?;
    // A resolving Aura spell attaches to its target.
    if matches!(object.role, ObjectRole::Spell(_) | ObjectRole::Permanent(_)) {
        return None;
    }
    // The effect describes the hosts: an Equipment takes one too.
    if gains_enchant || request.entry_host_among.is_some() {
        return Some(permanent.base_controller);
    }
    let possible = copy.as_ref().map_or_else(
        || may_be_aura(view, object) || face.is_some_and(|face| view.pack.is_aura_face(face)),
        |copy| {
            copy.copiable
                .abilities
                .iter()
                .any(|&ability| is_aura_ability(view, ability))
        },
    );
    possible.then_some(permanent.base_controller)
}

/// An entry effect is locked to a successor that has no object yet.
fn enchant_grant(view: &MagicEngine, effect: &crate::state::EffectState) -> Option<ObjectId> {
    use crate::state::{AffectedSetPolicy, EffectKind, ObjectReference, TypedValue};
    let EffectKind::Continuous(continuous) = &effect.kind else {
        return None;
    };
    let AffectedSetPolicy::Locked(affected) = &continuous.affected else {
        return None;
    };
    let [ObjectReference::Live(arriving)] = affected.as_slice() else {
        return None;
    };
    let enchant = effect.captured.iter().any(
        |value| matches!(value, TypedValue::AbilityDefinition(id) if is_aura_ability(view, *id)),
    );
    (enchant && view.state.objects().get(*arriving).is_none()).then_some(*arriving)
}

/// Every entrant that may need a host, with its chooser.
fn entrants<'a>(
    view: &MagicEngine,
    mutations: &'a [ResolutionMutation],
) -> Result<Vec<(Entrant<'a>, ObjectId, PlayerId)>, EngineFault> {
    let mut grants = std::collections::BTreeMap::new();
    let mut attached = BTreeSet::new();
    for mutation in mutations {
        let ResolutionMutation::Events(events) = mutation else {
            continue;
        };
        for event in events {
            if let MagicEventKind::EffectCreated(effect) = event
                && let Some(object) = enchant_grant(view, effect)
            {
                grants.insert(object, effect.as_ref());
            }
            if let MagicEventKind::RelationCreated(relation) = event
                && relation.kind == RelationKind::Attachment
                && let RelationEndpoint::Object(object) = relation.from
            {
                attached.insert(object);
            }
        }
    }
    let mut result = Vec::new();
    let mut prefix = Vec::new();
    for mutation in mutations {
        for request in requests(mutation) {
            let Some(player) = moved_controller(view, request, !grants.is_empty()) else {
                continue;
            };
            let effect = if grants.is_empty() {
                None
            } else {
                let batch = view.rules_query().proposed_move(request)?;
                crate::game::aura_entry::arrival(&batch, request.object)
                    .and_then(|object| grants.get(&object).copied())
            };
            result.push((Entrant::Move(request, effect), request.object, player));
        }
        let ResolutionMutation::Events(events) = mutation else {
            continue;
        };
        for event in events {
            prefix.push(event);
            if let MagicEventKind::ObjectCreated { object, .. } = event
                && !attached.contains(&object.id)
                && let ObjectRole::Permanent(permanent) = &object.role
                && may_be_aura(view, object)
            {
                result.push((
                    Entrant::Created(prefix.clone()),
                    object.id,
                    permanent.base_controller,
                ));
            }
        }
    }
    Ok(result)
}

/// An object that leaves its zone in the same batch cannot be a host.
fn moving(mutations: &[ResolutionMutation]) -> BTreeSet<ObjectId> {
    mutations
        .iter()
        .flat_map(requests)
        .map(|request| request.object)
        .collect()
}

/// The preview and legality test of one entrant, or `None` for no Aura.
fn domain(
    view: &MagicEngine,
    entrant: &Entrant<'_>,
    object: ObjectId,
    player: PlayerId,
    moving: &BTreeSet<ObjectId>,
) -> Result<Option<Domain>, EngineFault> {
    let hosts = match entrant {
        Entrant::Move(request, effect) => crate::game::aura_entry::hosts_with_changes(
            view,
            request,
            effect.map_or(&[][..], std::slice::from_ref),
        )?,
        Entrant::Created(events) => crate::game::aura_entry::created_hosts(
            view,
            events.iter().map(|&event| event.clone()).collect(),
            object,
        )?,
    };
    let Some(mut hosts) = hosts else {
        return Ok(None);
    };
    hosts.retain(|host| !matches!(host, Target::Object(object) if moving.contains(object)));
    if hosts.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    Ok(Some(Domain {
        object,
        player,
        hosts,
    }))
}

/// The first entrant whose controller has a choice to make. One domain read
/// for each unhosted Aura entrant of the bounded batch.
fn pending(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Result<Option<Domain>, EngineFault> {
    let entrants = entrants(view, &request.mutations)?;
    if entrants.is_empty() {
        return Ok(None);
    }
    let moving = moving(&request.mutations);
    let face_down = super::turned_face_down(&request.mutations);
    for (entrant, object, player) in entrants {
        if face_down.contains(&object) {
            continue;
        }
        if let Some(domain) = domain(view, &entrant, object, player, &moving)?
            && domain.hosts.len() > 1
        {
            return Ok(Some(domain));
        }
    }
    Ok(None)
}

/// The Aura of the next host question.
pub(super) fn entrant(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Result<Option<ObjectId>, EngineFault> {
    Ok(pending(view, request)?.map(|domain| domain.object))
}

pub(super) fn open(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Result<bool, EngineFault> {
    pending(view, request).map(|domain| domain.is_some())
}

fn group(hosts: Vec<Target>) -> PendingTargetGroup {
    PendingTargetGroup {
        id: 1,
        minimum: 1,
        maximum: 1,
        ordered: false,
        allow_repeated: false,
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
        legal_targets: hosts,
    }
}

pub(super) fn stage(
    view: &MagicEngine,
    request: &EntryIntegerInstruction,
) -> Result<Option<(PlayerId, InFlightStage)>, EngineFault> {
    Ok(pending(view, request)?.map(|domain| {
        (
            domain.player,
            InFlightStage::Targets {
                groups: vec![group(domain.hosts)],
                choices: StackChoices::default(),
            },
        )
    }))
}

pub(super) fn validate(
    view: &MagicEngine,
    cursor: &InFlightAction,
    request: &EntryIntegerInstruction,
) -> Result<(), EngineFault> {
    let (player, stage) = stage(view, request)?.ok_or(EngineFault::InvalidInFlightCursor)?;
    if cursor.stage != stage || cursor.decision_player != player {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

/// The requests of one mutation, to store a host on one of them.
fn request_mut(
    mutation: &mut ResolutionMutation,
    object: ObjectId,
) -> Option<&mut ZoneChangeRequest> {
    let found = |request: &&mut ZoneChangeRequest| request.object == object;
    match mutation {
        ResolutionMutation::ZoneChanges(requests) => requests.iter_mut().find(found),
        ResolutionMutation::ConditionalZoneMove(plan) => match plan {
            ConditionalZoneMovePlan::Single { request, then } => {
                if request.object == object {
                    return Some(request);
                }
                for followup in then {
                    match followup {
                        ConditionalZoneMoveFollowup::ZoneChanges(requests) => {
                            if let Some(request) = requests.iter_mut().find(found) {
                                return Some(request);
                            }
                        }
                        ConditionalZoneMoveFollowup::ReturnTransformed { .. }
                        | ConditionalZoneMoveFollowup::EnterAttacking(_)
                        | ConditionalZoneMoveFollowup::EnterAttackingChosen(_)
                        | ConditionalZoneMoveFollowup::Draw(_)
                        | ConditionalZoneMoveFollowup::ReleaseLinkedExiles { .. }
                        | ConditionalZoneMoveFollowup::ApplyMovedObjectEffects { .. } => {}
                    }
                }
                None
            }
            ConditionalZoneMovePlan::BatchWithDraws { requests } => {
                requests.iter_mut().map(|(request, _)| request).find(found)
            }
            ConditionalZoneMovePlan::BatchWithControlLoss { requests, .. } => {
                requests.iter_mut().find(found)
            }
            ConditionalZoneMovePlan::AttachOnEntry { .. }
            | ConditionalZoneMovePlan::AuraReanimation { .. }
            | ConditionalZoneMovePlan::Meld { .. }
            | ConditionalZoneMovePlan::NoteLinkedExilePayment { .. }
            | ConditionalZoneMovePlan::ConsultLibrary { .. } => None,
        },
        ResolutionMutation::Events(_)
        | ResolutionMutation::EnterAttacking { .. }
        | ResolutionMutation::RevealKnowledge(_)
        | ResolutionMutation::Library(_)
        | ResolutionMutation::Reveal(_)
        | ResolutionMutation::MiracleReveal(_)
        | ResolutionMutation::Draw(_)
        | ResolutionMutation::RandomDiscard(_)
        | ResolutionMutation::ReleaseLinkedExiles { .. }
        | ResolutionMutation::ApplyMovedObjectEffects { .. }
        | ResolutionMutation::CaptureTurnStart(_)
        | ResolutionMutation::ReturnTransformed { .. }
        | ResolutionMutation::CompleteOpeningRound => None,
    }
}

/// Give one entrant its host. A moved card carries it on its request. A token
/// takes an attachment after its creation, in the same event group.
fn assign(
    view: &MagicEngine,
    mutations: &mut [ResolutionMutation],
    object: ObjectId,
    host: Target,
) -> Result<(), EngineFault> {
    let host = match host {
        Target::Object(object) => TargetRef::Object(object),
        Target::Player(player) => TargetRef::Player(player),
    };
    give(view, mutations, object, &host)?;
    crate::game::aura_entry::number_planned_relations(view, mutations)
}

fn give(
    view: &MagicEngine,
    mutations: &mut [ResolutionMutation],
    object: ObjectId,
    host: &TargetRef,
) -> Result<(), EngineFault> {
    for mutation in mutations {
        if let Some(request) = request_mut(mutation, object) {
            request.entry_host = Some(host.clone());
            return Ok(());
        }
        let ResolutionMutation::Events(events) = mutation else {
            continue;
        };
        let created = events.iter().any(|event| {
            matches!(event, MagicEventKind::ObjectCreated { object: created, .. }
                if created.id == object)
        });
        if created {
            events.push(token_attachment(view, object, host)?);
            return Ok(());
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

/// The identity of the relation is set when the whole plan is numbered.
fn token_attachment(
    view: &MagicEngine,
    aura: ObjectId,
    host: &TargetRef,
) -> Result<MagicEventKind, EngineFault> {
    match host {
        TargetRef::Object(host) => {
            crate::game::aura_resolution::attachment_event(view, aura, *host)
        }
        TargetRef::Player(player) => {
            crate::game::aura_resolution::player_attachment_event(view, aura, *player)
        }
        TargetRef::Team(_) => Err(EngineFault::InvalidResolutionEffect),
    }
}

pub(super) fn answer(
    view: &MagicEngine,
    request: &mut EntryIntegerInstruction,
    target: TargetRef,
) -> Result<(), EngineFault> {
    let domain = pending(view, request)?.ok_or(EngineFault::InvalidInFlightCursor)?;
    let host = match &target {
        TargetRef::Object(object) => Target::Object(*object),
        TargetRef::Player(player) => Target::Player(*player),
        TargetRef::Team(_) => return Err(EngineFault::InvalidInFlightTargets),
    };
    if !domain.hosts.contains(&host) {
        return Err(EngineFault::InvalidInFlightTargets);
    }
    assign(view, &mut request.mutations, domain.object, host)?;
    request.defenders.push((domain.object, target));
    Ok(())
}

/// Keep a card with no legal host in its zone (CR 303.4g). The rest of its
/// plan that does not read the arrival still happens.
fn remain(mutations: &mut Vec<ResolutionMutation>, object: ObjectId) {
    let mut index = 0;
    while index < mutations.len() {
        match &mut mutations[index] {
            ResolutionMutation::ZoneChanges(requests) => {
                requests.retain(|request| request.object != object);
            }
            ResolutionMutation::ConditionalZoneMove(plan) => match plan {
                ConditionalZoneMovePlan::Single { request, then } if request.object == object => {
                    let rest = std::mem::take(then)
                        .into_iter()
                        .filter_map(|followup| match followup {
                            ConditionalZoneMoveFollowup::ZoneChanges(requests) => {
                                Some(ResolutionMutation::ZoneChanges(requests))
                            }
                            ConditionalZoneMoveFollowup::Draw(draw) => {
                                Some(ResolutionMutation::Draw(draw))
                            }
                            ConditionalZoneMoveFollowup::ReleaseLinkedExiles { source, actor } => {
                                Some(ResolutionMutation::ReleaseLinkedExiles { source, actor })
                            }
                            // These act on the arrival, which did not happen.
                            ConditionalZoneMoveFollowup::ReturnTransformed { .. }
                            | ConditionalZoneMoveFollowup::EnterAttacking(_)
                            | ConditionalZoneMoveFollowup::EnterAttackingChosen(_)
                            | ConditionalZoneMoveFollowup::ApplyMovedObjectEffects { .. } => None,
                        })
                        .collect::<Vec<_>>();
                    let followups = rest.len();
                    mutations.splice(index..=index, rest);
                    // The followups name other objects.
                    index += followups;
                    continue;
                }
                ConditionalZoneMovePlan::Single { then, .. } => {
                    for followup in then {
                        match followup {
                            ConditionalZoneMoveFollowup::ZoneChanges(requests) => {
                                requests.retain(|request| request.object != object);
                            }
                            ConditionalZoneMoveFollowup::ReturnTransformed { .. }
                            | ConditionalZoneMoveFollowup::EnterAttacking(_)
                            | ConditionalZoneMoveFollowup::EnterAttackingChosen(_)
                            | ConditionalZoneMoveFollowup::Draw(_)
                            | ConditionalZoneMoveFollowup::ReleaseLinkedExiles { .. }
                            | ConditionalZoneMoveFollowup::ApplyMovedObjectEffects { .. } => {}
                        }
                    }
                }
                ConditionalZoneMovePlan::BatchWithDraws { requests } => {
                    requests.retain(|(request, _)| request.object != object);
                }
                ConditionalZoneMovePlan::BatchWithControlLoss { requests, .. } => {
                    requests.retain(|request| request.object != object);
                }
                ConditionalZoneMovePlan::AttachOnEntry { .. }
                | ConditionalZoneMovePlan::AuraReanimation { .. }
                | ConditionalZoneMovePlan::Meld { .. }
                | ConditionalZoneMovePlan::NoteLinkedExilePayment { .. }
                | ConditionalZoneMovePlan::ConsultLibrary { .. } => {}
            },
            ResolutionMutation::Events(_)
            | ResolutionMutation::EnterAttacking { .. }
            | ResolutionMutation::RevealKnowledge(_)
            | ResolutionMutation::Library(_)
            | ResolutionMutation::Reveal(_)
            | ResolutionMutation::MiracleReveal(_)
            | ResolutionMutation::Draw(_)
            | ResolutionMutation::RandomDiscard(_)
            | ResolutionMutation::ReleaseLinkedExiles { .. }
            | ResolutionMutation::ApplyMovedObjectEffects { .. }
            | ResolutionMutation::CaptureTurnStart(_)
            | ResolutionMutation::ReturnTransformed { .. }
            | ResolutionMutation::CompleteOpeningRound => {}
        }
        index += 1;
    }
    // A move of nothing is not a mutation.
    mutations.retain(|mutation| !emptied(mutation));
}

fn emptied(mutation: &ResolutionMutation) -> bool {
    match mutation {
        ResolutionMutation::ZoneChanges(requests) => requests.is_empty(),
        ResolutionMutation::ConditionalZoneMove(plan) => match plan {
            ConditionalZoneMovePlan::BatchWithDraws { requests } => requests.is_empty(),
            ConditionalZoneMovePlan::BatchWithControlLoss { requests, .. } => requests.is_empty(),
            ConditionalZoneMovePlan::Single { .. }
            | ConditionalZoneMovePlan::AttachOnEntry { .. }
            | ConditionalZoneMovePlan::AuraReanimation { .. }
            | ConditionalZoneMovePlan::Meld { .. }
            | ConditionalZoneMovePlan::NoteLinkedExilePayment { .. }
            | ConditionalZoneMovePlan::ConsultLibrary { .. } => false,
        },
        ResolutionMutation::Events(_)
        | ResolutionMutation::EnterAttacking { .. }
        | ResolutionMutation::RevealKnowledge(_)
        | ResolutionMutation::Library(_)
        | ResolutionMutation::Reveal(_)
        | ResolutionMutation::MiracleReveal(_)
        | ResolutionMutation::Draw(_)
        | ResolutionMutation::RandomDiscard(_)
        | ResolutionMutation::ReleaseLinkedExiles { .. }
        | ResolutionMutation::ApplyMovedObjectEffects { .. }
        | ResolutionMutation::CaptureTurnStart(_)
        | ResolutionMutation::ReturnTransformed { .. }
        | ResolutionMutation::CompleteOpeningRound => false,
    }
}

/// Settle the entrants that leave no choice: one legal host is given, and a
/// moved card with none stays where it is. A token with none was never planned.
/// An open choice is left for its question.
pub(super) fn settle(
    view: &MagicEngine,
    mutations: &mut Vec<ResolutionMutation>,
) -> Result<(), EngineFault> {
    let entrants = entrants(view, mutations)?;
    if entrants.is_empty() {
        return Ok(());
    }
    let moving = moving(mutations);
    let face_down = super::turned_face_down(mutations);
    let mut decided = Vec::new();
    let mut cancelled = Vec::new();
    for (entrant, object, player) in entrants {
        if face_down.contains(&object) {
            continue;
        }
        let token = matches!(entrant, Entrant::Created(_));
        let Some(domain) = domain(view, &entrant, object, player, &moving)? else {
            continue;
        };
        match domain.hosts.as_slice() {
            [] if token => return Err(EngineFault::UnsupportedSpellProgram),
            [] => {
                if let Entrant::Move(_, Some(effect)) = entrant {
                    cancelled.push(effect.id);
                }
                decided.push((domain.object, None));
            }
            [host] => decided.push((domain.object, Some(*host))),
            [_, _, ..] => {}
        }
    }
    // The arrival did not happen. Never leave an effect targeting a
    // future arena slot when the card stays in its graveyard.
    if !cancelled.is_empty() {
        mutations.retain_mut(|mutation| {
            if let ResolutionMutation::Events(events) = mutation {
                events.retain(|event| {
                    !matches!(event, MagicEventKind::EffectCreated(effect) if cancelled.contains(&effect.id))
                });
                return !events.is_empty();
            }
            true
        });
    }
    for (object, host) in decided {
        match host {
            Some(host) => assign(view, mutations, object, host)?,
            None => remain(mutations, object),
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "resolution_evaluation_entry_host_tests.rs"]
mod tests;
