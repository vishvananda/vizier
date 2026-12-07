//! Typed starting-deck conditions for companion (CR 702.139).
//!
//! These are permissions to reveal an outside-game card, not restrictions on
//! including a card with companion in an ordinary deck. The Magic setup owner
//! evaluates them against the starting main deck, excluding the sideboard.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CompanionCondition {
    EvenManaValues,
    NoRepeatedManaSymbol,
    /// Every creature is a Cat, Elemental, Nightmare, Dinosaur, or Beast.
    CreatureSubtypes,
    MinimumNonlandManaValue(u32),
    MaximumPermanentManaValue(u32),
    DistinctNonlandNames,
    OddNonlandManaValues,
    CommonNonlandCardType,
    AdditionalStartingCards(u32),
    PermanentsHaveActivatedAbilities,
}

impl CompanionCondition {
    pub const PRINTED: [Self; 10] = [
        Self::EvenManaValues,
        Self::NoRepeatedManaSymbol,
        Self::CreatureSubtypes,
        Self::MinimumNonlandManaValue(3),
        Self::MaximumPermanentManaValue(2),
        Self::DistinctNonlandNames,
        Self::OddNonlandManaValues,
        Self::CommonNonlandCardType,
        Self::AdditionalStartingCards(20),
        Self::PermanentsHaveActivatedAbilities,
    ];

    #[must_use]
    pub fn rules_text(self) -> String {
        match self {
            Self::EvenManaValues => "Your starting deck contains only cards with even mana values.".into(),
            Self::NoRepeatedManaSymbol => "No card in your starting deck has more than one of the same mana symbol in its mana cost.".into(),
            Self::CreatureSubtypes => "Each creature card in your starting deck is a Cat, Elemental, Nightmare, Dinosaur, or Beast card.".into(),
            Self::MinimumNonlandManaValue(value) => format!("Your starting deck contains only cards with mana value {value} or greater and land cards."),
            Self::MaximumPermanentManaValue(value) => format!("Each permanent card in your starting deck has mana value {value} or less."),
            Self::DistinctNonlandNames => "Each nonland card in your starting deck has a different name.".into(),
            Self::OddNonlandManaValues => "Your starting deck contains only cards with odd mana values and land cards.".into(),
            Self::CommonNonlandCardType => "Each nonland card in your starting deck shares a card type.".into(),
            Self::AdditionalStartingCards(20) => "Your starting deck contains at least twenty cards more than the minimum deck size.".into(),
            Self::AdditionalStartingCards(value) => format!("Your starting deck contains at least {value} cards more than the minimum deck size."),
            Self::PermanentsHaveActivatedAbilities => "Each permanent card in your starting deck has an activated ability.".into(),
        }
    }
    /// Stable catalog encoding. Numeric bounds are retained as numbers.
    #[must_use]
    pub const fn encoding(self) -> (u8, u32) {
        match self {
            Self::EvenManaValues => (1, 0),
            Self::NoRepeatedManaSymbol => (2, 0),
            Self::CreatureSubtypes => (3, 0),
            Self::MinimumNonlandManaValue(value) => (4, value),
            Self::MaximumPermanentManaValue(value) => (5, value),
            Self::DistinctNonlandNames => (6, 0),
            Self::OddNonlandManaValues => (7, 0),
            Self::CommonNonlandCardType => (8, 0),
            Self::AdditionalStartingCards(value) => (9, value),
            Self::PermanentsHaveActivatedAbilities => (10, 0),
        }
    }

    #[must_use]
    pub const fn from_encoding(tag: u8, value: u32) -> Option<Self> {
        match (tag, value) {
            (1, 0) => Some(Self::EvenManaValues),
            (2, 0) => Some(Self::NoRepeatedManaSymbol),
            (3, 0) => Some(Self::CreatureSubtypes),
            (4, value) => Some(Self::MinimumNonlandManaValue(value)),
            (5, value) => Some(Self::MaximumPermanentManaValue(value)),
            (6, 0) => Some(Self::DistinctNonlandNames),
            (7, 0) => Some(Self::OddNonlandManaValues),
            (8, 0) => Some(Self::CommonNonlandCardType),
            (9, value) => Some(Self::AdditionalStartingCards(value)),
            (10, 0) => Some(Self::PermanentsHaveActivatedAbilities),
            _ => None,
        }
    }
}

/// Companion is a Magic pregame permission, active outside the game only.
#[must_use]
pub fn companion_program(condition: CompanionCondition) -> vizier_rules::Program {
    use vizier_rules::{Operation, Program, ProgramKind, Register, RestrictionKind, ValueType};
    let tag_register = Register::new(0, ValueType::Int);
    let operand_register = Register::new(1, ValueType::Int);
    let (tag, operand) = condition.encoding();
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: tag_register,
                value: i64::from(tag),
            },
            Operation::ConstInt {
                out: operand_register,
                value: i64::from(operand),
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::Companion,
                inputs: vec![tag_register, operand_register],
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn decode_companion(program: &vizier_rules::Program) -> Option<CompanionCondition> {
    use vizier_rules::{Operation, RestrictionKind};
    let [
        Operation::ConstInt { value: tag, .. },
        Operation::ConstInt { value: operand, .. },
        Operation::EmitRestriction {
            kind: RestrictionKind::Companion,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let condition =
        CompanionCondition::from_encoding(u8::try_from(*tag).ok()?, u32::try_from(*operand).ok()?)?;
    (program == &companion_program(condition)).then_some(condition)
}
