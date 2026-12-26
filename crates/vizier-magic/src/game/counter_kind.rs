#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::CounterKindId;

pub(crate) const CRYSTAL_COUNTER: CounterKindId = CounterKindId(51);
pub(crate) const PLAGUE_COUNTER: CounterKindId = CounterKindId(56);
pub(crate) const ORE_COUNTER: CounterKindId = CounterKindId(52);

pub(crate) const LIFELINK_COUNTER: CounterKindId = CounterKindId(43);
pub(crate) const REACH_COUNTER: CounterKindId = CounterKindId(44);
pub(crate) const TRAMPLE_COUNTER: CounterKindId = CounterKindId(45);

pub(crate) const FADE_COUNTER: CounterKindId = CounterKindId(41);
pub(crate) const KI_COUNTER: CounterKindId = CounterKindId(47);
pub(crate) const OIL_COUNTER: CounterKindId = CounterKindId(49);
pub(crate) const VERSE_COUNTER: CounterKindId = CounterKindId(46);

pub(crate) const ENERGY_COUNTER: CounterKindId = CounterKindId(42);

pub(crate) const LEVEL_COUNTER: CounterKindId = CounterKindId(40);

pub(crate) const DOUBLE_STRIKE_COUNTER: CounterKindId = CounterKindId(38);

pub(crate) const PLUS_ONE_PLUS_ONE_COUNTER: CounterKindId = CounterKindId(1);
pub(crate) const MIRE_COUNTER: CounterKindId = CounterKindId(2);
pub(crate) const PLUS_ONE_PLUS_ZERO_COUNTER: CounterKindId = CounterKindId(3);
pub(crate) const HONE_COUNTER: CounterKindId = CounterKindId(251);
pub(crate) const CORPSE_COUNTER: CounterKindId = CounterKindId(4);
pub(crate) const VITALITY_COUNTER: CounterKindId = CounterKindId(5);
pub(crate) const MINUS_ONE_MINUS_ONE_COUNTER: CounterKindId = CounterKindId(6);
pub(crate) const DOOM_COUNTER: CounterKindId = CounterKindId(7);
pub(crate) const WIND_COUNTER: CounterKindId = CounterKindId(8);
pub(crate) const AGE_COUNTER: CounterKindId = CounterKindId(9);
pub(crate) const MUSIC_COUNTER: CounterKindId = CounterKindId(10);
pub(crate) const TIME_COUNTER: CounterKindId = CounterKindId(11);
pub(crate) const SLEIGHT_COUNTER: CounterKindId = CounterKindId(12);
pub(crate) const HEALING_COUNTER: CounterKindId = CounterKindId(13);
pub(crate) const CHARGE_COUNTER: CounterKindId = CounterKindId(14);
pub(crate) const PLUS_TWO_PLUS_TWO_COUNTER: CounterKindId = CounterKindId(15);
pub(crate) const DEPLETION_COUNTER: CounterKindId = CounterKindId(16);
pub(crate) const ICE_COUNTER: CounterKindId = CounterKindId(17);
pub(crate) const PLUS_ZERO_PLUS_ONE_COUNTER: CounterKindId = CounterKindId(18);
pub(crate) const MINUS_ZERO_MINUS_ONE_COUNTER: CounterKindId = CounterKindId(35);
pub(crate) const STORAGE_COUNTER: CounterKindId = CounterKindId(19);
pub(crate) const SPORE_COUNTER: CounterKindId = CounterKindId(20);
pub(crate) const POISON_COUNTER: CounterKindId = CounterKindId(21);
pub(crate) const HUNGER_COUNTER: CounterKindId = CounterKindId(22);
pub(crate) const PLUS_TWO_PLUS_ZERO_COUNTER: CounterKindId = CounterKindId(23);
pub(crate) const PLUS_ZERO_PLUS_TWO_COUNTER: CounterKindId = CounterKindId(24);
pub(crate) const CREDIT_COUNTER: CounterKindId = CounterKindId(25);
pub(crate) const JAVELIN_COUNTER: CounterKindId = CounterKindId(26);
pub(crate) const MINUS_TWO_MINUS_TWO_COUNTER: CounterKindId = CounterKindId(27);
pub(crate) const PLUS_ONE_PLUS_TWO_COUNTER: CounterKindId = CounterKindId(28);
pub(crate) const NET_COUNTER: CounterKindId = CounterKindId(29);
pub(crate) const TIDE_COUNTER: CounterKindId = CounterKindId(30);
pub(crate) const CUBE_COUNTER: CounterKindId = CounterKindId(31);
pub(crate) const CARRION_COUNTER: CounterKindId = CounterKindId(32);
pub(crate) const PARALYZATION_COUNTER: CounterKindId = CounterKindId(33);
pub(crate) const MINUS_ZERO_MINUS_TWO_COUNTER: CounterKindId = CounterKindId(34);
pub(crate) const MINUS_TWO_MINUS_ONE_COUNTER: CounterKindId = CounterKindId(252);

