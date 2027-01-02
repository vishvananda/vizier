use std::collections::BTreeMap;

use super::{VerificationError, VerificationErrorKind, require_inputs, require_type};
use crate::{Register, SelectorKind, ValueType};

pub(super) fn verify_inputs(
    kind: SelectorKind,
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<ValueType, VerificationError> {
    let (signature, result) = selector_signature(kind);
    if kind == SelectorKind::ObjectsInSetWithAnySubtype {
        let [candidates, subtypes @ ..] = inputs else {
            return Err(invalid_alternatives());
        };
        if !(2..=crate::MAXIMUM_SUBTYPE_ALTERNATIVES).contains(&subtypes.len()) {
            return Err(invalid_alternatives());
        }
        require_type(*candidates, ValueType::ObjectSet, registers)?;
        for subtype in subtypes {
            require_type(*subtype, ValueType::Subtype, registers)?;
        }
    } else if kind == SelectorKind::UnionOfOrderedObjectSubsets {
        if !(3..=1 + crate::MAXIMUM_OBJECT_SUBSETS).contains(&inputs.len()) {
            return Err(VerificationError::new(
                VerificationErrorKind::ArityMismatch,
                "expected an object-set domain and a bounded list of its ordered subsets",
            ));
        }
        for input in inputs {
            require_type(*input, ValueType::ObjectSet, registers)?;
        }
    } else if kind == SelectorKind::PossibleBranchOptions {
        if !(2..=usize::from(crate::MAXIMUM_POSSIBLE_BRANCHES)).contains(&inputs.len()) {
            return Err(VerificationError::new(
                VerificationErrorKind::ArityMismatch,
                "expected a bounded list of possibility tests",
            ));
        }
        for input in inputs {
            require_type(*input, ValueType::Bool, registers)?;
        }
    } else if kind == SelectorKind::ColorOptions && !inputs.is_empty() {
        // "Any other color" excludes the answer to the earlier color choice.
        require_inputs(inputs, &[ValueType::Color], registers)?;
    } else if kind == SelectorKind::PlayerChoiceOptions && !inputs.is_empty() {
        // "Choose another player" names the chooser, who is left out.
        // A player set narrows the choice to its members.
        if !matches!(
            inputs,
            [register]
                if registers.get(&register.index).copied() == Some(ValueType::PlayerSet)
        ) {
            require_inputs(inputs, &[ValueType::Player], registers)?;
        }
    } else if matches!(
        kind,
        SelectorKind::CardNameOptions | SelectorKind::CreatureTypeOptions
    ) && !inputs.is_empty()
    {
        // The printed restriction or exclusion of the choice.
        require_inputs(inputs, &[ValueType::Int], registers)?;
    } else if kind == SelectorKind::SpentManaSources && !inputs.is_empty() {
        require_inputs(inputs, &[ValueType::Int], registers)?;
    } else if kind == SelectorKind::PlayersInTurnOrderFrom && inputs.len() == 2 {
        // The second operand is the step from seat to seat: one to the left,
        // as turn order goes, or minus one to the right (rule 103.1).
        require_inputs(inputs, &[ValueType::Player, ValueType::Int], registers)?;
    } else if kind == SelectorKind::TopObjectsInRegion && inputs.len() == 3 {
        // A mill names the player who mills (rule 701.17a).
        require_inputs(
            inputs,
            &[ValueType::Region, ValueType::Int, ValueType::Player],
            registers,
        )?;
    } else if kind == SelectorKind::TopLibraryCardsOfPlayers && inputs.len() == 3 {
        // The third operand states that each player mills the cards.
        require_inputs(
            inputs,
            &[ValueType::PlayerSet, ValueType::Int, ValueType::Int],
            registers,
        )?;
    } else if kind == SelectorKind::ObjectsInSetByCardNames {
        verify_card_names(inputs, registers)?;
    } else if kind == SelectorKind::ObjectsInSetByManaValue {
        verify_mana_value_tests(inputs, registers)?;
    } else {
        require_inputs(inputs, signature, registers)?;
    }
    Ok(result)
}

fn verify_card_names(
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let invalid = || {
        VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            "expected an object set, an exclusion flag, and a bounded list of card name hashes",
        )
    };
    let [candidates, exclude, words @ ..] = inputs else {
        return Err(invalid());
    };
    let hashes = words.len() / crate::CARD_NAME_HASH_WORDS;
    if words.len() % crate::CARD_NAME_HASH_WORDS != 0
        || !(1..=crate::MAXIMUM_NAME_ALTERNATIVES).contains(&hashes)
    {
        return Err(invalid());
    }
    require_type(*candidates, ValueType::ObjectSet, registers)?;
    require_type(*exclude, ValueType::Bool, registers)?;
    for word in words {
        require_type(*word, ValueType::Int, registers)?;
    }
    Ok(())
}

