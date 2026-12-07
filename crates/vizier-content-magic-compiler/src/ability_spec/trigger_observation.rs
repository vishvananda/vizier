//! Typed conditions evaluated only at trigger observation.
use super::{EffectCondition, ObjectSetSelector};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerObservationCondition {
    /// A controlled creature of this named subtype caused the observed combat hit.
    ControlledCombatDamageSourceSubtype(String),
    HauntedCreatureDies,
    /// The completed casting announcement originated outside the hand.
    SpellCastOutsideHand,
    SpellManaValueParity {
        odd: bool,
    },
    SpellManaValueAtMost(u32),
    SpellCardProperty(vizier_rules::CardProperty),
    FromSourceControllersZone,
    ToSourceControllersZone,
    PermanentSet(EffectCondition),
    /// The observed spell is this player's ordinal cast in the current turn.
    SpellCastOrdinal(u32),
    QualifiedSpellCastOrdinal {
        qualifier: vizier_content_magic::SpellCastQualifier,
        ordinal: u32,
    },
    /// The observed card is this player's ordinal draw in the current turn.
    DrawOrdinal(u32),
    FriendlyTargetOrdinal(u32),
    /// At least one announced target has one of these permanent types.
    SpellTargetsPermanentTypes(Vec<crate::PermanentType>),
    SourceSaddled,
    ControllerControlsCreaturePowerAtLeast(i64),
    /// Historical total sampled at the simultaneous attack declaration.
    DeclaredAttackersTotalPowerAtLeast(i64),
    SourceHasKeyword(crate::GrantedKeyword),
    OnlyOnceEachTurn,
    /// An independent limit carried through linking with the observation intact.
    OnceEachTurn(Option<Box<Self>>),
}

impl TriggerObservationCondition {
    pub(crate) fn observation(&self) -> Option<&Self> {
        match self {
            Self::OnceEachTurn(inner) => inner.as_deref(),
            observation => Some(observation),
        }
    }

    pub(crate) fn object_set(&self) -> Option<&ObjectSetSelector> {
        match self {
            Self::PermanentSet(condition) => condition.object_set(),
            Self::OnceEachTurn(observation) => observation.as_deref()?.object_set(),
            Self::ControlledCombatDamageSourceSubtype(_)
            | Self::SpellCastOutsideHand
            | Self::SpellManaValueParity { .. }
            | Self::SpellManaValueAtMost(_)
            | Self::SpellCardProperty(_)
            | Self::HauntedCreatureDies
            | Self::FromSourceControllersZone
            | Self::ToSourceControllersZone
            | Self::DrawOrdinal(_)
            | Self::FriendlyTargetOrdinal(_)
            | Self::SpellTargetsPermanentTypes(_)
            | Self::SpellCastOrdinal(_)
            | Self::QualifiedSpellCastOrdinal { .. }
            | Self::SourceSaddled
            | Self::DeclaredAttackersTotalPowerAtLeast(_)
            | Self::ControllerControlsCreaturePowerAtLeast(_)
            | Self::SourceHasKeyword(_)
            | Self::OnlyOnceEachTurn => None,
        }
    }
}
