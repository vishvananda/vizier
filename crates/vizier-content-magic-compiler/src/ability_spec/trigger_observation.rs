//! Typed conditions evaluated only at trigger observation.
use super::{EffectCondition, ObjectSetSelector};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerObservationCondition {
    /// A controlled creature of this named subtype caused the observed combat hit.
    ControlledCombatDamageSourceSubtype(String),
    HauntedCreatureDies,
    /// The completed casting announcement originated outside the hand.
    SpellCastOutsideHand,
    /// The completed casting announcement originated in the hand.
    SpellCastFromHand,
    SpellManaValueParity {
        odd: bool,
    },
    SpellManaValueAtMost(u32),
    SpellManaValueAtLeast(u32),
    /// A name of the spell is also a name of a card in its caster's
    /// graveyard when casting finishes (rules 201.2a and 601.2i).
    SpellNameInCasterGraveyard,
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
    /// The observed spell is the ordinal one that all players cast in the
    /// current turn. The qualifier states which spells count.
    TurnSpellOrdinal {
        qualifier: Option<vizier_content_magic::SpellCastQualifier>,
        ordinal: u32,
    },
    /// The observed card is this player's ordinal draw in the current turn.
    DrawOrdinal(u32),
    /// The observed card is not the first one that its player draws in a draw
    /// step of their own.
    ExceptFirstDrawOfDrawStep,
    ManaSpentReaches(u32),
    CounterTotalReaches(u32),
    LifeLostExactly(u32),
    CountersBy(vizier_content_magic::TriggerControllerScope),
    LeavesWithoutDying,
    /// The tap is not an attack declaration.
    NotDeclaredAsAttacker,
    OriginNotBattlefield,
    CausedByOpponent,
    CausedByOpponentToOwnZone,
    /// "Attacks for the first time each turn", said of the source.
    FirstAttackThisTurn,
    FirstForObjectThisTurn,
    CardPlayedFromExile,
    CardPlayedOutsideHand,
    Exploited,
    FriendlyTargetOrdinal(u32),
    /// At least one announced target has one of these permanent types.
    SpellTargetsPermanentTypes(Vec<crate::PermanentType>),
    SourceSaddled,
    ControllerControlsCreaturePowerAtLeast(i64),
    /// Historical total sampled at the simultaneous attack declaration.
    DeclaredAttackersTotalPowerAtLeast(i64),
    /// One declaration of attackers with at least `minimum` creatures that
    /// the object filter describes, the source among them when `with_source`.
    DeclaredAttackers {
        minimum: u16,
        with_source: bool,
    },
    /// The source, or the creature it is attached to, attacks beside at
    /// least `others` other described creatures.
    DeclaredAttackersBeside {
        others: u16,
        host: bool,
    },
    /// One trigger for each attacked player or planeswalker of one
    /// declaration that at least `minimum` described creatures attack.
    AttackGroup {
        minimum: u16,
        planeswalkers: bool,
        defenders: vizier_content_magic::AttackGroupDefenders,
    },
    /// The second object of an act of one object on another: the source
    /// without a predicate.
    ActsOn(Option<Box<crate::TargetSpecPredicate>>),
    SourceHasKeyword(crate::GrantedKeyword),
    OnlyOnceEachTurn,
    /// The observed event is a player playing a card (rule 601.1a): every
    /// land play, or a cast of a spell that is a card.
    CardPlayed,
    /// The permanent that a damage watch saw damaged satisfies this
    /// predicate as the damage is dealt (CR 603.2).
    DamagedPermanent(Box<crate::TargetSpecPredicate>),
    /// At least one recipient took this much from this source in this event.
    RecipientDamageEquals(u32),
    /// The amount from one source equals the matching permanent's toughness
    /// as the damage was dealt, before state-based actions (CR 120, 603.2).
    DamageEqualsToughness(Box<crate::TargetSpecPredicate>),
    /// The spell or ability that chose this permanent as a target is one that
    /// the trigger describes (CR 603.2).
    StackCause {
        kind: vizier_content_magic::StackCauseKind,
        controller: vizier_content_magic::TriggerControllerScope,
        spell: Option<Box<crate::TargetSpecPredicate>>,
    },
    /// An independent limit carried through linking with the observation intact.
    OnceEachTurn(Option<Box<Self>>),
    /// Another independent use limit, carried the same way.
    UseLimit(vizier_content_magic::TriggerUseLimit, Option<Box<Self>>),
    /// A condition of the event itself, with the event's own observation.
    /// The catalog keeps the program as the trigger's condition program and
    /// the observation as its observation condition.
    AtEvent {
        condition: Box<vizier_rules::Program>,
        observation: Option<Box<Self>>,
    },
}

