use super::{DurationKind, DurationPlayer, DurationStep, ValueType};

/// Placeholder deadline carried by a controller-untap land-type program.
///
/// The contribution kind supplies the affected object's controller semantics;
/// this value keeps the generic duration operand well-typed until the engine
/// replaces it with that controller's next untap boundary.
pub const CONTROLLER_UNTAP_PLACEHOLDER_DURATION: DurationKind = DurationKind::UntilNextStep {
    player: DurationPlayer::EffectController,
    step: DurationStep::Upkeep,
};

/// Rule-level meanings emitted by declarative continuous-contribution programs.
///
/// These tags distinguish contribution semantics from their operand shapes, so
/// unrelated rules with the same input types cannot be decoded as one another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContributionKind {
    ModifyPowerToughness,
    SetBasePowerToughness,
    SetBasePower,
    GrantKeyword,
    RemoveKeyword,
    SetColor,
    SetSourceChosenColor,
    ReplaceManaProduction,
    AddManaOnTap,
    SetBasicLandType,
    SetBasicLandTypeUntilControllerUntap,
    Animate,
    ProtectionFromColor,
    ProtectionFromCapturedColors,
    SetController,
    GrantAbility,
    GrantAbilityInstance,
    CantBeBlocked,
    CantBeEnchantedByOtherAuras,
    AnimateNoncreatureArtifactManaValue,
    RemoveAllAbilities,
    CantBeRegenerated,
    SetControllerToCapturedPlayer,
    ChangeCardTypes,
    SetCreatureType,
    DefinePowerToughness,
    ModifyPowerToughnessBySourceCounters,
    CanAttackAsThoughNoDefender,
    ReplaceBasicLandMana,
    GrantLandTypeLandwalk,
    SetNonbasicLandType,
    GrantSupertype,
    RemoveSupertype,
    ModifyAttachedPowerToughnessSnowLands,
    GrantSnowLandTypeLandwalk,
    SetBaseToughness,
    ModifyPowerToughnessByOpponentCounters,
    SetColorSet,
    Toxic,
    GrantActivatedAbilitiesFromLandCardsInGraveyards,
    AddSourceChosenColor,
    GrantActivatedAbilitiesFromAllGraveyards,
    AddColorSet,
    SetCardName,
    GrantActivatedAbilitiesFromLinkedExile,
    GrantActivatedAbilitiesFromCraftedExile,
    ProtectionFromMulticolored,
    SetControllerToMonarch,
}