pub(crate) const PIN_COUNTER: CounterKindId = CounterKindId(36);
pub(crate) const LOYALTY_COUNTER: CounterKindId = crate::state::LOYALTY_COUNTER;
pub(crate) const LORE_COUNTER: CounterKindId = CounterKindId(39);
pub(crate) const ARROW_COUNTER: CounterKindId = CounterKindId(50);
pub(crate) const FUSE_COUNTER: CounterKindId = CounterKindId(53);
pub(crate) const INFECTION_COUNTER: CounterKindId = CounterKindId(54);
pub(crate) const PAGE_COUNTER: CounterKindId = CounterKindId(55);

#[doc(hidden)]
#[must_use]
pub const fn kind_id(counter: vizier_content_magic::CounterKind) -> CounterKindId {
    use vizier_content_magic::CounterKind;
    match counter {
        vizier_content_magic::CounterKind::Fuse => FUSE_COUNTER,
        vizier_content_magic::CounterKind::Infection => INFECTION_COUNTER,
        vizier_content_magic::CounterKind::PlusOnePlusOne => super::PLUS_ONE_PLUS_ONE_COUNTER,
        vizier_content_magic::CounterKind::PlusTwoPlusTwo => super::PLUS_TWO_PLUS_TWO_COUNTER,
        vizier_content_magic::CounterKind::PlusOnePlusZero => super::PLUS_ONE_PLUS_ZERO_COUNTER,
        vizier_content_magic::CounterKind::PlusZeroPlusOne => super::PLUS_ZERO_PLUS_ONE_COUNTER,
        vizier_content_magic::CounterKind::PlusTwoPlusZero => super::PLUS_TWO_PLUS_ZERO_COUNTER,
        vizier_content_magic::CounterKind::PlusZeroPlusTwo => super::PLUS_ZERO_PLUS_TWO_COUNTER,
        vizier_content_magic::CounterKind::MinusOneMinusOne => super::MINUS_ONE_MINUS_ONE_COUNTER,
        vizier_content_magic::CounterKind::MinusTwoMinusTwo => super::MINUS_TWO_MINUS_TWO_COUNTER,
        vizier_content_magic::CounterKind::MinusZeroMinusOne => super::MINUS_ZERO_MINUS_ONE_COUNTER,
        vizier_content_magic::CounterKind::Corpse => super::CORPSE_COUNTER,
        vizier_content_magic::CounterKind::Crystal => super::counter_kind::CRYSTAL_COUNTER,
        vizier_content_magic::CounterKind::Vitality => super::VITALITY_COUNTER,
        vizier_content_magic::CounterKind::DoubleStrike => {
            super::counter_kind::DOUBLE_STRIKE_COUNTER
        }
        vizier_content_magic::CounterKind::Doom => super::DOOM_COUNTER,
        vizier_content_magic::CounterKind::Energy => super::counter_kind::ENERGY_COUNTER,
        vizier_content_magic::CounterKind::Ki => super::counter_kind::KI_COUNTER,
        vizier_content_magic::CounterKind::Oil => super::counter_kind::OIL_COUNTER,
        vizier_content_magic::CounterKind::Plague => super::counter_kind::PLAGUE_COUNTER,
        vizier_content_magic::CounterKind::Ore => super::counter_kind::ORE_COUNTER,
        vizier_content_magic::CounterKind::Verse => super::counter_kind::VERSE_COUNTER,
        vizier_content_magic::CounterKind::Wind => super::WIND_COUNTER,
        vizier_content_magic::CounterKind::Age => super::AGE_COUNTER,
        vizier_content_magic::CounterKind::Music => super::MUSIC_COUNTER,
        vizier_content_magic::CounterKind::Stun => CounterKindId(48),
        vizier_content_magic::CounterKind::Time => super::TIME_COUNTER,
        vizier_content_magic::CounterKind::Sleight => super::SLEIGHT_COUNTER,
        vizier_content_magic::CounterKind::Healing => super::HEALING_COUNTER,
        vizier_content_magic::CounterKind::Charge => super::CHARGE_COUNTER,
        vizier_content_magic::CounterKind::Depletion => super::DEPLETION_COUNTER,
        vizier_content_magic::CounterKind::Ice => super::ICE_COUNTER,
        vizier_content_magic::CounterKind::Storage => super::STORAGE_COUNTER,
        vizier_content_magic::CounterKind::Poison => super::POISON_COUNTER,
        vizier_content_magic::CounterKind::Hunger => super::HUNGER_COUNTER,
        vizier_content_magic::CounterKind::Credit => super::CREDIT_COUNTER,
        vizier_content_magic::CounterKind::Javelin => super::JAVELIN_COUNTER,
        vizier_content_magic::CounterKind::Spore => super::SPORE_COUNTER,
        vizier_content_magic::CounterKind::PlusOnePlusTwo => super::PLUS_ONE_PLUS_TWO_COUNTER,
        vizier_content_magic::CounterKind::Net => super::NET_COUNTER,
        vizier_content_magic::CounterKind::Tide => super::TIDE_COUNTER,
        vizier_content_magic::CounterKind::Cube => super::CUBE_COUNTER,
        vizier_content_magic::CounterKind::Carrion => super::CARRION_COUNTER,
        vizier_content_magic::CounterKind::Paralyzation => super::PARALYZATION_COUNTER,
        vizier_content_magic::CounterKind::MinusZeroMinusTwo => super::MINUS_ZERO_MINUS_TWO_COUNTER,
        vizier_content_magic::CounterKind::Mire => super::counter_kind::MIRE_COUNTER,
        vizier_content_magic::CounterKind::Pin => super::PIN_COUNTER,
        vizier_content_magic::CounterKind::Fade => super::counter_kind::FADE_COUNTER,
        vizier_content_magic::CounterKind::Level => super::counter_kind::LEVEL_COUNTER,
        vizier_content_magic::CounterKind::Lifelink => super::counter_kind::LIFELINK_COUNTER,
        vizier_content_magic::CounterKind::Reach => super::counter_kind::REACH_COUNTER,
        vizier_content_magic::CounterKind::Trample => super::counter_kind::TRAMPLE_COUNTER,
        vizier_content_magic::CounterKind::Loyalty => super::counter_kind::LOYALTY_COUNTER,
        vizier_content_magic::CounterKind::Lore => super::counter_kind::LORE_COUNTER,
        vizier_content_magic::CounterKind::Arrow => super::counter_kind::ARROW_COUNTER,
        vizier_content_magic::CounterKind::Page => PAGE_COUNTER,
        vizier_content_magic::CounterKind::Flying => CounterKindId(57),
        vizier_content_magic::CounterKind::FirstStrike => CounterKindId(58),
        vizier_content_magic::CounterKind::Deathtouch => CounterKindId(59),
        vizier_content_magic::CounterKind::Hexproof => CounterKindId(60),
        vizier_content_magic::CounterKind::Menace => CounterKindId(61),
        vizier_content_magic::CounterKind::Vigilance => CounterKindId(62),
        vizier_content_magic::CounterKind::Indestructible => CounterKindId(63),
        CounterKind::Aim => CounterKindId(64),
        CounterKind::Arrowhead => CounterKindId(65),
        CounterKind::Awakening => CounterKindId(66),
        CounterKind::Bait => CounterKindId(67),
        CounterKind::Blaze => CounterKindId(68),
        CounterKind::Blessing => CounterKindId(69),
        CounterKind::Blight => CounterKindId(70),
        CounterKind::Blood => CounterKindId(71),
        CounterKind::Bloodline => CounterKindId(72),
        CounterKind::Bloodstain => CounterKindId(73),
        CounterKind::Book => CounterKindId(74),
        CounterKind::Bore => CounterKindId(75),
        CounterKind::Bounty => CounterKindId(76),
        CounterKind::Bribery => CounterKindId(77),
        CounterKind::Brick => CounterKindId(78),
        CounterKind::Burden => CounterKindId(79),
        CounterKind::Chorus => CounterKindId(80),
        CounterKind::Coin => CounterKindId(81),
        CounterKind::Collection => CounterKindId(82),
        CounterKind::Component => CounterKindId(83),
        CounterKind::Conqueror => CounterKindId(84),
        CounterKind::Contested => CounterKindId(85),
        CounterKind::Corruption => CounterKindId(86),
        CounterKind::Currency => CounterKindId(87),
        CounterKind::Death => CounterKindId(88),
        CounterKind::Deceit => CounterKindId(89),
        CounterKind::Delay => CounterKindId(90),
        CounterKind::Descent => CounterKindId(91),
        CounterKind::Despair => CounterKindId(92),
        CounterKind::Devotion => CounterKindId(93),
        CounterKind::Divinity => CounterKindId(94),
        CounterKind::Dont => CounterKindId(95),
        CounterKind::Dread => CounterKindId(96),
        CounterKind::Dream => CounterKindId(97),
        CounterKind::Echo => CounterKindId(98),
        CounterKind::Egg => CounterKindId(99),
        CounterKind::Elixir => CounterKindId(100),
        CounterKind::Ember => CounterKindId(101),
        CounterKind::Enlightened => CounterKindId(102),
        CounterKind::Eon => CounterKindId(103),
        CounterKind::Eruption => CounterKindId(104),
        CounterKind::Everything => CounterKindId(105),
        CounterKind::Experience => CounterKindId(106),
        CounterKind::Exposure => CounterKindId(107),
        CounterKind::Eyeball => CounterKindId(108),
        CounterKind::Fate => CounterKindId(109),
        CounterKind::Feather => CounterKindId(110),
        CounterKind::Feeding => CounterKindId(111),
        CounterKind::Fetch => CounterKindId(112),
        CounterKind::Filibuster => CounterKindId(113),
        CounterKind::Film => CounterKindId(114),
        CounterKind::Fire => CounterKindId(115),
        CounterKind::Flame => CounterKindId(116),
        CounterKind::Flood => CounterKindId(117),
        CounterKind::Foreshadow => CounterKindId(118),
        CounterKind::Fungus => CounterKindId(119),
        CounterKind::Fury => CounterKindId(120),
        CounterKind::Gem => CounterKindId(121),
        CounterKind::Ghostform => CounterKindId(122),
        CounterKind::Glyph => CounterKindId(123),
        CounterKind::Gold => CounterKindId(124),
        CounterKind::Gravy => CounterKindId(125),
        CounterKind::Growth => CounterKindId(126),
        CounterKind::Harmony => CounterKindId(127),
        CounterKind::Hatchling => CounterKindId(128),
        CounterKind::Hit => CounterKindId(129),
        CounterKind::Hoofprint => CounterKindId(130),
        CounterKind::Hope => CounterKindId(131),
        CounterKind::Hour => CounterKindId(132),
        CounterKind::Hourglass => CounterKindId(133),
        CounterKind::Impostor => CounterKindId(134),
        CounterKind::Incarnation => CounterKindId(135),
        CounterKind::Incubation => CounterKindId(136),
        CounterKind::Influence => CounterKindId(137),
        CounterKind::Ingenuity => CounterKindId(138),
        CounterKind::Ingredient => CounterKindId(139),
        CounterKind::Intel => CounterKindId(140),
        CounterKind::Intervention => CounterKindId(141),
        CounterKind::Invasion => CounterKindId(142),
        CounterKind::Invitation => CounterKindId(143),
        CounterKind::Isolation => CounterKindId(144),
        CounterKind::Judgment => CounterKindId(145),
        CounterKind::Kick => CounterKindId(146),
        CounterKind::Knowledge => CounterKindId(147),
        CounterKind::Landmark => CounterKindId(148),
        CounterKind::Loot => CounterKindId(149),
        CounterKind::Luck => CounterKindId(150),
        CounterKind::Magnet => CounterKindId(151),
        CounterKind::Matrix => CounterKindId(152),
        CounterKind::Memory => CounterKindId(153),
        CounterKind::Midway => CounterKindId(154),
        CounterKind::Mine => CounterKindId(155),
        CounterKind::Mining => CounterKindId(156),
        CounterKind::Muster => CounterKindId(157),
        CounterKind::Nest => CounterKindId(158),
        CounterKind::Night => CounterKindId(159),
        CounterKind::Odor => CounterKindId(160),
        CounterKind::Omen => CounterKindId(161),
        CounterKind::Pain => CounterKindId(162),
        CounterKind::Palliation => CounterKindId(163),
        CounterKind::Petal => CounterKindId(164),
        CounterKind::Petrification => CounterKindId(165),
        CounterKind::Phyresis => CounterKindId(166),
        CounterKind::Plan => CounterKindId(167),
        CounterKind::Plot => CounterKindId(168),
        CounterKind::Point => CounterKindId(169),
        CounterKind::Polyp => CounterKindId(170),
        CounterKind::Possession => CounterKindId(171),
        CounterKind::Pressure => CounterKindId(172),
        CounterKind::Prey => CounterKindId(173),
        CounterKind::Promotion => CounterKindId(174),
        CounterKind::Pupa => CounterKindId(175),
        CounterKind::Quest => CounterKindId(176),
        CounterKind::Rally => CounterKindId(177),
        CounterKind::Rejection => CounterKindId(178),
        CounterKind::Reprieve => CounterKindId(179),
        CounterKind::Rev => CounterKindId(180),
        CounterKind::Ribbon => CounterKindId(181),
        CounterKind::Ritual => CounterKindId(182),
        CounterKind::Rope => CounterKindId(183),
        CounterKind::Rust => CounterKindId(184),
        CounterKind::Saurian => CounterKindId(185),
        CounterKind::Scream => CounterKindId(186),
        CounterKind::Scroll => CounterKindId(187),
        CounterKind::Shell => CounterKindId(188),
        CounterKind::Shred => CounterKindId(189),
        CounterKind::Sin => CounterKindId(190),
        CounterKind::Skewer => CounterKindId(191),
        CounterKind::Sleep => CounterKindId(192),
        CounterKind::Slime => CounterKindId(193),
        CounterKind::Slumber => CounterKindId(194),
        CounterKind::Soot => CounterKindId(195),
        CounterKind::Soul => CounterKindId(196),
        CounterKind::Spite => CounterKindId(197),
        CounterKind::Stash => CounterKindId(198),
        CounterKind::Story => CounterKindId(199),
        CounterKind::Strife => CounterKindId(200),
        CounterKind::Study => CounterKindId(201),
        CounterKind::Style => CounterKindId(202),
        CounterKind::Supply => CounterKindId(203),
        CounterKind::Suspect => CounterKindId(204),
        CounterKind::Takeover => CounterKindId(205),
        CounterKind::Task => CounterKindId(206),
        CounterKind::Theft => CounterKindId(207),
        CounterKind::Tower => CounterKindId(208),
        CounterKind::Transformation => CounterKindId(209),
        CounterKind::Trap => CounterKindId(210),
        CounterKind::Treasure => CounterKindId(211),
        CounterKind::Unity => CounterKindId(212),
        CounterKind::Unlock => CounterKindId(213),
        CounterKind::Velocity => CounterKindId(214),
        CounterKind::Void => CounterKindId(215),
        CounterKind::Vortex => CounterKindId(216),
        CounterKind::Wage => CounterKindId(217),
        CounterKind::Winch => CounterKindId(218),
        CounterKind::Wish => CounterKindId(219),
        CounterKind::Wreck => CounterKindId(220),
        CounterKind::Training => CounterKindId(221),
        CounterKind::Acorn => CounterKindId(222),
        CounterKind::Peace => CounterKindId(223),
        CounterKind::Valor => CounterKindId(224),
        CounterKind::Mannequin => CounterKindId(225),
        CounterKind::Revival => CounterKindId(226),
        CounterKind::Fellowship => CounterKindId(227),
        CounterKind::Shadow => CounterKindId(228),
        CounterKind::Haste => CounterKindId(229),
        CounterKind::Shield => CounterKindId(230),
        CounterKind::Finality => CounterKindId(231),
        CounterKind::Rad => CounterKindId(232),
        CounterKind::Aegis => CounterKindId(233),
        CounterKind::Brain => CounterKindId(234),
        CounterKind::Cage => CounterKindId(235),
        CounterKind::Cell => CounterKindId(236),
        CounterKind::Contract => CounterKindId(237),
        CounterKind::Croak => CounterKindId(238),
        CounterKind::Discovery => CounterKindId(239),
        CounterKind::Duty => CounterKindId(240),
        CounterKind::Hatching => CounterKindId(241),
        CounterKind::Manifestation => CounterKindId(242),
        CounterKind::Necrodermis => CounterKindId(243),
        CounterKind::Phylactery => CounterKindId(244),
        CounterKind::Recording => CounterKindId(245),
        CounterKind::Refine => CounterKindId(246),
        CounterKind::Silver => CounterKindId(247),
        CounterKind::Vow => CounterKindId(248),
        CounterKind::Voyage => CounterKindId(249),
        CounterKind::Defense => crate::state::DEFENSE_COUNTER,
        CounterKind::Hone => HONE_COUNTER,
        CounterKind::MinusTwoMinusOne => MINUS_TWO_MINUS_ONE_COUNTER,
    }
}

