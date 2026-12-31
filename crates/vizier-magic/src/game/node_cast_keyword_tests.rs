//! Node-lowered casting keywords retain their timing and payment rules.
use super::foretell;
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OTHER: PlayerId = PlayerId(2);
const FORETELL: &str = "00000000-0000-4000-8000-00000000bd01";
const SPLIT: &str = "00000000-0000-4000-8000-00000000bd02";
const INSTANT: &str = "00000000-0000-4000-8000-00000000bd03";

/// Foretell costs {2} now and permits its printed cost only on a later turn
/// (rule 702.143a).
#[test]
fn node_foretell_requires_payment_and_waits_for_a_later_turn() {
    use crate::{PuzzleCard, PuzzleSetup};
    const RELIC: &str = "00000000-0000-4000-8000-00000000bd04";
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Foretell Probe","layout":"normal","mana_cost":"{{4}}","type_line":"Creature — Bird","oracle_text":"Foretell {{0}}","power":"2","toughness":"2","keywords":["Foretell"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Mana Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"{{T}}: Add {{C}}."}}"#
        ),
        FORETELL, RELIC
    );
    let pack = node_fixture_pack(&source);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(FORETELL, PLAYER, ZoneKind::Hand),
        place(RELIC, PLAYER, ZoneKind::Battlefield),
        place(RELIC, PLAYER, ZoneKind::Battlefield),
    ];
    for player in [PLAYER, OTHER] {
        cards.extend((0..8).map(|_| place(FORETELL, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"node-foretell-01"),
        [43; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, FORETELL);
    let ordinal = foretell::ability(&engine, object).unwrap().ordinal;
    let command = || MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: object,
            ability_ordinal: ordinal,
        },
    };
    assert!(matches!(
        driver.submit(&mut engine, PLAYER, command(), String::new()),
        MagicOutcome::Rejected(_)
    ));
    driver.next_command += 1;
    assert_recipient_roots(&engine);
    for _ in 0..2 {
        let activation = *engine
            .available_mana_abilities(PLAYER)
            .first()
            .expect("available mana ability");
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    driver.commit(&mut engine, PLAYER, command());
    let exiled = object_in(&engine, None, ZoneKind::Exile, FORETELL);
    // A face-down exiled card is opaque to an opponent. Reconstruct each
    // recipient root with the actual identity supplied as a private hypothesis.
    for viewer in [PLAYER, OTHER] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut truth = super::test_support::recipient_truth(&engine, &graph);
        let definition = engine.card_definition(exiled).unwrap();
        for row in graph
            .battlefield
            .iter()
            .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        {
            if matches!(
                row.representation,
                crate::SemanticRowRepresentation::OpaqueFaceDown(_)
            ) {
                truth.opaque_cards.insert(row.handle, definition);
            }
        }
        let root = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([u8::try_from(viewer.0).unwrap(); 16]),
            [41; 32],
            engine.card_pack().clone(),
            &graph,
            &truth,
        )
        .expect("independent foretell root")
        .0;
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
    assert!(!foretell::can_cast(&engine, exiled, PLAYER));
    assert!(!foretell::can_cast(&engine, exiled, OTHER));
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    assert!(foretell::can_cast(&engine, exiled, PLAYER));
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: exiled },
    );
    driver.resolve(&mut engine);
    object_in(&engine, None, ZoneKind::Battlefield, FORETELL);
    assert_recipient_roots(&engine);
}

/// Split second prevents casting another spell while it is on the stack
/// (rule 702.61a).
#[test]
fn node_split_second_blocks_spells_only_while_on_stack() {
    use crate::{PuzzleCard, PuzzleSetup};
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Split Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Split second\nDraw a card.","keywords":["Split second"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Instant Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"You gain 1 life."}}"#
        ),
        SPLIT, INSTANT
    );
    let pack = node_fixture_pack(&source);
    let place = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            place(SPLIT, ZoneKind::Hand),
            place(INSTANT, ZoneKind::Hand),
            place(INSTANT, ZoneKind::Library),
        ],
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId(*b"node-split-00001"), [44; 32], pack, &setup).unwrap();
    let mut driver = Driver::new();
    let split = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPLIT);
    let instant = object_in(&engine, Some(PLAYER), ZoneKind::Hand, INSTANT);
    assert!(engine.can_offer_cast(PLAYER, instant));
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: split },
    );
    assert!(!engine.can_offer_cast(PLAYER, instant));
    let result = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: instant },
        String::new(),
    );
    assert!(matches!(result, MagicOutcome::Rejected(_)), "{result:?}");
    driver.next_command += 1;
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert!(engine.can_offer_cast(PLAYER, instant));
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: instant },
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PLAYER).unwrap().life.get(), 21);
    assert_recipient_roots(&engine);
}

