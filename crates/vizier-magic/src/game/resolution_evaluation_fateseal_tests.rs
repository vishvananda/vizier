//! The two parts of fateseal share one opponent's private inspection.
use crate::game::test_support::{
    Driver, engine_with_cardpack_and_opening, object_in, oracle_fixture_pack,
};
use crate::state::{DecisionValue, MagicEventKind, ZoneKind};
use crate::{MagicCommand, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

#[test]
fn fateseal_reuses_the_opponents_window_without_scry_receipts() {
    const ORACLE: &str = "00000000-0000-4000-8000-00000000fa83";
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000fa83","name":"Window Probe","layout":"normal","type_line":"Instant","mana_cost":"{0}","oracle_text":"Fateseal 3.","keywords":["Fateseal"]}"#;
    let pack = oracle_fixture_pack(source);
    let mut game =
        engine_with_cardpack_and_opening(MatchId([87; 16]), pack, &[ORACLE; 5], &[ORACLE; 5], 1);
    let (a, b) = (PlayerId(1), PlayerId(2));
    let mut driver = Driver::new();
    driver.enter_main(&mut game);
    let spell = object_in(&game, Some(a), ZoneKind::Hand, ORACLE);
    let own = game.location(ZoneKind::Library, Some(a));
    let other = game.location(ZoneKind::Library, Some(b));
    let kept = game.objects_in(own).to_vec();
    let original = game.objects_in(other).to_vec();
    let top = original.iter().rev().take(3).copied().collect::<Vec<_>>();
    driver.commit(&mut game, a, MagicCommand::CastSpell { object: spell });
    assert!(matches!(
        driver.pass_holder(&mut game),
        MagicOutcome::Committed(_)
    ));
    // Starting resolution commits the resolving flag and publishes the
    // opponent choice on that same boundary.
    assert!(matches!(
        driver.pass_holder(&mut game),
        MagicOutcome::Committed(_)
    ));
    let opponent = game.pending_value_decision().expect("opponent selection");
    driver.next_command = game.pending_command_id().unwrap().0;
    assert_eq!(opponent.candidates, vec![DecisionValue::Player(b)]);
    driver.checkpoint(&game);
    let command = MagicCommand::ChooseValue {
        decision_id: opponent.id,
        decision_revision: opponent.expected_revision,
        value: DecisionValue::Player(b),
    };
    let MagicOutcome::SuspendedObjectGroup(bottom) =
        driver.submit(&mut game, a, command, String::new())
    else {
        panic!("expected bottom selection");
    };
    assert_eq!(bottom.candidates, top);
    assert_eq!(
        super::visible_library_objects(&game, a),
        Some((b, top.clone()))
    );
    assert_eq!(super::visible_library_objects(&game, b), None);
    driver.checkpoint(&game);
    let MagicOutcome::SuspendedObjectGroup(order) = driver.submit(
        &mut game,
        a,
        bottom.choose(vec![top[1]]).unwrap(),
        String::new(),
    ) else {
        panic!("expected remaining top order");
    };
    assert_eq!(game.objects_in(other), original);
    assert_eq!(order.candidates, vec![top[0], top[2]]);
    assert_eq!(
        super::visible_library_objects(&game, a),
        Some((b, top.clone()))
    );
    driver.checkpoint(&game);
    let mut evaluation = game.in_flight.as_ref().unwrap().evaluation.clone().unwrap();
    let answer = vec![top[2], top[0]];
    let plan = super::apply_answer(&game, &mut evaluation, &answer).unwrap();
    assert!(matches!(
        plan.before.as_slice(),
        [MagicEventKind::RegionReordered(_)]
    ));
    assert!(plan.after.is_empty());
    driver.commit(&mut game, a, order.choose(answer).unwrap());
    let mut expected = vec![top[1]];
    expected.extend_from_slice(&original[..original.len() - 3]);
    expected.extend([top[0], top[2]]);
    assert_eq!(game.objects_in(other), expected);
    assert_eq!(game.objects_in(own), kept);
    assert_eq!(super::visible_library_objects(&game, a), None);
}
