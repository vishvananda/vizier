//! Printed player-Aura eligibility when a Vehicle gains and loses creature type.

use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{ObjectRole, ZoneKind};
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation,
    ManaPaymentChoice, PaymentSelection, PuzzleCard, PuzzleSetup, Target,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CURSE: &str = "71de5f9a-73e4-4a93-b199-b280687f71eb";
const VEHICLE: &str = "bc822c9a-633f-4830-9cb3-9af6a80622e4";
const ZOMBIES: &str = "e0fefaf0-da20-4d58-8db7-019dba16c780";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn fixture() -> (MagicEngine, Driver, ObjectId, Vec<ObjectId>, ObjectId) {
    let curse = serde_json::json!({"oracle_id":CURSE,"name":"Curse of Conformity","layout":"normal","mana_cost":"{4}{W}","type_line":"Enchantment — Aura Curse","oracle_text":"Enchant player\nNonlegendary creatures enchanted player controls have base power and toughness 3/3 and lose all creature types.","keywords":["Enchant"]});
    let vehicle = serde_json::json!({"oracle_id":VEHICLE,"name":"Consulate Dreadnought","layout":"normal","mana_cost":"{1}","type_line":"Artifact — Vehicle","oracle_text":"Crew 6 (Tap any number of creatures you control with total power 6 or more: This Vehicle becomes an artifact creature until end of turn.)","keywords":["Crew"],"power":"7","toughness":"11"});
    let zombies = serde_json::json!({"oracle_id":ZOMBIES,"name":"Scathe Zombies","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Zombie","oracle_text":"","power":"2","toughness":"2"});
    let plains = serde_json::json!({"oracle_id":PLAINS,"name":"Plains","layout":"normal","type_line":"Basic Land — Plains","oracle_text":"({T}: Add {W}.)","produced_mana":["W"]});
    let source = [curse, vehicle, zombies, plains]
        .into_iter()
        .map(|card| card.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let pack = node_fixture_pack(&source);
    let card = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(CURSE, A, ZoneKind::Hand),
        card(VEHICLE, A, ZoneKind::Battlefield),
        card(ZOMBIES, B, ZoneKind::Battlefield),
    ];
    cards.extend((0..3).map(|_| card(ZOMBIES, A, ZoneKind::Battlefield)));
    cards.extend((0..5).map(|_| card(PLAINS, A, ZoneKind::Battlefield)));
    for player in [A, B] {
        cards.extend((0..4).map(|_| card(PLAINS, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([62; 16]),
        [62; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let vehicle = object_in(&engine, None, ZoneKind::Battlefield, VEHICLE);
    let zombies = engine.card_pack().id_for_oracle(ZOMBIES).unwrap();
    let controlled = |player| {
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|id| engine.card_definition(*id) == Some(zombies))
            .filter(|id| engine.controller(*id) == Some(player))
            .collect::<Vec<_>>()
    };
    let crew = controlled(A);
    let opponent = controlled(B)[0];
    assert_eq!(crew.len(), 3);
    (engine, driver, vehicle, crew, opponent)
}

fn cast_curse(engine: &mut MagicEngine, driver: &mut Driver, target: PlayerId) {
    let plains = engine.card_pack().id_for_oracle(PLAINS).unwrap();
    let sources = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| engine.card_definition(*id) == Some(plains))
        .filter(|id| engine.controller(*id) == Some(A))
        .filter(|id| matches!(&engine.state.objects().get(*id).unwrap().role, ObjectRole::Permanent(permanent) if !permanent.tapped))
        .collect::<Vec<_>>();
    assert_eq!(sources.len(), 5);
    for source in sources {
        driver.commit(
            engine,
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
    let curse = object_in(engine, Some(A), ZoneKind::Hand, CURSE);
    let outcome = driver.submit(
        engine,
        A,
        MagicCommand::CastSpell { object: curse },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("curse target: {outcome:?}");
    };
    assert_recipient_roots(engine);
    driver.commit(
        engine,
        A,
        decision.choose_single(Target::Player(target)).unwrap(),
    );
    driver.resolve(engine);
}

fn crew_vehicle(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    vehicle: ObjectId,
    crew: &[ObjectId],
) {
    let definition = engine.card_pack().id_for_oracle(VEHICLE).unwrap();
    let ordinal = engine
        .card_pack()
        .abilities(definition)
        .iter()
        .find(|ability| ability.activation.is_some())
        .unwrap()
        .ordinal;
    let outcome = driver.submit(
        engine,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: vehicle,
                ability_ordinal: ordinal,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("crew payment: {outcome:?}");
    };
    assert_recipient_roots(engine);
    driver.commit(
        engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: crew.to_vec(),
                ..PaymentSelection::default()
            }),
        },
    );
    driver.resolve(engine);
}

fn assert_stats(engine: &MagicEngine, object: ObjectId, expected: (i64, i64)) {
    let current = engine.current_characteristics(object).unwrap();
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        expected
    );
}

fn assert_subtype(engine: &MagicEngine, object: ObjectId, subtype: &str, present: bool) {
    let id = engine
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for(subtype)
        .unwrap();
    assert_eq!(
        engine
            .current_characteristics(object)
            .unwrap()
            .type_line
            .subtypes
            .contains(&id),
        present
    );
}

fn exercise(curse_first: bool, enchanted: PlayerId) {
    let (mut engine, mut driver, vehicle, crew, opponent) = fixture();
    assert!(!engine.is_current_creature(vehicle));
    assert_recipient_roots(&engine);
    if curse_first {
        cast_curse(&mut engine, &mut driver, enchanted);
        assert!(!engine.is_current_creature(vehicle));
        assert_recipient_roots(&engine);
    }
    crew_vehicle(&mut engine, &mut driver, vehicle, &crew);
    assert!(engine.is_current_creature(vehicle));
    if !curse_first {
        assert_stats(&engine, vehicle, (7, 11));
        cast_curse(&mut engine, &mut driver, enchanted);
    }
    assert!(engine.is_current_creature(vehicle));
    assert_stats(
        &engine,
        vehicle,
        if enchanted == A { (3, 3) } else { (7, 11) },
    );
    // Vehicle is an artifact subtype, so the Aura must not remove it.
    assert_subtype(&engine, vehicle, "Vehicle", true);
    assert_stats(
        &engine,
        crew[0],
        if enchanted == A { (3, 3) } else { (2, 2) },
    );
    assert_subtype(&engine, crew[0], "Zombie", enchanted != A);
    assert_stats(
        &engine,
        opponent,
        if enchanted == B { (3, 3) } else { (2, 2) },
    );
    assert_subtype(&engine, opponent, "Zombie", enchanted != B);
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    assert!(!engine.is_current_creature(vehicle));
    assert_subtype(&engine, vehicle, "Vehicle", true);
    assert_stats(
        &engine,
        crew[0],
        if enchanted == A { (3, 3) } else { (2, 2) },
    );
    assert_recipient_roots(&engine);
}

#[test]
fn conformity_tracks_creature_type_added_after_the_aura_and_removed_at_cleanup() {
    exercise(true, A);
}

#[test]
fn conformity_tracks_an_already_crewed_vehicle_until_cleanup() {
    exercise(false, A);
}

#[test]
fn conformity_does_not_affect_an_unenchanted_players_vehicle() {
    exercise(true, B);
}
