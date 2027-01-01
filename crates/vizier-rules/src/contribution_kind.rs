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
    /// Each land the controller taps for mana produces a single unit of
    /// a color chosen independently on that tap (rules 106.12 and 614.1a).
    ChooseLandTapColor,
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
    /// Each affected object's own counters of one kind scale the modifier.
    ModifyPowerToughnessByOwnCounters,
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
    /// Protection from a set of colors that each read takes from permanents
    /// (rule 702.16a). The input says whether these are the permanents that
    /// the source's controller controls; else the recipient.
    ProtectionFromSharedColors,
    /// The attachments that the protection of the same source leaves on the
    /// permanent (rules 702.16n and 702.16p).
    ProtectionKeepsAttachments,
    SetControllerToMonarch,
    /// Switch the affected object’s current power and toughness in layer 7d.
    SwitchPowerToughness,
    /// A single color chosen on resolution for the captured recipient.
    ProtectionFromCapturedColor,
    /// Give the affected object the subtype that the source's controller
    /// chose for the source, in layer 4. The inputs are the type change mode
    /// and whether the chosen type is a basic land type.
    SourceChosenSubtype,
    /// A basic land type chosen on resolution replaces the land types of the
    /// captured recipient. The engine reads the type from the capture.
    SetChosenBasicLandType,
    /// A characteristic-defining power and toughness (rules 604.3 and
    /// 613.4a). Each axis is a multiple of one value of the object plus a
    /// constant. The inputs are the value, then for power and for toughness
    /// whether it is defined, the factor and the constant.
    DefinePowerToughnessByValue,
    /// Colors and subtypes that a characteristic-defining ability states
    /// about its own object (rules 604.3 and 613.3). The inputs are the
    /// color mask, the recorded choice and four subtype tags.
    DefineCharacteristics,
    /// The affected object has the activated abilities of each object that
    /// the contribution's set program selects (rule 613.1f).
    GrantActivatedAbilitiesFromSet,
    /// Each affected object's base power and toughness are its own mana
    /// value (rule 613.4b). The type change of the same ability chooses the
    /// objects (rule 613.6).
    SetBasePowerToughnessToManaValue,
    /// Each affected object's base power and toughness are the number of
    /// counters of one kind on it (rule 613.4b). The input is the kind.
    SetBasePowerToughnessToCounterCount,
    /// The affected object has the listed keywords of each object that the
    /// contribution's set program selects, with their qualities (rules 613.1f
    /// and 702.16). The input is the mask of keyword families.
    GrantKeywordsFromSet,
    /// The abilities of the families that the input names, of each object of
    /// the contribution's set.
    GrantKindedAbilitiesFromSet,
    /// The creature types of the cards that the set program selects.
    SetCreatureTypesFromSet,
    /// The activated abilities of the selected objects but mana abilities.
    GrantNonManaActivatedAbilitiesFromSet,
    /// The activated abilities of the selected objects, each usable once
    /// each turn.
    GrantOnceActivatedAbilitiesFromSet,
    /// The affected object gains the creature type or the basic land type
    /// that its creation captured, and keeps its other types (rule 205.1b).
    AddChosenSubtype,
    /// The recipient gains landwalk of the captured basic land type (702.14).
    GrantChosenLandwalk,
    /// Grant every activated ability of a captured permanent at resolution.
    /// The color mask is empty or names one color spendable as any color.
    GrantActivatedAbilitiesFromPermanent,
}

