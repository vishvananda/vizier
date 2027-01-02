//! One read per `ObjectStateFact`, from facts that the engine holds.
//!
//! `None` is an unknown object, or last known information that does not keep
//! the fact.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::cast_costs::PaidCost;
use vizier_content_magic::{SubtypeId, TypeList};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ObjectStateFact;

use super::RulesQuery;
use crate::game::evaluator::RuntimeQueries;
use crate::state::characteristics::{
    recorded_object_state, settled_object_state, turn_object_state,
};
use crate::state::{
    LastKnownId, LastKnownState, ObjectReference, RelationEndpoint, RelationKind, goaders,
};

/// Whether an effect or a static ability goads the creature.
fn goaded(query: &RulesQuery<'_>, object: ObjectId) -> Option<bool> {
    let goaders = goaders(
        query.state,
        query.pack.catalog(),
        query.characteristic_rules,
        object,
    )
    .ok()?;
    Some(!goaders.is_empty())
}

/// Whether last known information keeps a relation of this kind.
fn kept(query: &RulesQuery<'_>, id: LastKnownId, kind: RelationKind) -> Option<bool> {
    let snapshot = query.last_known(id)?;
    Some(
        snapshot
            .relations
            .iter()
            .any(|relation| relation.kind == kind),
    )
}

