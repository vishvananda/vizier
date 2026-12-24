//! Entry-value boundary mappings accept only the declaration's typed vocabulary.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::SemanticEntryValue;
use crate::state::TypedValue;
impl SemanticEntryValue {
    pub(crate) fn from_typed(value: &TypedValue) -> Option<Self> {
        match value {
            TypedValue::Player(player) => Some(Self::Player(*player)),
            TypedValue::Color(color) => Some(Self::Color(*color)),
            TypedValue::BasicLandType(kind) => Some(Self::BasicLandType(*kind)),
            TypedValue::CreatureType(kind) => Some(Self::CreatureType(*kind)),
            TypedValue::CardType(kind) => Some(Self::CardType(*kind)),
            TypedValue::CardName(name) => Some(Self::CardName(*name)),
            TypedValue::Integer(ordinal) => u32::try_from(ordinal.get()).ok().map(Self::Payment),
            TypedValue::Bool(_)
            | TypedValue::Object(_)
            | TypedValue::Component(_)
            | TypedValue::AbilityDefinition(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Rule(_) => None,
        }
    }
    pub(crate) fn typed(self) -> TypedValue {
        match self {
            Self::Player(player) => TypedValue::Player(player),
            Self::Color(color) => TypedValue::Color(color),
            Self::BasicLandType(kind) => TypedValue::BasicLandType(kind),
            Self::CreatureType(kind) => TypedValue::CreatureType(kind),
            Self::CardType(kind) => TypedValue::CardType(kind),
            Self::CardName(name) => TypedValue::CardName(name),
            Self::Payment(ordinal) => {
                TypedValue::Integer(vizier_core::CheckedI64::new(i64::from(ordinal)))
            }
        }
    }
}
