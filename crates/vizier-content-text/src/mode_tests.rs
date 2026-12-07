use crate::mode::{LoweredMode, ModeLoweringError, lower_modes};
use vizier_rules::VerificationReport;

fn body(value: u32) -> LoweredMode<u32, u32> {
    LoweredMode {
        targets: vec![value, value + 10],
        program: value,
        verification: VerificationReport {
            worst_case_work: u64::from(value),
            register_count: 2,
            continuation_count: 1,
        },
    }
}

#[test]
fn mode_lowering_preserves_branch_scopes_and_ordinals() {
    crate::top_region_move_tests::counted_moves_keep_constant_and_variable_operands_and_caller_regions();
    let modes = lower_modes(&[7, 3], |value| Ok::<_, ()>(body(*value))).unwrap();
    for (mode, (ordinal, value)) in modes.iter().zip([(1, 7), (2, 3)]) {
        assert_eq!(mode.ordinal, ordinal);
        assert_eq!(mode.targets, [value, value + 10]);
        assert_eq!(mode.program, value);
        assert_eq!(mode.verification, body(value).verification);
    }
}

#[test]
fn mode_lowering_stops_at_first_refusal() {
    let mut visited = Vec::new();
    let result = lower_modes(&[7, 3, 9], |value| {
        visited.push(*value);
        if *value == 3 {
            Err("unsupported branch")
        } else {
            Ok(body(*value))
        }
    });
    assert_eq!(result, Err(ModeLoweringError::Body("unsupported branch")));
    assert_eq!(visited, [7, 3]);
}