/// The printed Suspend action pays its own cost and exiles the actual card
/// with the printed number of time counters (rule 702.62a).
#[test]
fn node_durkwood_baloth_suspends_from_its_owners_hand() {
    use crate::{PuzzleCard, PuzzleSetup};
    const BALOTH: &str = "1732cd31-1393-426f-a2fe-9b6b3f27136b";
    const FOREST: &str = "00000000-0000-4000-8000-00000000bd05";
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Durkwood Baloth","layout":"normal","mana_cost":"{{4}}{{G}}{{G}}","type_line":"Creature — Beast","oracle_text":"Suspend 5—{{G}}","power":"5","toughness":"5","keywords":["Suspend"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        BALOTH, FOREST
    );
    let pack = node_fixture_pack(&source);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(BALOTH, PLAYER, ZoneKind::Hand),
        place(FOREST, PLAYER, ZoneKind::Battlefield),
    ];
    for player in [PLAYER, OTHER] {
        cards.extend((0..2).map(|_| place(FOREST, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([77; 16]),
        [77; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, BALOTH);
    assert!(super::suspend::hand_action_ordinal(&engine, PLAYER, object).is_none());
    let mana = *engine.available_mana_abilities(PLAYER).first().unwrap();
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateManaAbility { activation: mana },
    );
    let ordinal = super::suspend::hand_action_ordinal(&engine, PLAYER, object).unwrap();
    assert!(super::suspend::hand_action_ordinal(&engine, OTHER, object).is_none());
    let command = || MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: object,
            ability_ordinal: ordinal,
        },
    };
    assert!(matches!(
        driver.submit(&mut engine, OTHER, command(), String::new()),
        MagicOutcome::Rejected(_)
    ));
    driver.next_command += 1;
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.commit(&mut engine, PLAYER, command());
    let exiled = object_in(&engine, None, ZoneKind::Exile, BALOTH);
    assert_eq!(
        engine.state.active_object(exiled).unwrap().counters[&super::TIME_COUNTER].get(),
        5
    );
    assert_recipient_roots(&engine);
}

