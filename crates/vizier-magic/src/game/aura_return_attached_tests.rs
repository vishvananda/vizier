//! Exact incarnation, attachment, checkpoint and replay counterexamples.
use super::super::test_support::{self, Driver};
use super::super::{MagicEngine, Target};
use crate::state::{ObjectRole, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, ObjectId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const AURA: &str = "Return Aura";
const HOST: &str = "Return Host";

fn scene(text: &str) -> (MagicEngine, Driver) {
    scene_with_host(text, "")
}

fn scene_with_host(text: &str, host_text: &str) -> (MagicEngine, Driver) {
    let mut rows = vec![test_support::CARDS.to_owned()];
    for (id, name, kind, oracle) in [
        (1, AURA, "Enchantment — Aura", text),
        (2, HOST, "Creature", host_text),
        (3, "Return Kill", "Instant", "Destroy target creature."),
    ] {
        rows.push(
            serde_json::json!({"oracle_id":format!("00000000-0000-4000-8000-00000009310{id}"),
            "name": name, "layout":"normal", "mana_cost":"{0}", "type_line":kind,
            "oracle_text":oracle, "power":"2", "toughness":"2"})
            .to_string(),
        );
    }
    let pack = CardPack::from_json_lines(&rows.join("\n")).unwrap();
    let mut cards = [
        (HOST, B, ZoneKind::Battlefield),
        (AURA, A, ZoneKind::Battlefield),
        ("Return Kill", A, ZoneKind::Hand),
        ("Return Kill", A, ZoneKind::Hand),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (name, owner, zone))| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: (index == 1).then_some(0),
    })
    .collect::<Vec<_>>();
    for owner in [A, B] {
        cards.extend((0..4).map(|_| PuzzleCard {
            definition: pack.id_for_name("Forest").unwrap(),
            owner,
            zone: ZoneKind::Library,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([213; 16]),
        [213; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

fn object(engine: &MagicEngine, name: &str, zone: ZoneKind, owner: PlayerId) -> ObjectId {
    engine
        .objects_in(engine.location(zone, (zone != ZoneKind::Battlefield).then_some(owner)))
        .iter()
        .copied()
        .find(|id| engine.card_definition(*id) == engine.pack.id_for_name(name))
        .unwrap()
}

fn kill(engine: &mut MagicEngine, driver: &mut Driver) {
    if !matches!(engine.active_flow().priority, crate::state::PriorityState::Window { holder, .. } if holder == A)
    {
        driver.pass_holder(engine);
    }
    let host = object(engine, HOST, ZoneKind::Battlefield, B);
    let spell = object(engine, "Return Kill", ZoneKind::Hand, A);
    driver.cast_target(engine, A, spell, Target::Object(host));
    driver.pass_window(engine);
}

fn returned_scene() -> (MagicEngine, Driver) {
    let (mut engine, mut driver) = scene(
        "Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under its owner's control. Return this card to the battlefield attached to that creature at the beginning of the next end step.",
    );
    kill(&mut engine, &mut driver);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    (engine, driver)
}

fn move_object(engine: &mut MagicEngine, id: ObjectId, zone: ZoneKind, owner: PlayerId) {
    let role = if zone == ZoneKind::Battlefield {
        super::super::actions::permanent(owner, engine.state.next_timestamp, false)
    } else {
        ObjectRole::ZoneCard
    };
    test_support::move_to_zone(
        engine,
        id,
        zone,
        (zone != ZoneKind::Battlefield).then_some(owner),
        role,
        991,
    );
}

pub(in crate::game) fn delayed_aura_reattaches_repeatedly_with_checkpoint_and_replay() {
    let (mut engine, mut driver) = returned_scene();
    for cycle in 0..2 {
        driver.finish_turn(&mut engine);
        let aura = object(&engine, AURA, ZoneKind::Battlefield, A);
        let host = object(&engine, HOST, ZoneKind::Battlefield, B);
        assert_eq!(engine.rules_query().attached_object(aura), Some(host));
        driver.checkpoint(&engine);
        if cycle == 0 {
            kill(&mut engine, &mut driver);
            driver.resolve(&mut engine);
        }
    }
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

pub(in crate::game) fn delayed_aura_refuses_departed_host_and_new_host_incarnation() {
    for return_host in [false, true] {
        let (mut engine, _) = returned_scene();
        let host = object(&engine, HOST, ZoneKind::Battlefield, B);
        move_object(&mut engine, host, ZoneKind::Hand, B);
        if return_host {
            let host = object(&engine, HOST, ZoneKind::Hand, B);
            move_object(&mut engine, host, ZoneKind::Battlefield, B);
        }
        let mut driver = Driver::new();
        driver.next_command = 1000;
        driver.checkpoint(&engine);
        driver.finish_turn(&mut engine);
        object(&engine, AURA, ZoneKind::Graveyard, A);
    }
}

pub(in crate::game) fn delayed_aura_refuses_a_later_graveyard_incarnation() {
    let (mut engine, _) = returned_scene();
    let aura = object(&engine, AURA, ZoneKind::Graveyard, A);
    move_object(&mut engine, aura, ZoneKind::Hand, A);
    let aura = object(&engine, AURA, ZoneKind::Hand, A);
    move_object(&mut engine, aura, ZoneKind::Graveyard, A);
    let mut driver = Driver::new();
    driver.next_command = 1000;
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    object(&engine, AURA, ZoneKind::Graveyard, A);
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}

pub(in crate::game) fn entry_counter_is_in_the_return_transition() {
    let (mut engine, mut driver) = scene(
        "Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under your control with a +1/+1 counter on it.",
    );
    kill(&mut engine, &mut driver);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let host = object(&engine, HOST, ZoneKind::Battlefield, B);
    assert_eq!(engine.controller(host), Some(A));
    let counters = &engine.state.objects().get(host).unwrap().counters;
    assert_eq!(counters[&super::super::PLUS_ONE_PLUS_ONE_COUNTER].get(), 1);
    assert!(
        engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .any(|event| {
                let crate::state::MagicEventKind::ZoneChanged(batch) = &event.kind else {
                    return false;
                };
                batch
                    .transitions
                    .iter()
                    .flat_map(|transition| &transition.successors)
                    .any(|successor| {
                        successor.object.id == host && successor.object.counters == *counters
                    })
            })
    );
    driver.checkpoint(&engine);
}

pub(in crate::game) fn entry_counter_adds_to_the_creatures_intrinsic_counters() {
    let (mut engine, mut driver) = scene_with_host(
        "Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under your control with a +1/+1 counter on it.",
        "This creature enters with two +1/+1 counters on it.",
    );
    kill(&mut engine, &mut driver);
    driver.resolve(&mut engine);
    let host = object(&engine, HOST, ZoneKind::Battlefield, B);
    assert_eq!(
        engine.state.objects().get(host).unwrap().counters
            [&super::super::PLUS_ONE_PLUS_ONE_COUNTER]
            .get(),
        3
    );
    driver.checkpoint(&engine);
}

#[test]
fn the_trigger_returns_only_the_card_that_left_the_enchanted_creature() {
    use super::super::test_support::assert_recipient_roots;
    for moved_again in [false, true] {
        let (mut engine, mut driver) = scene(
            "Enchant creature\nEnchanted creature has toxic 2.\nWhen enchanted creature dies, return that card to the battlefield under your control.",
        );
        let original = object(&engine, HOST, ZoneKind::Battlefield, B);
        assert_recipient_roots(&engine);
        kill(&mut engine, &mut driver);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        let card = object(&engine, HOST, ZoneKind::Graveyard, B);
        if moved_again {
            move_object(&mut engine, card, ZoneKind::Hand, B);
            let card = object(&engine, HOST, ZoneKind::Hand, B);
            move_object(&mut engine, card, ZoneKind::Graveyard, B);
            // The fixture's out-of-band moves bypass the previous checkpoint.
            driver = Driver::new();
            driver.next_command = 1000;
            driver.checkpoint(&engine);
        }
        driver.resolve(&mut engine);
        object(&engine, AURA, ZoneKind::Graveyard, A);
        if moved_again {
            assert_ne!(card, object(&engine, HOST, ZoneKind::Graveyard, B));
        } else {
            let returned = object(&engine, HOST, ZoneKind::Battlefield, B);
            assert_ne!(original, returned);
            assert_eq!(engine.controller(returned), Some(A));
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}

#[test]
fn delayed_aura_enters_under_delayed_ability_controller() {
    let (mut engine, mut driver) = scene(
        "Enchant creature\nWhen enchanted creature dies, return that card to the battlefield under its owner's control. Return this card to the battlefield attached to that creature at the beginning of the next end step.",
    );
    let aura = object(&engine, AURA, ZoneKind::Battlefield, A);
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(aura).unwrap().role
    else {
        panic!("aura permanent")
    };
    permanent.base_controller = B;
    kill(&mut engine, &mut driver);
    driver.resolve(&mut engine);
    driver.finish_turn(&mut engine);
    let aura = object(&engine, AURA, ZoneKind::Battlefield, A);
    let host = object(&engine, HOST, ZoneKind::Battlefield, B);
    assert_eq!(engine.owner(aura), Some(A));
    assert_eq!(engine.controller(aura), Some(B));
    assert_eq!(engine.rules_query().attached_object(aura), Some(host));
}
