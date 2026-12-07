use crate::{EffectRecipient, NumberExpr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BasePowerToughnessValue {
    Fixed {
        power: NumberExpr,
        toughness: Option<NumberExpr>,
    },
    RecipientManaValue,
    TargetPowerPlus(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockPowerRestriction {
    MinimumPower(i64),
    MinimumPowerForColor {
        minimum_power: i64,
        color: crate::ManaColor,
    },
    MinimumPowerUnlessPaid {
        minimum_power: i64,
        generic_cost: u32,
    },
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CombatParticipationRole {
    Attacker,
    Blocker,
}

pub use vizier_content_magic::attached_combat_power_damage_program::CombatDamageAmount as UnblockedDamageAmount;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CombatCountSpec {
    BlockersBeyondFirst,
    OtherParticipantsWithSubtype {
        role: CombatParticipationRole,
        subtype: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryTopAction {
    /// At the enchanted creature controller's upkeep, reveal that player's top
    /// card: a land destroys the creature, otherwise modify it until end of turn.
    AttachedControllerLandBranch {
        power: i64,
        toughness: i64,
    },
    /// Optionally plot a nonland card, then put the remaining cards into hand.
    PlotNonlandRestToHand {
        count: u16,
    },
    PublicLibraryPiles {
        count: u16,
        opponent_separates: bool,
    },
    /// A compound Magic instruction: reveal, creature selection, +1/+1 counters, hexproof and shuffle.
    RevealCreatureWithCountersAndHexproof {
        count: u16,
        counters: u16,
    },
    RevealedDraw {
        count: u16,
        disposition: vizier_rules::RevealedDrawDisposition,
    },
    ExileForPlay {
        count: u16,
        duration: vizier_rules::DurationKind,
    },
    ExileForPlayIfFreerunning {
        ordinary_count: u16,
    },
    ExileUntilNextExile,
    ExileAndPlayDuringResolution {
        count: u16,
    },
    RandomExileAndReorder {
        look: u16,
        count: u16,
    },
    ChooseInspectedCardToHand {
        count: u16,
        remainder: vizier_content_magic::inspected_library_hand::Remainder,
        choice: Box<crate::ResolutionObjectChoiceSpec>,
    },
    ChooseInspectedPlacement {
        card_type: crate::PermanentType,
        tapped: bool,
        fallback: vizier_content_magic::inspected_top_placement::Fallback,
    },
    ExileFaceDownToHandAtNextEndStep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChosenValueUse {
    Record { recipient: EffectRecipient },
    SetSourceColors,
    SetTargetColor,
    RecordAndSetAttachedObjectColors,
    RecordAndSetTargetColors,
    SetSourceCreatureType,
    SetAttachedCreatureType,
    CompareTopCard { missed_damage: i64 },
    ConsultLibrary { initial_exile: u32 },
}

/// The typed subject of a private observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectionSubject {
    TargetObject,
    TargetHand {
        random_card: bool,
    },
    LibraryTop {
        owner: crate::EffectPlayer,
        count: u16,
    },
}
