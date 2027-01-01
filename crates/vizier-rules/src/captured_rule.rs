//! Rules carried by an effect with a locked player or object subject.
#![forbid(clippy::wildcard_enum_match_arm)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapturedRuleKind {
    AttackIfAble,
    CantBlock,
    CantRegenerateDamagedBySource,
    RememberLinkedExilePayment,
    RestoreLinkedExilePayment,
    ControlBlockers,
    CantPreventOrRedirectDamageToObject,
    ExileDamagedBySourceInsteadOfDying,
    CantAttack,
    Goad,
    Detain,
    CantBlockSource,
    /// The captured creature assigns no combat damage for the effect duration.
    AssignsNoCombatDamage,
    CantRegenerate,
    /// Spells the subject player casts have flash timing until end of turn.
    CastSpellsAsThoughFlash,
    /// The captured player's life total cannot change.
    PlayerLifeTotalLocked,
    /// The captured player has protection from all objects.
    PlayerProtectionFromEverything,
    /// The captured creature must be blocked while it attacks, if able.
    MustBeBlockedIfAble,
    /// Each creature able to block the captured creature does so.
    MustBeBlockedByAllAble,
    /// The captured creature blocks at least one attacker, if able.
    BlockIfAble,
    /// A creature that would die is exiled instead (rule 614.6). The captured
    /// player is the one who created the rule.
    ExileDyingCreatures,
    /// The same for the creatures that opponents of the captured player
    /// control.
    ExileDyingOpposingCreatures,
    /// A permanent that the captured object dealt damage to this turn is
    /// exiled instead of dying.
    ExilePermanentsDamagedBySourceInsteadOfDying,
    /// A card that would be put into the captured player's graveyard from
    /// anywhere is exiled instead (rule 614.6).
    ExileOwnedCardsInsteadOfGraveyard,
    /// Exile each permanent the captured player controls that would go to
    /// a graveyard and register the linked return for that move's arrivals.
    ExileControlledPermanentsUntilEndStep,
    /// The captured creature is goaded by the rule's controller for the
    /// duration that the effect states (rule 701.15a).
    LastingGoad,
    /// A planeswalk that a roll of the planar die would cause is chaos
    /// instead (rule 901.8). The captured player created the rule.
    PlaneswalkByDieIsChaos,
    /// Each blank roll of the planar die is a chaos roll (rule 901.9).
    BlankPlanarRollsAreChaos,
    /// The captured player chooses how the creatures of their opponents
    /// block, and no others (rule 509.1).
    ControlOpposingBlockers,
}

impl CapturedRuleKind {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::AttackIfAble => 1,
            Self::CantBlock => 2,
            Self::CantRegenerateDamagedBySource => 4,
            Self::RememberLinkedExilePayment => 5,
            Self::RestoreLinkedExilePayment => 6,
            Self::ControlBlockers => 7,
            Self::CantPreventOrRedirectDamageToObject => 8,
            Self::ExileDamagedBySourceInsteadOfDying => 9,
            Self::CantAttack => 10,
            Self::Goad => 11,
            Self::Detain => 12,
            Self::CantBlockSource => 14,
            Self::AssignsNoCombatDamage => 15,
            Self::CantRegenerate => 16,
            Self::CastSpellsAsThoughFlash => 17,
            Self::PlayerLifeTotalLocked => 18,
            Self::PlayerProtectionFromEverything => 19,
            Self::MustBeBlockedIfAble => 20,
            Self::MustBeBlockedByAllAble => 21,
            Self::BlockIfAble => 22,
            Self::ExileDyingCreatures => 33,
            Self::ExileDyingOpposingCreatures => 34,
            Self::ExilePermanentsDamagedBySourceInsteadOfDying => 35,
            Self::ExileOwnedCardsInsteadOfGraveyard => 36,
            Self::ExileControlledPermanentsUntilEndStep => 241,
            Self::LastingGoad => 27,
            Self::PlaneswalkByDieIsChaos => 116,
            Self::BlankPlanarRollsAreChaos => 117,
            Self::ControlOpposingBlockers => 137,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::AttackIfAble),
            2 => Some(Self::CantBlock),
            4 => Some(Self::CantRegenerateDamagedBySource),
            5 => Some(Self::RememberLinkedExilePayment),
            6 => Some(Self::RestoreLinkedExilePayment),
            7 => Some(Self::ControlBlockers),
            8 => Some(Self::CantPreventOrRedirectDamageToObject),
            9 => Some(Self::ExileDamagedBySourceInsteadOfDying),
            10 => Some(Self::CantAttack),
            11 => Some(Self::Goad),
            12 => Some(Self::Detain),
            14 => Some(Self::CantBlockSource),
            15 => Some(Self::AssignsNoCombatDamage),
            16 => Some(Self::CantRegenerate),
            17 => Some(Self::CastSpellsAsThoughFlash),
            18 => Some(Self::PlayerLifeTotalLocked),
            19 => Some(Self::PlayerProtectionFromEverything),
            20 => Some(Self::MustBeBlockedIfAble),
            21 => Some(Self::MustBeBlockedByAllAble),
            22 => Some(Self::BlockIfAble),
            27 => Some(Self::LastingGoad),
            33 => Some(Self::ExileDyingCreatures),
            34 => Some(Self::ExileDyingOpposingCreatures),
            35 => Some(Self::ExilePermanentsDamagedBySourceInsteadOfDying),
            36 => Some(Self::ExileOwnedCardsInsteadOfGraveyard),
            241 => Some(Self::ExileControlledPermanentsUntilEndStep),
            116 => Some(Self::PlaneswalkByDieIsChaos),
            117 => Some(Self::BlankPlanarRollsAreChaos),
            137 => Some(Self::ControlOpposingBlockers),
            _ => None,
        }
    }
}

#[test]
fn controlled_exile_tag_round_trip_and_unknown_refusal() {
    let rule = CapturedRuleKind::ExileControlledPermanentsUntilEndStep;
    assert_eq!(rule.tag(), 241);
    assert_eq!(CapturedRuleKind::from_tag(241), Some(rule));
    assert_eq!(CapturedRuleKind::from_tag(u8::MAX), None);
}
