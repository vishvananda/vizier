//! Finite scalar domains for choices returned to a verified program.
use crate::{DecisionKind, ValueType};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScalarChoiceKind {
    VoteOption,
    CardName,
    Color,
    Boolean,
    BasicLandType,
    LandType,
    CreatureType,
    CounterKind,
}

impl ScalarChoiceKind {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::VoteOption => 6,
            Self::CardName => 1,
            Self::Color => 2,
            Self::Boolean => 3,
            Self::BasicLandType => 4,
            Self::LandType => 7,
            Self::CounterKind => 8,
            Self::CreatureType => 5,
        }
    }
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            6 => Some(Self::VoteOption),
            1 => Some(Self::CardName),
            2 => Some(Self::Color),
            3 => Some(Self::Boolean),
            4 => Some(Self::BasicLandType),
            7 => Some(Self::LandType),
            8 => Some(Self::CounterKind),
            5 => Some(Self::CreatureType),
            _ => None,
        }
    }
    #[must_use]
    pub const fn value_type(self) -> ValueType {
        match self {
            Self::VoteOption | Self::LandType => ValueType::Int,
            Self::CardName => ValueType::CardName,
            Self::Color => ValueType::Color,
            Self::Boolean => ValueType::Bool,
            Self::BasicLandType => ValueType::BasicLandType,
            Self::CreatureType => ValueType::Subtype,
            Self::CounterKind => ValueType::CounterKind,
        }
    }
    #[must_use]
    pub const fn decision_kind(self) -> DecisionKind {
        match self {
            Self::VoteOption => DecisionKind::NameValue,
            Self::CardName => DecisionKind::NameCard,
            Self::Color => DecisionKind::Color,
            Self::Boolean => DecisionKind::Boolean,
            Self::BasicLandType => DecisionKind::BasicLandType,
            Self::LandType => DecisionKind::LandType,
            Self::CreatureType => DecisionKind::CreatureType,
            Self::CounterKind => DecisionKind::CounterKind,
        }
    }
}
