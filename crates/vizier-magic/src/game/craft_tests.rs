use super::*;
use crate::game::test_support::{Driver, object_in};
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice,
    PuzzleCard, PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};

const HOST: &str = "00000000-0000-4000-8000-000000c16701";
const MATERIAL: &str = "00000000-0000-4000-8000-000000c16702";

pub(in crate::game) fn paid_source_is_returned_instead_of_first_material_and_links_survive_restore()
{
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/foundation-craft.jsonl"
    )))
    .unwrap();
    let card = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            card(HOST, ZoneKind::Battlefield),
            card(MATERIAL, ZoneKind::Graveyard),
        ],
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId(*b"craft-source0001"), [17; 32], pack, &setup).unwrap();
    let source = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let material = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, MATERIAL);
    let mut driver = Driver::new();
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    ) else {
        panic!("craft must choose a material");
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![material],
            },
        },
    );
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack).unwrap().role else {
        panic!("activation");
    };
    let paid_source = ability.source.clone();
    let paid_material = ability.choices.ordered_objects[0].clone();
    assert_ne!(paid_source, paid_material);
    assert!(exiled_successor(engine.rules_query(), &paid_source).is_some());
    assert!(exiled_successor(engine.rules_query(), &paid_material).is_some());
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let returned = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let object = engine.state.objects().get(returned).unwrap();
    let face = engine
        .pack
        .catalog()
        .card(engine.pack.id_for_oracle(HOST).unwrap())
        .unwrap()
        .faces[1];
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics(returned)
            .unwrap()
            .name,
        engine.pack.catalog().face(face).unwrap().name
    );
    assert_eq!(
        object
            .designations
            .iter()
            .filter(|value| value.kind == crate::state::craft::MATERIAL_DESIGNATION)
            .count(),
        1
    );
    assert!(
        exiled_successor(engine.rules_query(), &paid_source).is_none(),
        "the paid exile incarnation is gone after return"
    );
    assert!(exiled_successor(engine.rules_query(), &ObjectReference::Live(returned)).is_none());
    driver.checkpoint(&engine);
    let colors = |engine: &MagicEngine| {
        crate::state::craft::colors(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            returned,
        )
        .unwrap()
    };
    assert_eq!(colors(&engine).bits().count_ones(), 1);
    let material = object_in(&engine, None, ZoneKind::Exile, MATERIAL);
    crate::game::test_support::move_to_zone(
        &mut engine,
        material,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        100,
    );
    assert_eq!(colors(&engine).bits(), 0);
    let material = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, MATERIAL);
    crate::game::test_support::move_to_zone(
        &mut engine,
        material,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        101,
    );
    assert_eq!(
        colors(&engine).bits(),
        0,
        "returning to exile does not restore a departed material link"
    );
}

pub(in crate::game) fn multiple_material_links_have_distinct_occurrences() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/foundation-craft.jsonl"
    )))
    .unwrap();
    let card = |zone| PuzzleCard {
        definition: pack.id_for_oracle(MATERIAL).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            card(ZoneKind::Battlefield),
            card(ZoneKind::Graveyard),
            card(ZoneKind::Graveyard),
        ],
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId(*b"craft-multi00001"), [18; 32], pack, &setup).unwrap();
    let source = object_in(&engine, None, ZoneKind::Battlefield, MATERIAL);
    let materials = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
        .to_vec();
    let mut driver = Driver::new();
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    ) else {
        panic!("choose two materials");
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: materials,
            },
        },
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let returned = object_in(&engine, None, ZoneKind::Battlefield, MATERIAL);
    let links = &engine.state.objects().get(returned).unwrap().designations;
    assert_eq!(links.len(), 2);
    assert_ne!(links[0].id, links[1].id);
    assert_ne!(links[0].value, links[1].value);
    assert_eq!(
        crate::state::craft::colors(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            returned
        )
        .unwrap()
        .bits()
        .count_ones(),
        1
    );
    driver.checkpoint(&engine);
}

#[test]
fn concurrent_crafts_keep_incarnation_links_independent() {
    let pack = CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/foundation-craft.jsonl"
    ))
    .unwrap();
    let card = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            card(HOST, ZoneKind::Battlefield),
            card(HOST, ZoneKind::Battlefield),
            card(MATERIAL, ZoneKind::Graveyard),
            card(MATERIAL, ZoneKind::Graveyard),
        ],
    };
    let mut engine =
        MagicEngine::new_puzzle(MatchId(*b"craft-concurrent"), [19; 32], pack, &setup).unwrap();
    let sources = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let materials = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
        .to_vec();
    let mut driver = Driver::new();
    for (source, material) in sources.into_iter().zip(materials) {
        let MagicOutcome::SuspendedPayment(payment) = driver.submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
            String::new(),
        ) else {
            panic!("craft requires a material");
        };
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: vec![material],
                },
            },
        );
        driver.resolve(&mut engine);
    }
    let hosts = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let links = hosts
        .iter()
        .map(|host| {
            engine.state.objects().get(*host).unwrap().designations[0]
                .value
                .clone()
        })
        .collect::<Vec<_>>();
    assert_ne!(links[0], links[1]);
    let TypedValue::Object(ObjectReference::Live(material)) = links[0] else {
        panic!("live material");
    };
    crate::game::test_support::move_to_zone(
        &mut engine,
        material,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        100,
    );
    let colors = |engine: &MagicEngine, source| {
        crate::state::craft::colors(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            source,
        )
        .unwrap()
        .bits()
    };
    assert_eq!(colors(&engine, hosts[0]), 0);
    assert_ne!(colors(&engine, hosts[1]), 0);
    let role = engine.state.objects().get(hosts[1]).unwrap().role.clone();
    crate::game::test_support::move_to_zone(
        &mut engine,
        hosts[1],
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        101,
    );
    let departed = object_in(&engine, None, ZoneKind::Exile, HOST);
    crate::game::test_support::move_to_zone(
        &mut engine,
        departed,
        ZoneKind::Battlefield,
        None,
        role,
        102,
    );
    let reentered = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| *object != hosts[0])
        .unwrap();
    assert!(
        engine
            .state
            .objects()
            .get(reentered)
            .unwrap()
            .designations
            .is_empty()
    );
    assert_eq!(colors(&engine, reentered), 0);
    driver.checkpoint(&engine);
}