#[cfg(test)]
mod tests {
    use super::{CUBE_COUNTER, MINUS_ZERO_MINUS_TWO_COUNTER, PIN_COUNTER, TIDE_COUNTER};

    #[test]
    fn counter_identity_does_not_alias_registered_kinds() {
        crate::game::counter_replacement::tests::stun_uses_pending_counter_totals_and_never_replaces_a_tap_or_noop(
        );
        crate::game::source_counter::keyword_tests::keyword_counters_derive_and_remove_only_their_named_ability();
        let mut ids = std::collections::BTreeSet::new();
        for &kind in vizier_content_magic::CounterKind::ALL {
            assert!(
                ids.insert(crate::game::source_counter::kind_id(kind)),
                "{kind:?} aliases another counter"
            );
        }
    }

    #[test]
    fn counter_identity_keeps_storage_out_of_toughness_and_costs() {
        use crate::game::{source_counter, test_support};
        use crate::state::{ObjectReference, RuleTag, RulesSource};
        use vizier_content_magic::{CounterKind, SourceCounterCostDefinition};
        use vizier_core::{CheckedI64, MatchId, PlayerId};
        crate::game::source_counter::sequence_tests::repeated_counter_changes_preserve_events_and_replay();
        let (mut engine, _, mut driver, first, _) = test_support::setup_battlefield(
            MatchId([96; 16]),
            test_support::CARDS,
            &[test_support::BEARS],
            &[],
        );
        let bear = first[0];
        for (kind, amount) in [
            (CounterKind::Storage, 3),
            (CounterKind::Mire, 2),
            (CounterKind::MinusZeroMinusOne, 1),
        ] {
            let mut events = Vec::new();
            source_counter::change(
                &engine,
                &ObjectReference::Live(bear),
                kind.runtime_tag(),
                amount,
                &mut events,
            )
            .unwrap();
            let outcome = engine.commit(
                driver.meta(&engine, PlayerId(1)),
                RulesSource::Rule(RuleTag(997)),
                events,
            );
            assert!(
                matches!(outcome, crate::MagicOutcome::Committed(_)),
                "{outcome:?}"
            );
            driver.next_command += 1;
            let characteristics = engine
                .current_characteristics(bear)
                .expect("storage counters must not kill the creature");
            let expected = if kind == CounterKind::MinusZeroMinusOne {
                1
            } else {
                2
            };
            assert_eq!(characteristics.toughness, Some(CheckedI64::new(expected)));
        }
        assert_eq!(
            engine.current_characteristics(bear).unwrap().toughness,
            Some(CheckedI64::new(1))
        );
        let mut events = Vec::new();
        source_counter::pay_cost(
            &engine,
            bear,
            SourceCounterCostDefinition {
                counter: CounterKind::Storage,
                count: 2,
            },
            &mut events,
        )
        .unwrap();
        let outcome = engine.commit(
            driver.meta(&engine, PlayerId(1)),
            RulesSource::Rule(RuleTag(997)),
            events,
        );
        assert!(
            matches!(outcome, crate::MagicOutcome::Committed(_)),
            "{outcome:?}"
        );
        assert_eq!(
            engine.current_characteristics(bear).unwrap().toughness,
            Some(CheckedI64::new(1))
        );
        for kind in [CounterKind::Storage, CounterKind::MinusZeroMinusOne] {
            assert_eq!(
                engine
                    .state
                    .objects()
                    .get(bear)
                    .unwrap()
                    .counters
                    .get(&source_counter::kind_id(kind)),
                Some(&CheckedI64::new(1))
            );
        }
        assert_eq!(
            engine
                .state
                .objects()
                .get(bear)
                .unwrap()
                .counters
                .get(&super::MIRE_COUNTER),
            Some(&CheckedI64::new(2))
        );
    }

    #[test]
    fn merged_counter_ids_remain_distinct() {
        assert_ne!(CUBE_COUNTER, TIDE_COUNTER);
        assert_ne!(CUBE_COUNTER, MINUS_ZERO_MINUS_TWO_COUNTER);
        assert_eq!(CUBE_COUNTER.0, 31);
        assert_eq!(MINUS_ZERO_MINUS_TWO_COUNTER.0, 34);
        assert_eq!(PIN_COUNTER.0, 36);
    }
}
