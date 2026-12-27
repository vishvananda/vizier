//! Costs that name the object that granted the ability: "Sacrifice
//! Deconstruction Hammer", "Unattach Leonin Bola", "Tap Fishing Pole" and
//! "Exile The Dominion Bracelet" (rules 113.7a, 701.3d, 701.13a, 701.21a and
//! 701.26a). The rules name the object, so the payer chooses nothing. The
//! grant of the activated ability fixes it, one instance for each grant.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AdditionalCostDefinition, TargetPredicate};
use vizier_core::{ObjectId, PlayerId};

use super::super::{MagicEngine, activation::grant_origin, in_flight::InFlightSubject};
use crate::state::{
    MagicEventKind, ObjectReference, RelationEndpoint, RelationKind, TargetRef, ZoneChangeRequest,
    ZoneMoveReason,
};

/// Whether a cost names the granting object, so that each grant of the ability
/// is a separate instance.
pub(in crate::game) fn names_grantor(costs: &[AdditionalCostDefinition]) -> bool {
    costs.iter().any(|cost| {
        matches!(
            cost,
            AdditionalCostDefinition::SacrificeGrantingObject
                | AdditionalCostDefinition::UnattachGrantingObject
                | AdditionalCostDefinition::TapGrantingObject
                | AdditionalCostDefinition::ExileGrantingObject
        )
    })
}

/// The granting object of the activation that `subject` announces.
fn grantor(engine: &MagicEngine, subject: InFlightSubject) -> Option<(ObjectId, ObjectId)> {
    let InFlightSubject::ActivatedAbility(activation) = subject else {
        return None;
    };
    let ability = engine.ability_for_subject(subject)?;
    let ObjectReference::Live(origin) = grant_origin::origin(engine, activation, ability)? else {
        return None;
    };
    Some((origin, activation.source))
}

/// The object to sacrifice, while the payer can sacrifice it.
fn sacrificed(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Option<ObjectId> {
    let (origin, _) = grantor(engine, subject)?;
    engine
        .sacrifice_cost_object_matches(player, subject, &TargetPredicate::Permanent, origin)
        .then_some(origin)
}

/// The granting object, while it is attached to the object with the ability.
fn attached(engine: &MagicEngine, subject: InFlightSubject) -> Option<ObjectId> {
    let (origin, source) = grantor(engine, subject)?;
    (engine.rules_query().attached_object(origin) == Some(source)).then_some(origin)
}

/// The granting object while it can become tapped. A cost is paid by
/// carrying out its instruction, so the payer need not control the object
/// (rule 118.1).
fn tappable(engine: &MagicEngine, subject: InFlightSubject) -> Option<ObjectId> {
    let (origin, _) = grantor(engine, subject)?;
    (!engine.selected_mana_activation_disposes(origin) && engine.can_still_tap_for_cost(origin))
        .then_some(origin)
}

/// The tap of the granting object.
pub(in crate::game) fn tap(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Option<MagicEventKind> {
    let object = tappable(engine, subject)?;
    engine
        .set_tapped_mutation(&TargetRef::Object(object), true, Some(player))
        .ok()?
}

/// The exile of the granting object as a zone change. The payer need not
/// control it (rule 118.1).
pub(in crate::game) fn exile(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> Option<ZoneChangeRequest> {
    let (object, _) = grantor(engine, subject)?;
    Some(engine.additional_cost_exile_move(object))
}

pub(in crate::game) fn can_pay(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    cost: &AdditionalCostDefinition,
) -> bool {
    if matches!(cost, AdditionalCostDefinition::UnattachGrantingObject) {
        attached(engine, subject).is_some()
    } else if matches!(cost, AdditionalCostDefinition::TapGrantingObject) {
        tappable(engine, subject).is_some()
    } else if matches!(cost, AdditionalCostDefinition::ExileGrantingObject) {
        grantor(engine, subject).is_some()
    } else {
        sacrificed(engine, player, subject).is_some()
    }
}

/// The sacrifice of the granting object as a zone change.
pub(in crate::game) fn sacrifice(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
) -> Option<ZoneChangeRequest> {
    let object = sacrificed(engine, player, subject)?;
    let owner = engine.owner(object)?;
    Some(
        engine
            .additional_cost_move(object, owner)
            .with_reason(ZoneMoveReason::Sacrifice),
    )
}

/// The removal of the attachment. One pass over the relations.
pub(in crate::game) fn unattach(
    engine: &MagicEngine,
    subject: InFlightSubject,
) -> Option<MagicEventKind> {
    let object = attached(engine, subject)?;
    engine.state.relations().iter().find_map(|(id, relation)| {
        (relation.kind == RelationKind::Attachment
            && matches!(relation.from, RelationEndpoint::Object(member) if member == object))
        .then(|| MagicEventKind::RelationRemoved {
            relation: id,
            before: relation.clone(),
        })
    })
}