/// Buyback returns the spell only when elected and the spell resolves
/// (rule 702.27a); a countered spell still goes to the graveyard.
#[test]
fn node_searing_touch_buyback_election_and_countered_spell() {
    use crate::{MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup, Target};
    const TOUCH: &str = "1cd9a3ba-a115-4e59-983d-605e4435f3a8";
    const COUNTER: &str = "00000000-0000-4000-8000-00000000bd06";
    const MOUNTAIN: &str = "00000000-0000-4000-8000-00000000bd07";
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Searing Touch","layout":"normal","mana_cost":"{{R}}","type_line":"Instant","oracle_text":"Buyback {{4}}\nSearing Touch deals 1 damage to any target.","keywords":["Buyback"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Counter Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Counter target spell."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Mountain","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":""}}"#
        ),
        TOUCH, COUNTER, MOUNTAIN
    );
    for (buyback, countered) in [(true, false), (false, false), (true, true)] {
        let pack = node_fixture_pack(&source);
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![
            place(TOUCH, PLAYER, ZoneKind::Hand),
            place(COUNTER, OTHER, ZoneKind::Hand),
            place(TOUCH, PLAYER, ZoneKind::Library),
            place(COUNTER, OTHER, ZoneKind::Library),
        ];
        cards.extend((0..5).map(|_| place(MOUNTAIN, PLAYER, ZoneKind::Battlefield)));
        let mut engine = MagicEngine::new_puzzle(
            MatchId([78; 16]),
            [78; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        for _ in 0..5 {
            let activation = *engine.available_mana_abilities(PLAYER).first().unwrap();
            driver.commit(
                &mut engine,
                PLAYER,
                MagicCommand::ActivateManaAbility { activation },
            );
        }
        let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, TOUCH);
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object },
            String::new(),
        );
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("{outcome:?}")
        };
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            targets.choose_single(Target::Player(OTHER)).unwrap(),
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(mut payment) = outcome else {
            panic!("{outcome:?}")
        };
        assert!(payment.buyback_available);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        if buyback {
            let outcome = driver.submit(
                &mut engine,
                PLAYER,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: ManaPaymentChoice::Buyback,
                },
                String::new(),
            );
            let MagicOutcome::SuspendedPayment(next) = outcome else {
                panic!("{outcome:?}")
            };
            assert!(!next.buyback_available);
            payment = next;
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
        }
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert_eq!(
            engine.player(PLAYER).unwrap().mana.len(),
            if buyback { 0 } else { 4 }
        );
        if countered {
            let target = engine.stack_objects()[0];
            driver.pass_holder(&mut engine);
            let counter = object_in(&engine, Some(OTHER), ZoneKind::Hand, COUNTER);
            driver.cast_target(&mut engine, OTHER, counter, Target::Object(target));
            driver.resolve(&mut engine);
        } else {
            driver.resolve(&mut engine);
        }
        let zone = if buyback && !countered {
            ZoneKind::Hand
        } else {
            ZoneKind::Graveyard
        };
        object_in(&engine, Some(PLAYER), zone, TOUCH);
        assert_eq!(
            engine.player(OTHER).unwrap().life.get(),
            if countered { 20 } else { 19 }
        );
        assert_recipient_roots(&engine);
    }
}

/// Rain of Rust announces one or both target groups; choosing both pays
/// Entwine and resolves both modes in printed order (rule 702.42a).
#[test]
fn node_rain_of_rust_entwines_both_modes() {
    use crate::state::ModeId;
    use crate::{ManaPaymentChoice, PuzzleCard, PuzzleSetup, Target, TargetSelection};
    const RAIN: &str = "074e467e-f574-4b44-b5a3-798b592a5a87";
    const ARTIFACT: &str = "00000000-0000-4000-8000-00000000bd08";
    const FOREST: &str = "00000000-0000-4000-8000-00000000bd09";
    const MOUNTAIN: &str = "00000000-0000-4000-8000-00000000bd10";
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Rain of Rust","layout":"normal","mana_cost":"{{3}}{{R}}{{R}}","type_line":"Instant","oracle_text":"Choose one —\n• Destroy target artifact.\n• Destroy target land.\nEntwine {{3}}{{R}}","keywords":["Entwine"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Artifact Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"{{0}}: You gain 1 life."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Mountain","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":""}}"#
        ),
        RAIN, ARTIFACT, FOREST, MOUNTAIN
    );
    for both in [false, true] {
        let pack = node_fixture_pack(&source);
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let mut cards = vec![
            place(RAIN, PLAYER, ZoneKind::Hand),
            place(RAIN, PLAYER, ZoneKind::Library),
            place(ARTIFACT, OTHER, ZoneKind::Battlefield),
            place(FOREST, OTHER, ZoneKind::Battlefield),
            place(FOREST, OTHER, ZoneKind::Library),
        ];
        cards.extend((0..9).map(|_| place(MOUNTAIN, PLAYER, ZoneKind::Battlefield)));
        let mut engine = MagicEngine::new_puzzle(
            MatchId([79; 16]),
            [79; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        for _ in 0..9 {
            let activation = *engine.available_mana_abilities(PLAYER).first().unwrap();
            driver.commit(
                &mut engine,
                PLAYER,
                MagicCommand::ActivateManaAbility { activation },
            );
        }
        let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, RAIN);
        let artifact = object_in(&engine, None, ZoneKind::Battlefield, ARTIFACT);
        let forest = object_in(&engine, None, ZoneKind::Battlefield, FOREST);
        let MagicOutcome::SuspendedModes(modes) = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object: spell },
            String::new(),
        ) else {
            panic!("mode decision")
        };
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        let chosen = if both {
            vec![ModeId(2), ModeId(1)]
        } else {
            vec![ModeId(1)]
        };
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            modes.choose_modes(chosen).unwrap(),
            String::new(),
        );
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("{outcome:?}")
        };
        assert_eq!(targets.groups.len(), if both { 2 } else { 1 });
        let chosen_targets = [artifact, forest];
        let groups = targets
            .groups
            .iter()
            .zip(chosen_targets)
            .map(|(group, target)| TargetSelection {
                group_id: group.id,
                targets: vec![Target::Object(target)],
                divisions: Vec::new(),
            })
            .collect();
        let outcome = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::ChooseTargets {
                decision_id: targets.id,
                decision_revision: targets.expected_revision,
                groups,
            },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("{outcome:?}")
        };
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert_eq!(
            engine.player(PLAYER).unwrap().mana.len(),
            if both { 0 } else { 4 }
        );
        driver.resolve(&mut engine);
        object_in(&engine, Some(OTHER), ZoneKind::Graveyard, ARTIFACT);
        object_in(
            &engine,
            if both { Some(OTHER) } else { None },
            if both {
                ZoneKind::Graveyard
            } else {
                ZoneKind::Battlefield
            },
            FOREST,
        );
        assert_recipient_roots(&engine);
    }
}

