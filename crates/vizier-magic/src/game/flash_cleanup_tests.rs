//! Casting-time and cleanup-boundary regressions on a generic printed subject.
use super::{
    MagicCommand, MagicEngine,
    test_support::{Driver, object_in},
};
use crate::{
    CardPack,
    state::{ObjectReference, ObjectRole, PhaseKind, StepKind, ZoneKind},
};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUBJECT: &str = "00000000-0000-4000-8000-00000000f226";
const TEXT: &str = "You may cast this spell as though it had flash. If you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes sacrifices it at the beginning of the next cleanup step.";

fn setup() -> (MagicEngine, Driver) {
    let source = serde_json::json!({"oracle_id":SUBJECT,"name":"Generic Cleanup Subject","layout":"normal","mana_cost":"{0}","type_line":"Enchantment","oracle_text":TEXT}).to_string();
    let pack = CardPack::from_json_lines(&source).unwrap();
    let card = pack.id_for_oracle(SUBJECT).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"cleanup-test-001"),
        [42; 32],
        pack,
        [(A, vec![card; 20]), (B, vec![card; 20])],
        3,
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

use super::test_support::assert_recipient_roots as roots;

pub(in crate::game) fn original_cast_window_is_locked_and_cleanup_trigger_uses_stack() {
    let (mut engine, mut driver) = setup();
    roots(&engine);
    let first = object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: first });
    let second = object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: second });
    let top = *engine.stack_objects().last().unwrap();
    let ObjectRole::Spell(spell) = &engine.state.active_object(top).unwrap().role else {
        panic!("spell");
    };
    assert!(spell.choices.cast_outside_sorcery_timing.is_outside());
    let copy = super::copy_spell_object::create(
        &engine,
        &ObjectReference::Live(top),
        A,
        top,
        spell.choices.clone(),
        None,
    )
    .unwrap();
    let ObjectRole::Spell(copy) = copy.role else {
        panic!("spell copy");
    };
    assert!(!copy.choices.cast_outside_sorcery_timing.is_outside());
    roots(&engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let expiring = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    roots(&engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    // The first spell was cast into an empty stack. It does not inherit the second's penalty.
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        2
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: Vec::new(),
            defender: B,
            bands: Vec::new(),
        },
    );
    while engine.active_flow().turn.step != Some(StepKind::End) {
        if matches!(
            engine.active_flow().priority,
            crate::state::PriorityState::Unavailable
        ) {
            driver.commit(
                &mut engine,
                B,
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            );
        } else {
            driver.pass_window(&mut engine);
        }
    }
    assert!(engine.state.active_object(expiring).is_some());
    assert!(engine.stack_objects().is_empty());
    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Cleanup));
    assert_eq!(engine.active_player(), Some(A));
    assert_eq!(engine.stack_objects().len(), 1);
    roots(&engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert!(engine.state.active_object(expiring).is_none());
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    roots(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(engine.active_player(), Some(B));
    assert_eq!(engine.active_flow().turn.phase, PhaseKind::Beginning);
    roots(&engine);
}

pub(in crate::game) fn back_face_timing_and_entry_follow_the_face_that_was_cast() {
    let id = "00000000-0000-4000-8000-00000000f227";
    let source = serde_json::json!({"oracle_id":id, "name":"Generic Front // Generic Cleanup Back", "layout":"modal_dfc", "card_faces":[{"name":"Generic Front", "type_line":"Creature", "mana_cost":"{0}", "oracle_text":"", "power":"2", "toughness":"2"}, {"name":"Generic Cleanup Back", "type_line":"Enchantment", "mana_cost":"{0}", "oracle_text":TEXT}]}).to_string();
    let pack = CardPack::from_json_lines(&source).unwrap();
    let card = pack.id_for_oracle(id).unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"cleanup-test-002"),
        [43; 32],
        pack,
        [(A, vec![card; 20]), (B, vec![card; 20])],
        2,
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    driver.pass_window(&mut engine);
    assert_eq!(
        engine.active_flow().turn.step,
        Some(StepKind::BeginningOfCombat)
    );
    let object = object_in(&engine, Some(A), ZoneKind::Hand, id);
    driver.rejected(
        &mut engine,
        A,
        MagicCommand::CastSpell { object },
        super::CommandRejection::SorceryTiming,
    );
    roots(&engine);
    driver.commit(&mut engine, A, MagicCommand::PlayBackFace { object });
    let stack = *engine.stack_objects().last().unwrap();
    let ObjectRole::Spell(spell) = &engine.state.active_object(stack).unwrap().role else {
        panic!("spell");
    };
    assert!(spell.choices.cast_outside_sorcery_timing.is_outside());
    roots(&engine);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    object_in(&engine, None, ZoneKind::Battlefield, id);
    roots(&engine);
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    object_in(&engine, Some(A), ZoneKind::Graveyard, id);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    roots(&engine);
}
