//! The aggregate selector observes only requested public positions, never hidden tails.
use super::*;

fn operations(count: i64, maximum: u16) -> Vec<Operation> {
    let players = Register::new(2, ValueType::PlayerSet);
    let count_reg = Register::new(3, ValueType::Int);
    let tops = Register::new(4, ValueType::ObjectSet);
    let total = Register::new(5, ValueType::Int);
    vec![
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: vec![],
            maximum: 2,
        },
        Operation::ConstInt {
            out: count_reg,
            value: count,
        },
        Operation::Select {
            out: tops,
            selector: SelectorKind::TopLibraryCardsOfPlayers,
            inputs: vec![players, count_reg],
            maximum,
        },
        Operation::Query {
            out: total,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![tops],
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![Register::new(0, ValueType::Player), total],
        },
        Operation::Return,
    ]
}

fn captured_tops_ignore_hidden_tails_and_count_each_player() {
    let knowledge = partial(100, &[31], &[(0, 31)]);
    assert_eq!(
        run(knowledge, operations(1, 2)),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(1),
            amount: 2
        }])
    );
}

fn unknown_top_and_aggregate_overflow_are_refused() {
    assert_eq!(
        run(partial(100, &[], &[]), operations(1, 2)),
        Err(EvaluationError::UnavailableSelectorQuery(
            SelectorKind::TopLibraryCardsOfPlayers
        ))
    );
    assert_eq!(
        run(partial(100, &[31], &[(0, 31)]), operations(1, 1)),
        Err(EvaluationError::InvalidActionCount(1))
    );
    assert_eq!(
        run(partial(100, &[], &[]), operations(-1, 2)),
        Err(EvaluationError::InvalidActionCount(-1))
    );
}

pub(super) fn assert_library_top_contract() {
    captured_tops_ignore_hidden_tails_and_count_each_player();
    unknown_top_and_aggregate_overflow_are_refused();
}
