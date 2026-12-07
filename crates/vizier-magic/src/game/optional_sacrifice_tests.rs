use super::*;

const DEMON: &str = "00000000-0000-4000-8000-000000000249";
const ARTIFACT: &str = "00000000-0000-4000-8000-000000000250";

fn optional_sacrifice_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000249","name":"Any Artifact Demon","layout":"normal","mana_cost":"{4}{B}{B}","type_line":"Creature — Phyrexian Demon","oracle_text":"Flying\nFirst strike\nAt the beginning of your upkeep, you may sacrifice an artifact. If you don't, tap this creature and it deals 2 damage to you.","power":"6","toughness":"6","keywords":["Flying","First strike"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000250","name":"Any Relic","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Golem","oracle_text":"","power":"1","toughness":"1"}"#,
    )
}

fn begin_upkeep_resolution(engine: &mut MagicEngine, driver: &mut Driver) -> MagicOutcome {
    driver.finish_turn(engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("upkeep priority")
    };
    driver.commit(engine, holder, MagicCommand::PassPriority);
    let PriorityState::Window { holder, .. } = engine.active_flow().priority else {
        panic!("second upkeep priority")
    };
    driver.submit(
        engine,
        holder,
        MagicCommand::PassPriority,
        "resolve optional sacrifice trigger".to_owned(),
    )
}

#[test]
fn optional_sacrifice_can_be_declined() {
    crate::game::optional_resolution::modular_tests::modular_optional_placement_and_decline_survive_checkpoint();
    let cards = optional_sacrifice_cards();
    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"opt-sac-decline1"),
        &cards,
        &[],
        &[DEMON, ARTIFACT],
    );
    let demon = second[0];
    let outcome = begin_upkeep_resolution(&mut engine, &mut driver);
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("optional sacrifice decision: {outcome:?}")
    };
    assert!(
        engine
            .project(PlayerId(2))
            .object_choice
            .expect("choice")
            .cancelable
    );
    let outcome = engine.submit(driver.meta(&engine, PlayerId(2)), decision.cancel());
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 18);
    assert!(matches!(
        &engine.state.objects().get(demon).expect("demon").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
}

#[test]
fn optional_sacrifice_can_be_paid_with_a_matching_permanent() {
    let cards = optional_sacrifice_cards();
    let (mut engine, _, mut driver, _, second) = setup_battlefield(
        MatchId(*b"opt-sac-artifact"),
        &cards,
        &[],
        &[DEMON, ARTIFACT],
    );
    let demon = second[0];
    let artifact = second[1];
    let outcome = begin_upkeep_resolution(&mut engine, &mut driver);
    let MagicOutcome::SuspendedObjectChoice(decision) = outcome else {
        panic!("optional sacrifice decision: {outcome:?}")
    };
    assert_eq!(decision.candidates, [artifact]);
    let outcome = engine.submit(
        driver.meta(&engine, PlayerId(2)),
        decision.choose(artifact).expect("artifact choice"),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 20);
    assert!(engine.state.objects().get(artifact).is_none());
    assert!(matches!(
        &engine.state.objects().get(demon).expect("demon").role,
        ObjectRole::Permanent(permanent) if !permanent.tapped
    ));
}

#[test]
fn unavailable_optional_sacrifice_uses_the_same_fallback() {
    let cards = optional_sacrifice_cards();
    let (mut engine, _, mut driver, _, second) =
        setup_battlefield(MatchId(*b"opt-sac-no-card!"), &cards, &[], &[DEMON]);
    let demon = second[0];
    let outcome = begin_upkeep_resolution(&mut engine, &mut driver);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 18);
    assert!(matches!(
        &engine.state.objects().get(demon).expect("demon").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
}
