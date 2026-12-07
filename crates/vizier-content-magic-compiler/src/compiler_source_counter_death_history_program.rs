fn death_history_counter_program(counter: CounterKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::CreaturesDiedThisTurn,
                inputs: Vec::new(),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}
