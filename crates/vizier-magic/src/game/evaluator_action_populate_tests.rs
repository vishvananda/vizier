use super::{CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, RuntimeValue};
use vizier_core::PlayerId;
use vizier_rules::{Register, ValueType};

pub(crate) fn populate_preserves_controller_and_repetitions_and_rejects_negative_count() {
    let inputs = [
        Register::new(0, ValueType::Player),
        Register::new(1, ValueType::Int),
    ];
    let mut registers = RegisterFile::new(2);
    registers.insert(0, RuntimeValue::Player(PlayerId(2)));
    let mut effects = Vec::new();
    for count in [0, 1, 3] {
        registers.insert(1, RuntimeValue::Int(count));
        super::action::populate::evaluate(&inputs, &registers, &mut effects)
            .expect("valid repetition");
        if count == 0 {
            assert!(effects.is_empty());
        } else {
            assert_eq!(
                effects,
                vec![ProgramEffect::CoreAction(CoreActionEffect::Populate {
                    controller: PlayerId(2),
                    times: count
                })]
            );
            let requests = crate::game::resolution_evaluation::populate_requests_for_test(&effects);
            assert_eq!(
                requests,
                Some(
                    [crate::state::EvaluationRequest::Populate(
                        crate::state::PopulateInstruction {
                            controller: PlayerId(2),
                            remaining: count
                        }
                    )]
                    .into()
                )
            );
        }
        effects.clear();
    }
    registers.insert(1, RuntimeValue::Int(-1));
    assert_eq!(
        super::action::populate::evaluate(&inputs, &registers, &mut effects),
        Err(EvaluationError::InvalidActionCount(-1))
    );
    assert!(effects.is_empty());
    registers.insert(1, RuntimeValue::Int(1));
    registers.insert(0, RuntimeValue::Bool(true));
    assert!(super::action::populate::evaluate(&inputs, &registers, &mut effects).is_err());
}
