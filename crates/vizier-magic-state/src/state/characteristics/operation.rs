//! Typed continuous-effect operations registered by characteristic rules.
use vizier_content_magic::{AbilityDefId, CardTypeId, SubtypeId};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacteristicEffectOperation {
    SetCardName {
        target_capture: usize,
        name_capture: usize,
    },
    AddPowerToughness {
        target_capture: usize,
        power_capture: usize,
        toughness_capture: usize,
    },
    ChangeCapturedCardTypes {
        target_capture: usize,
        card_types_capture: usize,
        type_change_capture: usize,
        subtype_capture: usize,
    },
    AddCardType {
        card_type: CardTypeId,
    },
    SwitchPowerToughness {
        target_capture: usize,
    },
    SetPowerToughness {
        target_capture: usize,
        power_capture: Option<usize>,
        toughness_capture: Option<usize>,
    },
    SetController {
        target_capture: usize,
        controller_capture: usize,
    },
    SetColors {
        target_capture: usize,
        color_captures: [usize; 5],
    },
    /// The target gains these colors and keeps its own (rule 105.3).
    AddColors {
        target_capture: usize,
        color_captures: [usize; 5],
    },
    SetColor {
        target_capture: usize,
        color_capture: usize,
    },
    /// The target loses its colors (rule 105.3).
    SetColorless {
        target_capture: usize,
    },
    GrantKeyword {
        target_capture: usize,
        keyword_capture: usize,
    },
    GrantSupertype {
        target_capture: usize,
        supertype_capture: usize,
    },
    GrantLandTypeLandwalk {
        target_capture: usize,
        land_type_capture: usize,
        snow: bool,
    },
    RemoveKeyword {
        keyword_capture: usize,
    },
    RemoveSupertype {
        target_capture: usize,
        supertype_capture: usize,
    },
    GrantAbility {
        target_capture: usize,
        ability_capture: usize,
    },
    /// An independent instance whose granting player can spend the
    /// captured color as any color to activate that instance.
    GrantAbilityWithSpending {
        target_capture: usize,
        ability_capture: usize,
        color_capture: usize,
    },
    GrantAbilityInstance {
        target_capture: usize,
        ability_capture: usize,
    },
    BecomeAura,
    BecomeNonAura,
    /// A copy effect (CR 613.2a). The copied values are stored on the object,
    /// so this part has nothing to derive.
    CopyValues,
    RemoveAbility {
        ability_capture: usize,
    },
    RemoveAllAbilities,
    SetPowerToughnessToManaValue,
    SetBasicLandType {
        target_capture: usize,
        subtype: SubtypeId,
        mana_ability: AbilityDefId,
    },
    SubstituteBasicLandType {
        target_capture: usize,
        from_capture: usize,
        to_capture: usize,
    },
    SubstituteColor {
        target_capture: usize,
        from_capture: usize,
        to_capture: usize,
    },
}
