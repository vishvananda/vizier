//! Node static selectors track controller, subtype, and source (rules 604.1 and 611.3).
use super::test_support::{
    Driver, assert_recipient_roots, engine_with_cardpack_and_opening, move_to_zone,
    node_fixture_pack, object_in,
};
use crate::MagicEngine;
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};

const ELF: &str = "00000000-0000-4000-8000-00000000f841";
const BEAR: &str = "00000000-0000-4000-8000-00000000f842";

fn enter(engine: &mut MagicEngine, id: ObjectId, controller: PlayerId) {
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        engine,
        id,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: controller,
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        7,
    );
}

#[test]
fn typed_selector_affects_only_other_controlled_elves() {
    let elf = serde_json::json!({"oracle_id":ELF,"name":"Selector Elf","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","power":"1","toughness":"1","oracle_text":"Other Elf creatures you control get +1/+1 and have trample."});
    let bear = serde_json::json!({"oracle_id":BEAR,"name":"Selector Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","power":"2","toughness":"2","oracle_text":""});
    let pack = node_fixture_pack(&format!("{elf}\n{bear}"));
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([124; 16]), pack, &[ELF; 40], &[BEAR; 40], 4);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ELF);
    enter(&mut engine, source, PlayerId(1));
    let source = object_in(&engine, None, ZoneKind::Battlefield, ELF);
    let target = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ELF);
    enter(&mut engine, target, PlayerId(1));
    let elves: Vec<_> = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|id| engine.card_definition(*id) == engine.pack.id_for_oracle(ELF))
        .collect();
    assert_eq!(elves.len(), 2);
    for elf in &elves {
        let characteristics = engine.current_characteristics(*elf).unwrap();
        assert_eq!(characteristics.power.unwrap().get(), 2);
        assert!(engine.object_has_keyword(*elf, "Trample"));
    }
    let bear = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, BEAR);
    enter(&mut engine, bear, PlayerId(1));
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
    assert!(!engine.object_has_keyword(bear, "Trample"));
    let opposing = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ELF);
    enter(&mut engine, opposing, PlayerId(2));
    let opposing = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| {
            engine.card_definition(*id) == engine.pack.id_for_oracle(ELF) && !elves.contains(id)
        })
        .unwrap();
    assert_eq!(
        engine
            .current_characteristics(opposing)
            .unwrap()
            .power
            .unwrap()
            .get(),
        1
    );
    assert!(!engine.object_has_keyword(opposing, "Trample"));
    assert_recipient_roots(&engine);
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        8,
    );
    let survivor = elves.into_iter().find(|id| *id != source).unwrap();
    assert_eq!(
        engine
            .current_characteristics(survivor)
            .unwrap()
            .power
            .unwrap()
            .get(),
        1
    );
    assert!(!engine.object_has_keyword(survivor, "Trample"));
    assert_recipient_roots(&engine);
}
