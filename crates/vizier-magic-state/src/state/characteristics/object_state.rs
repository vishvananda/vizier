//! The `ObjectStateFact`s that the game record holds. Rules queries and the
//! static selector share these reads.
//!
//! Work: constant, except that Enchanted and Equipped visit the attachments of
//! the one object, Blocked and Unblocked visit the attackers of its game, and
//! the damage and graveyard-arrival facts look up the index of `turn_record`.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;
use vizier_rules::ObjectStateFact;

use super::static_selector::{is_enchanted_by_any_aura, is_equipped};
use super::turn_record;
use super::{CharacteristicError, CharacteristicRules, DefinitionCatalog, MagicState};
use crate::state::Happening;
use crate::state::{
    BlockStatus, CombatStage, DesignationKindId, ObjectReference, ObjectRole, ObjectState,
};

/// The fact as the object record states it, live or last known. `None` is a
/// fact that the record does not hold.
pub fn recorded_object_state(
    state: &MagicState,
    object: &ObjectState,
    fact: ObjectStateFact,
) -> Option<bool> {
    let designated =
        |kind: DesignationKindId| object.designations.iter().any(|record| record.kind == kind);
    match fact {
        ObjectStateFact::Commander => Some(crate::state::commander::is_commander(state, object)),
        ObjectStateFact::OnBattlefield => Some(matches!(object.role, ObjectRole::Permanent(_))),
        ObjectStateFact::FaceDown => Some(
            object
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_some()),
        ),
        ObjectStateFact::Suspected => Some(designated(crate::state::SUSPECTED_DESIGNATION)),
        ObjectStateFact::Harnessed => Some(
            matches!(object.role, ObjectRole::Permanent(_))
                && designated(crate::state::HARNESSED_DESIGNATION),
        ),
        ObjectStateFact::Prepared => Some(designated(crate::state::PREPARED_DESIGNATION)),
        ObjectStateFact::Renowned => Some(designated(crate::state::RENOWNED_DESIGNATION)),
        ObjectStateFact::Monstrous => Some(designated(crate::state::MONSTROUS_DESIGNATION)),
        ObjectStateFact::Saddled => {
            // The designation ends with its turn.
            super::note_board_read();
            Some(object.designations.iter().any(|record| {
                record.kind == crate::state::SADDLED_DESIGNATION
                    && crate::state::duration_active(state, &record.duration)
            }))
        }
        ObjectStateFact::RingBearer => {
            // The answer reads a designation of a player.
            super::note_board_read();
            Some(crate::state::ring::is_ring_bearer(
                state,
                object.game,
                object.id,
            ))
        }
        ObjectStateFact::OneTarget => {
            // The answer reads choices that an effect can change.
            super::note_board_read();
            Some(one_target(object))
        }
        ObjectStateFact::Enchanted
        | ObjectStateFact::Equipped
        | ObjectStateFact::Blocked
        | ObjectStateFact::Unblocked
        | ObjectStateFact::PowerBelowToughness
        | ObjectStateFact::PowerEqualsToughness
        | ObjectStateFact::PowerAboveBase
        | ObjectStateFact::PowerDiffersFromBase
        | ObjectStateFact::Suspended
        | ObjectStateFact::EnteredThisTurn
        | ObjectStateFact::AttackedThisTurn
        | ObjectStateFact::TurnedFaceUpThisTurn
        | ObjectStateFact::WasDealtDamageThisTurn
        | ObjectStateFact::WasDealtNoncombatDamageThisTurn
        | ObjectStateFact::DealtDamageThisTurn
        | ObjectStateFact::HasDealtDamage
        | ObjectStateFact::PutIntoGraveyardThisTurn
        | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
        | ObjectStateFact::MilledThisTurn
        | ObjectStateFact::DiscardedThisTurn
        | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
        | ObjectStateFact::AttackingAlone
        | ObjectStateFact::Kicked
        | ObjectStateFact::KickedTwice
        | ObjectStateFact::Escaped
        | ObjectStateFact::Warped
        | ObjectStateFact::Bargained
        | ObjectStateFact::SpectaclePaid
        | ObjectStateFact::TeamworkPaid
        | ObjectStateFact::SurgePaid
        | ObjectStateFact::SneakPaid
        | ObjectStateFact::EmergePaid
        | ObjectStateFact::MadnessPaid
        | ObjectStateFact::ProwlPaid
        | ObjectStateFact::WebSlingingPaid
        | ObjectStateFact::AlternativeCostPaid
        | ObjectStateFact::KickedWithFirst
        | ObjectStateFact::KickedWithSecond
        | ObjectStateFact::Foretold
        | ObjectStateFact::HasAdventure
        | ObjectStateFact::ControlledSinceTurnBegan
        | ObjectStateFact::Damaged
        | ObjectStateFact::Goaded
        | ObjectStateFact::LandCouldProduceColorless
        | ObjectStateFact::NoAbilities
        | ObjectStateFact::Nameless => None,
    }
}

