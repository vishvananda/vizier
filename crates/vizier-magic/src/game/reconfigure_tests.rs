use super::*;
use crate::game::test_support::{BEARS, CARDS, Driver, move_to_zone, setup_battlefield};
use crate::state::ZoneKind;
use crate::{AbilityActivation, MagicCommand, MagicOutcome, Target};
use vizier_core::{MatchId, PlayerId};

const GEAR: &str = "00000000-0000-4000-8000-00000000ec51";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000ec51","name":"Generic Reconfigure Creature","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Equipment Cat","oracle_text":"Equipped creature gets +1/+2.\nReconfigure {0}","keywords":["Reconfigure"],"power":"2","toughness":"3"}"#;

fn activate(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    gear: ObjectId,
    ordinal: u32,
    host: Option<ObjectId>,
) {
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: gear,
                ability_ordinal: ordinal,
            },
        },
        String::new(),
    );
    if let Some(host) = host {
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("attachment target: {outcome:?}");
        };
        driver.commit(
            engine,
            PlayerId(1),
            decision.choose_single(Target::Object(host)).unwrap(),
        );
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        driver.next_command += 1;
    }
    driver.resolve(engine);
}

pub(in crate::game) fn reconfigure_reattaches_detaches_and_restores_creature_with_replay() {
    let source = format!("{CARDS}\n{SOURCE}");
    let (mut engine, initial, mut driver, objects, _) = setup_battlefield(
        MatchId(*b"reconfigure-0001"),
        &source,
        &[GEAR, BEARS, BEARS],
        &[],
    );
    driver.enter_main(&mut engine);
    let [gear, first, second] = objects.as_slice() else {
        panic!("setup");
    };
    assert!(engine.is_current_creature(*gear));
    activate(&mut engine, &mut driver, *gear, 1, Some(*first));
    assert!(!engine.is_current_creature(*gear));
    assert_eq!(engine.power(*first).unwrap().get(), 3);
    driver.checkpoint(&engine);
    activate(&mut engine, &mut driver, *gear, 1, Some(*second));
    assert_eq!(engine.power(*first).unwrap().get(), 2);
    assert_eq!(engine.power(*second).unwrap().get(), 3);
    activate(&mut engine, &mut driver, *gear, 2, None);
    assert!(engine.is_current_creature(*gear));
    assert_eq!(engine.power(*gear).unwrap().get(), 2);
    assert_eq!(engine.power(*second).unwrap().get(), 2);
    // Attached to nothing, it cannot be unattached (rule 702.151a).
    let refused = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: *gear,
                ability_ordinal: 2,
            },
        },
        String::new(),
    );
    assert!(matches!(refused, MagicOutcome::Rejected(_)), "{refused:?}");
    driver.next_command += 1;
    activate(&mut engine, &mut driver, *gear, 1, Some(*first));
    move_to_zone(
        &mut engine,
        *first,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1000,
    );
    assert!(engine.is_current_creature(*gear));
    driver.checkpoint(&engine);
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        *engine.state()
    );
}

#[test]
fn concurrent_equipment_and_departed_detach_keep_exact_sources() {
    let source = format!("{CARDS}\n{SOURCE}");
    let (mut engine, initial, mut driver, objects, _) = setup_battlefield(
        MatchId(*b"reconfigure-0002"),
        &source,
        &[GEAR, GEAR, BEARS, BEARS],
        &[],
    );
    driver.enter_main(&mut engine);
    let [first, second, first_host, second_host] = objects.as_slice() else {
        panic!("setup");
    };
    activate(&mut engine, &mut driver, *first, 1, Some(*first_host));
    activate(&mut engine, &mut driver, *second, 1, Some(*second_host));
    assert_eq!(engine.power(*first_host).unwrap().get(), 3);
    assert_eq!(engine.power(*second_host).unwrap().get(), 3);
    assert!(!engine.is_current_creature(*first));
    assert!(!engine.is_current_creature(*second));

    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: *first,
                ability_ordinal: 2,
            },
        },
    );
    let role = engine.state.objects().get(*first).unwrap().role.clone();
    move_to_zone(
        &mut engine,
        *first,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1000,
    );
    let in_hand =
        crate::game::test_support::object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, GEAR);
    assert_ne!(in_hand, *first);
    move_to_zone(
        &mut engine,
        in_hand,
        ZoneKind::Battlefield,
        None,
        role,
        1001,
    );
    let returned = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| {
            !objects.contains(object)
                && engine.card_definition(*object) == engine.pack.id_for_oracle(GEAR)
        })
        .unwrap();
    assert_ne!(returned, *first);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert!(engine.is_current_creature(returned));
    assert_eq!(engine.power(*first_host).unwrap().get(), 2);
    assert_eq!(engine.power(*second_host).unwrap().get(), 3);
    assert!(!engine.is_current_creature(*second));
    activate(&mut engine, &mut driver, returned, 1, Some(*first_host));
    activate(&mut engine, &mut driver, *second, 2, None);
    assert_eq!(engine.power(*first_host).unwrap().get(), 3);
    assert_eq!(engine.power(*second_host).unwrap().get(), 2);
    assert!(!engine.is_current_creature(returned));
    assert!(engine.is_current_creature(*second));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        *engine.state()
    );
}
