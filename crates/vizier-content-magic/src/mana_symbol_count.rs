//! Colored-symbol membership shared by devotion and chroma (CR 107.4).
use crate::{ManaKind, ManaSymbol};

/// A hybrid symbol contributes once for a matching color, irrespective of payment.
#[must_use]
pub fn has_color(symbol: &ManaSymbol, color: ManaKind) -> bool {
    match symbol {
        ManaSymbol::Kind(kind)
        | ManaSymbol::Phyrexian(kind)
        | ManaSymbol::GenericHybrid(_, kind) => *kind == color,
        ManaSymbol::Hybrid(left, right) | ManaSymbol::PhyrexianHybrid(left, right) => {
            *left == color || *right == color
        }
        ManaSymbol::Generic(_) | ManaSymbol::Variable | ManaSymbol::Snow => false,
    }
}

/// The increase a permanent contributes to each devotion query (rule
/// 700.5a). Read the copiable abilities before later layers apply. Count
/// each instance once, even for a combination of colors. This is separate
/// from counting symbols in the cost, which can be absent on a copy.
#[must_use]
pub fn devotion_bonus(
    catalog: &crate::DefinitionCatalog,
    abilities: &[crate::AbilityDefId],
) -> Option<i64> {
    let mut total = 0_i64;
    for id in abilities {
        let ability = catalog.ability(*id)?;
        for program in &ability.programs.continuous {
            if let Ok(crate::StaticRestriction::ControllerDevotionBonus { amount }) =
                crate::decode_static_restriction(catalog.program(*program)?)
            {
                total = total.checked_add(i64::from(amount))?;
            }
        }
    }
    Some(total)
}

/// Count symbols, not mana value, color identity, or mana actually spent.
#[must_use]
pub fn count(symbols: &[ManaSymbol], color: ManaKind) -> Option<i64> {
    i64::try_from(
        symbols
            .iter()
            .filter(|symbol| has_color(symbol, color))
            .count(),
    )
    .ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn colored_symbols_count_once_and_ignore_generic_variable_and_snow() {
        let symbols = [
            ManaSymbol::Generic(9),
            ManaSymbol::Variable,
            ManaSymbol::Snow,
            ManaSymbol::Kind(ManaKind::White),
            ManaSymbol::Hybrid(ManaKind::White, ManaKind::Blue),
            ManaSymbol::GenericHybrid(2, ManaKind::White),
            ManaSymbol::Phyrexian(ManaKind::White),
            ManaSymbol::Kind(ManaKind::Colorless),
            ManaSymbol::Kind(ManaKind::Green),
        ];
        assert_eq!(count(&symbols, ManaKind::White), Some(4));
        assert_eq!(count(&symbols, ManaKind::Blue), Some(1));
        assert_eq!(count(&symbols, ManaKind::Black), Some(0));
        assert_eq!(count(&[], ManaKind::White), Some(0));
        assert!(has_color(
            &ManaSymbol::Hybrid(ManaKind::White, ManaKind::White),
            ManaKind::White
        ));
    }
}

#[cfg(test)]
pub(crate) mod tag_tests {
    use crate::{CharacteristicCount, ManaColor};
    pub(crate) fn numeric_tags_keep_scope_and_color_distinct() {
        let mut tags = std::collections::BTreeSet::new();
        for color in ManaColor::ALL {
            for count in [
                CharacteristicCount::OwnManaSymbols(color),
                CharacteristicCount::ControllerGraveyardManaSymbols(color),
                CharacteristicCount::ControllerPermanentManaSymbols(color),
            ] {
                assert!(tags.insert(count.runtime_tag()));
                assert_eq!(
                    CharacteristicCount::from_runtime_tag(count.runtime_tag()),
                    Some(count)
                );
            }
        }
        assert_eq!(
            CharacteristicCount::OwnManaSymbols(ManaColor::White).runtime_tag(),
            34
        );
        assert_eq!(
            CharacteristicCount::from_runtime_tag(33),
            Some(CharacteristicCount::SourceControllerCreatures)
        );
        assert_eq!(
            CharacteristicCount::from_runtime_tag(53),
            Some(CharacteristicCount::AllGraveyardCardTypes)
        );
        assert_eq!(
            CharacteristicCount::from_runtime_tag(58),
            Some(CharacteristicCount::OtherCreaturesSharingCreatureType)
        );
        assert_eq!(
            CharacteristicCount::from_runtime_tag(59),
            Some(CharacteristicCount::OtherControlledCreaturesSharingName)
        );
        assert_eq!(
            CharacteristicCount::from_runtime_tag(60),
            Some(CharacteristicCount::AttachedEquipment)
        );
        assert_eq!(
            CharacteristicCount::from_runtime_tag(61),
            Some(CharacteristicCount::OwnColors)
        );
        assert_eq!(CharacteristicCount::from_runtime_tag(62), None);
    }
}
