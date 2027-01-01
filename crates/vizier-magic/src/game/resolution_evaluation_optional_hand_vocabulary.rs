//! Exhaustive optional-hand reconstruction vocabulary.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_rules::{DecisionKind, ObjectPredicate, RegionKind, SelectorKind};

#[path = "resolution_evaluation_optional_hand_action.rs"]
mod action_kind;
#[path = "resolution_evaluation_optional_hand_query.rs"]
mod query_kind;
pub(super) use action_kind::action;
pub(super) use query_kind::query;

#[rustfmt::skip]
pub(super) fn region(value: RegionKind) -> bool {
    match value {
        RegionKind::Hand
        => true,
        RegionKind::Library | RegionKind::Graveyard
        | RegionKind::Battlefield | RegionKind::Stack
        | RegionKind::Exile | RegionKind::Command
        | RegionKind::Ante
        => false,
    }
}

#[rustfmt::skip]
pub(super) fn decision(value: DecisionKind) -> bool {
    match value {
        DecisionKind::Boolean
        => true,
        DecisionKind::ChooseOne | DecisionKind::ChooseMany
        | DecisionKind::Order | DecisionKind::Divide
        | DecisionKind::NameValue | DecisionKind::NameCard
        | DecisionKind::Color | DecisionKind::BasicLandType
        | DecisionKind::CreatureType | DecisionKind::LandType
        | DecisionKind::CardType | DecisionKind::CounterKind
        | DecisionKind::Branch | DecisionKind::Player
        | DecisionKind::PlayerAtRandom
        => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Selection {
    Hand,
    Boolean,
    Refuse,
}

#[rustfmt::skip]
pub(super) fn selector(value: SelectorKind) -> Selection {
    match value {
        SelectorKind::ObjectsInRegion => Selection::Hand,
        SelectorKind::BooleanOptions => Selection::Boolean,
        SelectorKind::PlayersInTurnOrder | SelectorKind::TargetsDamagedBySource
        | SelectorKind::LegalTargets | SelectorKind::ObjectsInRegionByCardType
        | SelectorKind::ObjectsInRegionByCardTypeWithoutColor | SelectorKind::ObjectsInRegionByBasicLandType
        | SelectorKind::ObjectsInSetWithKeyword | SelectorKind::ObjectsInSetWithoutKeyword
        | SelectorKind::ObjectsInSetByCardType | SelectorKind::ObjectsInSetWithoutCardType
        | SelectorKind::ObjectsInSetControlledByPlayer | SelectorKind::ObjectsInSetControlledByOpponent
        | SelectorKind::ObjectsInSetWithSubtype | SelectorKind::ObjectsInSetWithoutSubtype
        | SelectorKind::TopLibraryCardsOfPlayers | SelectorKind::TopObjectsInRegion
        | SelectorKind::ObjectsInSetWithoutTokens | SelectorKind::ObjectsInSetOwnedByPlayer
        | SelectorKind::ObjectsInSetAttacking | SelectorKind::RelatedObjectsOfObject
        | SelectorKind::ObjectsInSetWithLeastPower | SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal
        | SelectorKind::ObjectsInSetBlocking | SelectorKind::LegalTargetsInGroup
        | SelectorKind::ObjectsInSetWithOriginalExpansion | SelectorKind::ObjectsInSetOtherThanObject
        | SelectorKind::ObjectsInSetCreatedByObject | SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat
        | SelectorKind::ObjectsInSetWithColor | SelectorKind::ObjectsInSetTargetOrSharedColor
        | SelectorKind::HandNameGuessOptions | SelectorKind::ManaValueGuessOptions
        | SelectorKind::CardNameOptions | SelectorKind::ColorOptions
        | SelectorKind::ObjectsInSetUntapped | SelectorKind::BasicLandTypeOptions
        | SelectorKind::ObjectsInSetTappedForAbilityThisTurn | SelectorKind::TargetsFromObjects
        | SelectorKind::ObjectsInSetNotControlledByPlayer | SelectorKind::CreatureTypeOptions
        | SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject | SelectorKind::ObjectsInSetEnchantableByObject
        | SelectorKind::ObjectsInSetAbleToHost | SelectorKind::ObjectsEnchantableByObject
        | SelectorKind::ObjectsFromPair | SelectorKind::LandTypeOptions
        | SelectorKind::ObjectsDealtDamage | SelectorKind::DeathArrivalsOfCreaturesDamagedBySource
        | SelectorKind::CounterKindsForTransfer | SelectorKind::CounterKindsToRemove
        | SelectorKind::ObjectsFromTargets | SelectorKind::ObjectsInSetWithSupertype
        | SelectorKind::ObjectsInSetWithAnySubtype | SelectorKind::ObjectsInSetWithBasicLandType
        | SelectorKind::ObjectsInSetByCardNames | SelectorKind::ObjectsInSetByManaValue
        | SelectorKind::ObjectsInRegionWithoutCardType | SelectorKind::ObjectsInSetWithoutSupertype
        | SelectorKind::ObjectsInSetTapped | SelectorKind::ObjectsInSetInRegion
        | SelectorKind::ObjectsInSetCanMoveToRegion | SelectorKind::ObjectsInSetByPower
        | SelectorKind::UnionOfOrderedObjectSubsets | SelectorKind::ObjectsInSetWithCardProperty
        | SelectorKind::ObjectsInGraveyardsOfPlayers | SelectorKind::ObjectsInSetByRegionCardType
        | SelectorKind::ObjectSetUnion | SelectorKind::ObjectsThatMayBeGivenUp
        | SelectorKind::ObjectsWithOwnersChosenType | SelectorKind::ObjectsWithControllersChosenColor
        | SelectorKind::ObjectsInHandsOfPlayers | SelectorKind::BranchOptions
        | SelectorKind::PresentObjects | SelectorKind::SourcesOfAbilities
        | SelectorKind::ObjectsExiledWithObject | SelectorKind::PlayersInTurnOrderFrom
        | SelectorKind::PlayersOfTheGame | SelectorKind::ObjectsByControllerInTurnOrder
        | SelectorKind::TargetsByControllerInTurnOrder | SelectorKind::ColorSubsetOptions
        | SelectorKind::PossibleBranchOptions | SelectorKind::PlayerChoiceOptions
        | SelectorKind::OpponentChoiceOptions | SelectorKind::EnergyAmountOptions
        | SelectorKind::LifeAmountOptions | SelectorKind::CardTypeOptions
        | SelectorKind::NumberRangeOptions | SelectorKind::NumberPairOptions
        | SelectorKind::TopObjectsOfSetInRegion | SelectorKind::ExcessDamageDealt
        | SelectorKind::OwnersOfObjects | SelectorKind::ObjectsInSetInGraveyards
        | SelectorKind::BottomObjectsInRegion | SelectorKind::TopObjectsThroughMatch
        | SelectorKind::PlaneCardsInSet | SelectorKind::TopObjectsThroughManaValue
        | SelectorKind::SpentManaSources
        => Selection::Refuse,
    }
}

pub(super) fn predicate(value: &ObjectPredicate) -> bool {
    match value {
        ObjectPredicate::Colors(_) => true,
        ObjectPredicate::All(..)
        | ObjectPredicate::Any(..)
        | ObjectPredicate::Not(..)
        | ObjectPredicate::CardTypes(..)
        | ObjectPredicate::Supertype(..)
        | ObjectPredicate::Subtype(..)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(..)
        | ObjectPredicate::ControlledBy(..)
        | ObjectPredicate::ControlledByOpponentOf(..)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(..)
        | ObjectPredicate::OwnedByOpponentOf(..)
        | ObjectPredicate::SameObject(..)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::CardName(..)
        | ObjectPredicate::CountsAsNamed(..)
        | ObjectPredicate::State(..)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(..)
        | ObjectPredicate::AttachedTo(..)
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::KeywordFamily(..)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(..)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::PairedWith(..)
        | ObjectPredicate::TargetsPermanent(..)
        | ObjectPredicate::TargetsPlayer(..)
        | ObjectPredicate::OnStack(..)
        | ObjectPredicate::AbilityOf(..)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(..)
        | ObjectPredicate::DamagedPlayerThisTurn(..)
        | ObjectPredicate::ConvokedSource(..)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::CardProperty(..)
        | ObjectPredicate::HasCardNameInput(..)
        | ObjectPredicate::HasCardTypeInput(..)
        | ObjectPredicate::ManaSpentFrom { .. } => false,
    }
}