/// Whether the spell or ability has targets and they are all one.
fn one_target(object: &ObjectState) -> bool {
    let choices = match &object.role {
        ObjectRole::Spell(spell) => &spell.choices,
        ObjectRole::StackAbility(ability) => &ability.choices,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => return false,
    };
    let mut targets = choices.targets();
    targets
        .next()
        .is_some_and(|first| targets.all(|target| target == first))
}

/// The fact of a live object when layers 1 to 5 settle it. `None` is a fact
/// that needs power, toughness or abilities.
pub fn settled_object_state(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    fact: ObjectStateFact,
) -> Result<Option<bool>, CharacteristicError> {
    let record = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?;
    Ok(match fact {
        ObjectStateFact::Enchanted => {
            Some(is_enchanted_by_any_aura(state, catalog, rules, object)?)
        }
        ObjectStateFact::Equipped => Some(is_equipped(state, catalog, rules, object)?),
        ObjectStateFact::EnteredThisTurn => {
            // The answer reads the turn, so it is stale when the turn changes.
            super::note_board_read();
            Some(entered_this_turn(state, record))
        }
        ObjectStateFact::Blocked | ObjectStateFact::Unblocked => {
            super::note_read(super::MemoReads::COMBAT);
            Some(state.instances.get(record.game).is_some_and(|game| {
                game.flows
                    .iter()
                    .filter_map(|(_, flow)| flow.combat.as_ref())
                    .any(|combat| {
                        // Rule 509.1h. No attacker is unblocked before blockers.
                        let declared = matches!(
                            combat.stage,
                            CombatStage::BlockersDeclared
                                | CombatStage::Damage
                                | CombatStage::Complete
                        );
                        combat.attackers.iter().any(|entry| {
                            entry.attacker == object
                                && match entry.block_status {
                                    BlockStatus::BecameBlocked { .. } => {
                                        fact == ObjectStateFact::Blocked
                                    }
                                    BlockStatus::Unblocked => {
                                        declared && fact == ObjectStateFact::Unblocked
                                    }
                                }
                        })
                    })
            }))
        }
        // Rule 506.5. A creature that left combat is not among the
        // attackers.
        ObjectStateFact::AttackingAlone => {
            super::note_read(super::MemoReads::COMBAT);
            Some(state.instances.get(record.game).is_some_and(|game| {
                game.flows
                    .iter()
                    .filter_map(|(_, flow)| flow.combat.as_ref())
                    .any(|combat| {
                        matches!(
                            combat.attackers.as_slice(),
                            [only] if only.attacker == object
                        )
                    })
            }))
        }
        ObjectStateFact::AttackedThisTurn
        | ObjectStateFact::TurnedFaceUpThisTurn
        | ObjectStateFact::WasDealtDamageThisTurn
        | ObjectStateFact::WasDealtNoncombatDamageThisTurn
        | ObjectStateFact::DealtDamageThisTurn
        | ObjectStateFact::HasDealtDamage
        | ObjectStateFact::PutIntoGraveyardThisTurn
        | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
        | ObjectStateFact::MilledThisTurn
        | ObjectStateFact::DiscardedThisTurn
        | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn => {
            turn_object_state(state, record, &ObjectReference::Live(object), fact)
        }
        ObjectStateFact::Commander
        | ObjectStateFact::OnBattlefield
        | ObjectStateFact::FaceDown
        | ObjectStateFact::Suspected
        | ObjectStateFact::Harnessed
        | ObjectStateFact::Prepared
        | ObjectStateFact::Renowned
        | ObjectStateFact::Monstrous
        | ObjectStateFact::Saddled
        | ObjectStateFact::RingBearer
        | ObjectStateFact::PowerBelowToughness
        | ObjectStateFact::PowerEqualsToughness
        | ObjectStateFact::PowerAboveBase
        | ObjectStateFact::PowerDiffersFromBase
        | ObjectStateFact::Suspended
        // The engine reads these from the spell and the card definition.
        | ObjectStateFact::Kicked
        | ObjectStateFact::KickedTwice
        | ObjectStateFact::Escaped
        | ObjectStateFact::Warped
        | ObjectStateFact::Bargained
        | ObjectStateFact::SpectaclePaid
        | ObjectStateFact::TeamworkPaid
        | ObjectStateFact::SurgePaid
        | ObjectStateFact::SneakPaid
        | ObjectStateFact::EmergePaid
        | ObjectStateFact::MadnessPaid
        | ObjectStateFact::ProwlPaid
        | ObjectStateFact::WebSlingingPaid
        | ObjectStateFact::AlternativeCostPaid
        | ObjectStateFact::KickedWithFirst
        | ObjectStateFact::KickedWithSecond
        | ObjectStateFact::Foretold
        | ObjectStateFact::HasAdventure
        | ObjectStateFact::ControlledSinceTurnBegan
        | ObjectStateFact::Damaged
        | ObjectStateFact::OneTarget
        | ObjectStateFact::Goaded
        | ObjectStateFact::LandCouldProduceColorless
        | ObjectStateFact::NoAbilities
        | ObjectStateFact::Nameless => recorded_object_state(state, record, fact),
    })
}

