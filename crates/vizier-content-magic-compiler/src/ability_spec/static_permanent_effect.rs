use super::{
    BasicLandType, CardTypeChangeMode, CombatParticipationRole, GrantedKeyword, ManaColor,
    ManaKind, PermanentType,
};

/// One independently composable rule applied by a static permanent selector.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum StaticPermanentEffect {
    ChangeCardTypes {
        card_types: Vec<PermanentType>,
        subtype: Option<String>,
        type_change: CardTypeChangeMode,
    },
    RemoveAllAbilities,
    SetCardName(String),
    ControlByMonarch,
    SetColors(Vec<ManaColor>),
    AddColor(ManaColor),
    GrantActivatedAbilitiesFromLandCardsInGraveyards,
    AddSourceChosenColorToAllObjects,
    SourceChosenSubtype {
        land: bool,
        type_change: CardTypeChangeMode,
    },
    SetSourceChosenColor,
    SetBasePowerToughness {
        power: i64,
        toughness: i64,
    },
    SetBasePower(i64),
    SetBaseToughness(i64),
    ModifyPowerToughness {
        power: i64,
        toughness: i64,
    },
    AssignCombatDamageEqualToToughness,
    ModifyPowerToughnessSnowLands,
    GrantKeyword(GrantedKeyword),
    ProtectionFromMulticolored {
        source_attachment_exempt: bool,
    },
    GrantSupertype(crate::Supertype),
    RemoveSupertype(crate::Supertype),
    RemoveKeyword(GrantedKeyword),
    RestrictAuraAttachment {
        source_attachment_exempt: bool,
        preserve_existing: bool,
    },
    RestrictControllerChangeToOtherPlayers,
    RestrictBlockersByPermanentTypes(Vec<PermanentType>),
    RestrictBlockersByPermanentTypesOrColor {
        permanent_types: Vec<PermanentType>,
        color: ManaColor,
    },
    RestrictBlockersByPowerAtLeastIfDefenderControlsSnowLand {
        minimum_power: i64,
    },
    RestrictBlockersByPowerAtLeast {
        minimum_power: i64,
    },
    RestrictBlockersUnlessAttackingOwnerOrOwnersPermanent,
    /// Selected creatures can attack only if their controller sacrifices one
    /// land for each of them that attacks. The selector names the color.
    RestrictAttackUnlessControllerSacrificesLand,
    RestrictAttackUnlessControllerSacrificesBasicLands {
        count: u16,
        basic_land_type: BasicLandType,
    },
    RestrictBlockersByColor(ManaColor),
    RestrictTargetingByPermanentTypes {
        origin: crate::StaticTargetingOrigin,
        permanent_types: Vec<PermanentType>,
    },
    RestrictTargetingUnlessAttackedOrBlocked,
    RestrictBlockUnlessControllerPays {
        generic_cost: u32,
    },
    RestrictAttackUnlessControllerPays {
        generic_cost: u32,
    },
    /// An attack on the source's controller or their planeswalkers costs
    /// generic mana.
    RestrictAttackOfSourceControllerUnlessPaid {
        generic_cost: u32,
        player: bool,
        planeswalkers: bool,
    },
    RestrictTargetingByColor {
        origin: crate::StaticTargetingOrigin,
        color: ManaColor,
    },
    RestrictAttackersToAlone,
    CombatParticipationRequirement {
        role: CombatParticipationRole,
        minimum_other_creatures: u16,
    },
    BlockableOnlyByWalls,
    CanBlockAnyNumber,
    ReplaceLandManaWith(ManaKind),
    RestrictAttacking,
    RequireAttackEachCombatIfAble,
    RestrictAttackOfSourceController,
    RequireAttackAttachedControllerEachCombatIfAble,
    RestrictBlocking,
    RestrictToAtMostOneBlocker,
    RestrictActivatedAbilities,
    AllowControllerIgnoreAttachedRestrictions {
        sacrifice: bool,
    },
    RestrictAttackIfAttackedDuringControllersLastTurn,
    RestrictControllerSpellCastingByPermanentType(PermanentType),
    GrantChosenLandTypeLandwalk,
    GrantChosenSnowLandTypeLandwalk,
    RestrictAttackOfSourceControllerOrPlaneswalkers,
}