pub(super) fn holds(
    query: &RulesQuery<'_>,
    reference: &ObjectReference,
    fact: ObjectStateFact,
) -> Option<bool> {
    let Some(object) = query.reference_object(reference) else {
        // A token that has not entered has no object and no record (rule
        // 614.12): it was not cast, and nothing was paid for it.
        return matches!(reference, ObjectReference::Live(id) if query.entering_spell() == Some(*id))
            .then_some(false);
    };
    match fact {
        ObjectStateFact::Nameless => query
            .object_card_names(reference)
            .map(|names| names == [None, None]),
        ObjectStateFact::Commander
        | ObjectStateFact::OnBattlefield
        | ObjectStateFact::FaceDown
        | ObjectStateFact::Suspected
        | ObjectStateFact::Harnessed
        | ObjectStateFact::Prepared
        | ObjectStateFact::Renowned
        | ObjectStateFact::Monstrous
        | ObjectStateFact::Saddled
        | ObjectStateFact::OneTarget => recorded_object_state(query.state, object, fact),
        ObjectStateFact::RingBearer => match reference {
            ObjectReference::Live(_) => recorded_object_state(query.state, object, fact),
            // A departed creature was a Ring-bearer if its last known
            // information says so.
            ObjectReference::LastKnown(id) => kept(query, *id, RelationKind::RingBearer),
        },
        // Last known information keeps the attack mark and the time of the
        // entry, and the damage records follow the object to it.
        ObjectStateFact::EnteredThisTurn
        | ObjectStateFact::AttackedThisTurn
        | ObjectStateFact::TurnedFaceUpThisTurn
        | ObjectStateFact::WasDealtDamageThisTurn
        | ObjectStateFact::WasDealtNoncombatDamageThisTurn
        | ObjectStateFact::DealtDamageThisTurn
        | ObjectStateFact::HasDealtDamage => {
            turn_object_state(query.state, object, reference, fact)
        }
        // Last known information keeps what was attached (rule 603.10a).
        ObjectStateFact::Enchanted => attached_subtype(query, reference, "Aura"),
        ObjectStateFact::Equipped => attached_subtype(query, reference, "Equipment"),
        ObjectStateFact::Blocked
        | ObjectStateFact::Unblocked
        | ObjectStateFact::PutIntoGraveyardThisTurn
        | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
        | ObjectStateFact::MilledThisTurn
        | ObjectStateFact::DiscardedThisTurn
        | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
        | ObjectStateFact::AttackingAlone => {
            // A departed object keeps no combat role, attachment types or
            // place in a graveyard.
            let ObjectReference::Live(object) = reference else {
                return None;
            };
            settled_object_state(
                query.state,
                query.pack.catalog(),
                query.characteristic_rules,
                *object,
                fact,
            )
            .ok()?
        }
        ObjectStateFact::PowerBelowToughness | ObjectStateFact::PowerEqualsToughness => {
            let (power, toughness) = match reference {
                ObjectReference::Live(id) => {
                    let current = query.current_characteristics_shared(*id).ok()?;
                    (current.power, current.toughness)
                }
                ObjectReference::LastKnown(id) => {
                    let known = query.last_known(*id)?;
                    (known.characteristics.power, known.characteristics.toughness)
                }
            };
            // An object with no power or toughness has neither relation.
            Some(power.zip(toughness).is_some_and(|(power, toughness)| {
                if fact == ObjectStateFact::PowerBelowToughness {
                    power.get() < toughness.get()
                } else {
                    power.get() == toughness.get()
                }
            }))
        }
        ObjectStateFact::PowerAboveBase | ObjectStateFact::PowerDiffersFromBase => {
            let (power, base) = match reference {
                ObjectReference::Live(id) => {
                    let current = query.current_characteristics_shared(*id).ok()?;
                    (current.power, current.base_power_toughness().0)
                }
                ObjectReference::LastKnown(id) => {
                    let known = &query.last_known(*id)?.characteristics;
                    (known.power, known.base_power_toughness().0)
                }
            };
            Some(power.is_some_and(|power| {
                if fact == ObjectStateFact::PowerAboveBase {
                    power.get() > base
                } else {
                    power.get() != base
                }
            }))
        }
        // A departed object is under no one's control and keeps no damage.
        ObjectStateFact::ControlledSinceTurnBegan => {
            let ObjectReference::Live(id) = reference else {
                return None;
            };
            Some(query.controller(*id).is_some_and(|controller| {
                query.continuously_controlled_since_turn_start(*id, controller)
            }))
        }
        ObjectStateFact::Damaged => {
            if !matches!(reference, ObjectReference::Live(_)) {
                return None;
            }
            Some(matches!(
                &object.role,
                crate::state::ObjectRole::Permanent(permanent)
                    if permanent.damage.marked > crate::state::GameInt::ZERO
            ))
        }
        ObjectStateFact::Suspended => query.object_is_suspended(reference),
        // Only a permanent on the battlefield is goaded.
        ObjectStateFact::Goaded => match reference {
            ObjectReference::Live(id) => goaded(query, *id),
            // Its last known information keeps a relation for each goader.
            ObjectReference::LastKnown(id) => kept(query, *id, RelationKind::Goaded),
        },
        // The spell and its permanent keep the record (rule 702.33d). A card
        // has none, so it is not kicked.
        ObjectStateFact::Kicked => Some(crate::game::kicker_record::times_kicked(object) >= 1),
        ObjectStateFact::KickedTwice => Some(crate::game::kicker_record::times_kicked(object) >= 2),
        ObjectStateFact::Warped => Some(crate::game::cast_costs::paid(object, PaidCost::Warp)),
        ObjectStateFact::Bargained => {
            Some(crate::game::cast_costs::paid(object, PaidCost::Bargain))
        }
        ObjectStateFact::SpectaclePaid => {
            Some(crate::game::cast_costs::paid(object, PaidCost::Spectacle))
        }
        ObjectStateFact::TeamworkPaid => {
            Some(crate::game::cast_costs::paid(object, PaidCost::Teamwork))
        }
        ObjectStateFact::SurgePaid => Some(crate::game::cast_costs::paid(object, PaidCost::Surge)),
        ObjectStateFact::SneakPaid => Some(crate::game::cast_costs::paid(object, PaidCost::Sneak)),
        ObjectStateFact::EmergePaid => {
            Some(crate::game::cast_costs::paid(object, PaidCost::Emerge))
        }
        ObjectStateFact::MadnessPaid => {
            Some(crate::game::cast_costs::paid(object, PaidCost::Madness))
        }
        ObjectStateFact::ProwlPaid => Some(crate::game::cast_costs::paid(object, PaidCost::Prowl)),
        ObjectStateFact::WebSlingingPaid => {
            Some(crate::game::cast_costs::paid(object, PaidCost::WebSlinging))
        }
        ObjectStateFact::AlternativeCostPaid => Some(crate::game::cast_costs::paid(
            object,
            PaidCost::PrintedAlternative,
        )),
        ObjectStateFact::KickedWithFirst => {
            Some(crate::game::cast_costs::paid(object, PaidCost::FirstKicker))
        }
        ObjectStateFact::KickedWithSecond => Some(crate::game::cast_costs::paid(
            object,
            PaidCost::SecondKicker,
        )),
        // Only a foretold card in exile has this face-down status
        // (rule 702.143c).
        ObjectStateFact::Foretold => Some(
            object
                .representation
                .card_like()
                .is_some_and(|card| crate::game::foretell::foretold(card.face.face_down)),
        ),
        // An object that was no spell was not cast, so it did not escape
        // (rule 702.138b).
        ObjectStateFact::Escaped => Some(crate::game::cast_costs::paid(object, PaidCost::Escape)),
        // A card shows its Adventure in every zone (rule 715.2). The engine
        // does not keep it on a copy.
        ObjectStateFact::HasAdventure => {
            let card = object.representation.card_like()?;
            if card.copy.is_some() {
                return None;
            }
            // A face-down card has no characteristics (rule 406.3).
            if card.face.face_down.is_some() {
                return Some(false);
            }
            Some(card.card_definition().is_some_and(|definition| {
                crate::game::adventure_layout::shows_adventure(query.pack, definition)
            }))
        }
        ObjectStateFact::LandCouldProduceColorless => match reference {
            ObjectReference::Live(id) => crate::game::payment::qualification::could_produce(
                *query,
                *id,
                crate::state::ManaKind::Colorless,
            )
            .ok(),
            ObjectReference::LastKnown(_) => None,
        },
        // A permanent can also hold a protection grant outside its derived
        // ability list (rule 113.1 and rule 702.16).
        ObjectStateFact::NoAbilities => match reference {
            ObjectReference::Live(id) => {
                let current = query.current_characteristics_shared(*id).ok()?;
                if !current.abilities.is_empty() || !current.keywords.is_empty() {
                    return Some(false);
                }
                if matches!(&object.role, crate::state::ObjectRole::Permanent(_)) {
                    let grants = crate::state::characteristics::protection_grants(
                        query.state,
                        query.pack.catalog(),
                        query.characteristic_rules,
                        *id,
                    )
                    .ok()?;
                    return Some(grants.is_empty());
                }
                Some(true)
            }
            ObjectReference::LastKnown(id) => {
                let known = query.last_known(*id)?;
                Some(
                    known.characteristics.abilities.is_empty()
                        && known.characteristics.keywords.is_empty(),
                )
            }
        },
    }
}