/// Whether the permanent entered the battlefield in the current turn of its
/// game. A change of control is not a new entry (rule 400.7). The battlefield
/// timestamp is a fact that a rebuilt recipient root keeps. The time of the
/// last zone change is not.
pub(super) fn entered_this_turn(state: &MagicState, object: &ObjectState) -> bool {
    let ObjectRole::Permanent(permanent) = &object.role else {
        return false;
    };
    state
        .active_or_enclosing_flow(object.game)
        .is_some_and(|context| permanent.battlefield_timestamp >= context.flow().turn.started_at)
}

/// A fact about what the object did or suffered in the current turn of its
/// game. `record` is the live object or its last known information, and
/// `reference` names the same. `None` is a fact of another kind.
/// Whether `source` dealt damage to `object` in the turn of its game.
pub fn damaged_by_this_turn(
    state: &MagicState,
    record: &ObjectState,
    object: &ObjectReference,
    source: &ObjectReference,
) -> bool {
    // The answer reads the turn and the history.
    super::note_board_read();
    state
        .active_or_enclosing_flow(record.game)
        .is_some_and(|context| {
            turn_record::was_dealt_damage_by(
                &context.instance().rules_history.facts,
                context.address().flow,
                context.flow().turn.turn,
                object,
                source,
            )
        })
}

/// Whether `object` dealt damage to `player` in the turn of its game.
pub fn damaged_player_this_turn(
    state: &MagicState,
    record: &ObjectState,
    object: &ObjectReference,
    player: vizier_core::PlayerId,
) -> bool {
    super::note_board_read();
    state
        .active_or_enclosing_flow(record.game)
        .is_some_and(|context| {
            turn_record::dealt_damage_to(
                &context.instance().rules_history.facts,
                context.address().flow,
                context.flow().turn.turn,
                object,
                player,
            )
        })
}

