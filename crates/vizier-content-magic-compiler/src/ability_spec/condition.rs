/// A union of card types or one exact subtype, with no implied card type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraveyardCardFilter {
    Types(Vec<vizier_content_magic::RegionCardType>),
    Subtype(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectCondition {
    /// A read-only program over the source and its controller, for a static
    /// ability whose condition no other form states.
    Program(Box<vizier_rules::Program>),
    SourceCountAtLeast {
        count: crate::CharacteristicCount,
        minimum: u32,
    },
    SpellCastDuringOwnMainPhase,
    GiftWasPromised,
    SpellWasKicked,
    /// Actual total payment of the spell observed at casting, retained through resolution.
    TriggeringSpellManaSpentAtLeast(u32),
    SpellProwlPaid,
    SpellManaSpentAtLeast {
        color: Option<super::ManaColor>,
        minimum: u32,
    },
    SpellUsedTeamwork,
    OpponentCountersAtLeast(vizier_content_magic::OpponentCounterThreshold),
    SourceControllerHasCitysBlessing,
    SourceControllerHasEnduringStory,
    SourceControllerHandEmpty,
    SourceControllerHandSizeAtLeast(u32),
    /// The source has a live Equipment attached to it.
    SourceEquipped,
    SourcePowerAtLeast(i64),
    SourceControllerLifeAtMost(i64),
    SourceControllerControlsOwnCommander,
    SourceControllerGainedLifeThisTurn,
    /// Positive threshold on the current controller’s actual draws.
    SourceControllerCardsDrawnThisTurnAtLeast(u32),
    /// Positive threshold on the current controller's spells at cast time.
    SourceControllerSpellsCastThisTurnAtLeast(
        Option<vizier_content_magic::SpellCastQualifier>,
        u32,
    ),
    Not(Box<Self>),
    AbilityActivationsThisTurnAtLeast(u32),
    ObjectAttackedThisTurn,
    ObjectCouldAttackThisTurn,
    ObjectBlockedOrWasBlockedSinceLastUpkeep,
    CreaturesDiedThisTurn,
    SourceControllerPermanentLeftBattlefieldThisTurn,
    VoidCondition,
    SourceControllerCelebration,
    ControllerControlsCreaturePowerAtLeast(i64),
    ControllerDistinctCreaturePowersAtLeast(i64),
    ObjectDidNotAttackThisTurn,
    ObjectDealtDamageToOpponentThisTurn,
    TargetHasKeyword(crate::GrantedKeyword),
    TargetHasColor(super::ManaColor),
    ObjectIsTapped,
    ObjectIsSuspected,
    ObjectSetNonEmpty(Box<super::ObjectSetSelector>),
    ObjectSetCountAtLeast {
        selector: Box<super::ObjectSetSelector>,
        count: u32,
    },
    SourceControllerMaxSpeed,
    SourceControllerControlsSnowLand,
    SourceControllerGraveyardCardTypesAtLeast(u32),
    AttachedObjectIsBasicLand(super::BasicLandType),
    AttachedObjectHasPermanentType(super::PermanentType),
    AttachedObjectHasOtherAura,
    AttachedObjectHasColor(super::ManaColor),
    AttachedObjectControllerControlsAnother(super::PermanentType),
    ChosenColorIsUniqueMostCommonNontokenColor,
    OpponentControlsPermanent {
        color: super::ManaColor,
    },
    TargetIsSnow,
    /// Test the object retained by the ability's single-object resolution choice.
    ResolutionObjectHasSubtype(String),
    /// Match the chosen object's pre-move characteristics and source relation.
    ResolutionObjectMatches(Box<super::ObjectSetSelector>),
    /// Test the card retained from an additional cost after it moved zones.
    AdditionalCostObjectHasPermanentType(super::PermanentType),
    /// Test the subtype of the card retained from an additional cost.
    AdditionalCostObjectHasPermanentSubtype(String),
    ObjectContinuouslyControlledBySinceTurnStart {
        player: super::EffectRecipient,
    },
    TargetIsGreenCreature,
    ObjectInRegion {
        object: super::EffectRecipient,
        region: vizier_rules::RegionKind,
    },
    SourceControllerIsActivePlayer,
    SourceCounterCountExact {
        counter: super::CounterKind,
        count: u32,
    },
    SourceCounterCountAtLeast {
        counter: super::CounterKind,
        count: u32,
    },
    /// Permanent cards (CR 110.4a), counted once each in the controller's graveyard.
    SourceControllerGraveyardPermanentCardCountAtLeast(u32),
    SourceControllerGraveyardCardCountAtLeast(u32),
    SourceControllerGraveyardFilteredCountAtLeast {
        filter: super::GraveyardCardFilter,
        minimum: u32,
    },
    SourceCounterCountAfterChangeAtLeast {
        counter: super::CounterKind,
        change: i64,
        threshold: u32,
    },
    AttachedObjectCounterCountAtLeast {
        counter: super::CounterKind,
        threshold: u32,
    },
    AttachedObjectCounterCountAfterChangeAtLeast {
        counter: super::CounterKind,
        change: i64,
        threshold: u32,
    },
    SourceControllerControlsSnowSwamp,
}

impl EffectCondition {
    pub(crate) fn object_set(&self) -> Option<&super::ObjectSetSelector> {
        match self.unnegated() {
            Self::ObjectSetNonEmpty(selector) | Self::ObjectSetCountAtLeast { selector, .. } => {
                Some(selector)
            }
            Self::ResolutionObjectMatches(selector) => Some(selector),
            _ => None,
        }
    }

    /// Whether the condition observes whose turn it is, before any negation.
    pub(crate) fn is_source_controller_turn(&self) -> bool {
        matches!(self.unnegated(), Self::SourceControllerIsActivePlayer)
    }

    pub(crate) fn is_permanent_set(&self) -> bool {
        matches!(
            self.unnegated(),
            Self::OpponentCountersAtLeast(_)
                | Self::ObjectSetNonEmpty(_)
                | Self::ObjectSetCountAtLeast { .. }
                | Self::SourceControllerMaxSpeed
                | Self::SourceControllerHasCitysBlessing
                | Self::SourceControllerHasEnduringStory
                | Self::SourceControllerCelebration
                | Self::SourceControllerHandEmpty
                | Self::SourceEquipped
                | Self::SourceControllerLifeAtMost(_)
                | Self::SourceControllerControlsOwnCommander
                | Self::SourceControllerGainedLifeThisTurn
                | Self::SourceControllerCardsDrawnThisTurnAtLeast(_)
                | Self::SourceControllerSpellsCastThisTurnAtLeast(_, _)
                | Self::SourceControllerControlsSnowLand
                | Self::SourceControllerGraveyardCardTypesAtLeast(_)
                | Self::AttachedObjectIsBasicLand(_)
                | Self::AttachedObjectHasPermanentType(_)
                | Self::AttachedObjectHasOtherAura
                | Self::AttachedObjectHasColor(_)
                | Self::AttachedObjectControllerControlsAnother(_)
                | Self::OpponentControlsPermanent { .. }
                | Self::SourceCounterCountExact { .. }
                | Self::SourceCounterCountAtLeast { .. }
                | Self::SourceControllerGraveyardPermanentCardCountAtLeast(_)
                | Self::SourceControllerGraveyardCardCountAtLeast(_)
                | Self::SourceControllerGraveyardFilteredCountAtLeast { .. }
        )
    }

    pub(crate) fn graveyard_card_types(&self) -> &[vizier_content_magic::RegionCardType] {
        match self.unnegated() {
            Self::SourceControllerGraveyardFilteredCountAtLeast {
                filter: super::GraveyardCardFilter::Types(types),
                ..
            } => types,
            _ => &[],
        }
    }

    pub(crate) fn referenced_subtype(&self) -> Option<&str> {
        match self.unnegated() {
            Self::SourceControllerGraveyardFilteredCountAtLeast {
                filter: super::GraveyardCardFilter::Subtype(subtype),
                ..
            }
            | Self::ResolutionObjectHasSubtype(subtype)
            | Self::AdditionalCostObjectHasPermanentSubtype(subtype) => Some(subtype),
            _ => None,
        }
    }

    pub(crate) fn program(&self) -> Option<&vizier_rules::Program> {
        if let Self::Program(program) = self.unnegated() {
            Some(program)
        } else {
            None
        }
    }

    pub(crate) fn unnegated(&self) -> &Self {
        let mut condition = self;
        while let Self::Not(inner) = condition {
            condition = inner;
        }
        condition
    }
}
