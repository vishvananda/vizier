use super::*;
use crate::state::{EvaluatedProposal, EvaluationGroup, ObjectLocation, RegionId, TargetRef};
use vizier_rules::ProposalKind;

fn explicit_damage_sources_survive_work_slices_and_keep_object_incarnations() {
    use crate::state::ObjectReference;
    use vizier_core::ObjectId;
    use vizier_rules::{CaptureKind, CaptureSpec, DAMAGE_SOURCE_CAPTURE};

    let first = Register::new(0, ValueType::Object);
    let second = Register::new(1, ValueType::Target);
    let recipient = Register::new(2, ValueType::Target);
    let amount = Register::new(3, ValueType::Int);
    let second_object = Register::new(4, ValueType::Object);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![first, second, recipient, amount],
        captures: vec![CaptureSpec {
            tag: DAMAGE_SOURCE_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DamageProposal]),
        operations: vec![
            Operation::Capture {
                capture_tag: DAMAGE_SOURCE_CAPTURE,
                value: first,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![recipient, amount],
            },
            Operation::Query {
                out: second_object,
                kind: QueryKind::TargetObject,
                inputs: vec![second],
            },
            Operation::Capture {
                capture_tag: DAMAGE_SOURCE_CAPTURE,
                value: second_object,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![recipient, amount],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().unwrap();
    let report = ruleset.verify(&program).unwrap();
    let first_object = ObjectReference::Live(ObjectId::from_parts(17, 1));
    let second_object = ObjectReference::Live(ObjectId::from_parts(17, 2));
    let recipient = TargetRef::Player(PlayerId(2));
    let arguments = vec![
        RuntimeValue::Object(first_object.clone()),
        RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(17, 2))),
        RuntimeValue::Target(recipient.clone()),
        RuntimeValue::Int(3),
    ];
    let initial = Continuation::new(
        &program,
        arguments.clone(),
        report.register_count,
        report.worst_case_work,
    )
    .unwrap();
    let expected = vec![ProgramEffect::Damage {
        target: recipient,
        amount: 3,
    }];
    let mut cursor = initial.clone();
    for source in [first_object, second_object] {
        assert_eq!(
            cursor
                .resume(&NoQueries, &ruleset, &program, Mode::UntilEffect)
                .unwrap()
                .effects,
            expected
        );
        assert_eq!(
            cursor.state.captures.get(&DAMAGE_SOURCE_CAPTURE),
            Some(&RuntimeValue::Object(source))
        );
        cursor.validate_for_program(&program, report).unwrap();
    }
    assert!(
        cursor
            .resume(&NoQueries, &ruleset, &program, Mode::Drain)
            .unwrap()
            .effects
            .is_empty()
    );
    for budget in [0, 1, 2, 3, 7, 100] {
        let mut sliced = initial.clone();
        assert_eq!(
            super::work_tests::sliced(&mut sliced, &program, &ruleset, budget),
            [expected.clone(), expected.clone()].concat()
        );
        assert_eq!(sliced, cursor);
    }
    let mut wrong_domain = arguments;
    wrong_domain[1] = RuntimeValue::Target(TargetRef::Player(PlayerId(1)));
    let mut cursor = Continuation::new(
        &program,
        wrong_domain,
        report.register_count,
        report.worst_case_work,
    )
    .unwrap();
    assert_eq!(
        cursor
            .resume(&NoQueries, &ruleset, &program, Mode::Drain)
            .err(),
        Some(super::super::EvaluationError::InvalidObjectReference)
    );
    program.captures[0].value_type = ValueType::Target;
    assert!(ruleset.verify(&program).is_err());
    program.captures[0].value_type = ValueType::Object;
    program.kind = ProgramKind::ContinuousContribution;
    assert!(ruleset.verify(&program).is_err());
}

#[test]
fn simultaneous_damage_work_slices_retain_one_batch_and_reject_wrong_group_domains() {
    explicit_damage_sources_survive_work_slices_and_keep_object_incarnations();
    let targets = Register::new(0, ValueType::TargetSet);
    let amount = Register::new(1, ValueType::Int);
    let item = Register::new(2, ValueType::Target);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![targets, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::DamageProposal]),
        operations: vec![
            Operation::Simultaneous {
                maximum: 2,
                operations: vec![Operation::ForEach {
                    collection: targets,
                    item,
                    maximum: 2,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![item, amount],
                    }],
                }],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::DamageProposal);
    let ruleset = builder.freeze().unwrap();
    let report = ruleset.verify(&program).unwrap();
    let recipients = [PlayerId(1), PlayerId(2)].map(TargetRef::Player);
    let initial = Continuation::new(
        &program,
        vec![
            RuntimeValue::TargetSet(recipients.to_vec()),
            RuntimeValue::Int(4),
        ],
        report.register_count,
        report.worst_case_work,
    )
    .unwrap();
    let expected = vec![ProgramEffect::Proposal(EvaluatedProposal::DamageBatch {
        recipients: recipients.into_iter().map(|target| (target, 4)).collect(),
    })];
    let mut drained = initial.clone();
    assert_eq!(
        drained
            .resume(&NoQueries, &ruleset, &program, Mode::Drain)
            .unwrap()
            .effects,
        expected
    );
    for budget in [0, 1, 2, 3, 7, 100] {
        let mut cursor = initial.clone();
        assert_eq!(
            super::work_tests::sliced(&mut cursor, &program, &ruleset, budget),
            expected
        );
        assert_eq!(cursor, drained);
    }
    let mut partial = initial.clone();
    assert!(
        partial
            .resume(
                &NoQueries,
                &ruleset,
                &program,
                Mode::Slice {
                    work: 3
                        + vizier_rules::work_price::ITERATION
                        + vizier_rules::work_price::PROPOSAL
                }
            )
            .unwrap()
            .effects
            .is_empty()
    );
    partial.validate_for_program(&program, report).unwrap();
    let Some(EvaluationGroup::Simultaneous { effects, .. }) = &mut partial.cursor.frames[0].group
    else {
        unreachable!()
    };
    assert_eq!(effects.len(), 1);
    effects[0] = EvaluatedProposal::ZoneMove(crate::state::EvaluatedZoneMove::ordinary(
        TargetRef::Player(PlayerId(1)),
        ObjectLocation {
            region: RegionId::from_index(8),
            container: None,
        },
        PlayerId(1),
    ));
    assert!(partial.validate_for_program(&program, report).is_err());
    let Operation::Simultaneous { maximum, .. } = &mut program.operations[0] else {
        unreachable!()
    };
    *maximum = 1;
    let report = ruleset.verify(&program).unwrap();
    let mut cursor = Continuation::new(
        &program,
        vec![
            RuntimeValue::TargetSet(vec![TargetRef::Player(PlayerId(1)); 2]),
            RuntimeValue::Int(4),
        ],
        report.register_count,
        report.worst_case_work,
    )
    .unwrap();
    assert_eq!(
        cursor
            .resume(&NoQueries, &ruleset, &program, Mode::Drain)
            .err(),
        Some(super::super::EvaluationError::SelectionBoundExceeded {
            actual: 2,
            maximum: 1
        })
    );
}