/// Mizzium Skin changes its one target into the controlled set for overload.
#[test]
fn node_mizzium_skin_overload_selects_the_matching_set() {
    use crate::state::ModeId;
    use crate::{ManaPaymentChoice, PuzzleCard, PuzzleSetup, Target};
    const SKIN: &str = "02d998a6-0afd-4be1-a209-05618fcc43ea";
    const ONE: &str = "00000000-0000-4000-8000-00000000be01";
    const TWO: &str = "00000000-0000-4000-8000-00000000be02";
    const ENEMY: &str = "00000000-0000-4000-8000-00000000be03";
    const ISLAND: &str = "00000000-0000-4000-8000-00000000be04";
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Mizzium Skin","layout":"normal","mana_cost":"{{U}}","type_line":"Instant","oracle_text":"Target creature you control gets +0/+1 and gains hexproof until end of turn.\nOverload {{1}}{{U}}","keywords":["Overload"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"First Witness","layout":"normal","mana_cost":"{{1}}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Second Witness","layout":"normal","mana_cost":"{{1}}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Enemy Witness","layout":"normal","mana_cost":"{{1}}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Island","layout":"normal","type_line":"Basic Land — Island","oracle_text":""}}"#
        ),
        SKIN, ONE, TWO, ENEMY, ISLAND
    );
    for overloaded in [false, true] {
        let pack = node_fixture_pack(&source);
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let cards = vec![
            place(SKIN, PLAYER, ZoneKind::Hand),
            place(ISLAND, PLAYER, ZoneKind::Library),
            place(ISLAND, OTHER, ZoneKind::Library),
            place(ISLAND, PLAYER, ZoneKind::Battlefield),
            place(ISLAND, PLAYER, ZoneKind::Battlefield),
            place(ONE, PLAYER, ZoneKind::Battlefield),
            place(TWO, PLAYER, ZoneKind::Battlefield),
            place(ENEMY, OTHER, ZoneKind::Battlefield),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([91; 16]),
            [91; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        for _ in 0..2 {
            let activation = *engine.available_mana_abilities(PLAYER).first().unwrap();
            driver.commit(
                &mut engine,
                PLAYER,
                MagicCommand::ActivateManaAbility { activation },
            );
        }
        let spell = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SKIN);
        let one = object_in(&engine, None, ZoneKind::Battlefield, ONE);
        let two = object_in(&engine, None, ZoneKind::Battlefield, TWO);
        let enemy = object_in(&engine, None, ZoneKind::Battlefield, ENEMY);
        let MagicOutcome::SuspendedModes(modes) = driver.submit(
            &mut engine,
            PLAYER,
            MagicCommand::CastSpell { object: spell },
            String::new(),
        ) else {
            panic!("cast form")
        };
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        let mut outcome = driver.submit(
            &mut engine,
            PLAYER,
            modes
                .choose_modes(vec![ModeId(if overloaded { 2 } else { 1 })])
                .unwrap(),
            String::new(),
        );
        if !overloaded {
            let MagicOutcome::Suspended(targets) = outcome else {
                panic!("{outcome:?}")
            };
            assert!(targets.choose_single(Target::Object(enemy)).is_none());
            outcome = driver.submit(
                &mut engine,
                PLAYER,
                targets.choose_single(Target::Object(one)).unwrap(),
                String::new(),
            );
        }
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("{outcome:?}")
        };
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert_eq!(
            engine.player(PLAYER).unwrap().mana.len(),
            usize::from(!overloaded)
        );
        driver.resolve(&mut engine);
        assert_eq!(
            engine
                .current_characteristics(one)
                .unwrap()
                .toughness
                .unwrap()
                .get(),
            3
        );
        assert_eq!(
            engine
                .current_characteristics(two)
                .unwrap()
                .toughness
                .unwrap()
                .get(),
            if overloaded { 3 } else { 2 }
        );
        assert_eq!(
            engine
                .current_characteristics(enemy)
                .unwrap()
                .toughness
                .unwrap()
                .get(),
            2
        );
        assert_recipient_roots(&engine);
    }
}

