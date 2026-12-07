use super::*;

const RAIDERS: &str = "00000000-0000-4000-8000-000000000250";

fn cards() -> String {
    format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000250","name":"Any Raiders","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Human Warrior","oracle_text":"At the beginning of your end step, if this creature didn't attack this turn, it deals 2 damage to you unless it came under your control this turn.","power":"2","toughness":"3","keywords":[],"produced_mana":null}"#,
    )
}

#[test]
fn continuously_controlled_nonattacker_damages_its_controller_at_end_step() {
    let (mut engine, _, mut driver, _, _) =
        setup_battlefield(MatchId(*b"end-step-raider1"), &cards(), &[RAIDERS], &[]);

    driver.finish_turn(&mut engine);

    assert_eq!(engine.player(PlayerId(1)).expect("player").life.get(), 18);
}