impl TriggerObservationCondition {
    pub(crate) fn observation(&self) -> Option<&Self> {
        match self {
            Self::OnceEachTurn(inner)
            | Self::UseLimit(_, inner)
            | Self::AtEvent {
                observation: inner, ..
            } => inner.as_deref().and_then(Self::observation),
            Self::ControlledCombatDamageSourceSubtype(_)
            | Self::SpellCastOutsideHand
            | Self::SpellCastFromHand
            | Self::SpellManaValueParity { .. }
            | Self::SpellManaValueAtMost(_)
            | Self::SpellManaValueAtLeast(_)
            | Self::SpellNameInCasterGraveyard
            | Self::SpellCardProperty(_)
            | Self::HauntedCreatureDies
            | Self::FromSourceControllersZone
            | Self::ToSourceControllersZone
            | Self::PermanentSet(_)
            | Self::DrawOrdinal(_)
            | Self::ExceptFirstDrawOfDrawStep
            | Self::ManaSpentReaches(_)
            | Self::CounterTotalReaches(_)
            | Self::LifeLostExactly(_)
            | Self::CountersBy(_)
            | Self::LeavesWithoutDying
            | Self::OriginNotBattlefield
            | Self::CausedByOpponent
            | Self::CausedByOpponentToOwnZone
            | Self::FirstAttackThisTurn
            | Self::FirstForObjectThisTurn
            | Self::Exploited
            | Self::NotDeclaredAsAttacker
            | Self::FriendlyTargetOrdinal(_)
            | Self::SpellTargetsPermanentTypes(_)
            | Self::SpellCastOrdinal(_)
            | Self::TurnSpellOrdinal { .. }
            | Self::QualifiedSpellCastOrdinal { .. }
            | Self::SourceSaddled
            | Self::DeclaredAttackersTotalPowerAtLeast(_)
            | Self::DeclaredAttackers { .. }
            | Self::DeclaredAttackersBeside { .. }
            | Self::AttackGroup { .. }
            | Self::ControllerControlsCreaturePowerAtLeast(_)
            | Self::SourceHasKeyword(_)
            | Self::OnlyOnceEachTurn
            | Self::CardPlayed
            | Self::CardPlayedFromExile
            | Self::CardPlayedOutsideHand
            | Self::DamagedPermanent(_)
            | Self::RecipientDamageEquals(_)
            | Self::DamageEqualsToughness(_)
            | Self::ActsOn(_)
            | Self::StackCause { .. } => Some(self),
        }
    }

    /// Whether the observed event is a player playing a card.
    pub(crate) fn marks_card_play(&self) -> bool {
        matches!(
            self,
            Self::CardPlayed | Self::CardPlayedFromExile | Self::CardPlayedOutsideHand
        )
    }

    /// Whether the ability triggers only once each turn. An event condition
    /// can hold the limit.
    pub(crate) fn once_each_turn(&self) -> bool {
        matches!(self, Self::OnceEachTurn(_))
            || matches!(
                self,
                Self::AtEvent { observation: Some(inner), .. } if inner.once_each_turn()
            )
    }

    /// The program that is tested once, as the event happens.
    pub(crate) fn event_condition(&self) -> Option<&vizier_rules::Program> {
        match self {
            Self::AtEvent { condition, .. } => Some(condition),
            Self::OnceEachTurn(inner) | Self::UseLimit(_, inner) => {
                inner.as_deref()?.event_condition()
            }
            Self::ControlledCombatDamageSourceSubtype(_)
            | Self::SpellCastOutsideHand
            | Self::SpellCastFromHand
            | Self::SpellManaValueParity { .. }
            | Self::SpellManaValueAtMost(_)
            | Self::SpellManaValueAtLeast(_)
            | Self::SpellNameInCasterGraveyard
            | Self::SpellCardProperty(_)
            | Self::HauntedCreatureDies
            | Self::FromSourceControllersZone
            | Self::ToSourceControllersZone
            | Self::PermanentSet(_)
            | Self::DrawOrdinal(_)
            | Self::ExceptFirstDrawOfDrawStep
            | Self::ManaSpentReaches(_)
            | Self::CounterTotalReaches(_)
            | Self::LifeLostExactly(_)
            | Self::CountersBy(_)
            | Self::LeavesWithoutDying
            | Self::OriginNotBattlefield
            | Self::CausedByOpponent
            | Self::CausedByOpponentToOwnZone
            | Self::FirstAttackThisTurn
            | Self::FirstForObjectThisTurn
            | Self::Exploited
            | Self::NotDeclaredAsAttacker
            | Self::FriendlyTargetOrdinal(_)
            | Self::SpellTargetsPermanentTypes(_)
            | Self::SpellCastOrdinal(_)
            | Self::TurnSpellOrdinal { .. }
            | Self::QualifiedSpellCastOrdinal { .. }
            | Self::SourceSaddled
            | Self::DeclaredAttackersTotalPowerAtLeast(_)
            | Self::DeclaredAttackers { .. }
            | Self::DeclaredAttackersBeside { .. }
            | Self::AttackGroup { .. }
            | Self::ControllerControlsCreaturePowerAtLeast(_)
            | Self::SourceHasKeyword(_)
            | Self::OnlyOnceEachTurn
            | Self::CardPlayed
            | Self::CardPlayedFromExile
            | Self::CardPlayedOutsideHand
            | Self::DamagedPermanent(_)
            | Self::RecipientDamageEquals(_)
            | Self::DamageEqualsToughness(_)
            | Self::ActsOn(_)
            | Self::StackCause { .. } => None,
        }
    }