impl ContributionKind {
    pub const ALL: [Self; 69] = [
        Self::ModifyPowerToughness,
        Self::GrantKeyword,
        Self::RemoveKeyword,
        Self::SetColor,
        Self::SetSourceChosenColor,
        Self::ReplaceManaProduction,
        Self::ChooseLandTapColor,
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
        Self::ModifyPowerToughnessByOwnCounters,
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
        Self::ProtectionFromSharedColors,
        Self::ProtectionKeepsAttachments,
        Self::SetControllerToMonarch,
        Self::SwitchPowerToughness,
        Self::ProtectionFromCapturedColor,
        Self::SourceChosenSubtype,
        Self::SetChosenBasicLandType,
        Self::DefinePowerToughnessByValue,
        Self::DefineCharacteristics,
        Self::GrantActivatedAbilitiesFromSet,
        Self::SetBasePowerToughnessToManaValue,
        Self::SetBasePowerToughnessToCounterCount,
        Self::GrantKeywordsFromSet,
        Self::GrantKindedAbilitiesFromSet,
        Self::SetCreatureTypesFromSet,
        Self::GrantNonManaActivatedAbilitiesFromSet,
        Self::GrantOnceActivatedAbilitiesFromSet,
        Self::AddChosenSubtype,
        Self::GrantChosenLandwalk,
        Self::GrantActivatedAbilitiesFromPermanent,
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
            Self::ChooseLandTapColor => 64,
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
            Self::ModifyPowerToughnessByOwnCounters => 162,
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
            Self::ProtectionFromSharedColors => 62,
            Self::ProtectionKeepsAttachments => 112,
            Self::SetControllerToMonarch => 48,
            Self::SwitchPowerToughness => 49,
            Self::ProtectionFromCapturedColor => 50,
            Self::SourceChosenSubtype => 51,
            Self::SetChosenBasicLandType => 52,
            Self::DefinePowerToughnessByValue => 53,
            Self::DefineCharacteristics => 54,
            Self::GrantActivatedAbilitiesFromSet => 55,
            Self::SetBasePowerToughnessToManaValue => 56,
            Self::SetBasePowerToughnessToCounterCount => 57,
            Self::GrantKeywordsFromSet => 58,
            Self::GrantKindedAbilitiesFromSet => 202,
            Self::SetCreatureTypesFromSet => 59,
            Self::GrantNonManaActivatedAbilitiesFromSet => 60,
            Self::GrantOnceActivatedAbilitiesFromSet => 61,
            Self::AddChosenSubtype => 182,
            Self::GrantChosenLandwalk => 63,
            Self::GrantActivatedAbilitiesFromPermanent => 65,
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
            64 => Some(Self::ChooseLandTapColor),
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
            162 => Some(Self::ModifyPowerToughnessByOwnCounters),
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
            62 => Some(Self::ProtectionFromSharedColors),
            112 => Some(Self::ProtectionKeepsAttachments),
            48 => Some(Self::SetControllerToMonarch),
            49 => Some(Self::SwitchPowerToughness),
            50 => Some(Self::ProtectionFromCapturedColor),
            51 => Some(Self::SourceChosenSubtype),
            52 => Some(Self::SetChosenBasicLandType),
            53 => Some(Self::DefinePowerToughnessByValue),
            54 => Some(Self::DefineCharacteristics),
            55 => Some(Self::GrantActivatedAbilitiesFromSet),
            56 => Some(Self::SetBasePowerToughnessToManaValue),
            57 => Some(Self::SetBasePowerToughnessToCounterCount),
            58 => Some(Self::GrantKeywordsFromSet),
            202 => Some(Self::GrantKindedAbilitiesFromSet),
            59 => Some(Self::SetCreatureTypesFromSet),
            60 => Some(Self::GrantNonManaActivatedAbilitiesFromSet),
            61 => Some(Self::GrantOnceActivatedAbilitiesFromSet),
            182 => Some(Self::AddChosenSubtype),
            63 => Some(Self::GrantChosenLandwalk),
            65 => Some(Self::GrantActivatedAbilitiesFromPermanent),
            _ => None,
        }
    }

    #[must_use]
    pub const fn inputs(self) -> &'static [ValueType] {
        match self {
            Self::ModifyPowerToughness
            | Self::SetBasePowerToughness
            | Self::ReplaceManaProduction
            | Self::ReplaceBasicLandMana
            | Self::SourceChosenSubtype => &[ValueType::Int, ValueType::Int],
            Self::ModifyPowerToughnessBySourceCounters
            | Self::ModifyPowerToughnessByOpponentCounters
            | Self::ModifyPowerToughnessByOwnCounters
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
            | Self::SetBaseToughness
            | Self::SetBasePowerToughnessToCounterCount
            | Self::GrantKeywordsFromSet
            | Self::GrantKindedAbilitiesFromSet
            | Self::SetCreatureTypesFromSet
            | Self::ProtectionKeepsAttachments => &[ValueType::Int],
            Self::SetCreatureType
            | Self::ChooseLandTapColor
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
            | Self::GrantActivatedAbilitiesFromSet
            | Self::GrantNonManaActivatedAbilitiesFromSet
            | Self::GrantOnceActivatedAbilitiesFromSet
            | Self::SetBasePowerToughnessToManaValue
            | Self::GrantActivatedAbilitiesFromLinkedExile
            | Self::GrantActivatedAbilitiesFromCraftedExile
            | Self::SetControllerToMonarch
            | Self::SwitchPowerToughness
            | Self::SetChosenBasicLandType
            | Self::GrantChosenLandwalk
            | Self::AddChosenSubtype => &[],
            Self::GrantAbility | Self::GrantAbilityInstance => &[ValueType::Int, ValueType::Bool],
            Self::ProtectionFromColor | Self::AnimateNoncreatureArtifactManaValue => {
                &[ValueType::Int, ValueType::Bool]
            }
            Self::DefineCharacteristics => &[ValueType::Int; 6],
            Self::DefinePowerToughnessByValue => &[
                ValueType::Int,
                ValueType::Bool,
                ValueType::Int,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::SetCardName => &[
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
                ValueType::Int,
            ],
            Self::ProtectionFromCapturedColors => &[ValueType::Object, ValueType::Int],
            Self::ProtectionFromCapturedColor => &[ValueType::Color],
            Self::RemoveAllAbilities
            | Self::ProtectionFromMulticolored
            | Self::ProtectionFromSharedColors => &[ValueType::Bool],
            Self::SetControllerToCapturedPlayer => &[ValueType::Target],
            Self::GrantActivatedAbilitiesFromPermanent => &[ValueType::Int, ValueType::Target],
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
