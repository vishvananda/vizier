use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, IR_VERSION, Operation, Program, ProgramKind, RegionKind,
    Register, ValueType,
};

use super::ProgramDecoder;

pub(super) fn trigger_surveil_requires_its_controllers_library_and_graveyard() {
    let controller = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let graveyard = Register::new(2, ValueType::Region);
    let count = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(controller),
            },
            Operation::ConstInt {
                out: count,
                value: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                inputs: vec![controller, controller, count],
                continuation_slot: None,
                item_bound: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![controller, library, count, graveyard],
                continuation_slot: Some(0),
                item_bound: 3,
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        ProgramDecoder::new(&program).unwrap().surveil_count(),
        Ok(3)
    );
    for mutation in 0..5 {
        let mut invalid = program.clone();
        match mutation {
            0 => invalid.kind = ProgramKind::ActivatedCost,
            1 => {
                if let Operation::ResolveRegion { kind, .. } = &mut invalid.operations[1] {
                    *kind = RegionKind::Library;
                }
            }
            2 => {
                if let Operation::ResolveRegion { owner, .. } = &mut invalid.operations[1] {
                    *owner = Some(Register::new(4, ValueType::Player));
                }
            }
            3 => {
                if let Operation::ApplyAction { inputs, .. } = &mut invalid.operations[3] {
                    inputs[1] = Register::new(4, ValueType::Player);
                }
            }
            _ => {
                if let Operation::ConstInt { value, .. } = &mut invalid.operations[2] {
                    *value = 0;
                }
            }
        }
        assert!(
            ProgramDecoder::new(&invalid)
                .unwrap()
                .surveil_count()
                .is_err(),
            "{mutation}"
        );
    }
}