    /// The predicate that the condition itself tests on an object of the event.
    fn observed_predicate(&self) -> Option<&crate::TargetSpecPredicate> {
        if let Some(Self::DamagedPermanent(predicate) | Self::DamageEqualsToughness(predicate)) =
            self.observation()
        {
            Some(predicate)
        } else if let Some(Self::StackCause { spell, .. }) = self.observation() {
            spell.as_deref()
        } else if let Some(Self::ActsOn(predicate)) = self.observation() {
            predicate.as_deref()
        } else {
            None
        }
    }

    pub(crate) fn object_set(&self) -> Option<&ObjectSetSelector> {
        match self {
            Self::PermanentSet(condition) => condition.object_set(),
            Self::OnceEachTurn(observation)
            | Self::UseLimit(_, observation)
            | Self::AtEvent { observation, .. } => observation.as_deref()?.object_set(),
            Self::ControlledCombatDamageSourceSubtype(_)
            | Self::SpellCastOutsideHand
            | Self::SpellCastFromHand
            | Self::SpellManaValueParity { .. }
            | Self::SpellManaValueAtMost(_)
            | Self::SpellManaValueAtLeast(_)
            | Self::SpellNameInCasterGraveyard
            | Self::SpellCardProperty(_)
            | Self::HauntedCreatureDies
            | Self::FromSourceControllersZone
            | Self::ToSourceControllersZone
            | Self::DrawOrdinal(_)
            | Self::ExceptFirstDrawOfDrawStep
            | Self::ManaSpentReaches(_)
            | Self::CounterTotalReaches(_)
            | Self::LifeLostExactly(_)
            | Self::CountersBy(_)
            | Self::LeavesWithoutDying
            | Self::OriginNotBattlefield
            | Self::CausedByOpponent
            | Self::CausedByOpponentToOwnZone
            | Self::FirstAttackThisTurn
            | Self::FirstForObjectThisTurn
            | Self::Exploited
            | Self::NotDeclaredAsAttacker
            | Self::FriendlyTargetOrdinal(_)
            | Self::SpellTargetsPermanentTypes(_)
            | Self::SpellCastOrdinal(_)
            | Self::TurnSpellOrdinal { .. }
            | Self::QualifiedSpellCastOrdinal { .. }
            | Self::SourceSaddled
            | Self::DeclaredAttackersTotalPowerAtLeast(_)
            | Self::DeclaredAttackers { .. }
            | Self::DeclaredAttackersBeside { .. }
            | Self::AttackGroup { .. }
            | Self::ControllerControlsCreaturePowerAtLeast(_)
            | Self::SourceHasKeyword(_)
            | Self::OnlyOnceEachTurn
            | Self::CardPlayed
            | Self::CardPlayedFromExile
            | Self::CardPlayedOutsideHand
            | Self::DamagedPermanent(_)
            | Self::RecipientDamageEquals(_)
            | Self::DamageEqualsToughness(_)
            | Self::ActsOn(_)
            | Self::StackCause { .. } => None,
        }
    }
}

impl crate::TriggerSpec {
    /// Every predicate that the observer tests on an object of the event.
    pub(crate) fn event_filters(&self) -> impl Iterator<Item = &crate::TargetSpecPredicate> {
        self.object_filter.iter().chain(
            self.observation_condition
                .as_ref()
                .and_then(TriggerObservationCondition::observed_predicate),
        )
    }
}