/// Rude Awakening combines a set operation with a continuous effect over
/// the controller's lands. Both modes act on the lands tapped to pay for it.
#[test]
fn entwined_lands_untap_and_become_creatures_until_end_of_turn() {
    use super::test_support::{CARDS, FOREST};
    use crate::state::{ModeId, ObjectRole};
    use crate::{ManaPaymentChoice, PuzzleCard, PuzzleSetup};

    const SPELL: &str = "685a7f67-6809-4386-990f-c52d1846a584";
    let card = serde_json::json!({
        "oracle_id": SPELL, "name": "Rude Awakening", "layout": "normal",
        "type_line": "Sorcery", "mana_cost": "{4}{G}", "keywords": ["Entwine"],
        "oracle_text": "Choose one —\n• Untap all lands you control.\n• Until end of turn, lands you control become 2/2 creatures that are still lands.\nEntwine {2}{G} (Choose both if you pay the entwine cost.)",
    });
    let forest = CARDS.lines().find(|line| line.contains(FOREST)).unwrap();
    let pack = node_fixture_pack(&format!("{card}\n{forest}"));
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(SPELL, PLAYER, ZoneKind::Hand),
        place(FOREST, PLAYER, ZoneKind::Library),
        place(FOREST, OTHER, ZoneKind::Library),
        place(FOREST, OTHER, ZoneKind::Battlefield),
    ];
    cards.extend((0..8).map(|_| place(FOREST, PLAYER, ZoneKind::Battlefield)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([80; 16]),
        [80; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    for _ in 0..8 {
        let activation = engine.available_mana_abilities(PLAYER)[0];
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let object = object_in(&engine, Some(PLAYER), ZoneKind::Hand, SPELL);
    let MagicOutcome::SuspendedModes(modes) = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("mode choice")
    };
    let choice = modes.choose_modes(vec![ModeId(1), ModeId(2)]).unwrap();
    let outcome = driver.submit(&mut engine, PLAYER, choice, String::new());
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(engine.player(PLAYER).unwrap().mana.is_empty());
    driver.resolve(&mut engine);
    let lands = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(lands.len(), 9);
    for land in &lands {
        let current = engine.current_characteristics(*land).unwrap();
        let expected = (engine.controller(*land) == Some(PLAYER)).then_some(2);
        assert_eq!(current.power.map(vizier_core::CheckedI64::get), expected);
        assert_eq!(
            current.toughness.map(vizier_core::CheckedI64::get),
            expected
        );
        assert!(
            matches!(&engine.state.objects().get(*land).unwrap().role, ObjectRole::Permanent(state) if !state.tapped)
        );
    }
    assert_recipient_roots(&engine);
    driver.finish_turn(&mut engine);
    for land in lands {
        assert!(
            engine
                .current_characteristics(land)
                .unwrap()
                .power
                .is_none()
        );
    }
    assert_recipient_roots(&engine);
}
