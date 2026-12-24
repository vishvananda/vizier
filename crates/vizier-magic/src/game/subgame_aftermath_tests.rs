use super::*;
use crate::game::evaluator::{ProgramEffect, RuntimeValue, evaluate};
use vizier_rules::Capability;

#[test]
fn subgame_aftermath_uses_the_selected_instances_life_and_exact_player_set() {
    let mut builder = vizier_content_magic_compiler::default_ruleset()
        .unwrap()
        .to_builder();
    builder.provide_capability(Capability::Subgames);
    let ruleset = builder.freeze().unwrap();
    let card = vizier_content_magic_compiler::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_json_line(
            include_str!("../../../../fixtures/cards/subgame.jsonl"),
            &ruleset,
        )
        .expect("staged subgame compiler");
    let program = &card.abilities[0].program;
    // Only the subgame return context supplies the set of participants.
    assert!(!crate::game::resolution_evaluation::handles(program));
    let mut engine = engine();
    let parent = engine.state.active_flow_address();
    let child = select_child(&mut engine);
    let a = PlayerId(1);
    let b = PlayerId(2);
    let cases = [
        (21, -11),
        (20, -10),
        (1, -1),
        (0, 0),
        (-3, 0),
        (i64::MAX, -(i64::MAX / 2 + 1)),
        (i64::MIN, 0),
    ];
    for (life, amount) in cases {
        engine
            .state
            .instances
            .get_mut(parent.game)
            .unwrap()
            .players
            .get_mut(&a)
            .unwrap()
            .life = GameInt::new(life);
        engine
            .state
            .instances
            .get_mut(parent.game)
            .unwrap()
            .players
            .get_mut(&b)
            .unwrap()
            .life = GameInt::new(9);
        engine.state.scheduler.active = parent;
        assert_eq!(
            evaluate(
                &engine.rules_query(),
                &ruleset,
                program,
                vec![RuntimeValue::PlayerSet(vec![a])]
            ),
            Ok(vec![ProgramEffect::LifeChange { player: a, amount }])
        );
        assert_eq!(
            evaluate(
                &engine.rules_query(),
                &ruleset,
                program,
                vec![RuntimeValue::PlayerSet(vec![b, a])]
            ),
            Ok(vec![
                ProgramEffect::LifeChange {
                    player: b,
                    amount: -5
                },
                ProgramEffect::LifeChange { player: a, amount }
            ])
        );
        assert_eq!(
            evaluate(
                &engine.rules_query(),
                &ruleset,
                program,
                vec![RuntimeValue::PlayerSet(Vec::new())]
            ),
            Ok(Vec::new())
        );
        engine.state.scheduler.active = child;
        assert_eq!(
            evaluate(
                &engine.rules_query(),
                &ruleset,
                program,
                vec![RuntimeValue::PlayerSet(vec![a])]
            ),
            Ok(vec![ProgramEffect::LifeChange {
                player: a,
                amount: -10
            }])
        );
    }
}
