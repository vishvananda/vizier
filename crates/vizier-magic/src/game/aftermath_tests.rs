use super::{
    CardPack, CastMethod, MagicEngine, ObjectRole, PlayerId, RegionPlacement, ZoneKind, can_cast,
    face_allowed, replace_stack_departures,
};
use crate::game::test_support::{Driver, object_in};
use crate::state::{ModeId, ZoneChangeRequest, ZoneDestination};
use crate::{MagicCommand, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

const ID: &str = "00000000-0000-4000-8000-00000000a127";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000a127","name":"Generic Start // Generic End","layout":"split","card_faces":[{"name":"Generic Start","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"You gain 1 life."},{"name":"Generic End","mana_cost":"{0}","type_line":"Instant","oracle_text":"Aftermath\nYou gain 3 life."}]}"#;

fn fixture(zone: ZoneKind) -> MagicEngine {
    fixture_with_count(zone, 1)
}

fn fixture_with_count(zone: ZoneKind, count: usize) -> MagicEngine {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![
            PuzzleCard {
                definition: pack.id_for_oracle(ID).unwrap(),
                owner: PlayerId(1),
                zone: if zone == ZoneKind::Exile {
                    ZoneKind::Hand
                } else {
                    zone
                },
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            };
            count
        ],
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([127; 16]), [127; 32], pack, &setup).unwrap();
    if zone == ZoneKind::Exile {
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ID);
        crate::game::test_support::move_to_zone(
            &mut engine,
            object,
            ZoneKind::Exile,
            None,
            ObjectRole::ZoneCard,
            100,
        );
    }
    engine
}

fn cast(engine: &mut MagicEngine, driver: &mut Driver) {
    let object = object_in(engine, Some(PlayerId(1)), ZoneKind::Graveyard, ID);
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedModes(pending) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(pending.modes, vec![ModeId(2)]);
    driver.checkpoint(engine);
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::ChooseModes {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            modes: vec![ModeId(2)],
        },
    );
    driver.checkpoint(engine);
}

pub(crate) fn face_permission_and_resolution_preserve_checkpoint_and_replay() {
    for zone in [ZoneKind::Hand, ZoneKind::Graveyard, ZoneKind::Exile] {
        let mut engine = fixture(zone);
        let object = object_in(
            &engine,
            if zone == ZoneKind::Exile {
                None
            } else {
                Some(PlayerId(1))
            },
            zone,
            ID,
        );
        let card = engine.card_definition(object).unwrap();
        let [front, back] = engine.pack.split_halves(card).unwrap();
        assert_eq!(
            can_cast(&engine, object, PlayerId(1)),
            zone == ZoneKind::Graveyard
        );
        assert!(!can_cast(&engine, object, PlayerId(2)));
        assert_eq!(
            face_allowed(&engine, object, front, PlayerId(1)),
            zone != ZoneKind::Graveyard
        );
        assert_eq!(
            face_allowed(&engine, object, back, PlayerId(1)),
            zone == ZoneKind::Graveyard
        );
        if zone == ZoneKind::Graveyard {
            let initial = engine.state.clone();
            let mut driver = Driver::new();
            cast(&mut engine, &mut driver);
            driver.resolve(&mut engine);
            assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 23);
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Exile, None))
                    .len(),
                1
            );
            assert_eq!(
                MagicEngine::production_replay(initial, engine.batches()).unwrap(),
                engine.state
            );
        }
    }
}

pub(crate) fn every_stack_destination_is_exile_but_a_copy_is_not_replaced() {
    let mut engine = fixture(ZoneKind::Graveyard);
    cast(&mut engine, &mut Driver::new());
    let object = engine.stack_objects()[0];
    for (zone, owner) in [
        (ZoneKind::Hand, Some(PlayerId(1))),
        (ZoneKind::Library, Some(PlayerId(1))),
        (ZoneKind::Graveyard, Some(PlayerId(1))),
        (ZoneKind::Exile, None),
    ] {
        let request = ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(zone, owner),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        );
        let replaced =
            replace_stack_departures(&engine.state, &engine.pack, std::slice::from_ref(&request));
        let ZoneDestination::Move { location, .. } = replaced[0].destination else {
            panic!("move");
        };
        assert_eq!(location, engine.location(ZoneKind::Exile, None));
        let mut copied = engine.state.clone();
        let objects = copied.objects_mut();
        let value = objects.get_mut(object).unwrap();
        let ObjectRole::Spell(spell) = &mut value.role else {
            panic!("spell");
        };
        spell.cast_via = CastMethod::Copy;
        assert_eq!(
            replace_stack_departures(&copied, &engine.pack, std::slice::from_ref(&request)),
            vec![request]
        );
    }
}

#[test]
fn departure_replacement_is_bound_to_each_stack_incarnation() {
    let mut engine = fixture(ZoneKind::Graveyard);
    cast(&mut engine, &mut Driver::new());
    let object = engine.stack_objects()[0];
    let same_zone = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.state.active_object(object).unwrap().location,
        RegionPlacement::Top,
        engine.state.active_object(object).unwrap().role.clone(),
    );
    assert_eq!(
        replace_stack_departures(
            &engine.state,
            &engine.pack,
            std::slice::from_ref(&same_zone)
        ),
        vec![same_zone],
    );
    let departing = ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    );
    let mut ordinary = engine.state.clone();
    if let ObjectRole::Spell(spell) = &mut ordinary.objects_mut().get_mut(object).unwrap().role {
        spell.cast_from = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    }
    assert_eq!(
        replace_stack_departures(&ordinary, &engine.pack, std::slice::from_ref(&departing)),
        vec![departing.clone()],
    );
    crate::game::test_support::move_to_zone(
        &mut engine,
        object,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        300,
    );
    let exiled = object_in(&engine, None, ZoneKind::Exile, ID);
    assert_ne!(exiled, object);
    assert_eq!(
        replace_stack_departures(
            &engine.state,
            &engine.pack,
            std::slice::from_ref(&departing)
        ),
        vec![departing],
    );
    crate::game::test_support::move_to_zone(
        &mut engine,
        exiled,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        301,
    );
    let returned = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, ID);
    assert_ne!(returned, exiled);
    assert!(can_cast(&engine, returned, PlayerId(1)));
    assert!(!can_cast(&engine, object, PlayerId(1)));
}

#[test]
fn concurrent_aftermath_casts_exile_only_their_own_objects() {
    let mut engine = fixture_with_count(ZoneKind::Graveyard, 2);
    let mut driver = Driver::new();
    cast(&mut engine, &mut driver);
    cast(&mut engine, &mut driver);
    let stack = engine.stack_objects().to_vec();
    assert_eq!(stack.len(), 2);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 23);
    assert_eq!(engine.stack_objects().len(), 1);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 26);
    assert!(engine.stack_objects().is_empty());
    let exile = engine.objects_in(engine.location(ZoneKind::Exile, None));
    assert_eq!(exile.len(), 2);
    assert!(stack.iter().all(|object| !exile.contains(object)));
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .is_empty()
    );
}
