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
            TypedValue::Bool(_)
            | TypedValue::Integer(_)
            | TypedValue::Object(_)
            | TypedValue::Component(_)
            | TypedValue::AbilityDefinition(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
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
        }
    }
}
