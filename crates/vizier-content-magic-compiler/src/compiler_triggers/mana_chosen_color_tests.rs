use super::*;

pub(crate) fn source_chosen_color_mana_trigger_queries_the_aura_source() {
    let program = lower(1);
    assert_eq!(program.kind, ProgramKind::TriggerResolution);
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|value| value.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Object, ValueType::Player]
    );
    assert!(matches!(
        program.operations.as_slice(),
        [
            Operation::Query {
                kind: QueryKind::ObjectChosenColor,
                inputs,
                ..
            },
            Operation::ConstInt { value: 1, .. },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: action_inputs,
                ..
            },
            Operation::Return,
        ] if inputs == &[program.parameters[0]]
            && action_inputs.first() == Some(&program.parameters[1])
    ));
}
