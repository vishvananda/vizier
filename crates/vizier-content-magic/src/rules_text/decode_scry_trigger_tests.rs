use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, IR_VERSION, Operation, Program, ProgramKind, RegionKind,
    Register, ValueType,
};

use super::ProgramDecoder;

pub(crate) fn trigger_scry_decoding_requires_the_controllers_library_as_destination() {
    crate::rules_text::render::spell_cantrip_render::tests::splits_a_typed_controller_draw_tail();
    crate::rules_text::render::spell_cantrip_render::tests::leaves_a_standalone_draw_program_intact(
    );
    crate::rules_text::render::spell_cantrip_render::tests::rejects_a_draw_that_is_not_the_final_resolution_clause();
    super::surveil_trigger_tests::trigger_surveil_requires_its_controllers_library_and_graveyard();
    let controller = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let count = Register::new(2, ValueType::Int);
    let mut program = Program {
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
            Operation::ConstInt {
                out: count,
                value: 2,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![controller, library, count, library],
                continuation_slot: Some(0),
                item_bound: 2,
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        ProgramDecoder::new(&program).unwrap().scry_count(false),
        Ok(2)
    );
    program.kind = ProgramKind::ActivatedCost;
    assert!(
        ProgramDecoder::new(&program)
            .unwrap()
            .scry_count(false)
            .is_err()
    );
    program.kind = ProgramKind::TriggerResolution;
    if let Operation::ResolveRegion { kind, .. } = &mut program.operations[0] {
        *kind = RegionKind::Hand;
    }
    assert!(
        ProgramDecoder::new(&program)
            .unwrap()
            .scry_count(false)
            .is_err()
    );
    if let Operation::ResolveRegion { kind, owner, .. } = &mut program.operations[0] {
        *kind = RegionKind::Library;
        *owner = Some(Register::new(3, ValueType::Player));
    }
    assert!(
        ProgramDecoder::new(&program)
            .unwrap()
            .scry_count(false)
            .is_err()
    );
}
