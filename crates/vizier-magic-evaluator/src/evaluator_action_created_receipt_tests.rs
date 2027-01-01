use super::{ProgramCapture, ProgramCaptureValue, ProgramEffect, RegisterFile, RuntimeValue};
use crate::state::ObjectReference;
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::AbilityDefId;
use vizier_core::ObjectId;
use vizier_rules::{ActionKind, Register, ScheduleBoundaryKind, ScheduleStep, ValueType};

#[test]
fn created_receipt_schedule_preserves_members_and_bounds() {
    let ability = AbilityDefId::from_index(3);
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::End);
    let inputs = [
        Register::new(0, ValueType::Ability),
        Register::new(1, ValueType::ScheduleBoundary),
    ];
    let mut registers = RegisterFile::new(2);
    registers.insert(0, RuntimeValue::Ability(ability));
    registers.insert(1, RuntimeValue::ScheduleBoundary(boundary));
    let objects = vec![
        ObjectReference::Live(ObjectId::from_parts(17, 1)),
        ObjectReference::Live(ObjectId::from_parts(17, 2)),
    ];
    for receipt in [
        Vec::new(),
        objects.clone(),
        vec![objects[0].clone(); usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)],
    ] {
        let captures = BTreeMap::from([
            (
                vizier_rules::CREATED_OBJECTS_CAPTURE,
                RuntimeValue::ObjectSet(receipt.clone()),
            ),
            (42, RuntimeValue::Int(99)),
        ]);
        let mut effects = Vec::new();
        super::evaluate_effect_action(
            ActionKind::ScheduleProgram,
            &inputs,
            &registers,
            &captures,
            &BTreeSet::new(),
            1,
            &mut effects,
        )
        .unwrap();
        let expected = receipt
            .into_iter()
            .enumerate()
            .map(|(index, object)| ProgramCapture {
                tag: u16::try_from(index).unwrap(),
                value: ProgramCaptureValue::Object(object),
            })
            .collect();
        assert_eq!(
            effects,
            vec![ProgramEffect::ScheduleProgram {
                ability,
                second: false,
                boundary,
                captures: expected
            }]
        );
    }
    let oversized = vec![objects[0].clone(); usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1];
    let captures = BTreeMap::from([(
        vizier_rules::CREATED_OBJECTS_CAPTURE,
        RuntimeValue::ObjectSet(oversized),
    )]);
    let mut effects = Vec::new();
    assert!(
        super::evaluate_effect_action(
            ActionKind::ScheduleProgram,
            &inputs,
            &registers,
            &captures,
            &BTreeSet::new(),
            1,
            &mut effects,
        )
        .is_err()
    );
    assert!(effects.is_empty());
}

#[test]
fn independent_step_link_requires_index_one_and_drops_the_first_capture() {
    let ability = AbilityDefId::from_index(3);
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::Upkeep);
    let inputs = [
        Register::new(0, ValueType::Ability),
        Register::new(1, ValueType::ScheduleBoundary),
        Register::new(2, ValueType::Int),
    ];
    for index in [-1, 0, 1, 2] {
        let mut registers = RegisterFile::new(3);
        registers.insert(0, RuntimeValue::Ability(ability));
        registers.insert(1, RuntimeValue::ScheduleBoundary(boundary));
        registers.insert(2, RuntimeValue::Int(index));
        let mut effects = Vec::new();
        let status = super::evaluate_effect_action(
            ActionKind::ScheduleProgram,
            &inputs,
            &registers,
            &BTreeMap::from([(42, RuntimeValue::Int(99))]),
            &BTreeSet::new(),
            1,
            &mut effects,
        );
        if index == 1 {
            status.unwrap();
            assert_eq!(
                effects,
                vec![ProgramEffect::ScheduleProgram {
                    ability,
                    boundary,
                    second: true,
                    captures: Vec::new(),
                }]
            );
        } else {
            assert!(status.is_err());
            assert!(effects.is_empty());
        }
    }
}
