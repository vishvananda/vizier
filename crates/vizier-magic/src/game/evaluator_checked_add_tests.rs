use super::*;

#[test]
fn checked_addition_produces_a_typed_integer_result() {
    crate::game::evaluator::action::player::life_drain::tests::drain_preserves_selected_players_and_refuses_negative_amounts();
    let player = Register::new(0, ValueType::Player);
    let two = Register::new(1, ValueType::Int);
    let three = Register::new(2, ValueType::Int);
    let five = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::LifeChangeProposal]),
        operations: vec![
            Operation::ConstInt { out: two, value: 2 },
            Operation::ConstInt {
                out: three,
                value: 3,
            },
            Operation::CheckedAdd {
                out: five,
                left: two,
                right: three,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, five],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::LifeChangeProposal);
    let ruleset = builder.freeze().expect("ruleset");

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(PlayerId(7))],
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(7),
            amount: 5,
        }])
    );
}
