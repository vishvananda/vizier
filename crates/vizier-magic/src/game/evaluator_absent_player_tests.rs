use super::*;

#[test]
fn absent_active_player_skips_only_dependent_instructions() {
    let controller = Register::new(0, ValueType::Player);
    let active = Register::new(1, ValueType::Player);
    let one = Register::new(2, ValueType::Int);
    let hand_size = Register::new(3, ValueType::Int);
    let increased = Register::new(4, ValueType::Int);
    let condition = Register::new(5, ValueType::Bool);
    let target = Register::new(6, ValueType::Target);
    let duration = Register::new(7, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]),
        operations: vec![
            Operation::ConstInt { out: one, value: 1 },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, one],
            },
            Operation::Query {
                out: active,
                kind: QueryKind::ActivePlayer,
                inputs: Vec::new(),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![active, one],
            },
            Operation::Query {
                out: hand_size,
                kind: QueryKind::PlayerHandSize,
                inputs: vec![active],
            },
            Operation::CheckedAdd {
                out: increased,
                left: hand_size,
                right: one,
            },
            Operation::CompareInt {
                out: condition,
                comparison: IntegerComparison::Equal,
                left: increased,
                right: one,
            },
            Operation::If {
                condition,
                then_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![controller, one],
                }],
                else_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![controller, one],
                }],
            },
            Operation::AsTarget {
                out: target,
                input: active,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ConstCapturedRule {
                out: Register::new(8, ValueType::CapturedRule),
                value: vizier_rules::CapturedRuleKind::AttackIfAble,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs: vec![Register::new(8, ValueType::CapturedRule), target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, one],
            },
            Operation::Return,
        ],
    };
    assert_independent_life_gain(&program, 2);
}

#[test]
fn absent_active_player_propagates_through_regions_selections_and_iteration() {
    let controller = Register::new(0, ValueType::Player);
    let active = Register::new(1, ValueType::Player);
    let region = Register::new(2, ValueType::Region);
    let objects = Register::new(3, ValueType::ObjectSet);
    let object = Register::new(4, ValueType::Object);
    let count = Register::new(5, ValueType::Int);
    let one = Register::new(6, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: active,
                kind: QueryKind::ActivePlayer,
                inputs: Vec::new(),
            },
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Hand,
                owner: Some(active),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![region],
                maximum: 8,
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: 8,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![controller, one],
                }],
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![objects],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, count],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, one],
            },
            Operation::Return,
        ],
    };
    assert_independent_life_gain(&program, 1);
}

fn assert_independent_life_gain(program: &Program, count: usize) {
    vizier_rules::verify(program, &vizier_rules::NativeRegistry::default())
        .expect("well-typed absence regression");
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().unwrap();
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            program,
            vec![RuntimeValue::Player(PlayerId(2))],
        ),
        Ok(vec![
            ProgramEffect::LifeChange {
                player: PlayerId(2),
                amount: 1,
            };
            count
        ]),
    );
}