pub fn turn_object_state(
    state: &MagicState,
    record: &ObjectState,
    reference: &ObjectReference,
    fact: ObjectStateFact,
) -> Option<bool> {
    match fact {
        ObjectStateFact::AttackedThisTurn
        | ObjectStateFact::TurnedFaceUpThisTurn
        | ObjectStateFact::WasDealtDamageThisTurn
        | ObjectStateFact::WasDealtNoncombatDamageThisTurn
        | ObjectStateFact::DealtDamageThisTurn
        | ObjectStateFact::HasDealtDamage
        | ObjectStateFact::PutIntoGraveyardThisTurn
        | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
        | ObjectStateFact::MilledThisTurn
        | ObjectStateFact::DiscardedThisTurn
        | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
        | ObjectStateFact::EnteredThisTurn => {}
        ObjectStateFact::Commander
        | ObjectStateFact::OnBattlefield
        | ObjectStateFact::Enchanted
        | ObjectStateFact::Equipped
        | ObjectStateFact::FaceDown
        | ObjectStateFact::Blocked
        | ObjectStateFact::Unblocked
        | ObjectStateFact::PowerBelowToughness
        | ObjectStateFact::PowerEqualsToughness
        | ObjectStateFact::PowerAboveBase
        | ObjectStateFact::PowerDiffersFromBase
        | ObjectStateFact::Suspected
        | ObjectStateFact::Harnessed
        | ObjectStateFact::Suspended
        | ObjectStateFact::Prepared
        | ObjectStateFact::Renowned
        | ObjectStateFact::Monstrous
        | ObjectStateFact::Saddled
        | ObjectStateFact::AttackingAlone
        | ObjectStateFact::Kicked
        | ObjectStateFact::KickedTwice
        | ObjectStateFact::Escaped
        | ObjectStateFact::Warped
        | ObjectStateFact::Bargained
        | ObjectStateFact::SpectaclePaid
        | ObjectStateFact::TeamworkPaid
        | ObjectStateFact::SurgePaid
        | ObjectStateFact::SneakPaid
        | ObjectStateFact::EmergePaid
        | ObjectStateFact::MadnessPaid
        | ObjectStateFact::ProwlPaid
        | ObjectStateFact::WebSlingingPaid
        | ObjectStateFact::AlternativeCostPaid
        | ObjectStateFact::KickedWithFirst
        | ObjectStateFact::KickedWithSecond
        | ObjectStateFact::Foretold
        | ObjectStateFact::HasAdventure
        | ObjectStateFact::ControlledSinceTurnBegan
        | ObjectStateFact::RingBearer
        | ObjectStateFact::OneTarget
        | ObjectStateFact::Damaged
        | ObjectStateFact::Goaded
        | ObjectStateFact::LandCouldProduceColorless
        | ObjectStateFact::NoAbilities
        | ObjectStateFact::Nameless => return None,
    }
    // The answer reads the turn and the history, so it is stale when either
    // changes.
    super::note_board_read();
    let Some(context) = state.active_or_enclosing_flow(record.game) else {
        return Some(false);
    };
    let (flow, turn) = (context.address().flow, context.flow().turn.turn);
    let facts = &context.instance().rules_history.facts;
    Some(match fact {
        // Rules 508.1 and 508.4: only a declaration marks an attacker.
        ObjectStateFact::AttackedThisTurn => matches!(
            &record.role,
            ObjectRole::Permanent(permanent)
                if permanent.last_declared_attacker_turn == Some(turn)
        ),
        ObjectStateFact::TurnedFaceUpThisTurn => {
            turn_record::happened(facts, flow, turn, reference, Happening::TurnedFaceUp)
        }
        ObjectStateFact::WasDealtNoncombatDamageThisTurn => {
            turn_record::happened(facts, flow, turn, reference, Happening::NoncombatDamaged)
        }
        ObjectStateFact::WasDealtDamageThisTurn => {
            turn_record::was_dealt_damage(facts, flow, turn, reference)
        }
        ObjectStateFact::DealtDamageThisTurn => {
            turn_record::dealt_damage(facts, flow, turn, reference)
        }
        ObjectStateFact::HasDealtDamage => {
            turn_record::has_dealt_damage(facts, flow, turn, reference)
        }
        ObjectStateFact::PutIntoGraveyardThisTurn => {
            turn_record::put_into_graveyard(facts, flow, turn, reference)
        }
        ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn => {
            turn_record::put_into_graveyard_from_battlefield(facts, flow, turn, reference)
        }
        ObjectStateFact::MilledThisTurn => {
            turn_record::happened(facts, flow, turn, reference, Happening::Milled)
        }
        ObjectStateFact::DiscardedThisTurn => {
            turn_record::happened(facts, flow, turn, reference, Happening::Discarded)
        }
        ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn => {
            turn_record::put_into_graveyard_from_library(facts, flow, turn, reference)
        }
        // Last known information keeps the time of the entry (rule 608.2h).
        ObjectStateFact::EnteredThisTurn => entered_this_turn(state, record),
        ObjectStateFact::Commander
        | ObjectStateFact::OnBattlefield
        | ObjectStateFact::Enchanted
        | ObjectStateFact::Equipped
        | ObjectStateFact::FaceDown
        | ObjectStateFact::Blocked
        | ObjectStateFact::Unblocked
        | ObjectStateFact::PowerBelowToughness
        | ObjectStateFact::PowerEqualsToughness
        | ObjectStateFact::PowerAboveBase
        | ObjectStateFact::PowerDiffersFromBase
        | ObjectStateFact::Suspected
        | ObjectStateFact::Harnessed
        | ObjectStateFact::Suspended
        | ObjectStateFact::Prepared
        | ObjectStateFact::Renowned
        | ObjectStateFact::Monstrous
        | ObjectStateFact::Saddled
        | ObjectStateFact::AttackingAlone
        | ObjectStateFact::Kicked
        | ObjectStateFact::KickedTwice
        | ObjectStateFact::Escaped
        | ObjectStateFact::Warped
        | ObjectStateFact::Bargained
        | ObjectStateFact::SpectaclePaid
        | ObjectStateFact::TeamworkPaid
        | ObjectStateFact::SurgePaid
        | ObjectStateFact::SneakPaid
        | ObjectStateFact::EmergePaid
        | ObjectStateFact::MadnessPaid
        | ObjectStateFact::ProwlPaid
        | ObjectStateFact::WebSlingingPaid
        | ObjectStateFact::AlternativeCostPaid
        | ObjectStateFact::KickedWithFirst
        | ObjectStateFact::KickedWithSecond
        | ObjectStateFact::Foretold
        | ObjectStateFact::HasAdventure
        | ObjectStateFact::ControlledSinceTurnBegan
        | ObjectStateFact::RingBearer
        | ObjectStateFact::OneTarget
        | ObjectStateFact::Damaged
        | ObjectStateFact::Goaded
        | ObjectStateFact::LandCouldProduceColorless
        | ObjectStateFact::NoAbilities
        | ObjectStateFact::Nameless => return None,
    })
}
