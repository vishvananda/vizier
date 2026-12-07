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
    BlockSourceIfAble,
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
            Self::BlockSourceIfAble => 13,
            Self::CantBlockSource => 14,
            Self::AssignsNoCombatDamage => 15,
            Self::CantRegenerate => 16,
            Self::CastSpellsAsThoughFlash => 17,
            Self::PlayerLifeTotalLocked => 18,
            Self::PlayerProtectionFromEverything => 19,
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
            13 => Some(Self::BlockSourceIfAble),
            14 => Some(Self::CantBlockSource),
            15 => Some(Self::AssignsNoCombatDamage),
            16 => Some(Self::CantRegenerate),
            17 => Some(Self::CastSpellsAsThoughFlash),
            18 => Some(Self::PlayerLifeTotalLocked),
            19 => Some(Self::PlayerProtectionFromEverything),
            _ => None,
        }
    }
}
