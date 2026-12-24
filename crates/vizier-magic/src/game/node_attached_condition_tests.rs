//! Conditional Aura bonuses use the characteristics of the attached object.
use super::test_support::{assert_recipient_roots, node_fixture_pack};
use crate::state::ZoneKind;
use crate::{MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

#[test]
fn color_conditions_follow_each_auras_host() {
    const HOST: &str = "00000000-0000-4000-8000-00000000f881";
    const OTHER: &str = "00000000-0000-4000-8000-00000000f882";
    const AURA: &str = "00000000-0000-4000-8000-00000000f883";
    let cards = [
        serde_json::json!({"oracle_id":HOST,"name":"White Black Host","layout":"normal","mana_cost":"{0}","colors":["W","B"],"type_line":"Artifact Creature — Human","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":OTHER,"name":"Red Host","layout":"normal","mana_cost":"{0}","colors":["R"],"type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":AURA,"name":"Color Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAs long as enchanted creature is white, it gets +1/+2.\nAs long as enchanted creature is black, it gets +2/+1.\nAs long as enchanted creature is an artifact, it gets +2/+1."}),
    ];
    let pack = node_fixture_pack(
        &cards
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let cards = [HOST, OTHER, AURA, AURA]
        .into_iter()
        .enumerate()
        .map(|(index, oracle)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: match index {
                2 => Some(0),
                3 => Some(1),
                _ => None,
            },
        })
        .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([128; 16]),
        [128; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let objects = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let stats = |id| {
        let c = engine.current_characteristics(id).unwrap();
        (c.power.unwrap().get(), c.toughness.unwrap().get())
    };
    assert_eq!(stats(objects[0]), (7, 6));
    assert_eq!(stats(objects[1]), (2, 2));
    assert_recipient_roots(&engine);
}

#[test]
fn attached_type_conditions_follow_equipment_between_hosts() {
    use super::test_support::{Driver, object_in};
    use crate::{AbilityActivation, MagicCommand, MagicOutcome, Target};
    const HUMAN: &str = "00000000-0000-4000-8000-00000000f884";
    const ELF: &str = "00000000-0000-4000-8000-00000000f885";
    const GEAR: &str = "00000000-0000-4000-8000-00000000f886";
    let cards = [
        serde_json::json!({"oracle_id":HUMAN,"name":"Human Host","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":ELF,"name":"Legendary Elf","layout":"normal","mana_cost":"{0}","type_line":"Legendary Creature — Elf","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":GEAR,"name":"Conditional Equipment","layout":"normal","mana_cost":"{0}","type_line":"Artifact — Equipment","oracle_text":"As long as equipped creature is a Human, it gets +1/+0.\nAs long as equipped creature is legendary, it has trample.\nEquip {0}","keywords":["Equip"]}),
    ];
    let pack = node_fixture_pack(
        &cards
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let cards = [HUMAN, ELF, GEAR]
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
        MatchId([129; 16]),
        [129; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let human = object_in(&engine, None, ZoneKind::Battlefield, HUMAN);
    let elf = object_in(&engine, None, ZoneKind::Battlefield, ELF);
    let gear = object_in(&engine, None, ZoneKind::Battlefield, GEAR);
    let power = |engine: &MagicEngine, object| {
        engine
            .current_characteristics(object)
            .unwrap()
            .power
            .unwrap()
            .get()
    };
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    assert_recipient_roots(&engine);
    for host in [human, elf, human] {
        let MagicOutcome::Suspended(decision) = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: gear,
                    ability_ordinal: 2,
                },
            },
            String::new(),
        ) else {
            panic!("equip target")
        };
        driver.commit(
            &mut engine,
            PlayerId(1),
            decision.choose_single(Target::Object(host)).unwrap(),
        );
        driver.resolve(&mut engine);
        assert_eq!(power(&engine, human), if host == human { 3 } else { 2 });
        assert!(!engine.object_has_keyword(human, "Trample"));
        assert_eq!(engine.object_has_keyword(elf, "Trample"), host == elf);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn equipped_source_ignores_auras_and_tracks_equipment_moving() {
    use super::test_support::{Driver, object_in};
    use crate::{AbilityActivation, MagicCommand, MagicOutcome, Target};
    const SOURCE: &str = "00000000-0000-4000-8000-00000000f887";
    const OTHER: &str = "00000000-0000-4000-8000-00000000f888";
    const GEAR: &str = "00000000-0000-4000-8000-00000000f889";
    const AURA: &str = "00000000-0000-4000-8000-00000000f88a";
    let cards = [
        serde_json::json!({"oracle_id":SOURCE,"name":"Equipped Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","power":"2","toughness":"2","oracle_text":"As long as this creature is equipped, it gets +1/+1 and has flying."}),
        serde_json::json!({"oracle_id":OTHER,"name":"Other Host","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":GEAR,"name":"Equipment","layout":"normal","mana_cost":"{0}","type_line":"Artifact — Equipment","oracle_text":"Equip {0}","keywords":["Equip"]}),
        serde_json::json!({"oracle_id":AURA,"name":"Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +0/+1."}),
    ];
    let pack = node_fixture_pack(
        &cards
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let cards = [SOURCE, OTHER, GEAR, AURA]
        .into_iter()
        .enumerate()
        .map(|(index, oracle)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: (index == 3).then_some(0),
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([131; 16]),
        [131; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let other = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
    let gear = object_in(&engine, None, ZoneKind::Battlefield, GEAR);
    let stats = |engine: &MagicEngine| {
        let current = engine.current_characteristics(source).unwrap();
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get(),
            engine.object_has_keyword(source, "Flying"),
        )
    };
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    assert_eq!(stats(&engine), (2, 3, false));
    assert_recipient_roots(&engine);
    for (host, expected) in [
        (source, (3, 4, true)),
        (other, (2, 3, false)),
        (source, (3, 4, true)),
    ] {
        let MagicOutcome::Suspended(decision) = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: gear,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        ) else {
            panic!("equip target")
        };
        driver.commit(
            &mut engine,
            PlayerId(1),
            decision.choose_single(Target::Object(host)).unwrap(),
        );
        driver.resolve(&mut engine);
        assert_eq!(stats(&engine), expected);
        assert_recipient_roots(&engine);
    }
}