fn verify_mana_value_tests(
    inputs: &[Register],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let invalid = || {
        VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            "expected candidates, a disjunction flag, and bounded comparison and value pairs",
        )
    };
    let [candidates, any, tests @ ..] = inputs else {
        return Err(invalid());
    };
    let (pairs, remainder) = tests.as_chunks::<2>();
    if !remainder.is_empty() || !(1..=crate::MAXIMUM_MANA_VALUE_COMPARISONS).contains(&pairs.len())
    {
        return Err(invalid());
    }
    require_type(*candidates, ValueType::ObjectSet, registers)?;
    require_type(*any, ValueType::Bool, registers)?;
    for register in tests {
        require_type(*register, ValueType::Int, registers)?;
    }
    Ok(())
}

fn invalid_alternatives() -> VerificationError {
    VerificationError::new(
        VerificationErrorKind::ArityMismatch,
        "expected an object set and a bounded list of subtype alternatives",
    )
}

pub(super) const fn selector_signature(kind: SelectorKind) -> (&'static [ValueType], ValueType) {
    match kind {
        SelectorKind::ObjectsFromPair => (
            &[ValueType::Object, ValueType::Object],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectsEnchantableByObject
        | SelectorKind::ObjectsExiledWithObject
        | SelectorKind::DeathArrivalsOfCreaturesDamagedBySource => {
            (&[ValueType::Object], ValueType::ObjectSet)
        }
        SelectorKind::ObjectsDealtDamage => (&[ValueType::DamageResult], ValueType::ObjectSet),
        SelectorKind::OwnersOfObjects => (&[ValueType::ObjectSet], ValueType::PlayerSet),
        SelectorKind::ExcessDamageDealt => (
            &[ValueType::DamageResult, ValueType::ObjectSet],
            ValueType::Int,
        ),
        SelectorKind::ObjectsInRegion => (&[ValueType::Region], ValueType::ObjectSet),
        SelectorKind::ObjectsInSetCanMoveToRegion => (
            &[ValueType::ObjectSet, ValueType::Region, ValueType::Player],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectSetUnion | SelectorKind::ObjectsInSetAbleToHost => (
            &[ValueType::ObjectSet, ValueType::ObjectSet],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectsInSetInRegion => (
            &[ValueType::ObjectSet, ValueType::Region],
            ValueType::ObjectSet,
        ),
        SelectorKind::PlayersInTurnOrder | SelectorKind::PlayersOfTheGame => {
            (&[], ValueType::PlayerSet)
        }
        SelectorKind::TargetsByControllerInTurnOrder => {
            (&[ValueType::TargetSet], ValueType::TargetSet)
        }
        SelectorKind::PlayersInTurnOrderFrom => (&[ValueType::Player], ValueType::PlayerSet),
        SelectorKind::BranchOptions
        | SelectorKind::ColorSubsetOptions
        | SelectorKind::CardTypeOptions => (&[ValueType::Int], ValueType::DecisionOptionSet),
        SelectorKind::NumberRangeOptions | SelectorKind::NumberPairOptions => (
            &[ValueType::Int, ValueType::Int],
            ValueType::DecisionOptionSet,
        ),
        SelectorKind::HandNameGuessOptions => (
            &[ValueType::Player, ValueType::CardName],
            ValueType::DecisionOptionSet,
        ),
        SelectorKind::ManaValueGuessOptions => (
            &[ValueType::Player, ValueType::ObjectSet, ValueType::Int],
            ValueType::DecisionOptionSet,
        ),
        SelectorKind::PossibleBranchOptions
        | SelectorKind::PlayerChoiceOptions
        | SelectorKind::OpponentChoiceOptions
        | SelectorKind::EnergyAmountOptions
        | SelectorKind::LifeAmountOptions
        | SelectorKind::CardNameOptions
        | SelectorKind::ColorOptions
        | SelectorKind::BasicLandTypeOptions
        | SelectorKind::LandTypeOptions
        | SelectorKind::CreatureTypeOptions
        | SelectorKind::BooleanOptions => (&[], ValueType::DecisionOptionSet),
        SelectorKind::ObjectsInGraveyardsOfPlayers | SelectorKind::ObjectsInHandsOfPlayers => {
            (&[ValueType::PlayerSet], ValueType::ObjectSet)
        }
        SelectorKind::TopLibraryCardsOfPlayers => (
            &[ValueType::PlayerSet, ValueType::Int],
            ValueType::ObjectSet,
        ),
        SelectorKind::CounterKindsForTransfer => (
            &[ValueType::Target, ValueType::Target],
            ValueType::DecisionOptionSet,
        ),
        SelectorKind::CounterKindsToRemove => (
            &[ValueType::Target, ValueType::Int, ValueType::Int],
            ValueType::DecisionOptionSet,
        ),
        SelectorKind::TargetsDamagedBySource => (
            &[ValueType::Object, ValueType::Player],
            ValueType::TargetSet,
        ),
        SelectorKind::LegalTargets => (&[ValueType::Ability], ValueType::TargetSet),
        SelectorKind::LegalTargetsInGroup => {
            (&[ValueType::Ability, ValueType::Int], ValueType::TargetSet)
        }
        SelectorKind::ObjectsInRegionByCardType
        | SelectorKind::ObjectsInRegionWithoutCardType
        | SelectorKind::ObjectsInRegionByBasicLandType
        | SelectorKind::TopObjectsInRegion
        | SelectorKind::TopObjectsThroughManaValue
        | SelectorKind::BottomObjectsInRegion => {
            (&[ValueType::Region, ValueType::Int], ValueType::ObjectSet)
        }
        SelectorKind::ObjectsInRegionByCardTypeWithoutColor => (
            &[ValueType::Region, ValueType::Int, ValueType::Int],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectsInSetWithKeyword
        | SelectorKind::ObjectsInSetWithoutKeyword
        | SelectorKind::ObjectsInSetByCardType
        | SelectorKind::ObjectsInSetByRegionCardType
        | SelectorKind::ObjectsInSetWithoutCardType
        | SelectorKind::ObjectsInSetWithOriginalExpansion
        | SelectorKind::ObjectsInSetWithColor
        | SelectorKind::ObjectsInSetWithSupertype
        | SelectorKind::ObjectsInSetWithoutSupertype
        | SelectorKind::ObjectsInSetWithCardProperty => (
            &[ValueType::ObjectSet, ValueType::Int],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectsInSetByPower => (
            &[ValueType::ObjectSet, ValueType::Int, ValueType::Int],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectsInSetTargetOrSharedColor => (
            &[ValueType::ObjectSet, ValueType::Target],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectsInSetControlledByPlayer
        | SelectorKind::ObjectsInSetControlledByOpponent
        | SelectorKind::ObjectsInSetNotControlledByPlayer
        | SelectorKind::ObjectsInSetOwnedByPlayer => (
            &[ValueType::ObjectSet, ValueType::Player],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectsInSetWithAnySubtype
        | SelectorKind::ObjectsInSetByCardNames
        | SelectorKind::ObjectsInSetByManaValue
        | SelectorKind::SpentManaSources
        | SelectorKind::UnionOfOrderedObjectSubsets => (&[], ValueType::ObjectSet),
        SelectorKind::ObjectsWithControllersChosenColor => (
            &[ValueType::ObjectSet, ValueType::Color],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectsWithOwnersChosenType
        | SelectorKind::ObjectsInSetWithSubtype
        | SelectorKind::ObjectsInSetWithoutSubtype => (
            &[ValueType::ObjectSet, ValueType::Subtype],
            ValueType::ObjectSet,
        ),
        SelectorKind::ObjectsInSetOtherThanObject
        | SelectorKind::ObjectsInSetCreatedByObject
        | SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat
        | SelectorKind::ObjectsInSetTappedForAbilityThisTurn
        | SelectorKind::ObjectsInSetSharingCreatureTypeWithAttachedObject
        | SelectorKind::ObjectsInSetEnchantableByObject => (
            &[ValueType::ObjectSet, ValueType::Object],
            ValueType::ObjectSet,
        ),
        SelectorKind::PresentObjects
        | SelectorKind::SourcesOfAbilities
        | SelectorKind::ObjectsByControllerInTurnOrder
        | SelectorKind::ObjectsInSetInGraveyards
        | SelectorKind::ObjectsInSetWithoutTokens
        | SelectorKind::ObjectsInSetAttacking
        | SelectorKind::ObjectsInSetBlocking
        | SelectorKind::ObjectsInSetWithBasicLandType
        | SelectorKind::ObjectsInSetWithLeastPower
        | SelectorKind::ObjectsInSetUntapped
        | SelectorKind::ObjectsThatMayBeGivenUp
        | SelectorKind::PlaneCardsInSet
        | SelectorKind::ObjectsInSetTapped => (&[ValueType::ObjectSet], ValueType::ObjectSet),
        SelectorKind::TargetsFromObjects => (&[ValueType::ObjectSet], ValueType::TargetSet),
        SelectorKind::ObjectsFromTargets => (&[ValueType::TargetSet], ValueType::ObjectSet),
        SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal => {
            (&[ValueType::PlayerSet], ValueType::PlayerSet)
        }
        SelectorKind::RelatedObjectsOfObject => {
            (&[ValueType::Object, ValueType::Int], ValueType::ObjectSet)
        }
        SelectorKind::TopObjectsOfSetInRegion => (
            &[ValueType::ObjectSet, ValueType::Region, ValueType::Int],
            ValueType::ObjectSet,
        ),
        SelectorKind::TopObjectsThroughMatch => (
            &[ValueType::Region, ValueType::ObjectSet, ValueType::Int],
            ValueType::ObjectSet,
        ),
    }
}

#[test]
fn other_color_requires_exactly_one_color_operand() {
    let registers = BTreeMap::from([(0, ValueType::Color), (1, ValueType::Int)]);
    let color = Register::new(0, ValueType::Color);
    let count = Register::new(1, ValueType::Int);
    let check = |inputs: &[Register]| verify_inputs(SelectorKind::ColorOptions, inputs, &registers);
    assert_eq!(check(&[]).unwrap(), ValueType::DecisionOptionSet);
    assert_eq!(check(&[color]).unwrap(), ValueType::DecisionOptionSet);
    assert!(check(&[count]).is_err());
    assert!(check(&[color, color]).is_err());
}
