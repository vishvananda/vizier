//! Missing query support must not become a proven absent rule subject.
use super::*;

fn lookup_program(kind: QueryKind) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let one = Register::new(2, ValueType::Int);
    let value_type = if kind == QueryKind::ActivePlayer {
        ValueType::Player
    } else {
        ValueType::Object
    };
    let looked_up = Register::new(3, value_type);
    let target = Register::new(4, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller, source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
            Capability::TapStateProposal,
        ]),
        operations: vec![
            Operation::ConstInt { out: one, value: 1 },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, one],
            },
            Operation::Query {
                out: looked_up,
                kind,
                inputs: if kind == QueryKind::ActivePlayer {
                    Vec::new()
                } else {
                    vec![source]
                },
            },
            Operation::AsTarget {
                out: target,
                input: looked_up,
            },
            Operation::ConstBool {
                out: Register::new(5, ValueType::Bool),
                value: true,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::TapState,
                inputs: vec![target, Register::new(5, ValueType::Bool)],
            },
            Operation::Return,
        ],
    }
}

fn lookup_result(
    queries: &dyn super::super::RuntimeQueries,
    kind: QueryKind,
) -> Result<Vec<ProgramEffect>, EvaluationError> {
    let program = lookup_program(kind);
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().unwrap();
    evaluate(
        queries,
        &ruleset,
        &program,
        vec![
            RuntimeValue::Player(PlayerId(1)),
            RuntimeValue::Object(ObjectReference::Live(ObjectId::from_parts(9, 1))),
        ],
    )
}

#[test]
fn unavailable_lookup_aborts_without_returning_independent_proposals() {
    for kind in [
        QueryKind::ActivePlayer,
        QueryKind::CurrentObject,
        QueryKind::ImmediateSuccessor,
    ] {
        // This adapter has participants, but does not implement either lookup.
        // Default query support is unknown, not an empty active turn or object.
        assert_eq!(
            lookup_result(&OrderedPlayers(vec![PlayerId(1)]), kind),
            Err(EvaluationError::UnavailableStateQuery(kind))
        );
    }
}

#[test]
fn proven_absence_still_skips_only_dependent_proposals() {
    crate::game::query::context::aura_tests::indirect_source_successors_remain_absent_in_recipient_roots();
    crate::game::query::context::aura_tests::immediate_successor_is_exactly_one_departure_and_survives_checkpoint();
    crate::game::query::context::aura_tests::named_token_mana_cost_reaches_value_devotion_targets_and_copy_values();
    for kind in [
        QueryKind::ActivePlayer,
        QueryKind::CurrentObject,
        QueryKind::ImmediateSuccessor,
    ] {
        assert_eq!(
            lookup_result(&NoQueries, kind),
            Ok(vec![ProgramEffect::LifeChange {
                player: PlayerId(1),
                amount: 1,
            }])
        );
    }
}
