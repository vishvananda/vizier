#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardTypeChangeMode {
    Replace,
    RetainExisting,
    /// Set land subtypes with the ability replacement required by CR 305.7.
    ReplaceLandSubtypes,
    RetainCardTypesReplaceCreatureSubtypes,
    /// Remove every creature type and keep all other types (CR 205.1a). The
    /// operation names no card type and no subtype.
    ClearCreatureSubtypes,
    /// Remove the one named subtype and keep all other types.
    RemoveSubtype,
    /// A creature gains every creature type and keeps all other types
    /// (CR 205.3m, 613.1d). The operation names no card type and no subtype.
    AllCreatureSubtypes,
    /// Remove the named card types and the subtypes that no remaining card
    /// type can have (CR 205.1a). The operation names no subtype.
    RemoveCardTypes,
    /// Remove every subtype of the one named card type and keep the card
    /// types and the other subtypes (CR 205.1a). The operation names no
    /// subtype.
    ClearSubtypesOfCardType,
}

impl CardTypeChangeMode {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::Replace => 0,
            Self::RetainExisting => 1,
            Self::ReplaceLandSubtypes => 3,
            Self::RetainCardTypesReplaceCreatureSubtypes => 2,
            Self::ClearCreatureSubtypes => 4,
            Self::RemoveSubtype => 5,
            Self::AllCreatureSubtypes => 6,
            Self::RemoveCardTypes => 7,
            Self::ClearSubtypesOfCardType => 8,
        }
    }

    #[must_use]
    pub const fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::Replace),
            1 => Some(Self::RetainExisting),
            3 => Some(Self::ReplaceLandSubtypes),
            2 => Some(Self::RetainCardTypesReplaceCreatureSubtypes),
            4 => Some(Self::ClearCreatureSubtypes),
            5 => Some(Self::RemoveSubtype),
            6 => Some(Self::AllCreatureSubtypes),
            7 => Some(Self::RemoveCardTypes),
            8 => Some(Self::ClearSubtypesOfCardType),
            _ => None,
        }
    }
}

type DecodedTypes = (
    [Option<crate::PermanentType>; 4],
    Option<&'static str>,
    CardTypeChangeMode,
);

pub(super) fn decode_operands(
    card_type_mask: i64,
    subtype: i64,
    type_change: i64,
) -> Result<DecodedTypes, super::StaticProgramError> {
    use super::StaticProgramError;
    use crate::PermanentType;
    let mask = u8::try_from(card_type_mask).map_err(|_| StaticProgramError)?;
    let mut card_types = [None; 4];
    let mut count = 0usize;
    let mut known_mask = 0u8;
    for card_type in PermanentType::ALL {
        known_mask |= card_type.runtime_bit();
        if mask & card_type.runtime_bit() != 0 {
            *card_types.get_mut(count).ok_or(StaticProgramError)? = Some(card_type);
            count += 1;
        }
    }
    if mask & !known_mask != 0 {
        return Err(StaticProgramError);
    }
    let subtype = match subtype {
        -1 => None,
        value => Some(crate::characteristic_subtype_name(value).ok_or(StaticProgramError)?),
    };
    let mode = CardTypeChangeMode::from_runtime_tag(type_change).ok_or(StaticProgramError)?;
    let valid_operands = match mode {
        CardTypeChangeMode::Replace
        | CardTypeChangeMode::RetainExisting
        | CardTypeChangeMode::ReplaceLandSubtypes
        | CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes => {
            count != 0 || subtype.is_some()
        }
        CardTypeChangeMode::ClearCreatureSubtypes | CardTypeChangeMode::AllCreatureSubtypes => {
            count == 0 && subtype.is_none()
        }
        CardTypeChangeMode::RemoveCardTypes => count != 0 && subtype.is_none(),
        CardTypeChangeMode::ClearSubtypesOfCardType => count == 1 && subtype.is_none(),
        CardTypeChangeMode::RemoveSubtype => count == 0 && subtype.is_some(),
    };
    if !valid_operands {
        return Err(StaticProgramError);
    }
    if mode == CardTypeChangeMode::ReplaceLandSubtypes
        && (card_types != [Some(PermanentType::Land), None, None, None]
            || !subtype.is_some_and(|name| {
                crate::BasicLandType::ALL
                    .iter()
                    .any(|ty| ty.oracle_name() == name)
            }))
    {
        return Err(StaticProgramError);
    }
    Ok((card_types, subtype, mode))
}
