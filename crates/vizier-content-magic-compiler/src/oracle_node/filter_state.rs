//! Owner of `ir::ObjectState` in the shared object predicate. A state lowers
//! only when one read of facts that the engine holds answers it for every
//! object that the reader can give it. Every other state is refused by name.
//!
//! Work: constant.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{CardProperty, ObjectStateFact};

use super::context::{Lowered, Lowering, NodeCapability};
use super::filter::Reads;

pub(super) fn lower(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    state: ir::ObjectState,
    reads: Reads,
) -> Lowered<ObjectStateFact> {
    let fact = fact(state)
        .map_err(|gap| lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap)))?;
    match unread(fact, reads) {
        Some(gap) => Err(lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap))),
        None => Ok(fact),
    }
}

/// The record that the cost of "if its cost was paid this turn" leaves.
pub(super) fn paid_this_turn(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    cost: ir::CastCost,
) -> Lowered<ObjectStateFact> {
    paid_fact(cost)
        .map_err(|gap| lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap)))
}

/// The states that are facts of the card or token that represents an object,
/// or of its printed mana cost. The card property atom reads them.
pub(super) fn card_property(state: ir::ObjectState) -> Option<CardProperty> {
    use ir::ObjectState as S;
    if matches!(state, S::DoubleFaced) {
        Some(CardProperty::DoubleFaced)
    } else if matches!(state, S::Transformed) {
        Some(CardProperty::Transformed)
    } else if matches!(state, S::HasX) {
        Some(CardProperty::ManaCostContainsX)
    } else if matches!(state, S::HybridInCost) {
        Some(CardProperty::ManaCostContainsHybrid)
    } else if matches!(state, S::PhyrexianInCost) {
        Some(CardProperty::ManaCostContainsPhyrexian)
    } else {
        None
    }
}

/// The record that a reader's candidates lack. The engine keeps the
/// Adventure on a card that is no copy.
fn unread(fact: ObjectStateFact, reads: Reads) -> Option<&'static str> {
    match fact {
        ObjectStateFact::HasAdventure if !reads.card_subtypes => {
            Some("Adventure of a permanent that can be a copy")
        }
        ObjectStateFact::Kicked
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
        | ObjectStateFact::Commander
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
        | ObjectStateFact::OnBattlefield
        | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
        | ObjectStateFact::AttackingAlone
        | ObjectStateFact::ControlledSinceTurnBegan
        | ObjectStateFact::OneTarget
        | ObjectStateFact::Damaged
        | ObjectStateFact::Saddled
        | ObjectStateFact::RingBearer
        | ObjectStateFact::Goaded
        | ObjectStateFact::LandCouldProduceColorless
        | ObjectStateFact::NoAbilities
        | ObjectStateFact::Nameless => None,
    }
}

/// The record of one optional cost on a spell and its permanent.
fn paid_fact(cost: ir::CastCost) -> Result<ObjectStateFact, &'static str> {
    use ir::CastCost as C;
    match cost {
        C::Spectacle => Ok(ObjectStateFact::SpectaclePaid),
        C::Teamwork => Ok(ObjectStateFact::TeamworkPaid),
        C::Prowl => Ok(ObjectStateFact::ProwlPaid),
        C::Sneak => Ok(ObjectStateFact::SneakPaid),
        C::Surge => Ok(ObjectStateFact::SurgePaid),
        C::Emerge => Ok(ObjectStateFact::EmergePaid),
        C::Madness => Ok(ObjectStateFact::MadnessPaid),
        C::WebSlinging => Ok(ObjectStateFact::WebSlingingPaid),
        // No one record says that some optional additional cost was paid.
        C::Additional => Err("record of an optional additional cost"),
    }
}

/// The engine fact that states `state`, or the record that the engine lacks.
fn fact(state: ir::ObjectState) -> Result<ObjectStateFact, &'static str> {
    use ir::ObjectState as S;
    match state {
        S::Commander => Ok(ObjectStateFact::Commander),
        S::Enchanted => Ok(ObjectStateFact::Enchanted),
        S::Equipped => Ok(ObjectStateFact::Equipped),
        S::FaceDown => Ok(ObjectStateFact::FaceDown),
        S::Blocked => Ok(ObjectStateFact::Blocked),
        S::Unblocked => Ok(ObjectStateFact::Unblocked),
        S::AttackingAlone => Ok(ObjectStateFact::AttackingAlone),
        S::PowerBelowToughness => Ok(ObjectStateFact::PowerBelowToughness),
        S::PowerEqualsToughness => Ok(ObjectStateFact::PowerEqualsToughness),
        S::Suspected => Ok(ObjectStateFact::Suspected),
        S::Suspended => Ok(ObjectStateFact::Suspended),
        S::Prepared => Ok(ObjectStateFact::Prepared),
        S::Renowned => Ok(ObjectStateFact::Renowned),
        S::Monstrous => Ok(ObjectStateFact::Monstrous),
        S::Kicked => Ok(ObjectStateFact::Kicked),
        S::KickedTwice => Ok(ObjectStateFact::KickedTwice),
        S::Bargained => Ok(ObjectStateFact::Bargained),
        S::Warped => Ok(ObjectStateFact::Warped),
        S::Foretold => Ok(ObjectStateFact::Foretold),
        S::Escaped => Ok(ObjectStateFact::Escaped),
        S::CostPaid(cost) => paid_fact(cost),
        S::CostPaidThisTurn(_) | S::Unearthed | S::Embalmed | S::Manifested => {
            Err("payment or origin of an object")
        }
        S::HasX
        | S::HybridInCost
        | S::PhyrexianInCost
        | S::RepeatedManaSymbol
        | S::ManaSpentBelowManaValue
        | S::SnowManaOfOwnColorSpent => Err("mana cost or mana spent"),
        S::Goaded => Ok(ObjectStateFact::Goaded),
        S::NoAbilities => Ok(ObjectStateFact::NoAbilities),
        S::HasAdventure => Ok(ObjectStateFact::HasAdventure),
        S::Saddled => Ok(ObjectStateFact::Saddled),
        S::ControlledSinceTurnBegan => Ok(ObjectStateFact::ControlledSinceTurnBegan),
        S::Damaged => Ok(ObjectStateFact::Damaged),
        S::Transformed | S::DoubleFaced | S::Modal => Err("card faces"),
        S::PowerAboveBase => Ok(ObjectStateFact::PowerAboveBase),
        S::PowerDiffersFromBase => Ok(ObjectStateFact::PowerDiffersFromBase),
        S::RingBearer => Ok(ObjectStateFact::RingBearer),
        S::Harnessed => Ok(ObjectStateFact::Harnessed),
        S::Worthy => Err("unread designation"),
        S::BlockingAlone | S::BlockedThisTurn | S::HadToAttack | S::CouldntAttack => {
            Err("combat history")
        }
        S::CastDuringOwnMainPhase
        | S::DevouredACreature
        | S::StartedTurnUntapped
        | S::ControlledSinceBeforeCombat
        | S::ControlledSinceMostRecentTurn
        | S::FirstLandPlayedThisTurn => Err("object history"),
        S::Paired | S::HauntedBySource => Err("object relation"),
        S::TributeNotPaid | S::MostVotes | S::ReceivedAVote => Err("choice record"),
        S::HasSticker | S::Sticker(_) | S::UnlockedDoor => Err("sticker or door"),
        S::Nameless => Ok(ObjectStateFact::Nameless),
        S::NonBasicLandType => Err("name or land type"),
    }
}
