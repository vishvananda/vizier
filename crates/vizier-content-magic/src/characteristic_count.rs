use crate::CharacteristicCount;

impl CharacteristicCount {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::OwnManaSymbols(color) => 34 + color as i64,
            Self::ControllerGraveyardManaSymbols(color) => 40 + color as i64,
            Self::ControllerPermanentManaSymbols(color) => 46 + color as i64,
            Self::SourceControllerColors => 26,
            Self::SourceControllerMonocolor(color) => 65 + color as i64,
            Self::SourceControllerColor(color) => match color {
                crate::ManaColor::White => 27,
                crate::ManaColor::Blue => 28,
                crate::ManaColor::Black => 29,
                crate::ManaColor::Red => 30,
                crate::ManaColor::Green => 31,
                crate::ManaColor::Colorless => 32,
            },
            Self::CraftedMaterialColors => 18,
            Self::CraftedMaterialColor(color) => match color {
                crate::ManaColor::White => 19,
                crate::ManaColor::Blue => 20,
                crate::ManaColor::Black => 21,
                crate::ManaColor::Red => 22,
                crate::ManaColor::Green => 23,
                crate::ManaColor::Colorless => 24,
            },
            Self::BattlefieldCreaturesNamedSource => 1,
            Self::SourceControllerNonWallCreatures => 2,
            Self::SourceControllerSwamps => 3,
            Self::SourceControllerOrAttackingDefenderForests => 4,
            Self::OpponentsArtifacts => 5,
            Self::ChosenPlayerCreatures => 6,
            Self::AllGraveyardCreatureCards => 7,
            Self::OpponentsSwamps => 8,
            Self::OpponentsWhiteNontokenPermanentsAndGraveyardCards => 9,
            Self::ActivePlayerChosenColorNontokenPermanents => 10,
            Self::ManaSpentToCast => 64,
            Self::SourceControllerForests => 11,
            Self::SourceControllerSnowLands => 12,
            Self::AllGraveyardArtifactCards => 13,
            Self::AllGraveyardCards => 14,
            Self::SourceControllerBasicLandTypes => 15,
            Self::SourceControllerArtifacts => 16,
            Self::SourceControllerEnchantments => 52,
            Self::SourceControllerLands => 17,
            Self::SourceControllerGraveyardInstantOrSorceryCards => 25,
            Self::SourceControllerCreatures => 33,
            Self::AllGraveyardCardTypes => 53,
            Self::SourceControllerGraveyardCreatureCards => 54,
            Self::SourceControllerHandSize => 55,
            Self::SourceControllerGraveyardCards => 56,
            Self::AttachedAurasAndEquipment => 57,
            Self::OtherCreaturesSharingCreatureType => 58,
            Self::OtherControlledCreaturesSharingName => 59,
            Self::AttachedEquipment => 60,
            Self::OwnColors => 61,
            Self::OwnBushidoValue => 63,
        }
    }

    #[must_use]
    pub const fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            34 => Some(Self::OwnManaSymbols(crate::ManaColor::White)),
            35 => Some(Self::OwnManaSymbols(crate::ManaColor::Blue)),
            36 => Some(Self::OwnManaSymbols(crate::ManaColor::Black)),
            37 => Some(Self::OwnManaSymbols(crate::ManaColor::Red)),
            38 => Some(Self::OwnManaSymbols(crate::ManaColor::Green)),
            39 => Some(Self::OwnManaSymbols(crate::ManaColor::Colorless)),
            40 => Some(Self::ControllerGraveyardManaSymbols(
                crate::ManaColor::White,
            )),
            41 => Some(Self::ControllerGraveyardManaSymbols(crate::ManaColor::Blue)),
            42 => Some(Self::ControllerGraveyardManaSymbols(
                crate::ManaColor::Black,
            )),
            43 => Some(Self::ControllerGraveyardManaSymbols(crate::ManaColor::Red)),
            44 => Some(Self::ControllerGraveyardManaSymbols(
                crate::ManaColor::Green,
            )),
            45 => Some(Self::ControllerGraveyardManaSymbols(
                crate::ManaColor::Colorless,
            )),
            46 => Some(Self::ControllerPermanentManaSymbols(
                crate::ManaColor::White,
            )),
            47 => Some(Self::ControllerPermanentManaSymbols(crate::ManaColor::Blue)),
            48 => Some(Self::ControllerPermanentManaSymbols(
                crate::ManaColor::Black,
            )),
            49 => Some(Self::ControllerPermanentManaSymbols(crate::ManaColor::Red)),
            50 => Some(Self::ControllerPermanentManaSymbols(
                crate::ManaColor::Green,
            )),
            51 => Some(Self::ControllerPermanentManaSymbols(
                crate::ManaColor::Colorless,
            )),

            65 => Some(Self::SourceControllerMonocolor(crate::ManaColor::White)),
            66 => Some(Self::SourceControllerMonocolor(crate::ManaColor::Blue)),
            67 => Some(Self::SourceControllerMonocolor(crate::ManaColor::Black)),
            68 => Some(Self::SourceControllerMonocolor(crate::ManaColor::Red)),
            69 => Some(Self::SourceControllerMonocolor(crate::ManaColor::Green)),
            70 => Some(Self::SourceControllerMonocolor(crate::ManaColor::Colorless)),
            26 => Some(Self::SourceControllerColors),
            27 => Some(Self::SourceControllerColor(crate::ManaColor::White)),
            28 => Some(Self::SourceControllerColor(crate::ManaColor::Blue)),
            29 => Some(Self::SourceControllerColor(crate::ManaColor::Black)),
            30 => Some(Self::SourceControllerColor(crate::ManaColor::Red)),
            31 => Some(Self::SourceControllerColor(crate::ManaColor::Green)),
            32 => Some(Self::SourceControllerColor(crate::ManaColor::Colorless)),
            18 => Some(Self::CraftedMaterialColors),
            19 => Some(Self::CraftedMaterialColor(crate::ManaColor::White)),
            20 => Some(Self::CraftedMaterialColor(crate::ManaColor::Blue)),
            21 => Some(Self::CraftedMaterialColor(crate::ManaColor::Black)),
            22 => Some(Self::CraftedMaterialColor(crate::ManaColor::Red)),
            23 => Some(Self::CraftedMaterialColor(crate::ManaColor::Green)),
            24 => Some(Self::CraftedMaterialColor(crate::ManaColor::Colorless)),
            1 => Some(Self::BattlefieldCreaturesNamedSource),
            2 => Some(Self::SourceControllerNonWallCreatures),
            3 => Some(Self::SourceControllerSwamps),
            4 => Some(Self::SourceControllerOrAttackingDefenderForests),
            5 => Some(Self::OpponentsArtifacts),
            6 => Some(Self::ChosenPlayerCreatures),
            7 => Some(Self::AllGraveyardCreatureCards),
            8 => Some(Self::OpponentsSwamps),
            9 => Some(Self::OpponentsWhiteNontokenPermanentsAndGraveyardCards),
            10 => Some(Self::ActivePlayerChosenColorNontokenPermanents),
            64 => Some(Self::ManaSpentToCast),
            11 => Some(Self::SourceControllerForests),
            12 => Some(Self::SourceControllerSnowLands),
            13 => Some(Self::AllGraveyardArtifactCards),
            14 => Some(Self::AllGraveyardCards),
            15 => Some(Self::SourceControllerBasicLandTypes),
            16 => Some(Self::SourceControllerArtifacts),
            52 => Some(Self::SourceControllerEnchantments),
            17 => Some(Self::SourceControllerLands),
            25 => Some(Self::SourceControllerGraveyardInstantOrSorceryCards),
            33 => Some(Self::SourceControllerCreatures),
            53 => Some(Self::AllGraveyardCardTypes),
            54 => Some(Self::SourceControllerGraveyardCreatureCards),
            55 => Some(Self::SourceControllerHandSize),
            56 => Some(Self::SourceControllerGraveyardCards),
            57 => Some(Self::AttachedAurasAndEquipment),
            58 => Some(Self::OtherCreaturesSharingCreatureType),
            59 => Some(Self::OtherControlledCreaturesSharingName),
            60 => Some(Self::AttachedEquipment),
            61 => Some(Self::OwnColors),
            63 => Some(Self::OwnBushidoValue),
            _ => None,
        }
    }
}

