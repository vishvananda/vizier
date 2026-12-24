//! Locked keyword changes follow layer-six timestamp order through cleanup.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LOSS: &str = "00000000-0000-4000-8000-00000000cb75";
const GRANT: &str = "00000000-0000-4000-8000-00000000cb76";
const FLYER: &str = "00000000-0000-4000-8000-00000000cb77";
const OTHER: &str = "00000000-0000-4000-8000-00000000cb78";

#[test]
fn keyword_loss_is_locked_ordered_and_expires_across_roots() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Keyword Loss Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature loses flying until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Keyword Grant Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature gains flying until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Flying Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bird","oracle_text":"Flying, vigilance","keywords":["Flying","Vigilance"],"power":"2","toughness":"2"}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Other Flying Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bird","oracle_text":"Flying","keywords":["Flying"],"power":"2","toughness":"2"}}"#
        ),
        LOSS, GRANT, FLYER, OTHER
    );
    for grant_first in [false, true] {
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
            place(LOSS, A, ZoneKind::Hand),
            place(GRANT, A, ZoneKind::Hand),
            place(FLYER, A, ZoneKind::Battlefield),
            place(OTHER, B, ZoneKind::Battlefield),
            place(OTHER, A, ZoneKind::Library),
            place(OTHER, B, ZoneKind::Library),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([125; 16]),
            [125; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let target = object_in(&engine, None, ZoneKind::Battlefield, FLYER);
        let other = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
        let flying = engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for("Flying")
            .unwrap();
        let vigilance = engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for("Vigilance")
            .unwrap();
        for (id, expected) in if grant_first {
            [(GRANT, true), (LOSS, false)]
        } else {
            [(LOSS, false), (GRANT, true)]
        } {
            let spell = object_in(&engine, Some(A), ZoneKind::Hand, id);
            driver.cast_target(&mut engine, A, spell, Target::Object(target));
            driver.resolve(&mut engine);
            let target_now = engine.current_characteristics(target).unwrap();
            assert_eq!(target_now.keywords.contains(&flying), expected);
            assert!(target_now.keywords.contains(&vigilance));
            assert!(
                engine
                    .current_characteristics(other)
                    .unwrap()
                    .keywords
                    .contains(&flying)
            );
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
        }
        driver.finish_turn(&mut engine);
        let after = engine.current_characteristics(target).unwrap();
        assert!(after.keywords.contains(&flying));
        assert!(after.keywords.contains(&vigilance));
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn a_source_can_lose_defender_until_cleanup() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000cb79";
    let card = format!(
        r#"{{"oracle_id":"{SOURCE}","name":"Defender Loss Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Wall","oracle_text":"Defender\n{{0}}: This creature loses defender until end of turn.","keywords":["Defender"],"power":"1","toughness":"4"}}"#
    );
    let pack = node_fixture_pack(&card);
    let place = |owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(SOURCE).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(A, ZoneKind::Battlefield),
        place(A, ZoneKind::Library),
        place(B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([126; 16]),
        [126; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let defender = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Defender")
        .unwrap();
    assert!(
        engine
            .current_characteristics(source)
            .unwrap()
            .keywords
            .contains(&defender)
    );
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    driver.resolve(&mut engine);
    assert!(
        !engine
            .current_characteristics(source)
            .unwrap()
            .keywords
            .contains(&defender)
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    // Losing defender does not remove the source's activated ability.
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    driver.resolve(&mut engine);
    driver.finish_turn(&mut engine);
    assert!(
        engine
            .current_characteristics(source)
            .unwrap()
            .keywords
            .contains(&defender)
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn losing_an_absent_keyword_still_resolves() {
    const VANILLA: &str = "00000000-0000-4000-8000-00000000cb80";
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Keyword Loss Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature loses flying until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Plain Creature","layout":"normal","mana_cost":"{{0}}","type_line":"Creature","oracle_text":"","keywords":[],"power":"2","toughness":"2"}}"#
        ),
        LOSS, VANILLA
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
    let cards = vec![
        place(LOSS, A, ZoneKind::Hand),
        place(VANILLA, B, ZoneKind::Battlefield),
        place(VANILLA, A, ZoneKind::Library),
        place(VANILLA, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([127; 16]),
        [127; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let target = object_in(&engine, None, ZoneKind::Battlefield, VANILLA);
    let flying = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Flying")
        .unwrap();
    assert!(
        !engine
            .current_characteristics(target)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, LOSS);
    driver.cast_target(&mut engine, A, spell, Target::Object(target));
    driver.resolve(&mut engine);
    assert!(
        !engine
            .current_characteristics(target)
            .unwrap()
            .keywords
            .contains(&flying)
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn fixed_keyword_loss_indexes_one_effect_as_the_battlefield_grows() {
    use crate::state::profile;
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Keyword Loss Probe","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature loses flying until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Flying Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Bird","oracle_text":"Flying","keywords":["Flying"],"power":"2","toughness":"2"}}"#
        ),
        LOSS, FLYER
    );
    let pack = node_fixture_pack(&source);
    for size in [50_usize, 200, 800] {
        let mut library = vec![pack.id_for_oracle(FLYER).unwrap(); size + 1];
        library.push(pack.id_for_oracle(LOSS).unwrap());
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId([128; 16]),
            [128; 32],
            pack.clone(),
            [(A, library), (B, vec![pack.id_for_oracle(FLYER).unwrap()])],
            0,
        )
        .unwrap();
        let spell = object_in(&engine, Some(A), ZoneKind::Library, LOSS);
        super::test_support::move_to_zone(
            &mut engine,
            spell,
            ZoneKind::Hand,
            Some(A),
            crate::state::ObjectRole::ZoneCard,
            1,
        );
        let mut flyers = engine
            .objects_in(engine.location(ZoneKind::Library, Some(A)))
            .to_vec();
        flyers.pop();
        let timestamp = engine.state.next_timestamp;
        super::test_support::move_batch_to_zone(
            &mut engine,
            &flyers,
            ZoneKind::Battlefield,
            None,
            crate::state::ObjectRole::Permanent(crate::state::PermanentState {
                base_controller: A,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: crate::state::DamageState {
                    marked: 0.into(),
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
            2,
        );
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let target = object_in(&engine, None, ZoneKind::Battlefield, FLYER);
        let spell = object_in(&engine, Some(A), ZoneKind::Hand, LOSS);
        driver.cast_target(&mut engine, A, spell, Target::Object(target));
        driver.resolve(&mut engine);
        let flying = engine
            .card_pack()
            .catalog()
            .registries
            .keywords
            .id_for("Flying")
            .unwrap();
        assert!(
            !engine
                .current_characteristics(target)
                .unwrap()
                .keywords
                .contains(&flying)
        );
        // Build the production index first, then compare it with a full scan.
        profile::begin_transition_counts();
        assert!(engine.state.validate_characteristic_effect_index().unwrap());
        let counts = profile::finish_transition_counts();
        assert_eq!(counts.characteristic_reference_scans, 1, "{size}");
        assert_eq!(counts.characteristic_reference_effects_scanned, 1, "{size}");
        assert_eq!(counts.proposal_queries, 0, "{size}");
    }
}