/// Whether an attachment of this subtype is on the object, or was on it as it
/// last existed. Each attachment is read where it is now, or as it last was.
/// The work is linear in the relations of the object.
fn attached_subtype(
    query: &RulesQuery<'_>,
    reference: &ObjectReference,
    subtype: &str,
) -> Option<bool> {
    let ObjectReference::LastKnown(id) = reference else {
        let ObjectReference::Live(object) = reference else {
            return None;
        };
        let fact = if subtype == "Aura" {
            ObjectStateFact::Enchanted
        } else {
            ObjectStateFact::Equipped
        };
        return settled_object_state(
            query.state,
            query.pack.catalog(),
            query.characteristic_rules,
            *object,
            fact,
        )
        .ok()?;
    };
    let snapshot = query.last_known(*id)?;
    let Some(subtype) = query.pack.catalog().registries.subtypes.id_for(subtype) else {
        return Some(false);
    };
    for attachment in last_known_attachments(snapshot) {
        let (subtypes, _) = attachment_now(query, attachment)?;
        if subtypes.contains(&subtype) {
            return Some(true);
        }
    }
    Some(false)
}

/// The attachments that were on the object as it last existed. The work is
/// linear in the relations of the object.
fn last_known_attachments(snapshot: &LastKnownState) -> impl Iterator<Item = ObjectId> + '_ {
    let host = RelationEndpoint::Object(snapshot.object.id);
    snapshot.relations.iter().filter_map(move |relation| {
        if relation.kind == RelationKind::Attachment
            && relation.to == host
            && let RelationEndpoint::Object(attachment) = relation.from
        {
            Some(attachment)
        } else {
            None
        }
    })
}

/// The subtypes and the controller of an attachment, where it is now or as it
/// last was.
fn attachment_now(
    query: &RulesQuery<'_>,
    attachment: ObjectId,
) -> Option<(TypeList<SubtypeId>, Option<PlayerId>)> {
    if query.object(attachment).is_some() {
        let current = query.current_characteristics_shared(attachment).ok()?;
        return Some((current.type_line.subtypes.clone(), current.controller));
    }
    let gone = query.latest_last_known(attachment)?;
    let current = &query.last_known(gone)?.characteristics;
    Some((current.type_line.subtypes.clone(), current.controller))
}

/// Whether a departed permanent was modified: it had a counter, an Equipment,
/// or an Aura of its controller (rule 700.9). The work is linear in its
/// counters and relations.
pub(super) fn last_known_modified(query: &RulesQuery<'_>, id: LastKnownId) -> Option<bool> {
    let snapshot = query.last_known(id)?;
    if snapshot
        .object
        .counters
        .values()
        .any(|count| count.get() > 0)
    {
        return Some(true);
    }
    let subtypes = &query.pack.catalog().registries.subtypes;
    let (equipment, aura) = (subtypes.id_for("Equipment"), subtypes.id_for("Aura"));
    let controller = snapshot.characteristics.controller;
    for attachment in last_known_attachments(snapshot) {
        let (held, attacher) = attachment_now(query, attachment)?;
        if equipment.is_some_and(|id| held.contains(&id))
            || (aura.is_some_and(|id| held.contains(&id))
                && controller.is_some()
                && attacher == controller)
        {
            return Some(true);
        }
    }
    Some(false)
}
