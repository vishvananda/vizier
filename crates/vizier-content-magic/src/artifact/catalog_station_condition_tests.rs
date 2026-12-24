use super::*;
use vizier_rules::{ContributionKind, Operation, ProgramKind, Register, ValueType};

pub(super) fn conditional_station_axes_are_admitted_and_malformed_guards_refused() {
    let pack = crate::test_packs::supported();
    let mut catalog = pack.catalog;
    let ability = catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.kind == crate::AbilityKind::Static && !ability.static_contributions.is_empty()
        })
        .expect("static ability")
        .clone();
    let mut contribution = ability.static_contributions[0].clone();
    contribution.condition = Some(PermanentSetCondition {
        quantifier: PermanentSetQuantifier::SourceCounterCountAtLeast {
            counter: crate::CounterKind::Charge,
            count: 3,
        },
        predicate: PermanentSetPredicate::default(),
        negated: false,
    });
    let value = Register::new(0, ValueType::Int);
    let another = Register::new(1, ValueType::Int);
    let color = Register::new(2, ValueType::Int);
    let mut program = catalog
        .program(contribution.program)
        .expect("program")
        .clone();
    program.kind = ProgramKind::ContinuousContribution;
    program.parameters.clear();
    program.captures.clear();
    program.required_capabilities.clear();
    for operations in [
        vec![
            Operation::ConstInt {
                out: value,
                value: 4,
            },
            Operation::ConstInt {
                out: another,
                value: 5,
            },
            Operation::ConstInt {
                out: color,
                value: -1,
            },
            Operation::EmitContribution {
                kind: ContributionKind::Animate,
                inputs: vec![value, another, color],
            },
            Operation::Return,
        ],
        vec![
            Operation::ConstInt {
                out: value,
                value: crate::GrantedKeyword::Flying.runtime_tag(),
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantKeyword,
                inputs: vec![value],
            },
            Operation::ConstInt {
                out: another,
                value: crate::GrantedKeyword::Haste.runtime_tag(),
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantKeyword,
                inputs: vec![another],
            },
            Operation::Return,
        ],
    ] {
        program.operations = operations;
        catalog.programs[contribution.program.index() as usize] = program.clone();
        validate_static(&catalog, &ability, &contribution).expect("conditional station axis");
        if matches!(
            crate::decode_static_operation(&program),
            Ok(crate::StaticOperation::AnimateBasicLand { .. })
        ) {
            let mut recursive = contribution.clone();
            let condition = recursive.condition.as_mut().unwrap();
            condition.quantifier = PermanentSetQuantifier::AnyPermanent;
            condition.predicate.card_types =
                vec![catalog.registries.card_types.id_for("Creature").unwrap()];
            assert_eq!(
                validate_static(&catalog, &ability, &recursive),
                Err(ArtifactError::InvalidReference),
                "early animation admits a counter guard, not a recursive derived-set guard"
            );
        }
        let mut invalid = contribution.clone();
        invalid.condition.as_mut().expect("condition").negated = true;
        assert_eq!(
            validate_static(&catalog, &ability, &invalid),
            Err(ArtifactError::InvalidReference)
        );
        let mut invalid = ability.clone();
        invalid.kind = crate::AbilityKind::Activated;
        assert_eq!(
            validate_static(&catalog, &invalid, &contribution),
            Err(ArtifactError::InvalidReference)
        );
    }
    program.operations = vec![
        Operation::ConstInt {
            out: value,
            value: 1,
        },
        Operation::EmitContribution {
            kind: ContributionKind::SetColorSet,
            inputs: vec![value],
        },
        Operation::Return,
    ];
    catalog.programs[contribution.program.index() as usize] = program.clone();
    validate_static(&catalog, &ability, &contribution).expect("conditional color");
    // A change of control admits no such guard.
    program.operations = vec![
        Operation::EmitContribution {
            kind: ContributionKind::SetController,
            inputs: Vec::new(),
        },
        Operation::Return,
    ];
    assert_eq!(
        crate::decode_static_operations(&program).map(|operations| operations.len()),
        Ok(1)
    );
    catalog.programs[contribution.program.index() as usize] = program;
    assert_eq!(
        validate_static(&catalog, &ability, &contribution),
        Err(ArtifactError::InvalidReference)
    );
}
