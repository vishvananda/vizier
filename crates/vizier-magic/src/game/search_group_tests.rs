use super::*;
use crate::game::test_support::{
    CARDS, Driver, MOUNTAIN, empty_board_command, engine_with_card_source_and_opening,
};
use vizier_core::MatchId;

fn position() -> MagicEngine {
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"grouped-search01"),
        CARDS,
        &[MOUNTAIN; 20],
        &[MOUNTAIN; 20],
        7,
    );
    engine.set_execution_mode(ExecutionMode::Search);
    engine.set_work_budget(1).unwrap();
    engine
}

#[test]
fn mixed_modes_fail_before_any_line_advances() {
    let first = position();
    for mode in [ExecutionMode::Production, ExecutionMode::Checked] {
        let mut engines = [first.clone(), first.clone()];
        engines[1].set_execution_mode(mode);
        assert_eq!(
            MagicEngine::run_search_group(
                &mut engines,
                |_, _| unreachable!(),
                |_, _| unreachable!()
            ),
            Err(1)
        );
        assert_eq!(engines[0].state(), first.state());
    }
}

#[test]
fn unequal_lines_and_a_rejection_match_independent_play() {
    let first = position();
    let mut engines = vec![first; 4];
    let mut references = engines.clone();
    let mut commands = Vec::new();
    let mut expected = Vec::new();
    for (index, limit) in [0, 5, 2, 25].into_iter().enumerate() {
        let engine = &mut references[index];
        let mut driver = Driver::new();
        let mut script = Vec::new();
        let mut outcomes = Vec::new();
        for step in 0..limit {
            let (player, command) = empty_board_command(engine);
            let mut meta = driver.meta(engine, player);
            if index == 2 && step == 1 {
                meta.match_id = MatchId([9; 16]);
            }
            script.push((meta, command.clone()));
            let outcome = engine.submit(meta, command);
            engine.discard_search_history();
            if index == 2 && step == 1 {
                assert!(matches!(outcome, MagicOutcome::Rejected(_)));
                script.push((meta, MagicCommand::PassPriority));
            } else {
                assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            }
            outcomes.push(outcome);
            driver.next_command += 1;
        }
        commands.push(script.into_iter());
        expected.push(outcomes);
    }
    let mut actual = vec![Vec::new(); engines.len()];
    let mut order = Vec::new();
    MagicEngine::run_search_group(
        &mut engines,
        |index, _| commands[index].next(),
        |index, outcome| {
            order.push(index);
            actual[index].push(outcome);
        },
    )
    .unwrap();
    assert_eq!(&order[..9], &[1, 2, 3, 1, 2, 3, 1, 3, 1]);
    assert_eq!(commands[2].len(), 1, "stop polling the rejected line");
    assert_eq!(actual, expected);
    for (engine, reference) in engines.iter().zip(references) {
        assert_eq!(engine.state(), reference.state());
        assert!(engine.batches.is_empty() && engine.idempotency.is_empty());
    }
}
