use super::destroy_event_recipient;
use vizier_rules::{ActionKind, Capability, Operation, ProgramKind, ValueType};

pub(crate) fn damaged_object_trigger_uses_typed_destroy_action() {
    let program = destroy_event_recipient(true);
    assert_eq!(program.kind, ProgramKind::TriggerResolution);
    assert_eq!(program.parameters.len(), 1);
    assert_eq!(program.parameters[0].value_type, ValueType::Object);
    assert!(
        program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::DestroyObject))
    );
    assert!(matches!(
        program.operations.as_slice(),
        [
            Operation::AsTarget { .. },
            Operation::ConstBool { value: true, .. },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                ..
            },
            Operation::Return,
        ]
    ));
}