#[cfg(test)]
#[path = "characteristic_hand_size_tests.rs"]
mod hand_size_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monocolor_tags_preserve_the_reserved_gap() {
        use crate::ManaColor;
        for (tag, color) in [
            (65, ManaColor::White),
            (66, ManaColor::Blue),
            (67, ManaColor::Black),
            (68, ManaColor::Red),
            (69, ManaColor::Green),
            (70, ManaColor::Colorless),
        ] {
            let selector = CharacteristicCount::SourceControllerMonocolor(color);
            assert_eq!(selector.runtime_tag(), tag);
            assert_eq!(CharacteristicCount::from_runtime_tag(tag), Some(selector));
        }
        for tag in [62, 64, 71, 255] {
            assert_eq!(CharacteristicCount::from_runtime_tag(tag), None);
        }
    }

    #[test]
    fn runtime_tags_are_unique_and_round_trip() {
        let attached_graveyard_count = CharacteristicCount::SourceControllerGraveyardCreatureCards;
        assert_eq!(attached_graveyard_count.runtime_tag(), 54);
        assert_eq!(
            CharacteristicCount::from_runtime_tag(54),
            Some(attached_graveyard_count)
        );
        assert_eq!(
            crate::rules_text::characteristic_subtype_tag("Assassin"),
            Some(21)
        );
        assert_eq!(
            crate::rules_text::characteristic_subtype_name(21),
            Some("Assassin")
        );
        assert_eq!(
            crate::rules_text::characteristic_subtype_name(999_999),
            None
        );
        crate::card_self_reference::tests::shortened_names_preserve_personal_names_and_remove_titles();
        crate::mana_symbol_count::tests::colored_symbols_count_once_and_ignore_generic_variable_and_snow();
        crate::mana_symbol_count::tag_tests::numeric_tags_keep_scope_and_color_distinct();
        crate::craft::tests::recipe_validation_refuses_ambiguous_repeated_slots();
        crate::source_count_condition::tests::source_count_guard_refuses_wrong_operand_and_unknown_numeric_tag();
        hand_size_tests::source_controller_hand_size_uses_a_new_round_trip_tag();
        crate::static_program::hand_size_tests::decodes_attached_hand_size_power_toughness_program(
        );
        crate::static_restriction::attached_redirection_requires_an_unfiltered_controller_damage_replacement();
        let values = [
            CharacteristicCount::SourceControllerGraveyardCards,
            CharacteristicCount::SourceControllerHandSize,
            CharacteristicCount::SourceControllerColors,
            CharacteristicCount::SourceControllerMonocolor(crate::ManaColor::White),
            CharacteristicCount::SourceControllerMonocolor(crate::ManaColor::Blue),
            CharacteristicCount::SourceControllerMonocolor(crate::ManaColor::Black),
            CharacteristicCount::SourceControllerMonocolor(crate::ManaColor::Red),
            CharacteristicCount::SourceControllerMonocolor(crate::ManaColor::Green),
            CharacteristicCount::SourceControllerMonocolor(crate::ManaColor::Colorless),
            CharacteristicCount::SourceControllerColor(crate::ManaColor::White),
            CharacteristicCount::SourceControllerColor(crate::ManaColor::Blue),
            CharacteristicCount::SourceControllerColor(crate::ManaColor::Black),
            CharacteristicCount::SourceControllerColor(crate::ManaColor::Red),
            CharacteristicCount::SourceControllerColor(crate::ManaColor::Green),
            CharacteristicCount::SourceControllerColor(crate::ManaColor::Colorless),
            CharacteristicCount::CraftedMaterialColors,
            CharacteristicCount::CraftedMaterialColor(crate::ManaColor::White),
            CharacteristicCount::CraftedMaterialColor(crate::ManaColor::Blue),
            CharacteristicCount::CraftedMaterialColor(crate::ManaColor::Black),
            CharacteristicCount::CraftedMaterialColor(crate::ManaColor::Red),
            CharacteristicCount::CraftedMaterialColor(crate::ManaColor::Green),
            CharacteristicCount::CraftedMaterialColor(crate::ManaColor::Colorless),
            CharacteristicCount::BattlefieldCreaturesNamedSource,
            CharacteristicCount::SourceControllerCreatures,
            CharacteristicCount::SourceControllerNonWallCreatures,
            CharacteristicCount::SourceControllerSwamps,
            CharacteristicCount::SourceControllerOrAttackingDefenderForests,
            CharacteristicCount::OpponentsArtifacts,
            CharacteristicCount::SourceControllerArtifacts,
            CharacteristicCount::SourceControllerEnchantments,
            CharacteristicCount::ChosenPlayerCreatures,
            CharacteristicCount::AllGraveyardCreatureCards,
            CharacteristicCount::SourceControllerGraveyardCreatureCards,
            CharacteristicCount::AllGraveyardCards,
            CharacteristicCount::AllGraveyardCardTypes,
            CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards,
            CharacteristicCount::OpponentsSwamps,
            CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards,
            CharacteristicCount::ActivePlayerChosenColorNontokenPermanents,
            CharacteristicCount::ManaSpentToCast,
            CharacteristicCount::SourceControllerLands,
            CharacteristicCount::SourceControllerForests,
            CharacteristicCount::SourceControllerSnowLands,
            CharacteristicCount::AllGraveyardArtifactCards,
            CharacteristicCount::SourceControllerBasicLandTypes,
            CharacteristicCount::AttachedAurasAndEquipment,
            CharacteristicCount::OtherCreaturesSharingCreatureType,
            CharacteristicCount::OtherControlledCreaturesSharingName,
            CharacteristicCount::AttachedEquipment,
            CharacteristicCount::OwnColors,
            CharacteristicCount::OwnBushidoValue,
        ];
        let mut tags = values
            .map(CharacteristicCount::runtime_tag)
            .into_iter()
            .collect::<Vec<_>>();
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), values.len());
        assert!(values.into_iter().all(|value| {
            CharacteristicCount::from_runtime_tag(value.runtime_tag()) == Some(value)
        }));
        assert_eq!(CharacteristicCount::CraftedMaterialColors.runtime_tag(), 18);
        for (color, tag) in [
            (crate::ManaColor::White, 19),
            (crate::ManaColor::Blue, 20),
            (crate::ManaColor::Black, 21),
            (crate::ManaColor::Red, 22),
            (crate::ManaColor::Green, 23),
            (crate::ManaColor::Colorless, 24),
        ] {
            assert_eq!(
                CharacteristicCount::CraftedMaterialColor(color).runtime_tag(),
                tag
            );
        }
        assert_eq!(
            CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards.runtime_tag(),
            25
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
            CharacteristicCount::from_runtime_tag(57),
            Some(CharacteristicCount::AttachedAurasAndEquipment)
        );
        assert_eq!(CharacteristicCount::from_runtime_tag(0), None);
    }
}

#[cfg(test)]
#[test]
fn own_bushido_value_tag_round_trips_and_unknown_tags_are_refused() {
    let count = CharacteristicCount::OwnBushidoValue;
    assert_eq!(count.runtime_tag(), 63);
    assert_eq!(CharacteristicCount::from_runtime_tag(63), Some(count));
    for tag in [i64::MIN, -1, 0, 62, 64, i64::MAX] {
        assert_eq!(CharacteristicCount::from_runtime_tag(tag), None);
    }
}
