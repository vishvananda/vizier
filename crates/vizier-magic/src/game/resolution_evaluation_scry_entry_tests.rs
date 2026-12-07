use vizier_core::{MatchId, PlayerId};

use crate::game::test_support::{Driver, engine_with_cardpack_and_opening, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicOutcome};

pub(super) fn entry_scry_uses_existing_resumable_evaluator() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Generic Entry Scry Creature","layout":"normal","type_line":"Creature — Wizard","mana_cost":"{0}","power":"1","toughness":"3","oracle_text":"When this creature enters, scry 2."}"#;
    let pack = crate::game::test_support::oracle_fixture_pack(source);
    let definition = &pack.catalog().abilities[0];
    let (program, _) = pack
        .verified_program(definition.primary_program().unwrap())
        .unwrap();
    assert!(super::supports_invocation(definition, program));
    assert!(
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::PlayerDecision)
    );
    assert!(
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(
                vizier_rules::ActionKind::ReorderRegionTop,
            ))
    );

    let oracle = "00000000-0000-4000-8000-000000000001";
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"entry-scry-test!"),
        pack,
        &[oracle; 6],
        &[oracle; 6],
        1,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let player = PlayerId(1);
    let subject = object_in(&engine, Some(player), ZoneKind::Hand, oracle);
    let library = engine.location(ZoneKind::Library, Some(player));
    let mut expected = engine.objects_in(library).to_vec();
    let other_library = engine.location(ZoneKind::Library, Some(PlayerId(2)));
    let untouched = engine.objects_in(other_library).to_vec();
    driver.commit(
        &mut engine,
        player,
        MagicCommand::CastSpell { object: subject },
    );
    let mut bottom = None;
    for _ in 0..4 {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::Committed(_) => {}
            MagicOutcome::SuspendedObjectGroup(decision) => {
                bottom = Some(decision);
                break;
            }
            other => panic!("entry trigger resolution: {other:?}"),
        }
    }
    let bottom = bottom.expect("entry scry asks for bottom selection");
    assert_eq!(bottom.player, player);
    assert_eq!((bottom.minimum, bottom.maximum), (0, 2));
    driver.checkpoint(&engine);
    let top = driver.submit(
        &mut engine,
        player,
        bottom.choose(Vec::new()).unwrap(),
        String::new(),
    );
    let MagicOutcome::SuspendedObjectGroup(top) = top else {
        panic!("top order: {top:?}");
    };
    assert_eq!((top.minimum, top.maximum), (2, 2));
    driver.checkpoint(&engine);
    let mut reordered = top.candidates.clone();
    reordered.reverse();
    driver.commit(&mut engine, player, top.choose(reordered).unwrap());
    let length = expected.len();
    expected.swap(length - 1, length - 2);
    assert_eq!(engine.objects_in(library), expected);
    assert_eq!(engine.objects_in(other_library), untouched);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
    );
}
