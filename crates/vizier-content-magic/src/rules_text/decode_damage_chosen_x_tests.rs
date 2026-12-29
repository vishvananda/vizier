use super::*;

fn damage_and_gain() -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let amount = Register::new(2, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player, amount],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::default(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn decodes_chosen_x_damage_and_controller_gain() {
    super::source_power::tests::decodes_damage_sources_power_as_star();
    super::source_power::tests::does_not_decode_a_different_objects_power_as_source_power();
    super::duration_attached::tests::reads_duration_inputs_from_an_attached_effect_action();
    let program = damage_and_gain();
    let decoder = ProgramDecoder::new(&program).expect("decoder");
    assert_eq!(
        decoder
            .targeted_damage_and_controller_life_gain()
            .expect("damage and gain"),
        (
            NumberExpr::Variable(NumberVariable::ChosenX),
            NumberExpr::Variable(NumberVariable::ChosenX),
        )
    );
}

pub(crate) fn rejects_unbound_amount_and_wrong_life_recipient() {
    let mut program = damage_and_gain();
    program.parameters.pop();
    assert!(
        ProgramDecoder::new(&program)
            .unwrap()
            .targeted_damage_and_controller_life_gain()
            .is_err()
    );
    let mut program = damage_and_gain();
    if let Operation::ProposeEvent { inputs, .. } = &mut program.operations[2] {
        inputs[0] = program.parameters[0];
    }
    assert!(
        ProgramDecoder::new(&program)
            .unwrap()
            .targeted_damage_and_controller_life_gain()
            .is_err()
    );
    let mut program = damage_and_gain();
    program.parameters.push(Register::new(3, ValueType::Int));
    assert!(
        ProgramDecoder::new(&program)
            .unwrap()
            .targeted_damage_and_controller_life_gain()
            .is_err()
    );
}

// The compiler selects the shared battlefield and then applies a typed
// predicate each time the instruction reads the count.
fn counted_damage_and_gain() -> Program {
    let mut program = damage_and_gain();
    program.parameters.pop();
    let target = program.parameters[0];
    let player = program.parameters[1];
    let count = |base: u16| {
        let region = Register::new(base, ValueType::Region);
        let candidates = Register::new(base + 1, ValueType::ObjectSet);
        let selected = Register::new(base + 2, ValueType::ObjectSet);
        let amount = Register::new(base + 3, ValueType::Int);
        (
            vec![
                Operation::ResolveRegion {
                    out: region,
                    kind: RegionKind::Battlefield,
                    owner: None,
                },
                Operation::Select {
                    out: candidates,
                    selector: SelectorKind::ObjectsInRegion,
                    inputs: vec![region],
                    maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::SelectMatching {
                    out: selected,
                    objects: candidates,
                    predicate: ObjectPredicate::All(vec![
                        ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
                        ObjectPredicate::ControlledBy(0),
                    ]),
                    inputs: vec![player],
                    maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                },
                Operation::Query {
                    out: amount,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![selected],
                },
            ],
            amount,
        )
    };
    let (mut first, damage) = count(3);
    let (second, life) = count(7);
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    operations.append(&mut first);
    operations.push(Operation::ProposeEvent {
        kind: ProposalKind::Damage,
        inputs: vec![target, damage],
    });
    operations.extend(second);
    operations.push(Operation::ProposeEvent {
        kind: ProposalKind::LifeChange,
        inputs: vec![player, life],
    });
    operations.push(Operation::Return);
    program.operations = operations;
    program
}

#[test]
fn damage_and_gain_distinguishes_announced_x_from_a_resolution_count() {
    let x = NumberExpr::Variable(NumberVariable::ChosenX);
    let announced = damage_and_gain();
    let decoder = ProgramDecoder::new(&announced).unwrap();
    assert_eq!(
        decoder.targeted_damage_and_controller_life_gain().unwrap(),
        (x.clone(), x.clone())
    );
    assert_eq!(decoder.paired_damage_and_life().unwrap(), x);

    let counted = counted_damage_and_gain();
    let decoder = ProgramDecoder::new(&counted).unwrap();
    let count = NumberExpr::Extension(crate::NumberQuery::ControlledCreatureCount);
    assert_eq!(
        decoder.targeted_damage_and_controller_life_gain().unwrap(),
        (count.clone(), count.clone())
    );
    assert_eq!(decoder.paired_damage_and_life().unwrap(), count);
}

#[test]
fn damage_and_gain_rejects_mismatched_count_and_bindings() {
    let original = counted_damage_and_gain();
    let rejects = |program: &Program| {
        assert!(
            ProgramDecoder::new(program)
                .map_or(true, |decoder| decoder.paired_damage_and_life().is_err())
        );
    };
    let mut wrong = original.clone();
    if let Operation::SelectMatching { predicate, .. } = &mut wrong.operations[3] {
        *predicate = ObjectPredicate::All(vec![
            ObjectPredicate::CardTypes(PermanentType::Land.runtime_bit()),
            ObjectPredicate::ControlledBy(0),
        ]);
    }
    rejects(&wrong);
    let mut wrong = original.clone();
    if let Operation::SelectMatching { inputs, .. } = &mut wrong.operations[8] {
        inputs[0] = Register::new(20, ValueType::Player);
    }
    rejects(&wrong);
    let mut wrong = original.clone();
    if let Operation::Query { inputs, .. } = &mut wrong.operations[9] {
        inputs[0] = Register::new(4, ValueType::ObjectSet);
    }
    rejects(&wrong);
    let mut wrong = original.clone();
    if let Operation::ProposeEvent { inputs, .. } = &mut wrong.operations[10] {
        inputs[0] = wrong.parameters[0];
    }
    rejects(&wrong);
    let mut wrong = original.clone();
    if let Operation::ProposeEvent { inputs, .. } = &mut wrong.operations[5] {
        inputs[0] = Register::new(20, ValueType::Target);
    }
    rejects(&wrong);
    let mut wrong = original.clone();
    wrong.operations.insert(
        1,
        Operation::ConstInt {
            out: Register::new(20, ValueType::Int),
            value: 1,
        },
    );
    rejects(&wrong);
    let mut wrong = original.clone();
    if let Operation::Query { kind, .. } = &mut wrong.operations[9] {
        *kind = QueryKind::RegionObjectCount;
    }
    rejects(&wrong);
    let mut wrong = original.clone();
    wrong.operations.insert(
        1,
        Operation::Capture {
            capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
            value: Register::new(20, ValueType::Object),
        },
    );
    rejects(&wrong);
    let mut wrong = original;
    if let Operation::SelectMatching { predicate, .. } = &mut wrong.operations[8] {
        *predicate = ObjectPredicate::All(vec![
            ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
            ObjectPredicate::ControlledByOpponentOf(0),
        ]);
    }
    rejects(&wrong);
}

#[test]
fn damage_and_gain_rejects_a_non_integer_parameter_as_announced_x() {
    let mut program = damage_and_gain();
    let ability = Register::new(2, ValueType::Ability);
    program.parameters[2] = ability;
    if let Operation::ProposeEvent { inputs, .. } = &mut program.operations[1] {
        inputs[1] = ability;
    }
    if let Operation::ProposeEvent { inputs, .. } = &mut program.operations[2] {
        inputs[1] = ability;
    }
    assert!(ProgramDecoder::new(&program).map_or(true, |decoder| {
        decoder.targeted_damage_and_controller_life_gain().is_err()
    }));
}
