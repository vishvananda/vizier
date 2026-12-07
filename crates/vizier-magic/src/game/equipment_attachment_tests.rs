use vizier_core::{MatchId, ObjectId, PlayerId};

use crate::game::test_support::{BEARS, CARDS, Driver, move_to_zone, object_in, setup_battlefield};
use crate::state::{ObjectRole, ZoneKind};
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, Target,
};

const EQUIPMENT: &str = "00000000-0000-4000-8000-00000000ec01";
const VEHICLE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000ec01","name":"Generic Crew Equipment","layout":"normal","mana_cost":"{0}","type_line":"Artifact — Equipment Vehicle","oracle_text":"Equipped creature gets +1/+1.\nEquip {0}\nCrew 2","keywords":["Equip","Crew"],"power":"2","toughness":"2"}"#;

fn equip(engine: &mut MagicEngine, driver: &mut Driver, source: ObjectId, host: ObjectId) {
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("equip target: {outcome:?}");
    };
    driver.commit(
        engine,
        PlayerId(1),
        decision.choose_single(Target::Object(host)).unwrap(),
    );
    driver.resolve(engine);
}

fn crew(engine: &mut MagicEngine, driver: &mut Driver, source: ObjectId, helper: ObjectId) {
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 2,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("crew payment: {outcome:?}");
    };
    let offers = engine.project(PlayerId(1)).payment.unwrap().sacrifices;
    assert!(!offers.is_empty());
    assert!(offers.iter().all(|offer| offer.label == "Tap"));

    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(crate::PaymentSelection {
                sacrifices: vec![helper],
                ..crate::PaymentSelection::default()
            }),
        },
    );
    driver.resolve(engine);
}

pub(in crate::game) fn assert_crew_detaches_only_its_equipment_and_cannot_reattach_until_cleanup() {
    let source = format!("{CARDS}\n{VEHICLE}");
    let (mut engine, initial, mut driver, objects, _) = setup_battlefield(
        MatchId(*b"crew-equipment01"),
        &source,
        &[EQUIPMENT, BEARS, BEARS, EQUIPMENT, BEARS],
        &[],
    );
    driver.enter_main(&mut engine);
    let [vehicle, bearer, helper, other_equipment, other_bearer] = objects.as_slice() else {
        panic!("equipment setup");
    };
    equip(&mut engine, &mut driver, *vehicle, *bearer);
    equip(&mut engine, &mut driver, *other_equipment, *other_bearer);
    assert_eq!(engine.power(*bearer).unwrap().get(), 3);
    assert_eq!(engine.power(*other_bearer).unwrap().get(), 3);
    driver.checkpoint(&engine);

    crew(&mut engine, &mut driver, *vehicle, *helper);
    assert!(engine.is_current_creature(*vehicle));
    assert_eq!(engine.power(*bearer).unwrap().get(), 2);
    assert_eq!(engine.power(*other_bearer).unwrap().get(), 3);
    equip(&mut engine, &mut driver, *vehicle, *bearer);
    assert_eq!(engine.power(*bearer).unwrap().get(), 2);
    crew(&mut engine, &mut driver, *vehicle, *bearer);
    assert_eq!(engine.power(*other_bearer).unwrap().get(), 3);

    driver.finish_turn(&mut engine);
    assert!(!engine.is_current_creature(*vehicle));
    assert_eq!(engine.power(*bearer).unwrap().get(), 2);
    assert_eq!(engine.power(*other_bearer).unwrap().get(), 3);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .contains(helper)
    );
    let replayed = MagicEngine::production_replay(initial, engine.batches())
        .expect("equipment transitions replay");
    assert_eq!(replayed, *engine.state());
}

pub(in crate::game) fn assert_protection_detaches_only_matching_equipment_and_replays_for_each_color()
 {
    for color in ["white", "blue", "black", "red", "green"] {
        assert_protection_detaches_equipment(color);
    }
}

fn assert_protection_detaches_equipment(color: &str) {
    const GEAR: &str = "00000000-0000-4000-8000-00000000ec02";
    const HOST: &str = "00000000-0000-4000-8000-00000000ec03";
    const PAINTER: &str = "00000000-0000-4000-8000-00000000ec04";
    let host_source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-00000000ec03","name":"Generic Protected Host","layout":"normal","mana_cost":"{{0}}","type_line":"Creature","oracle_text":"Protection from {color}","keywords":["Protection"],"power":"2","toughness":"2"}}"#
    );
    let painter_source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-00000000ec04","name":"Generic Equipment Painter","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target spell or permanent becomes {color}."}}"#
    );
    let source = [
        CARDS,
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ec02","name":"Generic Colorless Equipment","layout":"normal","mana_cost":"{0}","type_line":"Artifact — Equipment","oracle_text":"Equipped creature gets +1/+1.\nEquip {0}","keywords":["Equip"]}"#,
        &host_source,
        &painter_source,
    ].join("\n");
    let (mut engine, initial, mut driver, objects, _) = setup_battlefield(
        MatchId(*b"protect-equip-01"),
        &source,
        &[GEAR, GEAR, HOST, PAINTER],
        &[],
    );
    let [gear, control, host, painter] = objects.as_slice() else {
        panic!("equipment protection setup");
    };
    move_to_zone(
        &mut engine,
        *painter,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1000,
    );
    let painter = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, PAINTER);
    driver.enter_main(&mut engine);
    equip(&mut engine, &mut driver, *gear, *host);
    equip(&mut engine, &mut driver, *control, *host);
    assert_eq!(
        engine.power(*host).unwrap().get(),
        4,
        "both Equipment attached"
    );
    driver.checkpoint(&engine);
    driver.cast_target(&mut engine, PlayerId(1), painter, Target::Object(*gear));
    driver.resolve(&mut engine);
    assert_eq!(engine.power(*host).unwrap().get(), 3, "{color}");
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert!(battlefield.contains(gear));
    assert!(battlefield.contains(control));
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine.power(*host).unwrap().get(),
        3,
        "no automatic reattachment"
    );
    let replayed = MagicEngine::production_replay(initial, engine.batches())
        .expect("equipment protection transitions replay");
    assert_eq!(replayed, *engine.state());
}
