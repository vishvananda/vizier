//! The new Oracle form executes through the ordinary shared damage batch.
use super::test_support::Driver;
use crate::state::{ObjectRole, ZoneKind};
use crate::{CardPack, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, ObjectId, PlayerId};

fn marked(engine: &MagicEngine, object: ObjectId) -> i64 {
    let ObjectRole::Permanent(permanent) = &engine.state.active_object(object).unwrap().role else {
        panic!("permanent");
    };
    permanent.damage.marked.get()
}

fn setup(amount: i64) -> (MagicEngine, ObjectId, ObjectId, Vec<ObjectId>) {
    setup_with_oracle(&format!(
        "When this creature enters, it deals {amount} damage to each other creature."
    ))
}

fn setup_with_oracle(oracle: &str) -> (MagicEngine, ObjectId, ObjectId, Vec<ObjectId>) {
    let mut cards = vec![serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000008232", "name":"Generic Entry Pulse",
        "layout":"normal", "mana_cost":"{0}", "type_line":"Creature", "power":"2", "toughness":"2",
        "oracle_text":oracle,
    })];
    for (suffix, name, types, text) in [
        (
            "8233",
            "Generic Damage Survivor",
            "Artifact Creature",
            "Hexproof",
        ),
        ("8234", "Generic Noncreature", "Artifact", "{T}: Add {C}."),
        ("8235", "Generic Later Creature", "Creature", ""),
        (
            "8236",
            "Generic Return Spell",
            "Instant",
            "Return target creature to its owner's hand.",
        ),
    ] {
        cards.push(serde_json::json!({
            "oracle_id":format!("00000000-0000-4000-8000-00000000{suffix}"), "name":name,
            "layout":"normal", "mana_cost":"{0}", "type_line":types, "power":"1", "toughness":"9", "oracle_text":text,
        }));
    }
    let lines = cards
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let pack = CardPack::from_json_lines(&lines).unwrap();
    let pulse = pack.id_for_name("Generic Entry Pulse").unwrap();
    let survivor = pack.id_for_name("Generic Damage Survivor").unwrap();
    let prop = pack.id_for_name("Generic Noncreature").unwrap();
    let later = pack.id_for_name("Generic Later Creature").unwrap();
    let bounce = pack.id_for_name("Generic Return Spell").unwrap();
    let cards = [
        (pulse, PlayerId(1), ZoneKind::Hand),
        (survivor, PlayerId(1), ZoneKind::Battlefield),
        (survivor, PlayerId(2), ZoneKind::Battlefield),
        (prop, PlayerId(2), ZoneKind::Battlefield),
        (later, PlayerId(1), ZoneKind::Hand),
        (bounce, PlayerId(1), ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(definition, owner, zone)| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let engine = MagicEngine::new_puzzle(
        MatchId([87; 16]),
        [87; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
    let source = hand[0];
    let later = hand[1];
    let battlefield = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    (engine, source, later, battlefield)
}

pub(crate) fn entry_other_damage_hits_both_controllers_once_and_ignores_noncreatures_and_later_entries()
 {
    for amount in [1, 3, 4] {
        let (mut engine, source, later, battlefield) = setup(amount);
        let mut driver = Driver::new();
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: source },
        );
        for _ in 0..2 {
            driver.pass_holder(&mut engine);
        }
        driver.checkpoint(&engine);
        assert_eq!(engine.stack_objects().len(), 1, "one entry trigger");
        driver.resolve(&mut engine);
        let source = *engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .last()
            .unwrap();
        assert_eq!(marked(&engine, source), 0);
        for target in &battlefield[..2] {
            assert_eq!(marked(&engine, *target), amount);
        }
        assert_eq!(
            engine.state.active_object(battlefield[2]).unwrap().location,
            engine.location(ZoneKind::Battlefield, None)
        );
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: later },
        );
        driver.resolve(&mut engine);
        assert!(engine.stack_objects().is_empty());
        for target in &battlefield[..2] {
            assert_eq!(marked(&engine, *target), amount);
        }
        for player in [PlayerId(1), PlayerId(2)] {
            assert_eq!(engine.player(player).unwrap().life.get(), 20);
        }
        driver.checkpoint(&engine);
    }
}

pub(crate) fn entry_other_damage_still_resolves_after_source_leaves() {
    let (mut engine, source, _, battlefield) = setup(3);
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..2 {
        driver.pass_holder(&mut engine);
    }
    let source = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .last()
        .unwrap();
    let bounce = *engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .last()
        .unwrap();
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        bounce,
        crate::Target::Object(source),
    );
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    for target in &battlefield[..2] {
        assert_eq!(marked(&engine, *target), 3);
    }
    assert!(engine.stack_objects().is_empty());
}

pub(crate) fn energy_gain_precedes_choice_and_paid_damage_is_a_separate_trigger() {
    let (mut engine, source, _, battlefield) = setup_with_oracle(
        "When this creature enters, you get {E}{E}. Then you may pay one or more {E}. When you do, this creature deals that much damage to each other creature.",
    );
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..4 {
        driver.pass_holder(&mut engine);
    }
    let choice = engine.pending_variable_decision().unwrap_or_else(|| {
        panic!(
            "no energy choice: counters={:?}, stack={:?}, cursor={:?}, resolving={:?}",
            engine.player(PlayerId(1)).unwrap().counters,
            engine.stack_objects(),
            engine.in_flight,
            engine.active_flow().stack.resolving
        )
    });
    assert_eq!(choice.variables[0].minimum.get(), 1);
    assert_eq!(choice.variables[0].maximum.get(), 2);
    for target in &battlefield[..2] {
        assert_eq!(marked(&engine, *target), 0);
    }
    driver.checkpoint(&engine);
    driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseVariables {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            variables: vec![crate::VariableSelection {
                variable: crate::state::VariableId(0),
                value: 1_i64.into(),
            }],
        },
    );
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "separate reflexive trigger"
    );
    for target in &battlefield[..2] {
        assert_eq!(marked(&engine, *target), 0);
    }
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    for target in &battlefield[..2] {
        assert_eq!(marked(&engine, *target), 1);
    }
}