#[test]
fn departed_crafted_source_retains_only_its_own_live_exile_links() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/foundation-craft.jsonl"
    )))
    .unwrap();
    let card = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"craft-link-lki01"),
        [45; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(HOST, ZoneKind::Battlefield),
                card(MATERIAL, ZoneKind::Graveyard),
            ],
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let source = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let material = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, MATERIAL);
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    ) else {
        panic!("craft payment must choose a material");
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![material],
            },
        },
    );
    driver.resolve(&mut engine);
    let crafted = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let material = object_in(&engine, None, ZoneKind::Exile, MATERIAL);
    assert_eq!(
        crate::state::craft::cards_for_reference(&engine.state, &ObjectReference::Live(crafted)),
        [material]
    );
    let role = engine.state.objects().get(crafted).unwrap().role.clone();
    crate::game::test_support::move_to_zone(
        &mut engine,
        crafted,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        100,
    );
    let snapshot = engine
        .state
        .last_known
        .iter()
        .find(|(_, last)| last.object.id == crafted)
        .map(|(id, _)| id)
        .expect("crafted incarnation's LKI");
    let original = ObjectReference::LastKnown(snapshot);
    assert_eq!(
        crate::state::craft::cards_for_reference(&engine.state, &original),
        [material]
    );
    assert!(
        crate::state::craft::cards_for_reference(&engine.state, &ObjectReference::Live(crafted))
            .is_empty()
    );
    let successor = object_in(&engine, None, ZoneKind::Exile, HOST);
    crate::game::test_support::move_to_zone(
        &mut engine,
        successor,
        ZoneKind::Battlefield,
        None,
        role,
        101,
    );
    let reentered = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    assert_ne!(crafted, reentered);
    assert!(
        crate::state::craft::cards_for_reference(&engine.state, &ObjectReference::Live(reentered))
            .is_empty()
    );
    assert_eq!(
        crate::state::craft::cards_for_reference(&engine.state, &original),
        [material]
    );
    crate::game::test_support::move_to_zone(
        &mut engine,
        material,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        102,
    );
    assert!(crate::state::craft::cards_for_reference(&engine.state, &original).is_empty());
    let material = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, MATERIAL);
    crate::game::test_support::move_to_zone(
        &mut engine,
        material,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        103,
    );
    assert!(crate::state::craft::cards_for_reference(&engine.state, &original).is_empty());
}

#[test]
fn linked_craft_creature_cards_use_current_exile_incarnation_and_types() {
    const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
    const HOST: &str = "00000000-0000-4000-8000-000000c16700";
    let source = [
        include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/cards/foundation-craft.jsonl")),
        r#"{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
        "\n",
    ].concat();
    let pack = CardPack::from_json_lines(&source).unwrap();
    let card = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"craft-creatures1"),
        [46; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                card(HOST, ZoneKind::Battlefield),
                card(MATERIAL, ZoneKind::Graveyard),
                card(BEAR, ZoneKind::Graveyard),
            ],
        },
    )
    .unwrap();
    let source = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let artifact = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, MATERIAL);
    let bear = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, BEAR);
    let mut driver = Driver::new();
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    ) else {
        panic!("craft material choice")
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![artifact, bear],
            },
        },
    );
    driver.resolve(&mut engine);
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let bear = object_in(&engine, None, ZoneKind::Exile, BEAR);
    let artifact = object_in(&engine, None, ZoneKind::Exile, MATERIAL);
    let selected = crate::state::craft::creature_cards_for_reference(
        &engine.state,
        pack.catalog(),
        &engine.characteristic_rules,
        &ObjectReference::Live(host),
    )
    .unwrap();
    assert_eq!(selected, [bear]);
    assert!(
        crate::state::craft::cards_for_reference(&engine.state, &ObjectReference::Live(host))
            .contains(&artifact)
    );
    crate::game::test_support::move_to_zone(
        &mut engine,
        host,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        109,
    );
    let snapshot = engine
        .state
        .last_known
        .iter()
        .find(|(_, known)| known.object.id == host)
        .map(|(id, _)| id)
        .expect("crafted source snapshot");
    let departed_source = ObjectReference::LastKnown(snapshot);
    assert_eq!(
        crate::state::craft::creature_cards_for_reference(
            &engine.state,
            pack.catalog(),
            &engine.characteristic_rules,
            &departed_source
        )
        .unwrap(),
        [bear]
    );
    crate::game::test_support::move_to_zone(
        &mut engine,
        bear,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        110,
    );
    assert!(
        crate::state::craft::creature_cards_for_reference(
            &engine.state,
            pack.catalog(),
            &engine.characteristic_rules,
            &departed_source
        )
        .unwrap()
        .is_empty()
    );
}
