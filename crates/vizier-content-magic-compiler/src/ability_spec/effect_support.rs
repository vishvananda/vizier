#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockProhibition {
    All,
    Walls,
}

use crate::{EffectPlayer, EffectRecipient, NumberExpr};
use crate::{GrantedKeyword, PermanentType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplacementEffectSpec {
    Dredge {
        count: u32,
    },
    Riot,
    Tribute {
        amount: u32,
    },
    Amplify {
        multiplier: u32,
    },
    Devour {
        multiplier: u32,
    },
    ExileCreatureCardsOnEntry,
    OutsideGameCardDraw {
        recipient: EffectRecipient,
    },
    LibrarySelectionDraw {
        count: NumberExpr,
        recipient: EffectRecipient,
    },
    UntapDuringControllersUntapStep {
        recipient: EffectRecipient,
    },
    DestroyRemoveDamage {
        recipient: EffectRecipient,
    },
    AuraSacrificeForIndestructible,
    EnchantedCreatureWouldDieReturnToHand,
    CreatureDamageToController,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibrarySearchPlan {
    BasicLandToBattlefield {
        tapped: bool,
    },
    Fixed {
        owner: EffectPlayer,
        count: u16,
    },
    /// Preserve a parsed resolution selection when a search is composed into a trigger.
    Selected {
        owner: EffectPlayer,
        choice: Box<super::ResolutionObjectChoiceSpec>,
    },
    TargetHandSizeAfterMovingHandToLibrary,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvenlyDividedDamageRecipients {
    LegalTargets,
    TargetControllerCreatures,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerCounterRecipients {
    AbilityController,
    Target,
    TargetController,
    EachOpponent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CounterChangeAmount {
    Fixed(i64),
    TargetManaValue,
    /// Query this counter kind on the source, using its last-known incarnation after death.
    SourceCount,
    /// Read the same counter kind on the placement recipient.
    RecipientCount,
    /// Read the source incarnation, retaining its last-known power after a cost.
    SourcePower,
    /// Query the creature tapped for the additional cost at resolution (including LKI).
    AdditionalCostObjectPower,
    RemoveAll,
    /// One counter for each `per` damage a linked prevention shield recorded.
    PreventedDamage {
        per: i64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryBranchKind {
    AlternativeCostPaid(vizier_rules::AlternativeCountCost),
    Random,
    PermanentCountParity,
    RepeatingLifeStakes,
    FixedCoinBatch { count: u16 },
    CalledUntilLossCounters { counter: crate::CounterKind },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockerRestrictionSpec {
    PermanentTypes(Vec<PermanentType>),
    Keyword(GrantedKeyword),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectSetZoneChangeReason {
    Move,
    Discard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectSetZoneChangeSelection {
    Region(super::ObjectSetSelector),
    Operand(super::ObjectSetOperand),
    /// Graveyard arrivals of permanents damaged by the named source this turn.
    DamageDeathArrivalsThisTurn {
        damage_source: EffectRecipient,
        permanent_type: PermanentType,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectSetZoneChangeFollowup {
    None,
    DrawPreviousController,
    SacrificeArrivalsOnControlLoss {
        subject: EffectRecipient,
    },
    /// The controller chooses a subset; return its committed exile arrivals.
    ChooseAndReturnExileArrivalsAtNextEndStep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandResetMovement {
    Discard,
    ShuffleIntoLibrary { include_graveyard: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandResetDraw {
    Fixed(i64),
    MovedFromHand,
    /// Draw the number actually discarded plus a bounded fixed amount.
    MovedFromHandPlus(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestructionPaymentPayer {
    ObservedPlayer,
    AnyPlayer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestructionPaymentSelection {
    Recipient(super::EffectRecipient),
    Set(Box<super::ObjectSetSelector>),
}

/// The procedure executed at a scheduled boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduledPayload {
    Resolve(Box<super::EffectSpec>),
    CapturedObject {
        subject: EffectRecipient,
        action: ScheduledObjectAction,
    },
}

/// Mutation of the object captured when a scheduled procedure is registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduledObjectAction {
    Destroy {
        condition: Option<super::EffectCondition>,
    },
    SacrificeByObjectController,
    SacrificeByAbilityController,
    Move(super::ZoneMoveDestination),
}