impl ContributionKind {
    pub const ALL: [Self; 48] = [
        Self::ModifyPowerToughness,
        Self::GrantKeyword,
        Self::RemoveKeyword,
        Self::SetColor,
        Self::SetSourceChosenColor,
        Self::ReplaceManaProduction,
        Self::AddManaOnTap,
        Self::SetBasicLandType,
        Self::SetBasicLandTypeUntilControllerUntap,
        Self::Animate,
        Self::ProtectionFromColor,
        Self::ProtectionFromCapturedColors,
        Self::SetController,
        Self::GrantAbility,
        Self::GrantAbilityInstance,
        Self::CantBeBlocked,
        Self::CantBeEnchantedByOtherAuras,
        Self::SetBasePowerToughness,
        Self::AnimateNoncreatureArtifactManaValue,
        Self::RemoveAllAbilities,
        Self::CantBeRegenerated,
        Self::SetControllerToCapturedPlayer,
        Self::SetBasePower,
        Self::ChangeCardTypes,
        Self::SetCreatureType,
        Self::DefinePowerToughness,
        Self::ModifyPowerToughnessBySourceCounters,
        Self::CanAttackAsThoughNoDefender,
        Self::ReplaceBasicLandMana,
        Self::GrantLandTypeLandwalk,
        Self::SetNonbasicLandType,
        Self::GrantSupertype,
        Self::RemoveSupertype,
        Self::ModifyAttachedPowerToughnessSnowLands,
        Self::GrantSnowLandTypeLandwalk,
        Self::SetBaseToughness,
        Self::ModifyPowerToughnessByOpponentCounters,
        Self::SetColorSet,
        Self::Toxic,
        Self::GrantActivatedAbilitiesFromLandCardsInGraveyards,
        Self::AddSourceChosenColor,
        Self::GrantActivatedAbilitiesFromAllGraveyards,
        Self::AddColorSet,
        Self::SetCardName,
        Self::GrantActivatedAbilitiesFromLinkedExile,
        Self::GrantActivatedAbilitiesFromCraftedExile,
        Self::ProtectionFromMulticolored,
        Self::SetControllerToMonarch,
    ];

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::ModifyPowerToughness => 1,
            Self::GrantKeyword => 2,
            Self::RemoveKeyword => 3,
            Self::SetColor => 4,
            Self::SetSourceChosenColor => 23,
            Self::ReplaceManaProduction => 24,
            Self::AddManaOnTap => 25,
            Self::SetBasicLandType => 5,
            Self::SetBasicLandTypeUntilControllerUntap => 20,
            Self::Animate => 6,
            Self::ProtectionFromColor => 7,
            Self::ProtectionFromCapturedColors => 44,
            Self::SetController => 8,
            Self::GrantAbility => 9,
            Self::GrantAbilityInstance => 42,
            Self::CantBeBlocked => 10,
            Self::CantBeEnchantedByOtherAuras => 11,
            Self::SetBasePowerToughness => 12,
            Self::AnimateNoncreatureArtifactManaValue => 13,
            Self::RemoveAllAbilities => 14,
            Self::CantBeRegenerated => 15,
            Self::SetControllerToCapturedPlayer => 16,
            Self::SetBasePower => 17,
            Self::ChangeCardTypes => 18,
            Self::SetCreatureType => 45,
            Self::DefinePowerToughness => 19,
            Self::ModifyPowerToughnessBySourceCounters => 21,
            Self::CanAttackAsThoughNoDefender => 22,
            Self::ReplaceBasicLandMana => 26,
            Self::GrantLandTypeLandwalk => 27,
            Self::SetNonbasicLandType => 28,
            Self::GrantSupertype => 29,
            Self::RemoveSupertype => 30,
            Self::ModifyAttachedPowerToughnessSnowLands => 31,
            Self::GrantSnowLandTypeLandwalk => 32,
            Self::SetBaseToughness => 33,
            Self::ModifyPowerToughnessByOpponentCounters => 34,
            Self::SetColorSet => 35,
            Self::Toxic => 39,
            Self::GrantActivatedAbilitiesFromLandCardsInGraveyards => 36,
            Self::AddSourceChosenColor => 37,
            Self::GrantActivatedAbilitiesFromAllGraveyards => 38,
            Self::AddColorSet => 40,
            Self::SetCardName => 41,
            Self::GrantActivatedAbilitiesFromLinkedExile => 43,
            Self::GrantActivatedAbilitiesFromCraftedExile => 46,
            Self::ProtectionFromMulticolored => 47,
            Self::SetControllerToMonarch => 48,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::ModifyPowerToughness),
            2 => Some(Self::GrantKeyword),
            3 => Some(Self::RemoveKeyword),
            4 => Some(Self::SetColor),
            23 => Some(Self::SetSourceChosenColor),
            24 => Some(Self::ReplaceManaProduction),
            25 => Some(Self::AddManaOnTap),
            5 => Some(Self::SetBasicLandType),
            20 => Some(Self::SetBasicLandTypeUntilControllerUntap),
            6 => Some(Self::Animate),
            7 => Some(Self::ProtectionFromColor),
            44 => Some(Self::ProtectionFromCapturedColors),
            8 => Some(Self::SetController),
            9 => Some(Self::GrantAbility),
            42 => Some(Self::GrantAbilityInstance),
            10 => Some(Self::CantBeBlocked),
            11 => Some(Self::CantBeEnchantedByOtherAuras),
            12 => Some(Self::SetBasePowerToughness),
            13 => Some(Self::AnimateNoncreatureArtifactManaValue),
            14 => Some(Self::RemoveAllAbilities),
            15 => Some(Self::CantBeRegenerated),
            16 => Some(Self::SetControllerToCapturedPlayer),
            17 => Some(Self::SetBasePower),
            18 => Some(Self::ChangeCardTypes),
            45 => Some(Self::SetCreatureType),
            19 => Some(Self::DefinePowerToughness),
            21 => Some(Self::ModifyPowerToughnessBySourceCounters),
            22 => Some(Self::CanAttackAsThoughNoDefender),
            26 => Some(Self::ReplaceBasicLandMana),
            27 => Some(Self::GrantLandTypeLandwalk),
            28 => Some(Self::SetNonbasicLandType),
            29 => Some(Self::GrantSupertype),
            30 => Some(Self::RemoveSupertype),
            31 => Some(Self::ModifyAttachedPowerToughnessSnowLands),
            32 => Some(Self::GrantSnowLandTypeLandwalk),
            33 => Some(Self::SetBaseToughness),
            34 => Some(Self::ModifyPowerToughnessByOpponentCounters),
            35 => Some(Self::SetColorSet),
            39 => Some(Self::Toxic),
            36 => Some(Self::GrantActivatedAbilitiesFromLandCardsInGraveyards),
            37 => Some(Self::AddSourceChosenColor),
            38 => Some(Self::GrantActivatedAbilitiesFromAllGraveyards),
            40 => Some(Self::AddColorSet),
            41 => Some(Self::SetCardName),
            43 => Some(Self::GrantActivatedAbilitiesFromLinkedExile),
            46 => Some(Self::GrantActivatedAbilitiesFromCraftedExile),
            47 => Some(Self::ProtectionFromMulticolored),
            48 => Some(Self::SetControllerToMonarch),
            _ => None,
        }
    }

    #[must_use]
    pub const fn inputs(self) -> &'static [ValueType] {
        match self {
            Self::ModifyPowerToughness
            | Self::SetBasePowerToughness
            | Self::ReplaceManaProduction
            | Self::ReplaceBasicLandMana => &[ValueType::Int, ValueType::Int],
            Self::ModifyPowerToughnessBySourceCounters
            | Self::ModifyPowerToughnessByOpponentCounters
            | Self::Animate
            | Self::ChangeCardTypes
            | Self::AddManaOnTap => &[ValueType::Int, ValueType::Int, ValueType::Int],
            Self::DefinePowerToughness => &[
                ValueType::Bool,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Int,
            ],
            Self::SetBasePower
            | Self::GrantKeyword
            | Self::RemoveKeyword
            | Self::SetColor
            | Self::SetColorSet
            | Self::AddColorSet
            | Self::SetBasicLandType
            | Self::SetBasicLandTypeUntilControllerUntap
            | Self::SetNonbasicLandType
            | Self::GrantSupertype
            | Self::RemoveSupertype
            | Self::Toxic
            | Self::GrantLandTypeLandwalk
            | Self::GrantSnowLandTypeLandwalk
            | Self::SetBaseToughness => &[ValueType::Int],
            Self::SetCreatureType
            | Self::SetSourceChosenColor
            | Self::GrantActivatedAbilitiesFromLandCardsInGraveyards
            | Self::AddSourceChosenColor
            | Self::SetController
            | Self::CantBeBlocked
            | Self::CantBeEnchantedByOtherAuras
            | Self::CantBeRegenerated
            | Self::CanAttackAsThoughNoDefender
            | Self::ModifyAttachedPowerToughnessSnowLands
            | Self::GrantActivatedAbilitiesFromAllGraveyards
            | Self::GrantActivatedAbilitiesFromLinkedExile
            | Self::GrantActivatedAbilitiesFromCraftedExile
            | Self::SetControllerToMonarch => &[],
            Self::GrantAbility | Self::GrantAbilityInstance => &[ValueType::Int, ValueType::Bool],
            Self::ProtectionFromColor | Self::AnimateNoncreatureArtifactManaValue => {
                &[ValueType::Int, ValueType::Bool]
            }
            Self::SetCardName => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::ProtectionFromCapturedColors => &[ValueType::Object, ValueType::Int],
            Self::RemoveAllAbilities | Self::ProtectionFromMulticolored => &[ValueType::Bool],
            Self::SetControllerToCapturedPlayer => &[ValueType::Target],
        }
    }
}

/// Game-owned declarative contribution vocabulary on the common IR. Emission
/// records one typed contribution; collection traversal belongs in bounded
/// queries or loops, not in this constant-price instruction.
pub trait ProgramContribution: Copy + std::fmt::Debug + PartialEq + Eq {
    fn inputs(self) -> &'static [ValueType];
}
impl ProgramContribution for ContributionKind {
    fn inputs(self) -> &'static [ValueType] {
        Self::inputs(self)
    }
}
