//! Continuous player-state guards are rechecked when life or hand changes.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

#[test]
fn life_boundaries_and_hellbent_follow_the_controller() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f891";
    const DRAW: &str = "00000000-0000-4000-8000-00000000f892";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Player Guard","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":"As long as you have 5 or less life, this creature gets +2/+2.\nAs long as you have 6 or more life, this creature gets +3/+3.\nThis creature gets +4/+4 as long as you have no cards in hand.\n{0}: You gain 1 life.\n{0}: Draw a card."});
    let draw = serde_json::json!({"oracle_id":DRAW,"name":"Draw Card","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"1","toughness":"1","oracle_text":""});
    let pack = node_fixture_pack(&format!("{source}\n{draw}"));
    let card = |oracle, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(SOURCE, ZoneKind::Battlefield),
        card(DRAW, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([129; 16]),
        [129; 32],
        pack,
        &PuzzleSetup {
            life: [5, 20],
            cards,
        },
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let power = |engine: &MagicEngine| {
        engine
            .current_characteristics(source)
            .unwrap()
            .power
            .unwrap()
            .get()
    };
    let mut driver = Driver::new();
    assert_eq!(power(&engine), 8);
    assert_recipient_roots(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 3,
            },
        },
    );
    driver.resolve(&mut engine);
    assert_eq!(power(&engine), 9);
    assert_recipient_roots(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 4,
            },
        },
    );
    driver.resolve(&mut engine);
    assert_eq!(power(&engine), 5);
    assert_recipient_roots(&engine);
}

#[test]
fn hand_thresholds_change_at_the_boundary_and_survive_recipient_roots() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f894";
    const DRAW: &str = "00000000-0000-4000-8000-00000000f895";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Hand Threshold","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":"This creature gets +2/+2 as long as you have one or fewer cards in hand.\nAs long as you have two or more cards in hand, this creature gets +3/+3.\n{0}: Draw a card."});
    let draw = serde_json::json!({"oracle_id":DRAW,"name":"Draw Card","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"1","toughness":"1","oracle_text":""});
    let pack = node_fixture_pack(&format!("{source}\n{draw}"));
    let card = |oracle, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(SOURCE, ZoneKind::Battlefield),
        card(DRAW, ZoneKind::Library),
        card(DRAW, ZoneKind::Library),
        card(DRAW, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([130; 16]),
        [130; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let power = |engine: &MagicEngine| {
        engine
            .current_characteristics(source)
            .unwrap()
            .power
            .unwrap()
            .get()
    };
    let mut driver = Driver::new();
    assert_eq!(power(&engine), 4);
    assert_recipient_roots(&engine);
    for expected in [4, 5, 5] {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 2,
                },
            },
        );
        driver.resolve(&mut engine);
        assert_eq!(power(&engine), expected);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn activation_total_power_tracks_current_creatures_and_recipient_roots() {
    use super::test_support::object_in;
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f898";
    const BODY: &str = "00000000-0000-4000-8000-00000000f899";
    const OTHER: &str = "00000000-0000-4000-8000-00000000f89a";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Threshold Ability","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":"Formidable — {0}: You gain 1 life. Activate only if creatures you control have total power 8 or greater.","keywords":["Formidable"]});
    let body = serde_json::json!({"oracle_id":BODY,"name":"Power Booster","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"3","toughness":"3","oracle_text":"{0}: This creature gets +1/+1 until end of turn."});
    let other = serde_json::json!({"oracle_id":OTHER,"name":"Other Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""});
    let pack = node_fixture_pack(&format!("{source}\n{body}\n{other}"));
    let cards = [SOURCE, BODY, OTHER]
        .into_iter()
        .map(|oracle| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([132; 16]),
        [132; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let body = object_in(&engine, None, ZoneKind::Battlefield, BODY);
    let ability = engine
        .pack
        .abilities(engine.pack.id_for_oracle(SOURCE).unwrap())[0]
        .clone();
    let selected = AbilityActivation {
        source,
        ability_ordinal: 0,
    };
    assert!(!engine.activation_limits_hold(PlayerId(1), selected, &ability));
    assert_recipient_roots(&engine);
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: body,
                ability_ordinal: 0,
            },
        },
    );
    driver.resolve(&mut engine);
    assert!(engine.activation_limits_hold(PlayerId(1), selected, &ability));
    assert_recipient_roots(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: selected,
        },
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 21);
    assert_recipient_roots(&engine);
    driver.finish_turn(&mut engine);
    assert!(!engine.activation_limits_hold(PlayerId(1), selected, &ability));
    assert_recipient_roots(&engine);
}

#[test]
fn own_turn_before_attackers_closes_at_combat_and_on_the_opponents_turn() {
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f89b";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Window Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":"{0}: You gain 1 life. Activate only during your turn, before attackers are declared."});
    let pack = node_fixture_pack(&source.to_string());
    let cards = vec![PuzzleCard {
        definition: pack.id_for_oracle(SOURCE).unwrap(),
        owner: PlayerId(1),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    }];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([133; 16]),
        [133; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let selected = AbilityActivation {
        source,
        ability_ordinal: 0,
    };
    let ability = engine
        .pack
        .abilities(engine.pack.id_for_oracle(SOURCE).unwrap())[0]
        .clone();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    assert!(engine.activation_limits_hold(PlayerId(1), selected, &ability));
    assert_recipient_roots(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: selected,
        },
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 21);
    driver.pass_window(&mut engine);
    assert!(engine.activation_limits_hold(PlayerId(1), selected, &ability));
    assert_recipient_roots(&engine);
    driver.pass_window(&mut engine);
    assert!(!engine.activation_limits_hold(PlayerId(1), selected, &ability));
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: Vec::new(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    assert!(!engine.activation_limits_hold(PlayerId(1), selected, &ability));
    assert_recipient_roots(&engine);
    driver.finish_turn(&mut engine);
    assert!(!engine.activation_limits_hold(PlayerId(1), selected, &ability));
    assert_recipient_roots(&engine);
}
