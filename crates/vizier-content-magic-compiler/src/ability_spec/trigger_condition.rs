use super::{EffectCondition, GrantedKeyword, ObjectSetSelector, PermanentType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerConditionSpec {
    SourceToughnessAtMost(i64),
    DepartedObjectHadCounters,
    SourceHasNoCounter {
        counter: crate::CounterKind,
    },
    EnteringCreatureGreaterPowerOrToughness,
    SpellManaSpentGreaterThanSourcePowerOrToughness,
    MeldPartners,
    SourceWasCast,
    /// How the entering object was cast (CR 400.7d).
    CastFact(vizier_content_magic::CastTest),
    SourceGiftPromised,
    SourceWasBargained,
    SoulbondAvailable,
    SourceChosenXAtLeast {
        minimum: u32,
    },
    SourceWasKicked,
    SourceManaSpentAtLeast {
        color: Option<crate::ManaColor>,
        minimum: u32,
    },
    SourceWasEvoked,
    /// The permanent's impending cost was paid and it has a time counter.
    SourceImpending,
    SourceWasWebSlung,
    SourceSpectaclePaid,
    SourceProwlPaid,
    SourceOffspringPaid(crate::ManaCostExpr),
    /// Optional casualty sacrifice paid while casting this source spell.
    SourceCasualtyPaid(u16),
    /// Casualty X uses the announced X as its sacrifice power threshold.
    SourceCasualtyVariablePaid,
    NoSpellsCastLastTurn,
    PlayerCastTwoOrMoreSpellsLastTurn,
    SourceControlledSincePreviousUpkeep,
    SourceControllerAttackedThisTurn,
    SourceControllerPermanentLeftBattlefieldThisTurn,
    SourceControllerCelebration,
    SourceControllerDidNotAttackThisTurn,

    NoPermanents {
        permanent_types: Vec<PermanentType>,
    },
    AttachedObjectHasKeyword {
        keyword: GrantedKeyword,
    },
    AttachedObjectIsTapped,
    SourceAttackedOrBlockedThisCombat,
    /// An intervening "if" as a program, beside an event condition that is the
    /// ability's condition program.
    Program(Box<vizier_rules::Program>),
    SourceNotRenowned,
    SourceTributeNotPaid,
    /// The printed condition and the source's unsolved designation both intervene.
    CaseUnsolved(Box<super::EffectCondition>),
    UniqueGreatestLifePlayerExists,
    PermanentCountParity {
        even: bool,
    },
    OpponentControlsMoreLands,
    All(Vec<EffectCondition>),
    MatchingPermanentsExist {
        selector: ObjectSetSelector,
    },
    AttachedObjectHasRelatedPermanent {
        relation: crate::ObjectRelationKind,
        permanent_type: PermanentType,
    },
}
